// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::{git_commit_all, project, run, run_env, snapshots, write};

const GE_SOURCE: &str = "def ge(a, b): return a >= b\n";
const JAVA_SOURCE: &str = "class A {}\n";
const GO_SOURCE: &str = "package a\n";
const NO_SOURCE_NOTE: &str = "No source files. The coverage command did not run.";

/// A project with one Python file that has a single `a >= b` comparison.
fn ge_project() -> tempfile::TempDir {
    let dir = project();
    write(dir.path(), "src/m.py", GE_SOURCE);
    dir
}

/// Writes an LCOV record for `src/m.py` at `coverage/lcov.info`.
const WRITE_LCOV: &str = "mkdir -p coverage; \
    printf 'SF:src/m.py\\nDA:1,1\\nend_of_record\\n' > coverage/lcov.info";

/// Writes LCOV, Go, and JaCoCo reports, each in a place that a normal run discovers.
const WRITE_ALL_REPORTS: &str = "mkdir -p coverage target/coverage/go target/site/jacoco; \
    printf 'SF:src/m.py\\nDA:1,1\\nend_of_record\\n' > coverage/lcov.info; \
    printf 'mode: set\\n' > target/coverage/go/coverage.out; \
    printf '<report/>\\n' > target/site/jacoco/jacoco.xml";

/// The canonical project root, as the tool resolves it.
fn root_of(dir: &Path) -> PathBuf {
    fs::canonicalize(dir).expect("canonical project root")
}

/// The exact stdout for the given report paths, one absolute path per line.
fn stdout_for(dir: &Path, rels: &[&str]) -> String {
    let root = root_of(dir);
    rels.iter()
        .map(|rel| format!("{}\n", root.join(rel).display()))
        .collect()
}

fn argv_for(args: &[&str], command: &str) -> Vec<String> {
    let mut full: Vec<String> = args.iter().map(|arg| (*arg).to_string()).collect();
    full.insert(0, "--coverage-only".to_string());
    full.insert(1, "--coverage-command".to_string());
    full.insert(2, command.to_string());
    full
}

fn run_only(dir: &Path, args: &[&str], command: &str) -> common::Out {
    let full = argv_for(args, command);
    let borrowed: Vec<&str> = full.iter().map(String::as_str).collect();
    run(dir, &borrowed)
}

/// MU-36: the command writes one LCOV report, and stdout holds only its absolute path.
#[test]
fn mu_36_lcov_report_path_is_stdout_alone() {
    let dir = ge_project();
    let out = run_only(dir.path(), &[], WRITE_LCOV);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, stdout_for(dir.path(), &["coverage/lcov.info"]));
    assert!(out.stderr.is_empty(), "stderr: {}", out.stderr);
}

/// MU-36: a Python source lists only the LCOV report, even when Go and JaCoCo reports exist.
#[test]
fn mu_36_python_source_lists_only_lcov() {
    let dir = ge_project();
    let out = run_only(dir.path(), &[], WRITE_ALL_REPORTS);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, stdout_for(dir.path(), &["coverage/lcov.info"]));
}

/// MU-36: a Java source lists only the JaCoCo report.
#[test]
fn mu_36_java_source_lists_only_jacoco() {
    let dir = project();
    write(dir.path(), "src/A.java", JAVA_SOURCE);
    let out = run_only(dir.path(), &[], WRITE_ALL_REPORTS);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(
        out.stdout,
        stdout_for(dir.path(), &["target/site/jacoco/jacoco.xml"])
    );
}

/// MU-36: a Go source lists only the Go profile.
#[test]
fn mu_36_go_source_lists_only_go_profile() {
    let dir = project();
    write(dir.path(), "src/a.go", GO_SOURCE);
    let out = run_only(dir.path(), &[], WRITE_ALL_REPORTS);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(
        out.stdout,
        stdout_for(dir.path(), &["target/coverage/go/coverage.out"])
    );
}

/// MU-36: Python and Java sources list JaCoCo first and LCOV second, the fixed order.
#[test]
fn mu_36_python_and_java_list_jacoco_then_lcov() {
    let dir = project();
    write(dir.path(), "src/m.py", GE_SOURCE);
    write(dir.path(), "src/A.java", JAVA_SOURCE);
    let out = run_only(dir.path(), &[], WRITE_ALL_REPORTS);
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(
        out.stdout,
        stdout_for(
            dir.path(),
            &["target/site/jacoco/jacoco.xml", "coverage/lcov.info"]
        )
    );
}

/// MU-36: the output of the coverage command goes to stderr, never to stdout.
#[test]
fn mu_36_command_stdout_goes_to_stderr() {
    let dir = ge_project();
    let out = run_only(dir.path(), &[], "echo from-command; true");
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(
        !out.stdout.contains("from-command"),
        "stdout: {}",
        out.stdout
    );
    assert!(
        out.stderr.contains("from-command"),
        "stderr: {}",
        out.stderr
    );
}

/// MU-36: a command that exits 2 gives exit 4, the failure line, empty stdout, and no snapshot.
#[test]
fn mu_36_command_exit_2_exits_4_with_reason() {
    let dir = ge_project();
    let out = run_only(dir.path(), &[], "exit 2");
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
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
    assert!(
        snapshots(dir.path()).is_empty(),
        "snapshots: {:?}",
        snapshots(dir.path())
    );
}

/// MU-36: a command that a signal kills gives exit 4 and names the signal, and writes no snapshot.
#[test]
fn mu_36_command_killed_by_signal_exits_4_with_reason() {
    let dir = ge_project();
    let out = run_only(dir.path(), &[], "kill -9 $$");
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
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
    assert!(snapshots(dir.path()).is_empty(), "snapshots were written");
}

/// MU-36: a command whose shell cannot start gives exit 4 and names the start failure.
#[test]
fn mu_36_command_that_cannot_start_exits_4_with_reason() {
    let dir = ge_project();
    let empty = tempfile::tempdir().expect("temp dir");
    let path = empty.path().to_str().expect("utf-8 path");
    let out = run_env(
        dir.path(),
        &["--coverage-only", "--coverage-command", "true", "src/m.py"],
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
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
    assert!(snapshots(dir.path()).is_empty(), "snapshots were written");
}

/// MU-36: a report that holds a single byte is not empty and is listed.
#[test]
fn mu_36_single_byte_report_is_listed() {
    let dir = ge_project();
    let out = run_only(
        dir.path(),
        &[],
        "mkdir -p coverage; printf x > coverage/lcov.info",
    );
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(out.stdout, stdout_for(dir.path(), &["coverage/lcov.info"]));
}

/// MU-36: with no source files the command does not run, stdout is empty, and stderr says so.
#[test]
fn mu_36_no_source_files_skips_the_command() {
    let dir = project();
    let out = run_only(dir.path(), &[], "touch RAN; exit 3");
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
    assert!(
        out.stderr.contains(NO_SOURCE_NOTE),
        "stderr: {}",
        out.stderr
    );
    assert!(
        !dir.path().join("RAN").exists(),
        "the coverage command ran; stderr: {}",
        out.stderr
    );
}

/// MU-36: a missing report and an empty report are not listed, and both runs exit 0.
#[test]
fn mu_36_missing_and_empty_reports_are_not_listed() {
    let missing = ge_project();
    let out = run_only(missing.path(), &[], "true");
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);

    let empty = ge_project();
    let out = run_only(
        empty.path(),
        &[],
        "mkdir -p coverage; : > coverage/lcov.info",
    );
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
}

/// MU-36: an existing non-empty report is listed even when the command writes nothing.
#[test]
fn mu_36_stale_report_is_listed() {
    let dir = ge_project();
    write(
        dir.path(),
        "target/coverage/lcov.info",
        "SF:src/m.py\nDA:1,1\nend_of_record\n",
    );
    let out = run_only(dir.path(), &[], "true");
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(
        out.stdout,
        stdout_for(dir.path(), &["target/coverage/lcov.info"])
    );
}

/// MU-36: one real report reached by two paths is listed once, with the first path.
#[test]
fn mu_36_symlinked_duplicate_report_is_listed_once() {
    let dir = ge_project();
    let root = root_of(dir.path());
    write(
        dir.path(),
        "coverage/lcov.info",
        "SF:src/m.py\nDA:1,1\nend_of_record\n",
    );
    fs::create_dir_all(root.join("target/coverage")).expect("create dirs");
    std::os::unix::fs::symlink(
        root.join("coverage/lcov.info"),
        root.join("target/coverage/lcov.info"),
    )
    .expect("create symlink");
    let out = run_only(dir.path(), &[], "true");
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert_eq!(
        out.stdout,
        stdout_for(dir.path(), &["target/coverage/lcov.info"])
    );
}

/// MU-36: the mode writes no snapshot, runs no baseline, and ignores --max-workers and
/// --test-command.
#[test]
fn mu_36_no_snapshot_no_baseline_and_flags_do_not_change_stdout() {
    let dir = ge_project();
    let plain = run_only(dir.path(), &[], WRITE_LCOV);
    let flagged = run_only(
        dir.path(),
        &["--max-workers", "2", "--test-command", "touch BASELINE"],
        WRITE_LCOV,
    );
    assert_eq!(plain.code, 0, "stderr: {}", plain.stderr);
    assert_eq!(flagged.code, 0, "stderr: {}", flagged.stderr);
    assert_eq!(flagged.stdout, plain.stdout);
    assert!(
        !dir.path().join("BASELINE").exists(),
        "the baseline ran; stderr: {}",
        flagged.stderr
    );
    assert!(
        snapshots(dir.path()).is_empty(),
        "snapshots: {:?}",
        snapshots(dir.path())
    );
}

/// MU-36: the flag needs a command, and it conflicts with --no-coverage,
/// --use-existing-coverage, and --scan. Each case exits 1 before the command runs.
#[test]
fn mu_36_usage_errors_exit_1_with_message_and_help() {
    let dir = ge_project();
    let cases: &[(&[&str], &str)] = &[
        (
            &["--coverage-only"],
            "--coverage-only requires --coverage-command",
        ),
        (
            &[
                "--coverage-only",
                "--coverage-command",
                "touch RAN",
                "--no-coverage",
                "src/m.py",
            ],
            "--coverage-only cannot be combined with --no-coverage",
        ),
        (
            &[
                "--coverage-only",
                "--coverage-command",
                "touch RAN",
                "--use-existing-coverage",
                "src/m.py",
            ],
            "--coverage-only cannot be combined with --use-existing-coverage",
        ),
        (
            &[
                "--coverage-only",
                "--coverage-command",
                "touch RAN",
                "--scan",
                "src/m.py",
            ],
            "--coverage-only cannot be combined with --scan",
        ),
    ];
    for (args, message) in cases {
        let out = run(dir.path(), args);
        assert_eq!(out.code, 1, "args {args:?}: stderr {}", out.stderr);
        assert!(
            out.stderr.contains(message),
            "args {args:?}: stderr {}",
            out.stderr
        );
        assert!(
            out.stderr.contains("Usage: mutator"),
            "args {args:?}: stderr {}",
            out.stderr
        );
        assert!(
            out.stdout.is_empty(),
            "args {args:?}: stdout {}",
            out.stdout
        );
        assert!(
            !dir.path().join("RAN").exists(),
            "args {args:?}: the coverage command ran; stderr {}",
            out.stderr
        );
    }
}

/// MU-36: --changed selects the files, so a clean git project has no source files and the
/// command does not run.
#[test]
fn mu_36_changed_with_no_changes_skips_the_command() {
    let dir = project();
    write(dir.path(), "src/m.py", GE_SOURCE);
    git_commit_all(dir.path());
    let out = run_only(dir.path(), &["--changed"], "touch RAN; exit 3");
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
    assert!(
        out.stderr.contains(NO_SOURCE_NOTE),
        "stderr: {}",
        out.stderr
    );
    assert!(
        !dir.path().join("RAN").exists(),
        "the coverage command ran; stderr: {}",
        out.stderr
    );
}

/// MU-36: a command that exits 0 and writes no report gives empty stdout and exit 0.
#[test]
fn mu_36_success_with_no_report_prints_nothing() {
    let dir = ge_project();
    let out = run_only(dir.path(), &[], "true");
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
}
