// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Fix memory-cap (MU-46, AC-44). The original has no memory limit, so each test here fails on
//! its behavior.

mod common;

use common::{git_commit_all, project, run, write};

const M_PY: &str = "def f(a, b):\n    return a < b\n";
const HUGE: &str = "99999999999";

/// The numbers of the notice line `Memory budget <b> MiB: the cap of <c> MiB lowered ...`.
fn notice_numbers(stderr: &str) -> Option<(u64, u64)> {
    let line = stderr
        .lines()
        .find(|line| line.starts_with("Memory budget "))?;
    let words: Vec<&str> = line.split_whitespace().collect();
    assert_eq!(words.last(), Some(&"--max-memory-mb."), "{line}");
    let budget = words.get(2)?.parse().ok()?;
    let cap = words.get(7)?.parse().ok()?;
    Some((budget, cap))
}

// AC-44 case 2 (MU-46 rule 3): a value above any real cap prints the notice, with a cap that
// is a positive number of MiB and a budget that equals it.
#[test]
fn mu_46_a_value_above_the_cap_prints_the_notice() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    git_commit_all(dir.path());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--max-workers",
            "1",
            "--max-memory-mb",
            HUGE,
            "--test-command",
            "true",
        ],
    );
    let (budget, cap) = notice_numbers(&out.stderr).unwrap_or_else(|| panic!("{}", out.stderr));
    assert!(cap > 0, "{}", out.stderr);
    assert_eq!(budget, cap, "{}", out.stderr);
    assert_eq!(out.stderr.matches("Memory budget ").count(), 1);
}

// AC-44 case 4 (MU-46 rule 3): a run that starts no test command prints no notice.
#[test]
fn mu_46_no_notice_when_no_test_command_starts() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    git_commit_all(dir.path());
    let kill = "grep -q 'a < b' src/m.py";
    let first = run(
        dir.path(),
        &[
            "--no-coverage",
            "--max-workers",
            "1",
            "--test-command",
            kill,
        ],
    );
    assert_eq!(first.code, 0, "{}", first.stderr);
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--max-workers",
            "1",
            "--max-memory-mb",
            HUGE,
            "--test-command",
            kill,
        ],
    );
    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(!out.stderr.contains("Memory budget"), "{}", out.stderr);
}

// AC-44 case 13 (MU-46 rule 10): the help text names the cap and the budget.
#[test]
fn mu_46_the_help_text_names_the_cap() {
    let dir = project();
    let out = run(dir.path(), &["--help"]);
    assert_eq!(out.code, 0);
    let help = out.stdout.split_whitespace().collect::<Vec<_>>().join(" ");
    for want in [
        "The memory of all test commands together",
        "The value 0 and the default give 50 percent of the host memory.",
        "The cap is 80 percent of the host memory",
        "Default: 3, at most half the cores, at least one.",
    ] {
        assert!(help.contains(want), "missing {want:?} in:\n{help}");
    }
}

/// A test command that holds about 200 MiB of touched memory for half a second and then fails
/// when its source file differs from the copy of the original. Every worker directory it runs
/// in is logged.
fn holding_command(original: &str, log: &str) -> String {
    format!(
        "case \"$(basename \"$PWD\")\" in worker-*) basename \"$PWD\" >> '{log}';; esac; \
         python3 -c \"import time; b = bytearray(200 * 1024 * 1024); \
         b[::4096] = b'x' * len(b[::4096]); time.sleep(0.5)\"; cmp -s src/m.py '{original}'"
    )
}

fn verdicts(stdout: &str) -> Vec<String> {
    let mut lines: Vec<String> = stdout
        .lines()
        .filter(|line| line.starts_with("KILLED") || line.starts_with("SURVIVED"))
        .map(str::to_owned)
        .collect();
    lines.sort();
    lines
}

// AC-44 case 14 (MU-46 rules 4 and 11): with a budget of 300 MiB, two workers whose test command
// holds about 200 MiB each cannot run together. One gives way, waits and runs again, so the
// verdicts are the same as with one worker, and no mutant counts as survived for its memory.
#[test]
fn mu_46_two_workers_give_the_same_verdicts_as_one_worker() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    if cores < 4 {
        eprintln!("SKIP: needs 4 cores");
        return;
    }
    let source = "def f(a, b):\n    return a < b\n\n\ndef g(a, b):\n    return a > b\n\n\ndef h(a, b):\n    return a == b\n";
    let scratch = tempfile::tempdir().unwrap();
    let original = scratch.path().join("m.py");
    std::fs::write(&original, source).unwrap();
    let run_with = |workers: &str| {
        let dir = project();
        write(dir.path(), "src/m.py", source);
        git_commit_all(dir.path());
        let log = scratch.path().join(format!("workers-{workers}.log"));
        let command = holding_command(&original.to_string_lossy(), &log.to_string_lossy());
        let out = run(
            dir.path(),
            &[
                "--no-coverage",
                "--max-workers",
                workers,
                "--max-memory-mb",
                "300",
                "--test-command",
                &command,
            ],
        );
        let ran: std::collections::BTreeSet<String> = std::fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        (out, ran)
    };
    let (one, one_dirs) = run_with("1");
    let (two, two_dirs) = run_with("2");
    assert_eq!(one.code, 0, "{}\n{}", one.stdout, one.stderr);
    assert_eq!(two.code, 0, "{}\n{}", two.stdout, two.stderr);
    assert!(!two.stdout.contains("SURVIVED"), "{}", two.stdout);
    assert_eq!(verdicts(&one.stdout), verdicts(&two.stdout));
    assert!(!verdicts(&two.stdout).is_empty(), "{}", two.stdout);
    assert_eq!(one_dirs.len(), 1, "{one_dirs:?}");
    assert_eq!(two_dirs.len(), 2, "{two_dirs:?}");
}
