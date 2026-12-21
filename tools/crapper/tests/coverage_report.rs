// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! Black-box tests of `--coverage-report` (CR-38). The option names the only
//! coverage input of a normal run: the files are read in the order given, the
//! report type comes from the file name, and no coverage tool runs.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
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

/// Runs crapper with each report path exactly as given, then `extra`.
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

fn snapshot(root: &Path) -> Vec<u8> {
    fs::read(root.join(".metrics/crap.edn")).expect("snapshot written")
}

/// The `Cov%` cell of the row of `name`, as its own token.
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

/// A relative named path is relative to `--root`, so this writes under the root.
fn python_project(root: &Path) {
    write_file(root, "src/app.py", CHOOSE_SOURCE);
}

fn outside_report(dir: &Path, name: &str, content: &str) -> String {
    fs::create_dir_all(dir).expect("create report dir");
    let path = dir.join(name);
    fs::write(&path, content).expect("write report");
    path.to_str().expect("utf-8 report path").to_string()
}

// CR-38: a named LCOV copy outside the project gives the same stdout, snapshot,
// and exit code as `--use-existing-coverage` with the report in its usual place.
#[test]
fn cr_38_lcov_named_copy_parity_with_use_existing_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let baseline_root = temp.path().join("baseline");
    let named_root = temp.path().join("named");
    python_project(&baseline_root);
    python_project(&named_root);
    write_file(
        &baseline_root,
        "coverage/lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    let copy = outside_report(
        &temp.path().join("outside"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );

    let baseline = crapper_in(&baseline_root, &["--use-existing-coverage"]);
    assert_eq!(
        exit_code(&baseline),
        0,
        "baseline stderr was: {}",
        stderr(&baseline)
    );
    assert_eq!(
        coverage_cell(&baseline, "choose"),
        "100.0%",
        "the baseline run must read the report: {}",
        stdout(&baseline)
    );

    let named = crapper_with_reports(&named_root, &[&copy], &[]);
    assert_eq!(
        exit_code(&named),
        exit_code(&baseline),
        "named stderr was: {}",
        stderr(&named)
    );
    assert_eq!(stdout(&named), stdout(&baseline));
    assert_eq!(snapshot(&named_root), snapshot(&baseline_root));
}

// CR-38: a named Go profile copy outside the project gives the same stdout,
// snapshot, and exit code as the discovered `target/coverage/go/coverage.out`.
#[test]
fn cr_38_go_named_copy_parity_with_use_existing_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let baseline_root = temp.path().join("baseline");
    let named_root = temp.path().join("named");
    for root in [&baseline_root, &named_root] {
        write_file(root, "go.mod", GO_MOD);
        write_file(root, "calc/calc.go", GO_SOURCE);
    }
    write_file(
        &baseline_root,
        "target/coverage/go/coverage.out",
        GO_PROFILE,
    );
    let copy = outside_report(&temp.path().join("outside"), "coverage.out", GO_PROFILE);

    let baseline = crapper_in(&baseline_root, &["--use-existing-coverage"]);
    assert_eq!(
        exit_code(&baseline),
        0,
        "baseline stderr was: {}",
        stderr(&baseline)
    );
    assert_eq!(
        coverage_cell(&baseline, "Grade"),
        "50.0%",
        "the baseline run must read the profile: {}",
        stdout(&baseline)
    );
    assert_eq!(coverage_cell(&baseline, "Sum"), "100.0%");

    let named = crapper_with_reports(&named_root, &[&copy], &[]);
    assert_eq!(
        exit_code(&named),
        exit_code(&baseline),
        "named stderr was: {}",
        stderr(&named)
    );
    assert_eq!(stdout(&named), stdout(&baseline));
    assert_eq!(snapshot(&named_root), snapshot(&baseline_root));
}

// CR-38: a named JaCoCo copy outside the project gives the same stdout,
// snapshot, and exit code as the discovered `target/site/jacoco/jacoco.xml`.
#[test]
fn cr_38_jacoco_named_copy_parity_with_use_existing_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let baseline_root = temp.path().join("baseline");
    let named_root = temp.path().join("named");
    for root in [&baseline_root, &named_root] {
        write_file(root, "src/main/java/demo/pkg/Board.java", JAVA_SOURCE);
    }
    write_file(
        &baseline_root,
        "target/site/jacoco/jacoco.xml",
        JACOCO_REPORT,
    );
    let copy = outside_report(&temp.path().join("outside"), "jacoco.xml", JACOCO_REPORT);

    let baseline = crapper_in(&baseline_root, &["--use-existing-coverage"]);
    assert_eq!(
        exit_code(&baseline),
        0,
        "baseline stderr was: {}",
        stderr(&baseline)
    );
    assert_eq!(
        coverage_cell(&baseline, "place"),
        "40.0%",
        "the baseline run must read the report: {}",
        stdout(&baseline)
    );
    assert_eq!(coverage_cell(&baseline, "name"), "100.0%");

    let named = crapper_with_reports(&named_root, &[&copy], &[]);
    assert_eq!(
        exit_code(&named),
        exit_code(&baseline),
        "named stderr was: {}",
        stderr(&named)
    );
    assert_eq!(stdout(&named), stdout(&baseline));
    assert_eq!(snapshot(&named_root), snapshot(&baseline_root));
}

// CR-44, AC-49 item 2: two named LCOV files with different records for one
// source exit 5 with the message, an empty stdout, and no snapshot, in either order.
#[test]
fn cr_44_named_lcov_files_with_different_records_for_one_source_exit_5() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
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
    let full_path = fs::canonicalize(&full).expect("canonical report");
    let none_path = fs::canonicalize(&none).expect("canonical report");
    let snapshot = root.join(".metrics/crap.edn");

    let full_then_none = crapper_with_reports(&root, &[&full, &none], &[]);
    let forward_err = stderr(&full_then_none);
    assert_eq!(exit_code(&full_then_none), 5, "stderr was: {forward_err}");
    assert_eq!(stdout(&full_then_none), "");
    assert!(!snapshot.exists(), "snapshot written");
    assert!(
        forward_err.contains(&format!(
            "Coverage reports conflict for src/app.py: {}, {}",
            full_path.display(),
            none_path.display()
        )),
        "stderr was: {forward_err}"
    );

    let none_then_full = crapper_with_reports(&root, &[&none, &full], &[]);
    let backward_err = stderr(&none_then_full);
    assert_eq!(exit_code(&none_then_full), 5, "stderr was: {backward_err}");
    assert_eq!(stdout(&none_then_full), "");
    assert!(!snapshot.exists(), "snapshot written");
    assert!(
        backward_err.contains(&format!(
            "Coverage reports conflict for src/app.py: {}, {}",
            none_path.display(),
            full_path.display()
        )),
        "stderr was: {backward_err}"
    );
}

// CR-38: the named files are the only coverage input, so a discovered report
// with full coverage is not read when another file is named.
#[test]
fn cr_38_a_discovered_report_is_not_read_when_a_file_is_named() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    write_file(
        &root,
        "coverage/lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    let none = outside_report(
        &temp.path().join("outside"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 0),
    );

    let output = crapper_with_reports(&root, &[&none], &[]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert_eq!(
        coverage_cell(&output, "choose"),
        "0.0%",
        "the discovered report must not be read: {}",
        stdout(&output)
    );
}

// CR-38: an unsupported file name is rejected before any work, with the path
// as the caller gave it, and no snapshot.
#[test]
fn cr_38_an_unsupported_report_name_is_rejected() {
    for name in ["report.txt", "lcov.out", "coverage.xml", "index.html"] {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        python_project(root);
        write_file(root, name, "not a report\n");

        let output = crapper_with_reports(root, &[name], &[]);
        let err = stderr(&output);
        assert_eq!(exit_code(&output), 1, "{name}: stderr was: {err}");
        assert_eq!(stdout(&output), "", "{name}");
        assert!(
            err.contains(&format!("Report type is not supported: {name}")),
            "{name}: stderr was: {err}"
        );
        assert!(err.contains("Usage: crapper"), "{name}: stderr was: {err}");
        assert!(!root.join(".metrics/crap.edn").exists(), "{name}");
    }
}

// CR-38: `--coverage-report` conflicts with `--coverage-command`, and the
// command does not run.
#[test]
fn cr_38_conflicts_with_coverage_command() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    python_project(root);
    write_file(root, "reports/lcov.info", &lcov_record("src/app.py", 6, 1));

    let output = crapper_with_reports(
        root,
        &["reports/lcov.info"],
        &["--coverage-command", "touch RAN"],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("--coverage-report cannot be combined with --coverage-command"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
    assert!(!root.join("RAN").exists(), "coverage command ran");
}

// CR-38: `--coverage-report` conflicts with `--use-existing-coverage`.
#[test]
fn cr_38_conflicts_with_use_existing_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    python_project(root);
    write_file(root, "reports/lcov.info", &lcov_record("src/app.py", 6, 1));

    let output = crapper_with_reports(root, &["reports/lcov.info"], &["--use-existing-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("--coverage-report cannot be combined with --use-existing-coverage"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
}

// CR-38: `--coverage-report` conflicts with `--no-coverage`.
#[test]
fn cr_38_conflicts_with_no_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    python_project(root);
    write_file(root, "reports/lcov.info", &lcov_record("src/app.py", 6, 1));

    let output = crapper_with_reports(root, &["reports/lcov.info"], &["--no-coverage"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("--coverage-report cannot be combined with --no-coverage"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
}

// CR-38: `--coverage-report` conflicts with `--coverage-only`. The message
// names `--coverage-report` first, and the command does not run.
#[test]
fn cr_38_conflicts_with_coverage_only() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    python_project(root);
    write_file(root, "reports/lcov.info", &lcov_record("src/app.py", 6, 1));

    let output = crapper_with_reports(
        root,
        &["reports/lcov.info"],
        &["--coverage-only", "--coverage-command", "touch RAN"],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("--coverage-report cannot be combined with --coverage-only"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
    assert!(!root.join("RAN").exists(), "coverage command ran");
}

// CR-38: a named file that is missing or empty gives no coverage and no error.
#[test]
fn cr_38_missing_and_empty_named_files_give_zero_coverage_without_an_error() {
    for (label, name, content) in [
        ("missing", "reports/missing/lcov.info", None),
        ("empty", "reports/empty/lcov.info", Some("")),
    ] {
        let temp = tempfile::tempdir().expect("tempdir");
        let root = temp.path();
        python_project(root);
        if let Some(content) = content {
            write_file(root, name, content);
        }

        let output = crapper_with_reports(root, &[name], &[]);
        let err = stderr(&output);
        assert_eq!(exit_code(&output), 0, "{label}: stderr was: {err}");
        assert_eq!(coverage_cell(&output, "choose"), "0.0%", "{label}");
        assert!(
            err.lines().all(|line| line.starts_with("Wrote ")),
            "{label}: stderr carried an error: {err}"
        );
    }
}

// CR-38: a malformed named Go profile exits 1 with a message that names the file.
#[test]
fn cr_38_a_malformed_go_profile_names_the_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    let bad = outside_report(
        &temp.path().join("outside"),
        "coverage.out",
        "mode: set\nsrc/app.py:1.1,2.2 1\n",
    );

    let output = crapper_with_reports(&root, &[&bad], &[]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(err.contains(&bad), "stderr did not name the file: {err}");
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-38: a malformed named JaCoCo report exits 1 with a message that names the file.
#[test]
fn cr_38_a_malformed_jacoco_report_names_the_file() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    let bad = outside_report(
        &temp.path().join("outside"),
        "jacoco.xml",
        "<report><class name=\"a/B\"",
    );

    let output = crapper_with_reports(&root, &[&bad], &[]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(err.contains(&bad), "stderr did not name the file: {err}");
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-38: the same real file named twice, once through a symlink, reads once,
// so the result equals a run with the path once.
#[test]
fn cr_38_a_file_and_a_symlink_to_it_give_the_same_result_as_once() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    let real = outside_report(
        &temp.path().join("real"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    let alias_dir = temp.path().join("alias");
    fs::create_dir_all(&alias_dir).expect("create alias dir");
    let alias = alias_dir.join("lcov.info");
    symlink(&real, &alias).expect("create symlink");
    let alias = alias.to_str().expect("utf-8 alias path").to_string();

    let once = crapper_with_reports(&root, &[&real], &[]);
    assert_eq!(exit_code(&once), 0, "stderr was: {}", stderr(&once));
    assert_eq!(coverage_cell(&once, "choose"), "100.0%");
    let once_snapshot = snapshot(&root);
    let twice = crapper_with_reports(&root, &[&real, &alias], &[]);
    assert_eq!(exit_code(&twice), 0, "stderr was: {}", stderr(&twice));
    assert_eq!(stdout(&twice), stdout(&once));
    assert_eq!(snapshot(&root), once_snapshot);
}

// CR-38: a relative named path is relative to `--root`, outside it (`../ext`)
// or inside it (`reports/`).
#[test]
fn cr_38_a_relative_named_path_is_relative_to_root() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    outside_report(
        &temp.path().join("ext"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );
    write_file(&root, "reports/lcov.info", &lcov_record("src/app.py", 6, 1));

    let outside = crapper_with_reports(&root, &["../ext/lcov.info"], &[]);
    assert_eq!(exit_code(&outside), 0, "stderr was: {}", stderr(&outside));
    assert_eq!(
        coverage_cell(&outside, "choose"),
        "100.0%",
        "reading ../ext/lcov.info: {}",
        stdout(&outside)
    );

    let inside = crapper_with_reports(&root, &["reports/lcov.info"], &[]);
    assert_eq!(exit_code(&inside), 0, "stderr was: {}", stderr(&inside));
    assert_eq!(
        coverage_cell(&inside, "choose"),
        "100.0%",
        "reading reports/lcov.info: {}",
        stdout(&inside)
    );
}

// CR-38: no coverage tool runs, so no `+ (` command line appears and the
// project gets no `target` directory.
#[test]
fn cr_38_no_coverage_tool_runs() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    python_project(&root);
    let report = outside_report(
        &temp.path().join("outside"),
        "lcov.info",
        &lcov_record("src/app.py", 6, 1),
    );

    let output = crapper_with_reports(&root, &[&report], &[]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 0, "stderr was: {err}");
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert!(
        !err.lines().any(|line| line.starts_with("+ (")),
        "a coverage tool ran: {err}"
    );
    assert!(!root.join("target").exists(), "target directory exists");
    assert!(root.join(".metrics/crap.edn").is_file(), "no snapshot");
}
