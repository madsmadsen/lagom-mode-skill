// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! CR-44: conflicting LCOV reports for a selected source file exit 5 with no table
//! and no snapshot, and the message names the key and both report paths.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CHOOSE_SOURCE: &str = "def choose(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    return 0\n";

const CLOJURE_SOURCE: &str = "(ns demo.core)\n\n(defn choose [x]\n  (if (pos? x) 1 0))\n";

const GO_MOD: &str = "module example.com/gofixture\n\ngo 1.21\n";

const GO_SOURCE: &str =
    "package calc\n\nfunc Choose(x int) int {\n\tif x > 0 {\n\t\treturn 1\n\t}\n\treturn 0\n}\n";

const JAVA_SOURCE: &str = "package demo.pkg;\n\npublic class Board {\n    public int choose(int x) {\n        return x > 0 ? 1 : 0;\n    }\n}\n";

fn crapper_in(root: &Path, args: &[&str]) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut full = vec!["--root", root];
    full.extend_from_slice(args);
    Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(&full)
        .output()
        .expect("crapper binary runs")
}

fn crapper_with_reports(root: &Path, reports: &[&str], extra: &[&str]) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut args = vec!["--root".to_string(), root.to_string()];
    for report in reports {
        args.push("--coverage-report".to_string());
        args.push((*report).to_string());
    }
    args.extend(extra.iter().map(|item| item.to_string()));
    Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(&args)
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

fn outside_report(dir: &Path, name: &str, content: &str) -> PathBuf {
    fs::create_dir_all(dir).expect("create report dir");
    let path = dir.join(name);
    fs::write(&path, content).expect("write report");
    path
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

// CR-44: two reports with different records for a selected source file exit 5.
#[test]
fn cr_44_two_reports_with_different_records_for_a_scored_file_exit_5() {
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
        &lcov_record("src/app.py", 6, 0),
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "stderr was: {err}");
    assert!(
        err.contains("Coverage reports conflict for src/app.py: "),
        "stderr was: {err}"
    );
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
}

// CR-44: the message names the source key and the report of the first record and the
// report of the first later record that differs, in the order of reading.
#[test]
fn cr_44_the_message_names_the_key_and_both_report_paths() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    write_file(&root, "src/app.py", CHOOSE_SOURCE);
    let full = outside_report(
        &temp.path().join("a"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    let none = outside_report(
        &temp.path().join("b"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 0),
    );

    let output = crapper_with_reports(
        &root,
        &[
            full.to_str().expect("utf-8 report path"),
            none.to_str().expect("utf-8 report path"),
        ],
        &[],
    );
    let err = stderr(&output);
    let expected = format!(
        "Coverage reports conflict for src/app.py: {}, {}",
        canonical(&full).display(),
        canonical(&none).display()
    );
    assert_eq!(exit_code(&output), 5, "stderr was: {err}");
    assert!(err.contains(&expected), "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(&root);
}

// CR-44: a conflict prints no table and writes no snapshot.
#[test]
fn cr_44_no_table_and_no_snapshot_are_written_on_a_conflict() {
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
        &lcov_record("src/app.py", 6, 0),
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_eq!(exit_code(&output), 5, "stderr was: {}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert!(
        !stderr(&output).contains("Wrote "),
        "stderr was: {}",
        stderr(&output)
    );
    assert_no_snapshot(root);
}

// CR-44: two reports with equal records for one source file do not conflict.
#[test]
fn cr_44_two_reports_with_equal_records_do_not_conflict() {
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
        &lcov_record("src/app.py", 6, 1),
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(!err.contains("conflict"), "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert!(snapshot_path(root).is_file(), "snapshot not written");
}

// CR-44: a conflicting key that no selected source file resolves to does not conflict.
#[test]
fn cr_44_a_key_that_no_selected_file_uses_does_not_conflict() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "coverage/a/lcov.info",
        &lcov_record("src/other.py", 2, 1),
    );
    write_file(
        root,
        "coverage/b/lcov.info",
        &lcov_record("src/other.py", 2, 0),
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(!err.contains("conflict"), "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "0.0%");
    assert!(snapshot_path(root).is_file(), "snapshot not written");
}

// CR-44: two spellings of one path are different keys, so they do not conflict.
#[test]
fn cr_44_differently_spelled_keys_do_not_conflict() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    write_file(&root, "src/app.py", CHOOSE_SOURCE);
    let plain = outside_report(
        &temp.path().join("a"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    let dotted = outside_report(
        &temp.path().join("b"),
        "lcov.info",
        &lcov_record("./src/app.py", 6, 0),
    );

    let output = crapper_with_reports(
        &root,
        &[
            plain.to_str().expect("utf-8 report path"),
            dotted.to_str().expect("utf-8 report path"),
        ],
        &[],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(!err.contains("conflict"), "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert!(snapshot_path(&root).is_file(), "snapshot not written");
}

// CR-44: the conflict and the message keep the reading order of the two reports.
#[test]
fn cr_44_the_order_of_the_reports_does_not_change_the_result() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    write_file(&root, "src/app.py", CHOOSE_SOURCE);
    let full = outside_report(
        &temp.path().join("a"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    let none = outside_report(
        &temp.path().join("b"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 0),
    );
    let full_text = full.to_str().expect("utf-8 report path");
    let none_text = none.to_str().expect("utf-8 report path");

    let forward = crapper_with_reports(&root, &[full_text, none_text], &[]);
    let backward = crapper_with_reports(&root, &[none_text, full_text], &[]);
    for output in [&forward, &backward] {
        assert_eq!(exit_code(output), 5, "stderr was: {}", stderr(output));
        assert_eq!(stdout(output), "");
        assert_no_snapshot(&root);
    }
    let forward_message = format!(
        "Coverage reports conflict for src/app.py: {}, {}",
        canonical(&full).display(),
        canonical(&none).display()
    );
    let backward_message = format!(
        "Coverage reports conflict for src/app.py: {}, {}",
        canonical(&none).display(),
        canonical(&full).display()
    );
    assert!(
        stderr(&forward).contains(&forward_message),
        "stderr was: {}",
        stderr(&forward)
    );
    assert!(
        stderr(&backward).contains(&backward_message),
        "stderr was: {}",
        stderr(&backward)
    );
}

// CR-44: two reports in coverage/ and target/coverage/ conflict under --use-existing-coverage.
#[test]
fn cr_44_use_existing_coverage_fails_on_a_conflict() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    write_file(root, "coverage/lcov.info", &lcov_record("src/app.py", 6, 0));

    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "stderr was: {err}");
    let first = canonical(root).join("target/coverage/lcov.info");
    let second = canonical(root).join("coverage/lcov.info");
    assert!(
        err.contains(&format!(
            "Coverage reports conflict for src/app.py: {}, {}",
            first.display(),
            second.display()
        )),
        "stderr was: {err}"
    );
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
}

// CR-44: --coverage-only prints report paths and does not check for a conflict.
#[test]
fn cr_44_coverage_only_does_not_check_for_a_conflict() {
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
        &lcov_record("src/app.py", 6, 0),
    );

    let output = crapper_in(root, &["--coverage-only", "--coverage-command", "true"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(!err.contains("conflict"), "stderr was: {err}");
    let out = stdout(&output);
    assert!(out.contains("coverage/a/lcov.info"), "stdout was: {out}");
    assert!(out.contains("coverage/b/lcov.info"), "stdout was: {out}");
    assert_no_snapshot(root);
}

// CR-44: two records in one report keep the behavior of the original, the later record wins.
#[test]
fn cr_44_two_records_of_one_report_keep_the_later_record() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "coverage/lcov.info",
        &format!(
            "{}{}",
            lcov_record("src/app.py", 6, 1),
            lcov_record("src/app.py", 6, 0)
        ),
    );
    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(!err.contains("conflict"), "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "0.0%");
    assert!(snapshot_path(root).is_file(), "snapshot not written");

    write_file(
        root,
        "coverage/lcov.info",
        &format!(
            "{}{}",
            lcov_record("src/app.py", 6, 0),
            lcov_record("src/app.py", 6, 1)
        ),
    );
    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(!err.contains("conflict"), "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
}

// CR-44: --no-coverage skips the conflict check.
#[test]
fn cr_44_no_coverage_skips_the_check() {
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
        &lcov_record("src/app.py", 6, 0),
    );

    let output = crapper_in(root, &["--no-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(!err.contains("conflict"), "stderr was: {err}");
    assert!(!stdout(&output).is_empty(), "no table printed");
    assert!(snapshot_path(root).is_file(), "snapshot not written");
}

// CR-44: the key belongs to the longer selected source when the sources are bound.
#[test]
fn cr_44_a_key_that_belongs_to_the_longer_source_is_checked_with_the_sources_bound() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "pkg/src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "coverage/a/lcov.info",
        &lcov_record("pkg/src/app.py", 6, 1),
    );
    write_file(
        root,
        "coverage/b/lcov.info",
        &lcov_record("pkg/src/app.py", 6, 0),
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "stderr was: {err}");
    assert!(
        err.contains("Coverage reports conflict for pkg/src/app.py: "),
        "stderr was: {err}"
    );
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
}

// CR-44: a source file that Cloverage form coverage scores is not checked against LCOV.
#[test]
fn cr_44_a_source_scored_from_form_html_is_not_checked() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/demo/core.clj", CLOJURE_SOURCE);
    write_file(
        root,
        "target/coverage/demo/core.clj.html",
        "<span class=\"pc\" title=\"1 out of 2 forms covered\">   4&nbsp;&nbsp;(if (pos? x) 1 0)</span>",
    );
    write_file(
        root,
        "coverage/a/lcov.info",
        &lcov_record("src/demo/core.clj", 4, 1),
    );
    write_file(
        root,
        "coverage/b/lcov.info",
        &lcov_record("src/demo/core.clj", 4, 0),
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert!(!err.contains("conflict"), "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "50.0%");
    assert!(snapshot_path(root).is_file(), "snapshot not written");
}

// CR-44: a Go or Java source file is not checked against LCOV records.
#[test]
fn cr_44_a_go_or_java_source_is_not_checked() {
    let temp = tempfile::tempdir().expect("tempdir");
    let go_root = temp.path().join("go");
    write_file(&go_root, "go.mod", GO_MOD);
    write_file(&go_root, "calc/choose.go", GO_SOURCE);
    write_file(
        &go_root,
        "coverage/a/lcov.info",
        &lcov_record("calc/choose.go", 4, 1),
    );
    write_file(
        &go_root,
        "coverage/b/lcov.info",
        &lcov_record("calc/choose.go", 4, 0),
    );
    let go_output = crapper_in(&go_root, &["--use-existing-coverage"]);
    let go_err = stderr(&go_output);
    assert_eq!(exit_code(&go_output), 0, "Go stderr was: {go_err}");
    assert!(!go_err.contains("conflict"), "Go stderr was: {go_err}");
    assert!(snapshot_path(&go_root).is_file(), "Go snapshot not written");

    let java_root = temp.path().join("java");
    write_file(&java_root, "src/main/java/demo/pkg/Board.java", JAVA_SOURCE);
    write_file(
        &java_root,
        "coverage/a/lcov.info",
        &lcov_record("src/main/java/demo/pkg/Board.java", 5, 1),
    );
    write_file(
        &java_root,
        "coverage/b/lcov.info",
        &lcov_record("src/main/java/demo/pkg/Board.java", 5, 0),
    );
    let java_output = crapper_in(&java_root, &["--use-existing-coverage"]);
    let java_err = stderr(&java_output);
    assert_eq!(exit_code(&java_output), 0, "Java stderr was: {java_err}");
    assert!(
        !java_err.contains("conflict"),
        "Java stderr was: {java_err}"
    );
    assert!(
        snapshot_path(&java_root).is_file(),
        "Java snapshot not written"
    );
}
