// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-39 (AC-38): the option `--fast-test-command <command>`. The port runs the fast command
//! before the full command for each mutant, and it runs both as baselines. The mutant timeout
//! comes from the full baseline only, and the fast command is killed like any other run.

mod common;

use common::{logged, project, run, snapshots, write};
use std::path::Path;

const M_PY: &str = "def f(a, b):\n    return a < b\n";
const TWO_SITES: &str = "def f(a, b):\n    return a < b and a != 0\n";

/// The count of the lines of `log` that are `text`.
fn count(log: &Path, text: &str) -> usize {
    logged(log)
        .iter()
        .filter(|line| line.as_str() == text)
        .count()
}

/// MU-39, AC-38: `--help` lists the option.
#[test]
fn mu_39_ac_38_help_lists_the_fast_test_command() {
    let dir = project();
    let out = run(dir.path(), &["--help"]);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(
        out.stdout.contains("--fast-test-command <cmd>"),
        "stdout: {}",
        out.stdout
    );
}

/// MU-39 rule 1, AC-38: with one worker the full baseline runs first and the fast baseline
/// second. Each mutant then runs the fast command before the full command.
#[test]
fn mu_39_ac_38_one_worker_runs_the_full_baseline_then_the_fast_one() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let full = format!("echo full >> '{}'; exit 0", log.display());
    let fast = format!("echo fast >> '{}'; exit 0", log.display());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            &full,
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 3,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert_eq!(
        logged(&log),
        ["full", "fast", "fast", "full"],
        "the baselines run first, then the mutant"
    );
}

/// MU-39 rule 1, AC-38: a failed full baseline gives exit 2, names the full command, and runs no
/// fast command.
#[test]
fn mu_39_ac_38_a_failed_full_baseline_runs_no_fast_command() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let marker = scratch.path().join("fast-ran");
    let full = format!(
        "echo 'full says no' >> '{}'; exit 1",
        scratch.path().join("out").display()
    );
    let fast = format!("touch '{}'", marker.display());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            &full,
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 2,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .starts_with("Baseline failed for src/m.py in worker 0:"),
        "stderr: {}",
        out.stderr
    );
    assert!(out.stderr.contains(&full), "stderr: {}", out.stderr);
    assert!(
        out.stderr.lines().any(|line| line == "exit code 1"),
        "stderr: {}",
        out.stderr
    );
    assert!(!marker.exists(), "the fast command ran");
}

/// MU-39 rule 1, AC-38: a failed fast baseline in the sole worker gives exit 2, names the fast
/// command, and runs once.
#[test]
fn mu_39_ac_38_a_failed_fast_baseline_names_the_fast_command_and_runs_once() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let fast = format!("echo fast >> '{}'; exit 1", log.display());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            "exit 0",
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 2,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .starts_with("Baseline failed for src/m.py in worker 0:"),
        "stderr: {}",
        out.stderr
    );
    assert!(out.stderr.contains(&fast), "stderr: {}", out.stderr);
    assert_eq!(count(&log, "fast"), 1, "the fast baseline ran once");
}

/// MU-39 rule 1, AC-38: with more than one worker the full baseline runs in every worker first.
/// The fast baseline then runs in each worker, and the passes-alone check reruns the fast command
/// that failed.
#[test]
fn mu_39_ac_38_two_workers_run_the_fast_baseline_after_every_full_one() {
    let dir = project();
    write(dir.path(), "src/m.py", TWO_SITES);
    let scratch = tempfile::tempdir().unwrap();
    let lock = scratch.path().join("lock");
    let full = format!(
        "echo full >> '{}'; exit 0",
        scratch.path().join("order.log").display()
    );
    let fast = format!(
        "mkdir '{lock}' 2>/dev/null || exit 1; echo fast >> '{order}'; sleep 1; rmdir '{lock}'",
        lock = lock.display(),
        order = scratch.path().join("fast.log").display()
    );
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "2",
            "--test-command",
            &full,
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 2,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .contains("The command passes alone. Run with --max-workers 1."),
        "stderr: {}",
        out.stderr
    );
    assert!(out.stderr.contains(&fast), "stderr: {}", out.stderr);
    let order = logged(&scratch.path().join("order.log"));
    let fast_log = logged(&scratch.path().join("fast.log"));
    // The root baseline runs the full command only (MU-39 rule 1), and each worker runs it.
    assert_eq!(
        order.len(),
        3,
        "the full baseline ran in the root and in both workers: {order:?}"
    );
    assert_eq!(
        fast_log.len(),
        2,
        "the fast command ran in the two baselines and in the passes-alone check: {fast_log:?}"
    );
}

/// MU-39 rule 3, AC-38: a fast mutant run that exits non-zero kills the mutant, and the full
/// command does not run.
#[test]
fn mu_39_ac_38_a_failed_fast_mutant_run_kills_before_the_full_command() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let full = format!("echo full >> '{}'; exit 0", log.display());
    let fast = format!(
        "if grep -q 'a <= b' src/m.py; then echo killed-by-fast >> '{}'; exit 1; fi; exit 0",
        log.display()
    );
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            &full,
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 0,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line == "KILLED    src/m.py:2 < -> <="),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(
        logged(&log),
        ["full", "killed-by-fast"],
        "the full command ran only as the baseline"
    );
}

/// MU-39 rule 3, AC-38: when the fast command passes, the full command decides the mutant.
#[test]
fn mu_39_ac_38_the_full_command_decides_a_mutant_that_passes_the_fast_one() {
    let dir = project();
    write(dir.path(), "src/m.py", TWO_SITES);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let fast = format!("echo fast >> '{}'; exit 0", log.display());
    let full = format!(
        "echo full >> '{}'; if grep -q 'a <= b' src/m.py; then exit 1; fi; exit 0",
        log.display()
    );
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            &full,
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 3,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line == "KILLED    src/m.py:2 < -> <="),
        "stdout:\n{}",
        out.stdout
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line == "SURVIVED  src/m.py:2 != -> =="),
        "stdout:\n{}",
        out.stdout
    );
    // The baselines ran both commands once, and every mutant ran both.
    let runs = logged(&log);
    assert_eq!(count(&log, "fast"), count(&log, "full"), "runs: {runs:?}");
    assert!(count(&log, "fast") > 1, "runs: {runs:?}");
}

/// MU-39 rule 3, MU-21, AC-38: a timeout of the fast command counts as killed after the MU-21
/// second run, and the full command does not run.
#[test]
fn mu_39_ac_38_a_timeout_of_the_fast_command_is_a_kill_after_the_second_run() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let fast = format!(
        "if grep -q 'a <= b' src/m.py; then echo fast >> '{}'; sleep 30; fi; exit 0",
        log.display()
    );
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--timeout-factor",
            "1",
            "--test-command",
            "exit 0",
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 0,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line == "KILLED    src/m.py:2 < -> <="),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(count(&log, "fast"), 2, "the timed-out run ran once more");
}

/// MU-39 rule 3, MU-46 rule 12, AC-38: a memory kill of the fast command counts as survived, the
/// run exits 3, the full command does not run for the mutant, and the fast command runs once.
#[test]
fn mu_39_ac_38_a_memory_kill_of_the_fast_command_is_a_survivor() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let grow = "s=$(head -c 10485760 /dev/zero | tr '\\0' a); i=0; \
                while [ $i -lt 5 ]; do s=$s$s; i=$((i+1)); done";
    let fast = format!(
        "if grep -q 'a <= b' src/m.py; then echo fast >> '{}'; {grow}; fi; exit 0",
        log.display()
    );
    let full = format!("echo full >> '{}'; exit 0", log.display());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--max-memory-mb",
            "64",
            "--test-command",
            &full,
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 3,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line == "SURVIVED  src/m.py:2 < -> <="),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(count(&log, "fast"), 1);
    assert_eq!(
        count(&log, "full"),
        1,
        "only the baseline ran the full command"
    );
}

/// MU-39 rule 2, AC-38: the mutant timeout comes from the full baseline only. A 2 s full baseline
/// with factor 3 gives 6 s, so a 5 s fast run passes. The fast baseline is near instant, and a
/// timeout from it would kill the run.
#[test]
fn mu_39_ac_38_the_mutant_timeout_comes_from_the_full_baseline_only() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let full = format!(
        "if [ ! -e '{mark}' ]; then : > '{mark}'; sleep 2; fi; exit 0",
        mark = scratch.path().join("full-ran").display()
    );
    let fast = format!(
        "if grep -q 'a <= b' src/m.py; then echo fast >> '{}'; sleep 5; fi; exit 0",
        log.display()
    );
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--timeout-factor",
            "3",
            "--test-command",
            &full,
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 3,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line == "SURVIVED  src/m.py:2 < -> <="),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(count(&log, "fast"), 1, "the fast run was not repeated");
}

/// MU-39 rule 1, MU-15, MU-21, AC-38: with more than one worker a hanging fast baseline runs
/// again with twice the timeout and then fails the run. The mutant runs do not start.
#[test]
fn mu_39_ac_38_a_hanging_fast_baseline_times_out_after_the_second_run() {
    let dir = project();
    write(dir.path(), "src/m.py", TWO_SITES);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let fast = format!("echo fast >> '{}'; sleep 30", log.display());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "2",
            "--timeout-factor",
            "1",
            "--test-command",
            "exit 0",
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 2,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .contains("Baseline failed for src/m.py in worker "),
        "stderr: {}",
        out.stderr
    );
    assert!(out.stderr.contains(&fast), "stderr: {}", out.stderr);
    assert!(
        out.stderr
            .lines()
            .any(|line| line == "timed out after 4 seconds"),
        "stderr: {}",
        out.stderr
    );
    assert_eq!(
        count(&log, "fast"),
        6,
        "two runs in each worker and two in the passes-alone check: {:?}",
        logged(&log)
    );
}

/// MU-39 rule 1, AC-38: a slow fast baseline completes and runs once in the sole worker.
#[test]
fn mu_39_ac_38_a_slow_fast_baseline_has_no_timeout_and_no_second_run() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let fast = format!(
        "if [ ! -e '{mark}' ]; then : > '{mark}'; echo fast >> '{log}'; sleep 3; fi; exit 0",
        mark = scratch.path().join("fast-ran").display(),
        log = log.display()
    );
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--timeout-factor",
            "1",
            "--test-command",
            "exit 0",
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 3,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        !out.stderr.contains("Baseline failed"),
        "stderr: {}",
        out.stderr
    );
    assert_eq!(count(&log, "fast"), 1);
}

/// MU-39 rule 5, AC-38: `--scan` and `--coverage-only` ignore the fast command.
#[test]
fn mu_39_ac_38_scan_and_coverage_only_ignore_the_fast_command() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let marker = scratch.path().join("fast-ran");
    let fast = format!("touch '{}'", marker.display());
    let scan_with = run(
        dir.path(),
        &["--scan", "--no-coverage", "--fast-test-command", &fast],
    );
    let scan_without = run(dir.path(), &["--scan", "--no-coverage"]);
    assert_eq!(scan_with.code, 0, "stderr: {}", scan_with.stderr);
    assert_eq!(scan_with.stdout, scan_without.stdout);
    assert_eq!(scan_with.stderr, scan_without.stderr);
    assert!(!marker.exists(), "the fast command ran during --scan");

    let only_with = run(
        dir.path(),
        &[
            "--coverage-only",
            "--coverage-command",
            "true",
            "--fast-test-command",
            &fast,
        ],
    );
    let only_without = run(
        dir.path(),
        &["--coverage-only", "--coverage-command", "true"],
    );
    assert_eq!(only_with.code, 0, "stderr: {}", only_with.stderr);
    assert_eq!(only_with.stdout, only_without.stdout);
    assert!(
        !marker.exists(),
        "the fast command ran during --coverage-only"
    );
}

/// MU-39 rule 6, AC-38: without `--test-command` the default test command of the language is the
/// full command, and the fast command runs after it.
#[test]
fn mu_39_ac_38_without_test_command_the_default_command_is_the_full_one() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    write(
        dir.path(),
        "test_m.py",
        "import pathlib\nimport unittest\n\n\
         class Source(unittest.TestCase):\n\
         \x20   def test_source(self):\n\
         \x20       self.assertIn('a < b', pathlib.Path('src/m.py').read_text())\n",
    );
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let fast = format!("echo fast >> '{}'; exit 0", log.display());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--fast-test-command",
            &fast,
        ],
    );
    assert_eq!(
        out.code, 0,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line == "KILLED    src/m.py:2 < -> <="),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(
        count(&log, "fast"),
        2,
        "the fast baseline and the fast mutant run: {:?}",
        logged(&log)
    );
}

/// MU-39 rule 4, AC-38: the snapshot keys and the exit codes 0, 2 and 3 do not change. A run with
/// the fast command writes the same snapshot as a run without it.
#[test]
fn mu_39_ac_38_the_snapshot_keys_and_exit_codes_do_not_change() {
    let command = "if grep -q 'a <= b' src/m.py; then exit 1; fi; exit 0";
    let with = project();
    write(with.path(), "src/m.py", M_PY);
    let with_out = run(
        with.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            command,
            "--fast-test-command",
            command,
        ],
    );
    let without = project();
    write(without.path(), "src/m.py", M_PY);
    let without_out = run(
        without.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            command,
        ],
    );
    assert_eq!(with_out.code, 0, "stderr: {}", with_out.stderr);
    assert_eq!(without_out.code, 0, "stderr: {}", without_out.stderr);
    assert_eq!(snapshots(with.path()), snapshots(without.path()));
}

/// MU-39 rule 5, AC-38: an empty value and a value that starts with `-` give exit 1 and the
/// message of the option.
#[test]
fn mu_39_ac_38_an_empty_or_dash_value_exits_one() {
    let dir = project();
    for value in ["", "-x"] {
        let out = run(dir.path(), &["--fast-test-command", value]);
        assert_eq!(out.code, 1, "value {value:?}: stderr {}", out.stderr);
        assert!(
            out.stderr.contains("--fast-test-command requires a value"),
            "value {value:?}: stderr {}",
            out.stderr
        );
        assert!(
            out.stderr.contains("Usage: mutator"),
            "value {value:?}: stderr {}",
            out.stderr
        );
    }
}
