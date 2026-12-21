// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! CR-45: an LCOV report whose last non-empty line is not `end_of_record` is
//! incomplete. Crapper names it on stderr, and exits 5 after a successful coverage
//! step, with no table and no snapshot.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CHOOSE_SOURCE: &str = "def choose(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    return 0\n";

const CLOJURE_SOURCE: &str = "(ns demo.core)\n\n(defn choose [x]\n  (if (pos? x) 1 0))\n";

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

fn lcov_record(path: &str, lines: u32, hits: u32) -> String {
    let mut record = format!("SF:{path}\n");
    for line in 1..=lines {
        record.push_str(&format!("DA:{line},{hits}\n"));
    }
    record.push_str("end_of_record\n");
    record
}

fn incomplete_record(path: &str, lines: u32, hits: u32) -> String {
    let mut record = format!("SF:{path}\n");
    for line in 1..=lines {
        record.push_str(&format!("DA:{line},{hits}\n"));
    }
    record
}

fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).expect("canonical path")
}

fn snapshot_path(root: &Path) -> PathBuf {
    canonical(root).join(".metrics/crap.edn")
}

fn assert_no_snapshot(root: &Path) {
    assert!(!snapshot_path(root).exists(), "snapshot written");
}

fn note_for(path: &Path) -> String {
    format!("Coverage report is incomplete: {}", path.display())
}

fn coverage_cell(output: &Output, name: &str) -> String {
    let report = stdout(output);
    let row = report
        .lines()
        .find(|line| line.split_whitespace().next() == Some(name))
        .unwrap_or_else(|| panic!("report has no row for {name}:\n{report}"));
    row.split_whitespace()
        .nth(3)
        .unwrap_or_else(|| panic!("row of {name} has no coverage cell: {row}"))
        .to_string()
}

const COPY_PARTIAL: &str =
    "mkdir -p target/coverage/python && cp partial.lcov target/coverage/python/lcov.info";

// CR-45: an incomplete report written by a successful coverage command exits 5 with no table.
#[test]
fn cr_45_a_report_without_end_of_record_exits_5_after_a_command() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "partial.lcov", &incomplete_record("src/app.py", 6, 1));

    let output = crapper_in(root, &["--coverage-command", COPY_PARTIAL]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
    let report = canonical(root).join("target/coverage/python/lcov.info");
    assert!(err.contains(&note_for(&report)), "stderr was: {err}");
}

// CR-45: a run with an incomplete report and a conflict prints both messages and exits 5,
// with the note before the analysis and the conflict message after it.
#[test]
fn cr_45_an_incomplete_report_and_a_conflict_print_both_messages() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "coverage/a/lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    write_file(
        root,
        "coverage/b/lcov.info",
        &incomplete_record("src/app.py", 6, 0),
    );

    let output = crapper_in(root, &["--coverage-command", "true"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
    let incomplete = canonical(root).join("coverage/b/lcov.info");
    let note = note_for(&incomplete);
    let conflict = format!(
        "Coverage reports conflict for src/app.py: {}, {}",
        canonical(root).join("coverage/a/lcov.info").display(),
        incomplete.display()
    );
    let note_at = err.find(&note).unwrap_or_else(|| panic!("no note: {err}"));
    let conflict_at = err
        .find(&conflict)
        .unwrap_or_else(|| panic!("no conflict message: {err}"));
    assert!(note_at < conflict_at, "stderr was: {err}");
}

// CR-45: a stale incomplete report left by an earlier run counts and is named.
#[test]
fn cr_45_a_stale_incomplete_report_is_named_and_gives_exit_5() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/lcov.info",
        &incomplete_record("src/app.py", 6, 1),
    );

    let output = crapper_in(root, &["--coverage-command", "true"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
    let report = canonical(root).join("target/coverage/lcov.info");
    assert!(err.contains(&note_for(&report)), "stderr was: {err}");
}

// CR-45: a failed default command prints the note and gives no exit 5.
#[test]
fn cr_45_a_failed_default_command_prints_the_note_and_gives_no_exit_5() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    write_file(&root, "deps.edn", "{}\n");
    write_file(&root, "src/demo/core.clj", CLOJURE_SOURCE);
    let bin = temp.path().join("bin");
    fs::create_dir_all(&bin).expect("mkdir bin");
    let clj = bin.join("clj");
    fs::write(
        &clj,
        "#!/bin/sh\ncase \"$*\" in\n  *--lcov*) exit 1 ;;\nesac\nmkdir -p target/coverage\nprintf 'SF:src/demo/core.clj\\nDA:3,1\\n' > target/coverage/lcov.info\nexit 0\n",
    )
    .expect("write stub clj");
    fs::set_permissions(&clj, fs::Permissions::from_mode(0o755)).expect("chmod clj");
    let path = format!(
        "{}:{}",
        bin.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let output = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(["--root", root.to_str().expect("utf-8 temp path")])
        .env("PATH", path)
        .output()
        .expect("crapper binary runs");
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    let report = canonical(&root).join("target/coverage/lcov.info");
    assert!(err.contains(&note_for(&report)), "stderr was: {err}");
    assert!(
        stdout(&output).contains("choose"),
        "stdout was: {}",
        stdout(&output)
    );
    assert!(snapshot_path(&root).is_file(), "snapshot not written");
}

// CR-45: --use-existing-coverage prints the note and exits as before.
#[test]
fn cr_45_use_existing_coverage_prints_the_note_and_exits_as_before() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "coverage/lcov.info",
        &incomplete_record("src/app.py", 6, 1),
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert!(snapshot_path(root).is_file(), "snapshot not written");
    let report = canonical(root).join("coverage/lcov.info");
    assert!(err.contains(&note_for(&report)), "stderr was: {err}");
}

// CR-45: --coverage-report prints the note and exits as before.
#[test]
fn cr_45_coverage_report_prints_the_note_and_exits_as_before() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "reports/lcov.info",
        &incomplete_record("src/app.py", 6, 1),
    );

    let output = crapper_in(root, &["--coverage-report", "reports/lcov.info"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert!(snapshot_path(root).is_file(), "snapshot not written");
    let report = canonical(root).join("reports/lcov.info");
    assert!(err.contains(&note_for(&report)), "stderr was: {err}");
}

// CR-45: --coverage-only exits 5 and prints no report path for an incomplete report.
#[test]
fn cr_45_coverage_only_exits_5_and_prints_no_path() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "partial.lcov", &incomplete_record("src/app.py", 6, 1));

    let output = crapper_in(
        root,
        &[
            "--coverage-only",
            "--coverage-command",
            "mkdir -p target/coverage && cp partial.lcov target/coverage/lcov.info",
        ],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    let report = canonical(root).join("target/coverage/lcov.info");
    assert!(err.contains(&note_for(&report)), "stderr was: {err}");
    assert_no_snapshot(root);
}

// CR-45: an incomplete report writes no snapshot, and its exit 5 wins over exit 6.
#[test]
fn cr_45_an_incomplete_report_writes_no_snapshot() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "partial.lcov", &incomplete_record("src/app.py", 6, 1));
    let output = crapper_in(root, &["--coverage-command", COPY_PARTIAL]);
    assert_eq!(exit_code(&output), 5, "stderr was: {}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);

    let empty_temp = tempfile::tempdir().expect("tempdir");
    let empty_root = empty_temp.path();
    write_file(empty_root, "empty.py", "x = 1\n");
    write_file(
        empty_root,
        "target/coverage/lcov.info",
        &incomplete_record("empty.py", 1, 1),
    );
    let threshold = crapper_in(
        empty_root,
        &["--threshold", "10", "--coverage-command", "true"],
    );
    let err = stderr(&threshold);
    assert_eq!(exit_code(&threshold), 5, "stderr was: {err}");
    assert_eq!(stdout(&threshold), "");
    assert_no_snapshot(empty_root);
}

// CR-45: a complete report exits as before, and an exit-1 error wins over exit 5.
#[test]
fn cr_45_a_complete_report_exits_as_before() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "coverage/lcov.info",
        &format!(
            "{}{}",
            lcov_record("src/app.py", 6, 1),
            lcov_record("src/other.py", 2, 1)
        ),
    );
    let output = crapper_in(root, &["--coverage-command", "true"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(
        !err.contains("Coverage report is incomplete"),
        "stderr was: {err}"
    );
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert!(snapshot_path(root).is_file(), "snapshot not written");

    let broken_temp = tempfile::tempdir().expect("tempdir");
    let broken_root = broken_temp.path();
    fs::create_dir_all(broken_root.join("src")).expect("mkdir src");
    symlink("/nonexistent/missing.py", broken_root.join("src/broken.py")).expect("symlink");
    write_file(
        broken_root,
        "coverage/lcov.info",
        &incomplete_record("src/broken.py", 1, 1),
    );
    let broken = crapper_in(broken_root, &["--coverage-command", "true"]);
    let broken_err = stderr(&broken);
    assert_eq!(exit_code(&broken), 1, "stderr was: {broken_err}");
    assert_eq!(stdout(&broken), "");
    assert_no_snapshot(broken_root);
    let report = canonical(broken_root).join("coverage/lcov.info");
    assert!(
        broken_err.contains(&note_for(&report)),
        "stderr was: {broken_err}"
    );
    assert!(
        broken_err.contains("cannot read"),
        "stderr was: {broken_err}"
    );
    assert!(broken_err.contains("broken.py"), "stderr was: {broken_err}");
}

// CR-45: a report of only white space is complete and gives no note.
#[test]
fn cr_45_a_white_space_only_report_is_complete() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "coverage/lcov.info", "  \n\t\n\n");

    let output = crapper_in(root, &["--coverage-command", "true"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(
        !err.contains("Coverage report is incomplete"),
        "stderr was: {err}"
    );
    assert_eq!(coverage_cell(&output, "choose"), "0.0%");
    assert!(snapshot_path(root).is_file(), "snapshot not written");
}

// CR-45: a failed explicit command keeps exit 4 and prints no note.
#[test]
fn cr_45_a_failed_explicit_command_keeps_exit_4_and_gives_no_note() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "coverage/lcov.info",
        &incomplete_record("src/app.py", 6, 1),
    );

    let output = crapper_in(root, &["--coverage-command", "exit 3"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 4, "stderr was: {err}");
    assert!(
        err.contains("Coverage command failed: exited with code 3"),
        "stderr was: {err}"
    );
    assert!(
        !err.contains("Coverage report is incomplete"),
        "stderr was: {err}"
    );
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
}
