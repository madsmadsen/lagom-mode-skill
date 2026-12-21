// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! CR-46: notes on stderr that name why a run has no row, which `--lines` line is in no
//! function or past the end of its file, a source file that changed while coverage ran,
//! and exit 6 when `--threshold` has no row to check.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CHOOSE_SOURCE: &str = "def choose(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    return 0\n";

const NO_FUNCTION_SOURCE: &str = "x = 1\n";

const EMPTY_TABLE: &str = "CRAP Report\n===========\nFunction                       Namespace                             CC    Cov%     CRAP\n----------------------------------------------------------------------------------------\n";

fn crapper(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(args)
        .output()
        .expect("crapper binary runs")
}

fn crapper_in(root: &Path, args: &[&str]) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut full = vec!["--root", root];
    full.extend_from_slice(args);
    crapper(&full)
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

fn write_lcov(root: &Path, records: &str) {
    write_file(root, "target/coverage/python/lcov.info", records);
}

fn snapshot_path(root: &Path) -> PathBuf {
    fs::canonicalize(root)
        .expect("canonical root")
        .join(".metrics/crap.edn")
}

fn snapshot(root: &Path) -> String {
    fs::read_to_string(snapshot_path(root)).expect("snapshot written")
}

fn assert_no_snapshot(root: &Path) {
    assert!(!snapshot_path(root).exists(), "snapshot written");
}

fn assert_empty_table(output: &Output) {
    assert_eq!(stdout(output), EMPTY_TABLE, "{}", stderr(output));
}

fn assert_empty_snapshot(root: &Path) {
    assert_eq!(snapshot(root), "{:entries []}\n");
}

fn assert_wrote(root: &Path, output: &Output) {
    let line = format!("Wrote {}", snapshot_path(root).display());
    assert!(stderr(output).contains(&line), "{}", stderr(output));
}

fn assert_row(output: &Output, root: &Path, name: &str) {
    let out = stdout(output);
    assert!(
        out.lines()
            .any(|line| line.split_whitespace().next() == Some(name)),
        "{out}"
    );
    let text = snapshot(root);
    assert!(text.contains(&format!(":name \"{name}\"")), "{text}");
}

// CR-46: a file with no function gives an empty table, and the reason names the missing function.
#[test]
fn cr_46_an_empty_table_names_no_function_as_the_reason() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", NO_FUNCTION_SOURCE);

    let output = crapper_in(root, &["--no-coverage", "app.py"]);
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_empty_table(&output);
    assert_empty_snapshot(root);
    assert_wrote(root, &output);
    assert!(
        stderr(&output).contains("No row: no source file holds a function"),
        "{}",
        stderr(&output)
    );
}

// CR-46: when `--lines` removes every function, the reason names `--lines`.
#[test]
fn cr_46_an_empty_table_names_the_lines_as_the_reason() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--no-coverage", "--lines", "99", "app.py"]);
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_empty_table(&output);
    assert_empty_snapshot(root);
    assert_wrote(root, &output);
    let err = stderr(&output);
    assert!(
        err.contains("No row: no function holds a line of --lines"),
        "{err}"
    );
    assert!(err.contains("Line 99 is past the end of app.py"), "{err}");
}

// CR-46: a line of `--lines` that no function holds is named with its file.
#[test]
fn cr_46_a_line_in_no_function_is_named_for_its_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(
        root,
        "app.py",
        "def a():\n    return 1\n\nX = 2\n\ndef b():\n    return 2\n",
    );

    let output = crapper_in(root, &["--no-coverage", "--lines", "4", "app.py"]);
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_empty_table(&output);
    assert_empty_snapshot(root);
    assert_wrote(root, &output);
    let err = stderr(&output);
    assert!(
        err.contains("Line 4 is in no scored function of app.py"),
        "{err}"
    );
    assert!(
        err.contains("No row: no function holds a line of --lines"),
        "{err}"
    );
}

// CR-46: a line of `--lines` past the end of its file is named as past the end.
#[test]
fn cr_46_a_line_past_the_end_of_the_file_is_named() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--no-coverage", "--lines", "1,99", "app.py"]);
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_row(&output, root, "choose");
    assert_wrote(root, &output);
    assert!(
        stderr(&output).contains("Line 99 is past the end of app.py"),
        "{}",
        stderr(&output)
    );
}

// CR-46: at most 20 line notes are printed, and the rest are counted in one line.
#[test]
fn cr_46_more_than_20_lines_are_summed_up() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", &NO_FUNCTION_SOURCE.repeat(30));
    let lines: Vec<String> = (1..=25).map(|n| n.to_string()).collect();

    let output = crapper_in(
        root,
        &["--no-coverage", "--lines", &lines.join(","), "app.py"],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "{err}");
    assert_empty_table(&output);
    assert_empty_snapshot(root);
    assert_wrote(root, &output);
    assert_eq!(
        err.matches("is in no scored function of").count(),
        20,
        "{err}"
    );
    assert!(err.contains("and 5 more"), "{err}");
    assert!(
        err.contains("No row: no source file holds a function"),
        "{err}"
    );
}

// CR-46: a line between two functions is in no scored function, and it is named.
#[test]
fn cr_46_a_line_between_two_functions_is_named() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(
        root,
        "app.py",
        "def a():\n    return 1\n\ndef b():\n    return 2\n",
    );

    let output = crapper_in(root, &["--no-coverage", "--lines", "3,4", "app.py"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "{err}");
    assert_row(&output, root, "b");
    assert!(
        !snapshot(root).contains(":name \"a\""),
        "{}",
        snapshot(root)
    );
    assert_wrote(root, &output);
    assert!(
        err.contains("Line 3 is in no scored function of app.py"),
        "{err}"
    );
    assert!(!err.contains("Line 4 is in no scored function"), "{err}");
}

// CR-46: a source file that changes while coverage runs is named after the run.
#[test]
fn cr_46_a_changed_source_file_is_named() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("app.py", 6, 1));

    let baseline = crapper_in(root, &["--use-existing-coverage", "app.py"]);
    assert_eq!(exit_code(&baseline), 0, "{}", stderr(&baseline));
    assert_row(&baseline, root, "choose");
    let baseline_stdout = stdout(&baseline);
    let baseline_snapshot = snapshot(root);

    let output = crapper_in(root, &["--coverage-command", "echo '# changed' >> app.py"]);
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_row(&output, root, "choose");
    assert_wrote(root, &output);
    assert!(
        stderr(&output).contains("Source file changed while coverage ran: app.py"),
        "{}",
        stderr(&output)
    );
    assert_eq!(stdout(&output), baseline_stdout);
    assert_eq!(snapshot(root), baseline_snapshot);
}

// CR-46: an incomplete report still names a source file that changed while coverage ran.
#[test]
fn cr_46_a_changed_source_is_named_when_an_incomplete_report_exits_5() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    let command = "echo '# changed' >> src/app.py && mkdir -p target/coverage && printf 'SF:src/app.py\\nDA:1,1\\n' > target/coverage/lcov.info";
    let output = crapper_in(root, &["--coverage-command", command]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "{err}");
    assert_no_snapshot(root);
    assert!(err.contains("Coverage report is incomplete: "), "{err}");
    assert!(
        err.contains("Source file changed while coverage ran: src/app.py"),
        "{err}"
    );
}

// CR-46: a conflicting report still names a source file that changed while coverage ran.
#[test]
fn cr_46_a_changed_source_is_named_when_reports_conflict_and_exit_5() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "coverage/a/lcov.info", &lcov_record("src/app.py", 6, 1));
    write_file(root, "coverage/b/lcov.info", &lcov_record("src/app.py", 6, 0));
    let command = "echo '# changed' >> src/app.py";
    let output = crapper_in(root, &["--coverage-command", command]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 5, "{err}");
    assert_no_snapshot(root);
    assert!(
        err.contains("Coverage reports conflict for src/app.py: "),
        "{err}"
    );
    assert!(
        err.contains("Source file changed while coverage ran: src/app.py"),
        "{err}"
    );
}

// CR-46: the notes go to stderr, so the table and the snapshot are the same with or without them.
#[test]
fn cr_46_the_notes_do_not_change_stdout() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let plain = crapper_in(root, &["--no-coverage", "--lines", "1", "app.py"]);
    assert_eq!(exit_code(&plain), 0, "{}", stderr(&plain));
    assert_row(&plain, root, "choose");
    let plain_stdout = stdout(&plain);
    let plain_snapshot = snapshot(root);

    let noted = crapper_in(root, &["--no-coverage", "--lines", "1,99", "app.py"]);
    assert_eq!(exit_code(&noted), 0, "{}", stderr(&noted));
    assert!(
        stderr(&noted).contains("past the end"),
        "{}",
        stderr(&noted)
    );
    assert_eq!(stdout(&noted), plain_stdout);
    assert_eq!(snapshot(root), plain_snapshot);
    assert_eq!(exit_code(&noted), exit_code(&plain));
}

// CR-46: a threshold with no row to check exits 6.
#[test]
fn cr_46_a_threshold_with_no_row_exits_6() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", NO_FUNCTION_SOURCE);

    let output = crapper_in(root, &["--no-coverage", "--threshold", "10", "app.py"]);
    assert_eq!(exit_code(&output), 6, "{}", stderr(&output));
    assert_empty_table(&output);
    assert_empty_snapshot(root);
    assert_wrote(root, &output);
    let err = stderr(&output);
    assert!(
        err.contains("No row: no source file holds a function"),
        "{err}"
    );
    assert!(
        err.contains("CRAP threshold cannot be checked: the table has no row"),
        "{err}"
    );
}

// CR-46: with no source file, a threshold still exits 0, and the reason is named.
#[test]
fn cr_46_a_threshold_with_no_source_file_keeps_exit_0_and_names_the_reason() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();

    let output = crapper_in(root, &["--no-coverage", "--threshold", "10"]);
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_eq!(stdout(&output), "No source files to analyze.\n");
    assert_no_snapshot(root);
    let err = stderr(&output);
    assert!(err.contains("No row: no source file was selected"), "{err}");
    assert!(!err.contains("Wrote "), "{err}");
}

// CR-46: without a threshold, no source file exits 0 and names the reason.
#[test]
fn cr_46_no_source_file_without_a_threshold_names_the_reason_and_exits_0() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();

    let output = crapper_in(root, &["--no-coverage"]);
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_eq!(stdout(&output), "No source files to analyze.\n");
    assert_no_snapshot(root);
    let err = stderr(&output);
    assert!(err.contains("No row: no source file was selected"), "{err}");
    assert!(!err.contains("Wrote "), "{err}");
}

// CR-46: an empty table without a threshold exits 0, and it still names the reason.
#[test]
fn cr_46_an_empty_table_without_a_threshold_exits_0() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", NO_FUNCTION_SOURCE);

    let output = crapper_in(root, &["--no-coverage", "app.py"]);
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_empty_table(&output);
    assert_empty_snapshot(root);
    assert_wrote(root, &output);
    assert!(
        stderr(&output).contains("No row: no source file holds a function"),
        "{}",
        stderr(&output)
    );
}

// CR-46: a threshold with a row keeps its exit code: 2 when the worst score is above it, 0 below.
#[test]
fn cr_46_a_threshold_with_a_row_keeps_its_exit_code() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("app.py", 6, 0));

    let above = crapper_in(
        root,
        &["--use-existing-coverage", "--threshold", "10", "app.py"],
    );
    assert_eq!(exit_code(&above), 2, "{}", stderr(&above));
    assert_row(&above, root, "choose");
    assert_wrote(root, &above);
    assert!(snapshot(root).contains(":crap 12.0"), "{}", snapshot(root));
    let err = stderr(&above);
    assert!(
        err.contains("CRAP threshold exceeded: 12.0 > 10.0"),
        "{err}"
    );
    assert!(!err.contains("cannot be checked"), "{err}");

    write_lcov(root, &lcov_record("app.py", 6, 1));
    let below = crapper_in(
        root,
        &["--use-existing-coverage", "--threshold", "10", "app.py"],
    );
    assert_eq!(exit_code(&below), 0, "{}", stderr(&below));
    assert_row(&below, root, "choose");
    assert_wrote(root, &below);
    assert!(snapshot(root).contains(":crap 3.0"), "{}", snapshot(root));
    let err = stderr(&below);
    assert!(!err.contains("cannot be checked"), "{err}");
    assert!(!err.contains("exceeded"), "{err}");
}

// CR-46: `--coverage-only` never runs the scoring, so it never exits 6 and prints no reason.
#[test]
fn cr_46_a_threshold_with_coverage_only_never_exits_6() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", NO_FUNCTION_SOURCE);

    let output = crapper_in(
        root,
        &[
            "--coverage-only",
            "--coverage-command",
            "true",
            "--threshold",
            "10",
        ],
    );
    assert_eq!(exit_code(&output), 0, "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
    let err = stderr(&output);
    assert!(!err.contains("No row:"), "{err}");
    assert!(!err.contains("cannot be checked"), "{err}");
}

// CR-46: exit 6 prints the threshold line last, after the reason.
#[test]
fn cr_46_exit_6_prints_the_threshold_line() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", NO_FUNCTION_SOURCE);

    let output = crapper_in(root, &["--no-coverage", "--threshold", "10", "app.py"]);
    assert_eq!(exit_code(&output), 6, "{}", stderr(&output));
    assert_empty_table(&output);
    assert_empty_snapshot(root);
    assert_wrote(root, &output);
    let err = stderr(&output);
    assert!(
        err.contains("No row: no source file holds a function"),
        "{err}"
    );
    let last = err.lines().last().expect("stderr has a line");
    assert_eq!(
        last, "CRAP threshold cannot be checked: the table has no row",
        "{err}"
    );
}
