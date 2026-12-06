// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-38 (AC-37): a run with one worker runs no baseline in the project root. Its sole worker
//! baseline has no timeout, has the memory limit of MU-25, gets no second run of MU-21, and sets
//! the mutant timeout. A run with more than one worker keeps the root baseline of MU-14 and the
//! worker baselines of MU-27.

mod common;

use common::{project, run, write};
use std::fs;
use std::path::Path;
use std::time::Instant;

const M_PY: &str = "def f(a, b):\n    return a < b\n";
const TWO_SITES: &str = "def f(a, b):\n    return a < b and a != 0\n";

/// The lines that the command appended to `log`, newest last.
fn logged(log: &Path) -> Vec<String> {
    fs::read_to_string(log)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

/// A command that appends the name of the run and the working directory to `log`.
fn logged_command(log: &Path, body: &str) -> String {
    format!("echo \"run $PWD\" >> '{log}'; {body}", log = log.display())
}

/// MU-38, AC-37: with one worker the test command runs in the worker only. On the original
/// behavior the run starts with a baseline in the project root, and the log holds it.
#[test]
fn mu_38_ac_37_one_worker_runs_no_baseline_in_the_project_root() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let command = logged_command(&log, "exit 0");
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            &command,
        ],
    );
    assert_eq!(
        out.code, 3,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    let seen = logged(&log);
    assert_eq!(seen.len(), 2, "one baseline and one mutant run: {seen:?}");
    let root = dir.path().canonicalize().unwrap();
    for entry in &seen {
        let cwd = Path::new(entry.strip_prefix("run ").unwrap());
        assert_ne!(cwd, root, "the project root ran the baseline: {seen:?}");
        assert!(
            entry.contains("mutation-workers"),
            "a run outside a worker: {seen:?}"
        );
    }
}

/// MU-38, AC-37: the sole worker baseline has no timeout and no MU-21 second run. A slow worker
/// baseline that the original times out, and runs again, runs once here and passes.
#[test]
fn mu_38_ac_37_the_sole_worker_baseline_has_no_timeout_and_no_second_run() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let command = logged_command(&log, "case \"$PWD\" in */worker-*) sleep 3;; esac; exit 0");
    let started = Instant::now();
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
            &command,
        ],
    );
    let seen = logged(&log);
    assert_eq!(
        out.code, 3,
        "stdout: {}\nstderr: {}\nruns: {seen:?}",
        out.stdout, out.stderr
    );
    assert!(
        !out.stderr.contains("Baseline failed"),
        "stderr: {}",
        out.stderr
    );
    // The worker baseline runs once. The mutant runs for 3 s against a 3 s timeout, so MU-21
    // runs it once more with 6 s. The original runs the baseline twice before the mutants, so it
    // logs four runs.
    assert_eq!(seen.len(), 3, "runs: {seen:?}");
    assert!(
        started.elapsed().as_secs() >= 3,
        "the baseline did not sleep"
    );
}

/// MU-38, AC-37: a failing suite fails the worker baseline. The message names worker 0, not the
/// project root as the original does.
#[test]
fn mu_38_ac_37_a_failing_sole_worker_baseline_names_worker_zero() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let command = logged_command(&log, "exit 1");
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            &command,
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
    assert!(
        !out.stderr.contains("The command passes alone"),
        "one worker cannot pass alone: {}",
        out.stderr
    );
    assert_eq!(logged(&log).len(), 1, "the failing baseline ran once");
}

/// MU-38, AC-37: the sole worker baseline has the memory limit of MU-25. A baseline over the
/// limit is killed with the memory message and runs no mutant.
#[test]
fn mu_38_ac_37_the_sole_worker_baseline_has_the_memory_limit_of_mu_25() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let grow = "s=$(head -c 10485760 /dev/zero | tr '\\0' a); i=0; \
                while [ $i -lt 5 ]; do s=$s$s; i=$((i+1)); done";
    let command = logged_command(
        &log,
        &format!("case \"$PWD\" in */worker-*) {grow};; esac; exit 0"),
    );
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
            &command,
        ],
    );
    assert_eq!(
        out.code, 2,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .contains("Baseline failed for src/m.py in worker 0:"),
        "stderr: {}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line == "memory limit of 64 MiB"),
        "stderr: {}",
        out.stderr
    );
}

/// MU-38, AC-37: the mutant timeout is the time of the worker baseline multiplied by
/// `--timeout-factor`, with the 2 second minimum. A 2 s baseline with factor 3 gives 6 s, so a
/// 5 s mutant run is not killed. The original times it from the fast root baseline and kills it.
#[test]
fn mu_38_ac_37_the_mutant_timeout_is_the_worker_baseline_times_the_factor() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let command = logged_command(
        &log,
        "case \"$PWD\" in */worker-*) if [ -e .baselined ]; then sleep 5; else : > .baselined; sleep 2; fi;; esac; exit 0",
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
            &command,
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
}

/// MU-38, AC-37: the mutant timeout has the 2 second minimum. A near-instant worker baseline
/// gives 2 s, so a 1 s mutant run survives.
#[test]
fn mu_38_ac_37_the_mutant_timeout_has_the_two_second_minimum() {
    let dir = project();
    write(dir.path(), "src/m.py", M_PY);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    let command = logged_command(
        &log,
        "case \"$PWD\" in */worker-*) if [ -e .baselined ]; then sleep 1; else : > .baselined; fi;; esac; exit 0",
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
            &command,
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
}

/// MU-38 rule 2, MU-27: with more than one worker nothing changes. The root baseline runs first,
/// each worker runs the baseline with the timeout from the root, and a worker baseline that
/// sleeps past factor x root time after the MU-21 second run gives exit 2.
#[test]
fn mu_38_ac_37_two_workers_keep_the_root_baseline_and_its_timeout() {
    // Two workers need two selected sites (MU-17).
    let dir = project();
    write(dir.path(), "src/m.py", TWO_SITES);
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("runs.log");
    // The first four worker runs each take a lock of their own and sleep past the timeout. The
    // fifth run is the passes-alone check, which finds every lock taken and passes.
    let command = logged_command(
        &log,
        &format!(
            "case \"$PWD\" in */worker-*) mkdir -p '{locks}'; for i in 1 2 3 4; do \
             mkdir '{locks}/lock'$i 2>/dev/null && sleep 30; done;; esac; exit 0",
            locks = scratch.path().join("locks").display()
        ),
    );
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
            &command,
        ],
    );
    assert_eq!(
        out.code, 2,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    let seen = logged(&log);
    let root = dir.path().canonicalize().unwrap();
    assert!(
        seen.iter()
            .any(|entry| entry == &format!("run {}", root.display())),
        "the root baseline did not run: {seen:?}"
    );
    assert!(
        out.stderr
            .contains("Baseline failed for src/m.py in worker 0:"),
        "stderr: {}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line.starts_with("timed out after ")),
        "stderr: {}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line == "The command passes alone. Run with --max-workers 1."),
        "stderr: {}",
        out.stderr
    );
}
