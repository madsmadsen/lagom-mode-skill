// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
mod common;

use common::{project, run, run_env, snapshots, write};

const GE_SOURCE: &str = "def ge(a, b): return a >= b\n";
const FAILED: &str = "Coverage command failed:";

/// A project with one Python file that has a single `a >= b` comparison.
fn ge_project() -> tempfile::TempDir {
    let dir = project();
    write(dir.path(), "src/m.py", GE_SOURCE);
    dir
}

/// MU-35, MU-3: a coverage command that exits 2 stops the run with exit 4, names the exit code on
/// stderr, and writes no snapshot.
#[test]
fn mu_3_coverage_command_exit_2_exits_4_and_writes_no_snapshot() {
    let dir = ge_project();
    let out = run(dir.path(), &["--coverage-command", "exit 2", "src/m.py"]);
    assert_eq!(
        out.code, 4,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .contains("Coverage command failed: exited with code 2"),
        "stderr: {}",
        out.stderr
    );
    assert!(
        snapshots(dir.path()).is_empty(),
        "snapshots: {:?}",
        snapshots(dir.path())
    );
}

/// MU-35, MU-3: the failure names any exit code, here 3.
#[test]
fn mu_3_coverage_command_exit_3_exits_4() {
    let dir = ge_project();
    let out = run(dir.path(), &["--coverage-command", "exit 3", "src/m.py"]);
    assert_eq!(
        out.code, 4,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .contains("Coverage command failed: exited with code 3"),
        "stderr: {}",
        out.stderr
    );
}

/// MU-35, MU-3: a coverage command that a signal kills exits 4 and names the signal.
#[test]
fn mu_3_coverage_command_killed_by_signal_exits_4() {
    let dir = ge_project();
    let out = run(
        dir.path(),
        &["--coverage-command", "kill -9 $$", "src/m.py"],
    );
    assert_eq!(
        out.code, 4,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .contains("Coverage command failed: killed by signal 9"),
        "stderr: {}",
        out.stderr
    );
}

/// MU-35, MU-3: a coverage command that cannot start exits 4 and names the start failure.
#[test]
fn mu_3_coverage_command_that_cannot_start_exits_4() {
    let dir = ge_project();
    let empty = tempfile::tempdir().expect("temp dir");
    let path = empty.path().to_str().expect("utf-8 path");
    let out = run_env(
        dir.path(),
        &["--coverage-command", "true", "src/m.py"],
        &[("PATH", path)],
    );
    assert_eq!(
        out.code, 4,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .contains("Coverage command failed: could not start:"),
        "stderr: {}",
        out.stderr
    );
}

/// MU-35, MU-3: a coverage command that exits 0 does not report a coverage command failure.
#[test]
fn mu_3_successful_coverage_command_reports_no_failure() {
    let dir = ge_project();
    let out = run(dir.path(), &["--coverage-command", "true", "src/m.py"]);
    assert!(
        !out.stderr.contains(FAILED),
        "stdout: {}\nstderr: {}",
        out.stdout,
        out.stderr
    );
}

/// MU-35, MU-3: decision 8: --use-existing-coverage does not run an explicit coverage command.
#[test]
fn mu_3_use_existing_coverage_skips_the_coverage_command() {
    let dir = ge_project();
    let out = run(
        dir.path(),
        &[
            "--use-existing-coverage",
            "--coverage-command",
            "touch RAN; exit 3",
            "src/m.py",
        ],
    );
    assert!(
        !dir.path().join("RAN").exists(),
        "coverage command ran; stderr: {}",
        out.stderr
    );
    assert_ne!(
        out.code, 4,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
}

/// MU-35, MU-3: decision 8: --scan does not run an explicit coverage command.
#[test]
fn mu_3_scan_skips_the_coverage_command() {
    let dir = ge_project();
    let out = run(
        dir.path(),
        &[
            "--scan",
            "--coverage-command",
            "touch RAN; exit 3",
            "src/m.py",
        ],
    );
    assert_eq!(
        out.code, 0,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        !dir.path().join("RAN").exists(),
        "coverage command ran; stderr: {}",
        out.stderr
    );
}

/// MU-35, MU-3: an empty or dash-leading --coverage-command value is rejected with the usage text.
#[test]
fn mu_3_coverage_command_requires_a_value() {
    let dir = project();
    for value in ["", "-x"] {
        let out = run(dir.path(), &["--coverage-command", value]);
        assert_eq!(out.code, 1, "value {value:?}: stderr {}", out.stderr);
        assert!(
            out.stderr.contains("--coverage-command requires a value"),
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

/// MU-35, MU-3: the failure line comes before the last 20 lines of the command output, and older
/// output is dropped.
#[test]
fn mu_3_coverage_failure_line_comes_before_the_output_tail() {
    let dir = ge_project();
    let command = "i=0; while [ $i -lt 25 ]; do echo l$i; i=$((i+1)); done; exit 2";
    let out = run(dir.path(), &["--coverage-command", command, "src/m.py"]);
    assert_eq!(
        out.code, 4,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    let failure = "Coverage command failed: exited with code 2";
    let failure_at = out
        .stderr
        .find(failure)
        .unwrap_or_else(|| panic!("no failure line; stderr: {}", out.stderr));
    let last_at = out
        .stderr
        .find("l24")
        .unwrap_or_else(|| panic!("no l24 in tail; stderr: {}", out.stderr));
    assert!(
        failure_at < last_at,
        "failure line after the tail; stderr: {}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("l4"),
        "old output kept; stderr: {}",
        out.stderr
    );
    assert!(
        out.stderr.contains("l5"),
        "tail starts too late; stderr: {}",
        out.stderr
    );
}
