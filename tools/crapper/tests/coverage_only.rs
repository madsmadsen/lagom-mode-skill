// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! Black-box tests of `--coverage-only` (CR-37). The mode runs the coverage
//! command once and prints the report files that it finds, one absolute path
//! per line on stdout. It writes no snapshot, and a command failure exits 4.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::{Command, Output};

const CHOOSE_SOURCE: &str = "def choose(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    return 0\n";

/// A command that writes all three report kinds, in the order that the mode lists them.
const WRITE_REPORTS: &str = "mkdir -p target/coverage/go target/site/jacoco coverage && printf 'mode: set\\n' > target/coverage/go/coverage.out && printf '<report/>' > target/site/jacoco/jacoco.xml && printf 'SF:src/app.py\\nDA:1,1\\nend_of_record\\n' > coverage/lcov.info";

fn crapper_in(root: &Path, args: &[&str]) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut full = vec!["--root", root];
    full.extend_from_slice(args);
    Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(&full)
        .output()
        .expect("crapper binary runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn exit_code(output: &Output) -> i32 {
    output.status.code().expect("process exits normally")
}

fn write_file(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().expect("file has parent")).expect("create dirs");
    fs::write(path, content).expect("write file");
}

fn git(root: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "-c",
            "user.name=test",
            "-c",
            "user.email=test@example.com",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .status()
        .expect("git runs");
    assert!(status.success(), "git {args:?} failed");
}

/// Every printed path is absolute, names the expected file (the temp root may
/// sit behind a symlink, so compare canonical paths), and comes in that order.
fn assert_report_paths(output: &Output, root: &Path, expected: &[&str]) {
    let out = stdout(output);
    assert!(
        out.ends_with('\n'),
        "stdout must end each path with a newline: {out:?}"
    );
    assert_eq!(
        out.matches('\n').count(),
        expected.len(),
        "one line per report path, no others: {out:?}"
    );
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), expected.len(), "stdout was: {out:?}");
    for (line, relative) in lines.iter().zip(expected) {
        assert!(
            Path::new(line).is_absolute(),
            "path is not absolute: {line:?}"
        );
        let want = fs::canonicalize(root.join(relative)).expect("report file exists");
        let got = fs::canonicalize(line).expect("printed path points at a file");
        assert_eq!(got, want, "report order or file mismatch: {out:?}");
    }
}

// CR-37
#[test]
fn cr_37_coverage_only_lists_go_jacoco_then_lcov() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(
        root,
        &["--coverage-only", "--coverage-command", WRITE_REPORTS],
    );
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert_report_paths(
        &output,
        root,
        &[
            "target/coverage/go/coverage.out",
            "target/site/jacoco/jacoco.xml",
            "coverage/lcov.info",
        ],
    );
}

// CR-37
#[test]
fn cr_37_coverage_only_sends_command_stdout_to_stderr() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(
        root,
        &[
            "--coverage-only",
            "--coverage-command",
            "echo from-command; true",
        ],
    );
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert!(
        !stdout(&output).contains("from-command"),
        "stdout carried the command output: {:?}",
        stdout(&output)
    );
    assert!(
        stderr(&output).contains("from-command"),
        "stderr did not carry the command output: {:?}",
        stderr(&output)
    );
}

// CR-37
#[test]
fn cr_37_coverage_only_failing_command_exits_4() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--coverage-only", "--coverage-command", "exit 3"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 4, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("Coverage command failed: exited with code 3"),
        "stderr was: {err}"
    );
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-37
#[test]
fn cr_37_coverage_only_command_killed_by_signal_exits_4() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(
        root,
        &["--coverage-only", "--coverage-command", "kill -9 $$"],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 4, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("Coverage command failed: killed by signal 9"),
        "stderr was: {err}"
    );
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-37
#[test]
fn cr_37_coverage_only_without_source_files_does_not_run_the_command() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();

    let output = crapper_in(
        root,
        &["--coverage-only", "--coverage-command", "touch RAN; exit 3"],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("No source files. The coverage command did not run."),
        "stderr was: {err}"
    );
    assert!(!root.join("RAN").exists(), "coverage command ran");
}

// CR-37
#[test]
fn cr_37_coverage_only_missing_and_empty_reports_are_not_listed() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "coverage/lcov.info", "");

    let output = crapper_in(root, &["--coverage-only", "--coverage-command", "true"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert_eq!(stdout(&output), "");
}

// CR-37
#[test]
fn cr_37_coverage_only_lists_a_report_that_the_command_leaves_alone() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/lcov.info",
        "SF:src/app.py\nDA:1,1\nend_of_record\n",
    );

    let output = crapper_in(root, &["--coverage-only", "--coverage-command", "true"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert_report_paths(&output, root, &["target/coverage/lcov.info"]);
}

// CR-37
#[test]
fn cr_37_coverage_only_lists_a_real_file_once_first_path_wins() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "coverage/lcov.info",
        "SF:src/app.py\nDA:1,1\nend_of_record\n",
    );
    fs::create_dir_all(root.join("target/coverage")).expect("create target/coverage");
    symlink(
        root.join("coverage/lcov.info"),
        root.join("target/coverage/lcov.info"),
    )
    .expect("create symlink");

    let output = crapper_in(root, &["--coverage-only", "--coverage-command", "true"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    let out = stdout(&output);
    assert_eq!(
        out.lines().count(),
        1,
        "file listed more than once: {out:?}"
    );
    let line = out.lines().next().expect("one report path");
    assert!(
        line.ends_with("target/coverage/lcov.info"),
        "first path of the normal order must win: {line:?}"
    );
    let got = fs::canonicalize(line).expect("printed path points at a file");
    let want = fs::canonicalize(root.join("coverage/lcov.info")).expect("report exists");
    assert_eq!(got, want, "printed path points at another file: {line:?}");
}

// CR-37
#[test]
fn cr_37_coverage_only_writes_no_snapshot() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(
        root,
        &["--coverage-only", "--coverage-command", WRITE_REPORTS],
    );
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert_report_paths(
        &output,
        root,
        &[
            "target/coverage/go/coverage.out",
            "target/site/jacoco/jacoco.xml",
            "coverage/lcov.info",
        ],
    );
    assert!(!root.join(".metrics/crap.edn").exists(), "snapshot written");
}

// CR-37
#[test]
fn cr_37_coverage_only_requires_coverage_command() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--coverage-only"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("--coverage-only requires --coverage-command"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
}

// CR-37
#[test]
fn cr_37_coverage_only_conflicts_with_no_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(
        root,
        &[
            "--coverage-only",
            "--no-coverage",
            "--coverage-command",
            "touch RAN",
        ],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("--coverage-only cannot be combined with --no-coverage"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
    assert!(!root.join("RAN").exists(), "coverage command ran");
}

// CR-37
#[test]
fn cr_37_coverage_only_conflicts_with_use_existing_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(
        root,
        &[
            "--coverage-only",
            "--use-existing-coverage",
            "--coverage-command",
            "touch RAN",
        ],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("--coverage-only cannot be combined with --use-existing-coverage"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
    assert!(!root.join("RAN").exists(), "coverage command ran");
}

// CR-37
#[test]
fn cr_37_coverage_only_ignores_lines_and_threshold() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let plain = crapper_in(
        root,
        &["--coverage-only", "--coverage-command", WRITE_REPORTS],
    );
    assert_eq!(exit_code(&plain), 0, "stderr was: {}", stderr(&plain));

    let filtered = crapper_in(
        root,
        &[
            "--coverage-only",
            "--coverage-command",
            WRITE_REPORTS,
            "--lines",
            "1",
            "--threshold",
            "0.1",
        ],
    );
    assert_eq!(exit_code(&filtered), 0, "stderr was: {}", stderr(&filtered));
    assert_eq!(stdout(&filtered), stdout(&plain));
    assert_report_paths(
        &filtered,
        root,
        &[
            "target/coverage/go/coverage.out",
            "target/site/jacoco/jacoco.xml",
            "coverage/lcov.info",
        ],
    );
}

// CR-37
#[test]
fn cr_37_coverage_only_with_changed_and_no_changes_does_not_run_the_command() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    git(root, &["init", "-q"]);
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "init"]);

    let output = crapper_in(
        root,
        &[
            "--changed",
            "--coverage-only",
            "--coverage-command",
            "touch RAN",
        ],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("No source files. The coverage command did not run."),
        "stderr was: {err}"
    );
    assert!(!root.join("RAN").exists(), "coverage command ran");
}

// CR-37
#[test]
fn cr_37_coverage_only_without_reports_exits_0() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--coverage-only", "--coverage-command", "true"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert_eq!(stdout(&output), "");
}

// CR-37
#[test]
fn cr_37_coverage_only_lists_a_report_of_one_byte() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "target/coverage/coverage.out", "x");

    let output = crapper_in(root, &["--coverage-only", "--coverage-command", "true"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert_report_paths(&output, root, &["target/coverage/coverage.out"]);
}
