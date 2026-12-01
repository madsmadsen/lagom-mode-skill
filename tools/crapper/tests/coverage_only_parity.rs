// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! Parity tests of `--coverage-only` (CR-37) and `--coverage-report` (CR-38).
//!
//! Each test compares a `--coverage-only` plus `--coverage-report` flow with a
//! normal `--coverage-command` run, or checks the stated output of one run.
//! The snapshot is `.metrics/crap.edn`. The named flow runs in a second copy of
//! the project, so it starts with a fresh `.metrics`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const CHOOSE_SOURCE: &str = "def choose(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    return 0\n";

const GO_MOD: &str = "module example.com/gofixture\n\ngo 1.21\n";

const GO_SOURCE: &str = r#"package calc

func Grade(score int) string {
	if score >= 90 {
		return "A"
	} else if score >= 80 {
		return "B"
	}
	return "C"
}

func Sum(xs []int) int {
	total := 0
	for _, x := range xs {
		total += x
	}
	return total
}
"#;

const GO_PROFILE: &str = "mode: set\nexample.com/gofixture/calc/calc.go:3.25,4.19 1 1\nexample.com/gofixture/calc/calc.go:4.20,5.10 1 1\nexample.com/gofixture/calc/calc.go:6.23,7.10 1 0\nexample.com/gofixture/calc/calc.go:9.2,9.13 1 0\nexample.com/gofixture/calc/calc.go:12.25,13.13 1 1\nexample.com/gofixture/calc/calc.go:14.24,15.10 1 1\nexample.com/gofixture/calc/calc.go:17.2,17.15 1 1\n";

const JAVA_SOURCE: &str = r#"package demo.pkg;

public class Board {
    public int place(int x, int y) {
        if (x < 0 || y < 0) {
            return -1;
        }
        for (int i = 0; i < x; i++) {
            y += i;
        }
        return y > 10 ? y : 10;
    }

    public String name(int k) {
        switch (k) {
            case 1:
                return "one";
            case 2:
                return "two";
            default:
                return "many";
        }
    }
}
"#;

const JACOCO_REPORT: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!DOCTYPE report PUBLIC "-//JACOCO//DTD Report 1.0//EN" "report.dtd">
<report name="board">
  <package name="demo/pkg">
    <class name="demo/pkg/Board" sourcefilename="Board.java">
      <method name="place" desc="(II)I" line="4">
        <counter type="INSTRUCTION" missed="6" covered="4"/>
      </method>
      <method name="name" desc="(I)Ljava/lang/String;" line="14">
        <counter type="INSTRUCTION" missed="0" covered="7"/>
      </method>
    </class>
    <sourcefile name="Board.java">
      <counter type="INSTRUCTION" missed="6" covered="11"/>
    </sourcefile>
  </package>
</report>
"#;

fn crapper_in(root: &Path, args: &[&str]) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut full = vec!["--root", root];
    full.extend_from_slice(args);
    Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(&full)
        .output()
        .expect("crapper binary runs")
}

/// Runs crapper with `PATH` set to `path`, so the child cannot find `sh`.
fn crapper_with_path(root: &Path, args: &[&str], path: &Path) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut full = vec!["--root", root];
    full.extend_from_slice(args);
    Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(&full)
        .env("PATH", path)
        .output()
        .expect("crapper binary runs")
}

/// The normal run: `--coverage-command` only.
fn normal_run(root: &Path, command: &str) -> Output {
    crapper_in(root, &["--coverage-command", command])
}

/// The T2 flow: `--coverage-only`, which prints the report paths.
fn coverage_only(root: &Path, command: &str) -> Output {
    crapper_in(root, &["--coverage-only", "--coverage-command", command])
}

/// The T3 flow: one `--coverage-report` per printed path, in that order.
fn t3(root: &Path, reports: &[String]) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut args = vec!["--root".to_string(), root.to_string()];
    for report in reports {
        args.push("--coverage-report".to_string());
        args.push(report.clone());
    }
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

fn snapshot(root: &Path) -> Vec<u8> {
    fs::read(root.join(".metrics/crap.edn")).expect("snapshot written")
}

/// The lines of stdout, which must be empty or end in a newline.
fn report_lines(output: &Output) -> Vec<String> {
    let out = stdout(output);
    if out.is_empty() {
        return Vec::new();
    }
    assert!(
        out.ends_with('\n'),
        "stdout must end each path with a newline: {out:?}"
    );
    out.lines().map(str::to_string).collect()
}

/// Every printed path is absolute, names the expected file, and comes in that order.
fn assert_report_paths(output: &Output, root: &Path, expected: &[&str]) {
    assert_eq!(exit_code(output), 0, "stderr was: {}", stderr(output));
    let lines = report_lines(output);
    let out = stdout(output);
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

/// A shell command that writes each file, directory first.
fn reports_script(files: &[(&str, &str)]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for (path, content) in files {
        if let Some(dir) = Path::new(path)
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
        {
            parts.push(format!("mkdir -p {}", dir.display()));
        }
        parts.push(format!("printf '%s' '{content}' > {path}"));
    }
    parts.push("true".to_string());
    parts.join(" && ")
}

fn python_project(root: &Path) {
    write_file(root, "src/app.py", CHOOSE_SOURCE);
}

fn go_project(root: &Path) {
    write_file(root, "go.mod", GO_MOD);
    write_file(root, "calc/calc.go", GO_SOURCE);
}

fn java_project(root: &Path) {
    write_file(root, "src/main/java/demo/pkg/Board.java", JAVA_SOURCE);
}

fn all_languages(root: &Path) {
    python_project(root);
    go_project(root);
    java_project(root);
}

/// The first root runs the normal run and the T2 flow, the second runs T3.
fn two_roots(temp: &Path, fixture: &dyn Fn(&Path)) -> (PathBuf, PathBuf) {
    let first = temp.join("first");
    let second = temp.join("second");
    fixture(&first);
    fixture(&second);
    (first, second)
}

/// Copies a report, keeping its name, into a directory outside the checkout.
fn copy_report(root: &Path, relative: &str, dest_dir: &Path) -> String {
    fs::create_dir_all(dest_dir).expect("create copy dir");
    let name = Path::new(relative).file_name().expect("report has a name");
    let dest = dest_dir.join(name);
    fs::copy(root.join(relative), &dest).expect("copy report");
    dest.to_str().expect("utf-8 copy path").to_string()
}

// CR-37, CR-38: a command that writes LCOV, Go, and JaCoCo reports is listed
// in the normal run's order, and naming the files gives the normal snapshot
// and exit code.
#[test]
fn cr_parity_1_three_report_kinds_match_the_normal_run() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (first, second) = two_roots(temp.path(), &all_languages);
    let lcov = lcov_record("src/app.py", 6, 1);
    let command = reports_script(&[
        ("target/coverage/go/coverage.out", GO_PROFILE),
        ("target/site/jacoco/jacoco.xml", JACOCO_REPORT),
        ("coverage/lcov.info", &lcov),
    ]);

    let normal = normal_run(&first, &command);
    assert_eq!(
        exit_code(&normal),
        0,
        "normal stderr was: {}",
        stderr(&normal)
    );
    let normal_snapshot = snapshot(&first);

    let only = coverage_only(&first, &command);
    assert_report_paths(
        &only,
        &first,
        &[
            "target/coverage/go/coverage.out",
            "target/site/jacoco/jacoco.xml",
            "coverage/lcov.info",
        ],
    );

    let named = t3(&second, &report_lines(&only));
    assert_eq!(
        exit_code(&named),
        exit_code(&normal),
        "named stderr was: {}",
        stderr(&named)
    );
    assert_eq!(snapshot(&second), normal_snapshot);
}

// CR-37, CR-38: three LCOV files in the normal discovery places are listed in
// that order, and naming them gives the normal snapshot and exit code.
#[test]
fn cr_parity_1_three_lcov_files_match_the_normal_run() {
    let temp = tempfile::tempdir().expect("tempdir");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    for name in ["src/a.py", "src/b.py", "src/c.py"] {
        write_file(&first, name, CHOOSE_SOURCE);
        write_file(&second, name, CHOOSE_SOURCE);
    }
    let a = lcov_record("src/a.py", 6, 1);
    let b = lcov_record("src/b.py", 6, 1);
    let c = lcov_record("src/c.py", 6, 1);
    let command = reports_script(&[
        ("target/coverage/a/lcov.info", &a),
        ("target/coverage/b/lcov.info", &b),
        ("coverage/lcov.info", &c),
    ]);

    let normal = normal_run(&first, &command);
    assert_eq!(
        exit_code(&normal),
        0,
        "normal stderr was: {}",
        stderr(&normal)
    );
    let normal_snapshot = snapshot(&first);

    let only = coverage_only(&first, &command);
    assert_report_paths(
        &only,
        &first,
        &[
            "target/coverage/a/lcov.info",
            "target/coverage/b/lcov.info",
            "coverage/lcov.info",
        ],
    );

    let named = t3(&second, &report_lines(&only));
    assert_eq!(
        exit_code(&named),
        exit_code(&normal),
        "named stderr was: {}",
        stderr(&named)
    );
    assert_eq!(snapshot(&second), normal_snapshot);
}

// CR-36, CR-37: a command that exits 1, 2, or 3 makes both the normal run and
// the mode exit 4 with the same failure line.
#[test]
fn cr_parity_2_failing_commands_exit_4_with_the_same_line() {
    for code in [1, 2, 3] {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().join("project");
        python_project(&root);
        let command = format!("exit {code}");
        let expected = format!("Coverage command failed: exited with code {code}");

        let normal = normal_run(&root, &command);
        let err = stderr(&normal);
        assert_eq!(exit_code(&normal), 4, "normal stderr was: {err}");
        assert!(
            err.lines().any(|line| line == expected),
            "normal stderr was: {err}"
        );
        assert!(
            !root.join(".metrics/crap.edn").exists(),
            "normal run wrote a snapshot"
        );

        let only = coverage_only(&root, &command);
        let err = stderr(&only);
        assert_eq!(exit_code(&only), 4, "mode stderr was: {err}");
        assert!(
            err.lines().any(|line| line == expected),
            "mode stderr was: {err}"
        );
        assert_eq!(stdout(&only), "");
    }
}

// CR-36, CR-37: a command that kills its own `sh` fails the normal run and
// the mode with the signal line and exit 4.
#[test]
fn cr_parity_3_signal_death_reads_killed_by_signal() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    let command = "kill -9 $$";
    let expected = "Coverage command failed: killed by signal 9";

    let normal = normal_run(&root, command);
    let err = stderr(&normal);
    assert_eq!(exit_code(&normal), 4, "normal stderr was: {err}");
    assert!(
        err.lines().any(|line| line == expected),
        "normal stderr was: {err}"
    );

    let only = coverage_only(&root, command);
    let err = stderr(&only);
    assert_eq!(exit_code(&only), 4, "mode stderr was: {err}");
    assert!(
        err.lines().any(|line| line == expected),
        "mode stderr was: {err}"
    );
    assert_eq!(stdout(&only), "");
}

// CR-36, CR-37: a missing program under `sh -c` is exit 127 with the code
// line, in the normal run and in the mode.
#[test]
fn cr_parity_4_missing_program_reads_exited_with_127() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    let command = "crapper-parity-missing-program-xyz";
    let expected = "Coverage command failed: exited with code 127";

    let normal = normal_run(&root, command);
    let err = stderr(&normal);
    assert_eq!(exit_code(&normal), 4, "normal stderr was: {err}");
    assert!(
        err.lines().any(|line| line == expected),
        "normal stderr was: {err}"
    );

    let only = coverage_only(&root, command);
    let err = stderr(&only);
    assert_eq!(exit_code(&only), 4, "mode stderr was: {err}");
    assert!(
        err.lines().any(|line| line == expected),
        "mode stderr was: {err}"
    );
}

// CR-36, CR-37: an empty `PATH` stops `sh` from starting, and both the normal
// run and the mode read `could not start:` with exit 4.
#[test]
fn cr_parity_4_empty_path_reads_could_not_start() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    let empty_path = temp.path().join("empty-path");
    fs::create_dir_all(&empty_path).expect("create empty PATH dir");
    let prefix = "Coverage command failed: could not start:";

    let normal = crapper_with_path(&root, &["--coverage-command", "true"], &empty_path);
    let err = stderr(&normal);
    assert_eq!(exit_code(&normal), 4, "normal stderr was: {err}");
    assert!(
        err.lines().any(|line| line.starts_with(prefix)),
        "normal stderr was: {err}"
    );

    let only = crapper_with_path(
        &root,
        &["--coverage-only", "--coverage-command", "true"],
        &empty_path,
    );
    let err = stderr(&only);
    assert_eq!(exit_code(&only), 4, "mode stderr was: {err}");
    assert!(
        err.lines().any(|line| line.starts_with(prefix)),
        "mode stderr was: {err}"
    );
    assert_eq!(stdout(&only), "");
}

// CR-36, CR-37: an empty command value is the same usage error in the normal
// run and in the mode.
#[test]
fn cr_parity_5_empty_command_value_is_a_usage_error() {
    for args in [
        &["--coverage-command", ""][..],
        &["--coverage-only", "--coverage-command", ""][..],
    ] {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path().join("project");
        python_project(&root);

        let output = crapper_in(&root, args);
        let err = stderr(&output);
        assert_eq!(exit_code(&output), 1, "stderr was: {err}");
        assert_eq!(stdout(&output), "");
        assert!(
            err.contains("--coverage-command requires a value"),
            "stderr was: {err}"
        );
        assert!(err.contains("Usage: crapper"), "stderr was: {err}");
        assert!(!root.join(".metrics/crap.edn").exists());
    }
}

// CR-37: a command that exits 0 and writes no report leaves stdout empty.
#[test]
fn cr_parity_6_success_without_reports_prints_nothing() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);

    let only = coverage_only(&root, "true");
    assert_eq!(exit_code(&only), 0, "mode stderr was: {}", stderr(&only));
    assert_eq!(stdout(&only), "");
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-37, CR-38: a stale LCOV report that the command leaves alone is listed by
// the mode, read by the named flow, and read by the normal run.
#[test]
fn cr_parity_7_stale_lcov_report_is_listed_and_read() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (first, second) = two_roots(temp.path(), &python_project);
    write_file(
        &first,
        "target/coverage/lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );

    let normal = normal_run(&first, "true");
    assert_eq!(
        exit_code(&normal),
        0,
        "normal stderr was: {}",
        stderr(&normal)
    );
    let normal_snapshot = snapshot(&first);

    let only = coverage_only(&first, "true");
    assert_report_paths(&only, &first, &["target/coverage/lcov.info"]);

    let named = t3(&second, &report_lines(&only));
    assert_eq!(
        exit_code(&named),
        exit_code(&normal),
        "named stderr was: {}",
        stderr(&named)
    );
    assert_eq!(snapshot(&second), normal_snapshot);
}

// CR-37, CR-38: copies of the printed reports outside the checkout, keeping
// their names in separate directories, give the same result as the originals.
#[test]
fn cr_parity_8_copies_outside_the_checkout_match_the_originals() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (first, second) = two_roots(temp.path(), &all_languages);
    let lcov = lcov_record("src/app.py", 6, 1);
    let command = reports_script(&[
        ("target/coverage/go/coverage.out", GO_PROFILE),
        ("target/site/jacoco/jacoco.xml", JACOCO_REPORT),
        ("coverage/lcov.info", &lcov),
    ]);

    let only = coverage_only(&first, &command);
    assert_report_paths(
        &only,
        &first,
        &[
            "target/coverage/go/coverage.out",
            "target/site/jacoco/jacoco.xml",
            "coverage/lcov.info",
        ],
    );
    let originals = report_lines(&only);

    let named = t3(&second, &originals);
    let err = stderr(&named);
    assert_eq!(exit_code(&named), 0, "named stderr was: {err}");
    let original_snapshot = snapshot(&second);

    let outside = temp.path().join("outside");
    let copies = vec![
        copy_report(
            &first,
            "target/coverage/go/coverage.out",
            &outside.join("go"),
        ),
        copy_report(
            &first,
            "target/site/jacoco/jacoco.xml",
            &outside.join("jacoco"),
        ),
        copy_report(&first, "coverage/lcov.info", &outside.join("lcov")),
    ];
    let copied = t3(&second, &copies);
    let err = stderr(&copied);
    assert_eq!(exit_code(&copied), exit_code(&named), "stderr was: {err}");
    assert_eq!(snapshot(&second), original_snapshot);
}

// CR-38: an HTML report is refused, whether the mode listed it or the caller
// names it directly, and no snapshot is written.
#[test]
fn cr_parity_9_html_reports_are_refused() {
    let temp = tempfile::tempdir().expect("tempdir");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    python_project(&first);
    python_project(&second);
    let html =
        "<span class=\"pc\" title=\"1 out of 2 forms covered\">   4&nbsp;&nbsp;(if x 1)</span>";
    let command = reports_script(&[("target/coverage/report.html", html)]);

    let only = coverage_only(&first, &command);
    assert_report_paths(&only, &first, &["target/coverage/report.html"]);
    let listed = report_lines(&only);

    let reported = t3(&second, &listed);
    let err = stderr(&reported);
    assert_eq!(exit_code(&reported), 1, "stderr was: {err}");
    assert_eq!(stdout(&reported), "");
    assert!(
        err.contains("Report type is not supported"),
        "stderr was: {err}"
    );
    assert!(err.contains("report.html"), "stderr was: {err}");
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
    assert!(!second.join(".metrics/crap.edn").exists());

    let direct = t3(&second, &["index.html".to_string()]);
    let err = stderr(&direct);
    assert_eq!(exit_code(&direct), 1, "stderr was: {err}");
    assert!(
        err.contains("Report type is not supported"),
        "stderr was: {err}"
    );
    assert!(err.contains("index.html"), "stderr was: {err}");
    assert!(!second.join(".metrics/crap.edn").exists());
}

// CR-38: two files with overlapping `SF:` spellings of one source file give a
// stable result across runs, and the normal snapshot.
#[test]
fn cr_parity_10_overlapping_sf_records_are_stable() {
    let temp = tempfile::tempdir().expect("tempdir");
    let (first, second) = two_roots(temp.path(), &python_project);
    let from_src = lcov_record("src/app.py", 6, 1);
    let without_dir = lcov_record("app.py", 6, 0);
    let command = reports_script(&[
        ("target/coverage/lcov.info", &from_src),
        ("coverage/lcov.info", &without_dir),
    ]);

    let normal = normal_run(&first, &command);
    assert_eq!(
        exit_code(&normal),
        0,
        "normal stderr was: {}",
        stderr(&normal)
    );
    let normal_snapshot = snapshot(&first);

    let only = coverage_only(&first, &command);
    assert_report_paths(
        &only,
        &first,
        &["target/coverage/lcov.info", "coverage/lcov.info"],
    );
    let reports = report_lines(&only);

    for run in 1..=3 {
        let named = t3(&second, &reports);
        assert_eq!(
            exit_code(&named),
            0,
            "run {run} stderr was: {}",
            stderr(&named)
        );
        assert_eq!(
            snapshot(&second),
            normal_snapshot,
            "run {run} differs from the normal snapshot"
        );
    }
}

// CR-37, CR-38: two paths to one real file are listed once, with the first
// path, and naming both gives the snapshot of naming one.
#[test]
fn cr_parity_11_symlink_is_listed_once_and_read_once() {
    let temp = tempfile::tempdir().expect("tempdir");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    python_project(&first);
    python_project(&second);
    write_file(
        &first,
        "coverage/lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    fs::create_dir_all(first.join("target/coverage")).expect("create target/coverage");
    symlink(
        first.join("coverage/lcov.info"),
        first.join("target/coverage/lcov.info"),
    )
    .expect("create symlink");

    let only = coverage_only(&first, "true");
    assert_eq!(exit_code(&only), 0, "mode stderr was: {}", stderr(&only));
    let lines = report_lines(&only);
    assert_eq!(lines.len(), 1, "stdout was: {:?}", stdout(&only));
    let first_path = lines.first().expect("one report path").clone();
    assert!(
        first_path.ends_with("target/coverage/lcov.info"),
        "first path of the normal order must win: {first_path:?}"
    );
    let real = first.join("coverage/lcov.info");
    let real = real.to_str().expect("utf-8 report path").to_string();

    let once = t3(&second, std::slice::from_ref(&first_path));
    let err = stderr(&once);
    assert_eq!(exit_code(&once), 0, "stderr was: {err}");
    let once_snapshot = snapshot(&second);

    let twice = t3(&second, &[first_path, real]);
    let err = stderr(&twice);
    assert_eq!(exit_code(&twice), exit_code(&once), "stderr was: {err}");
    assert_eq!(snapshot(&second), once_snapshot);
}

// CR-37: with no source files the command does not run, stdout stays empty,
// the note is on stderr, and the exit is 0.
#[test]
fn cr_parity_12_no_source_files_does_not_run_the_command() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("empty");

    let only = coverage_only(&root, "touch RAN; exit 3");
    let err = stderr(&only);
    assert_eq!(exit_code(&only), 0, "mode stderr was: {err}");
    assert_eq!(stdout(&only), "");
    assert!(
        err.contains("No source files. The coverage command did not run."),
        "mode stderr was: {err}"
    );
    assert!(!root.join("RAN").exists(), "coverage command ran");
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-37: `--lines` and `--threshold` do not change the mode's stdout.
#[test]
fn cr_parity_12_lines_and_threshold_do_not_change_stdout() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    let lcov = lcov_record("src/app.py", 6, 1);
    let command = reports_script(&[("coverage/lcov.info", &lcov)]);

    let plain = coverage_only(&root, &command);
    assert_report_paths(&plain, &root, &["coverage/lcov.info"]);

    let filtered = crapper_in(
        &root,
        &[
            "--coverage-only",
            "--coverage-command",
            &command,
            "--lines",
            "1",
            "--threshold",
            "0.1",
        ],
    );
    assert_eq!(
        exit_code(&filtered),
        0,
        "filtered stderr was: {}",
        stderr(&filtered)
    );
    assert_eq!(stdout(&filtered), stdout(&plain));
}

// CR-37: `--coverage-only` with `--use-existing-coverage` is a usage error,
// and the command does not run.
#[test]
fn cr_parity_12_conflicts_with_use_existing_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);

    let output = crapper_in(
        &root,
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
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-37: `--coverage-only` with `--no-coverage` is a usage error, and the
// command does not run.
#[test]
fn cr_parity_12_conflicts_with_no_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);

    let output = crapper_in(
        &root,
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
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-38: a malformed Go profile exits 1 with a message that names the file,
// both in the normal run and in the named flow.
#[test]
fn cr_parity_13_malformed_go_profile_names_the_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    python_project(&first);
    python_project(&second);
    let malformed = "mode: set\nsrc/app.py:1.1,2.2 1\n";
    let command = reports_script(&[("target/coverage/go/coverage.out", malformed)]);

    let normal = normal_run(&first, &command);
    let err = stderr(&normal);
    assert_eq!(exit_code(&normal), 1, "normal stderr was: {err}");
    assert_eq!(stdout(&normal), "");
    assert!(err.contains("coverage.out"), "normal stderr was: {err}");
    assert!(
        err.contains("invalid coverage segment"),
        "normal stderr was: {err}"
    );
    assert!(!first.join(".metrics/crap.edn").exists());

    let report = first.join("target/coverage/go/coverage.out");
    let report = report.to_str().expect("utf-8 report path").to_string();
    let named = t3(&second, &[report]);
    let err = stderr(&named);
    assert_eq!(exit_code(&named), 1, "named stderr was: {err}");
    assert_eq!(stdout(&named), "");
    assert!(err.contains("coverage.out"), "named stderr was: {err}");
    assert!(
        err.contains("invalid coverage segment"),
        "named stderr was: {err}"
    );
    assert!(!second.join(".metrics/crap.edn").exists());
}

// CR-38: a malformed JaCoCo report exits 1 with a message that names the file,
// both in the normal run and in the named flow.
#[test]
fn cr_parity_13_malformed_jacoco_report_names_the_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let first = temp.path().join("first");
    let second = temp.path().join("second");
    python_project(&first);
    python_project(&second);
    let malformed = "<report><class name=\"a/B\"";
    let command = reports_script(&[("target/site/jacoco/jacoco.xml", malformed)]);

    let normal = normal_run(&first, &command);
    let err = stderr(&normal);
    assert_eq!(exit_code(&normal), 1, "normal stderr was: {err}");
    assert_eq!(stdout(&normal), "");
    assert!(err.contains("jacoco.xml"), "normal stderr was: {err}");
    assert!(!first.join(".metrics/crap.edn").exists());

    let report = first.join("target/site/jacoco/jacoco.xml");
    let report = report.to_str().expect("utf-8 report path").to_string();
    let named = t3(&second, &[report]);
    let err = stderr(&named);
    assert_eq!(exit_code(&named), 1, "named stderr was: {err}");
    assert_eq!(stdout(&named), "");
    assert!(err.contains("jacoco.xml"), "named stderr was: {err}");
    assert!(!second.join(".metrics/crap.edn").exists());
}
