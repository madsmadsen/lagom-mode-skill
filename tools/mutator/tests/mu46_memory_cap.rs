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

/// The binary, started with the four signals reset (or `SIGHUP` ignored), and the processes of
/// its test command. Drop kills all of them, so a failed test leaves no process.
struct Port {
    child: std::process::Child,
    group: Option<i32>,
    sleeper: Option<i32>,
}

impl Drop for Port {
    fn drop(&mut self) {
        // SAFETY: plain `kill` calls on ids that this test started.
        unsafe {
            libc::kill(self.child.id() as i32, libc::SIGKILL);
            if let Some(group) = self.group {
                libc::kill(-group, libc::SIGKILL);
            }
            if let Some(sleeper) = self.sleeper {
                libc::kill(sleeper, libc::SIGKILL);
            }
        }
        let _ = self.child.wait();
    }
}

const DEADLINE: std::time::Duration = std::time::Duration::from_secs(10);

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !done() {
        assert!(start.elapsed() < DEADLINE, "timed out: {what}");
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn gone(id: i32) -> bool {
    // SAFETY: signal 0 only checks that the process or group exists.
    let result = unsafe { libc::kill(id, 0) };
    result == -1 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

fn start_port(dir: &std::path::Path, marker: &std::path::Path, ignore_hup: bool) -> Port {
    let command = format!("sleep 30 & echo \"$$ $!\" > '{}'; wait", marker.display());
    let args = ["--no-coverage", "--max-workers", "1", "--test-command"];
    start_port_with(
        dir,
        args.iter().copied().chain([command.as_str()]),
        ignore_hup,
    )
}

fn start_port_with<'a>(
    dir: &std::path::Path,
    args: impl IntoIterator<Item = &'a str>,
    ignore_hup: bool,
) -> Port {
    use std::os::unix::process::CommandExt;
    let mut process = std::process::Command::new(common::bin());
    process
        .args(args)
        .current_dir(dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    // SAFETY: the closure only calls `signal`, which is async-signal-safe.
    unsafe {
        process.pre_exec(move || {
            for signal in [libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGHUP] {
                libc::signal(signal, libc::SIG_DFL);
            }
            if ignore_hup {
                libc::signal(libc::SIGHUP, libc::SIG_IGN);
            }
            Ok(())
        });
    }
    Port {
        child: process.spawn().expect("spawn mutator"),
        group: None,
        sleeper: None,
    }
}

/// Waits for the marker file, checks the process group of the shell, and records the ids.
fn wait_for_the_test_command(port: &mut Port, marker: &std::path::Path) {
    let mut ids = None;
    wait_until("the test command wrote its ids", || {
        let text = std::fs::read_to_string(marker).unwrap_or_default();
        let parsed: Vec<i32> = text
            .split_whitespace()
            .filter_map(|w| w.parse().ok())
            .collect();
        ids = (parsed.len() == 2).then(|| (parsed[0], parsed[1]));
        ids.is_some()
    });
    let (shell, sleeper) = ids.expect("ids");
    port.group = Some(shell);
    port.sleeper = Some(sleeper);
    // SAFETY: `getpgid` only reads the group of a live process.
    let (shell_group, port_group) =
        unsafe { (libc::getpgid(shell), libc::getpgid(port.child.id() as i32)) };
    assert_eq!(shell_group, shell, "the shell leads its own group");
    assert_ne!(port_group, shell, "the port is not in that group");
}

fn wait_for_exit(port: &mut Port) -> std::process::ExitStatus {
    let mut status = None;
    wait_until("the port ended", || {
        status = port.child.try_wait().expect("try_wait");
        status.is_some()
    });
    status.expect("status")
}

fn signal_kills_the_groups(signal: i32) {
    use std::os::unix::process::ExitStatusExt;
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    git_commit_all(dir.path());
    let scratch = tempfile::tempdir().expect("scratch");
    let marker = scratch.path().join("ids");
    let mut port = start_port(dir.path(), &marker, false);
    wait_for_the_test_command(&mut port, &marker);
    // SAFETY: the port is a child of this test.
    unsafe { libc::kill(port.child.id() as i32, signal) };
    assert_eq!(wait_for_exit(&mut port).signal(), Some(signal));
    let (group, sleeper) = (port.group.expect("group"), port.sleeper.expect("sleeper"));
    wait_until("the sleep ended", || gone(sleeper));
    wait_until("the group ended", || gone(-group));
}

// AC-44 case 8 (MU-46 rule 7): a signal to the port kills the running test group and ends the
// port by that signal.
#[test]
fn mu_46_sigterm_kills_the_test_groups() {
    signal_kills_the_groups(libc::SIGTERM);
}

#[test]
fn mu_46_sigint_kills_the_test_groups() {
    signal_kills_the_groups(libc::SIGINT);
}

#[test]
fn mu_46_sigquit_kills_the_test_groups() {
    signal_kills_the_groups(libc::SIGQUIT);
}

#[test]
fn mu_46_sighup_kills_the_test_groups() {
    signal_kills_the_groups(libc::SIGHUP);
}

// AC-44 case 8 (MU-46 rule 7): a `SIGHUP` that the port ignores stays ignored, and a `SIGTERM`
// still ends the port and the group.
#[test]
fn mu_46_ignored_sighup_stays_ignored() {
    use std::os::unix::process::ExitStatusExt;
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    git_commit_all(dir.path());
    let scratch = tempfile::tempdir().expect("scratch");
    let marker = scratch.path().join("ids");
    let mut port = start_port(dir.path(), &marker, true);
    wait_for_the_test_command(&mut port, &marker);
    let (group, sleeper) = (port.group.expect("group"), port.sleeper.expect("sleeper"));
    // SAFETY: the port is a child of this test.
    unsafe { libc::kill(port.child.id() as i32, libc::SIGHUP) };
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(
        port.child.try_wait().expect("try_wait").is_none(),
        "the port lives"
    );
    assert!(!gone(sleeper), "the test group lives");
    // SAFETY: as above.
    unsafe { libc::kill(port.child.id() as i32, libc::SIGTERM) };
    assert_eq!(wait_for_exit(&mut port).signal(), Some(libc::SIGTERM));
    wait_until("the sleep ended", || gone(sleeper));
    wait_until("the group ended", || gone(-group));
}

// AC-44 case 12 (MU-46 rule 8): a `SIGTERM` to the port also kills the group of a running
// `--coverage-only` command, which runs in its own session.
#[test]
fn mu_46_sigterm_kills_the_group_of_a_coverage_command() {
    use std::os::unix::process::ExitStatusExt;
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    git_commit_all(dir.path());
    let scratch = tempfile::tempdir().expect("scratch");
    let marker = scratch.path().join("ids");
    let command = format!("sleep 30 & echo \"$$ $!\" > '{}'; wait", marker.display());
    let mut port = start_port_with(
        dir.path(),
        ["--coverage-only", "--coverage-command", command.as_str()],
        false,
    );
    wait_for_the_test_command(&mut port, &marker);
    let (group, sleeper) = (port.group.expect("group"), port.sleeper.expect("sleeper"));
    // SAFETY: the port is a child of this test.
    unsafe { libc::kill(port.child.id() as i32, libc::SIGTERM) };
    assert_eq!(wait_for_exit(&mut port).signal(), Some(libc::SIGTERM));
    wait_until("the sleep ended", || gone(sleeper));
    wait_until("the group ended", || gone(-group));
}
