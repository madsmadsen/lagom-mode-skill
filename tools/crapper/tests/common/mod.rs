// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! Helpers shared by the CR-44 and CR-45 integration tests.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

pub const CHOOSE_SOURCE: &str = "def choose(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    return 0\n";

pub fn crapper_in(root: &Path, args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_crapper"));
    command.arg("--root").arg(root).args(args);
    command.output().expect("crapper binary runs")
}

pub fn crapper_with_reports(root: &Path, reports: &[&str], extra: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_crapper"));
    command.arg("--root").arg(root);
    for report in reports {
        command.arg("--coverage-report").arg(report);
    }
    command.args(extra);
    command.output().expect("crapper binary runs")
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

pub fn exit_code(output: &Output) -> i32 {
    output.status.code().expect("process exits normally")
}

pub fn write_file(root: &Path, relative: &str, content: &str) {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create dirs");
    }
    fs::write(&path, content).expect("write file");
}

fn lcov_lines(path: &str, lines: u32, hits: u32) -> String {
    let mut record = format!("SF:{path}\n");
    record.extend((1..=lines).map(|line| format!("DA:{line},{hits}\n")));
    record
}

pub fn lcov_record(path: &str, lines: u32, hits: u32) -> String {
    format!("{}end_of_record\n", lcov_lines(path, lines, hits))
}

pub fn partial_lcov_record(path: &str, lines: u32, hits: u32) -> String {
    lcov_lines(path, lines, hits)
}

pub fn outside_report(dir: &Path, name: &str, content: &str) -> PathBuf {
    fs::create_dir_all(dir).expect("create report dir");
    let path = dir.join(name);
    fs::write(&path, content).expect("write report");
    path
}

pub fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).expect("canonical path")
}

pub fn snapshot_path(root: &Path) -> PathBuf {
    canonical(root).join(".metrics/crap.edn")
}

pub fn assert_no_snapshot(root: &Path) {
    assert!(!snapshot_path(root).exists(), "snapshot written");
}

pub fn coverage_cell(output: &Output, name: &str) -> String {
    let report = stdout(output);
    report
        .lines()
        .find_map(|line| {
            let mut cells = line.split_whitespace();
            (cells.next() == Some(name))
                .then(|| cells.nth(2))
                .flatten()
                .map(str::to_string)
        })
        .unwrap_or_else(|| panic!("report has no coverage cell for {name}:\n{report}"))
}

pub fn table_row<'a>(output: &'a Output, name: &str) -> Option<&'a str> {
    let text = std::str::from_utf8(&output.stdout).ok()?;
    text.lines()
        .find(|line| line.split_whitespace().next() == Some(name))
}

pub fn table_basis(output: &Output, name: &str) -> String {
    table_row(output, name)
        .and_then(|row| row.split_whitespace().last())
        .unwrap_or_default()
        .to_string()
}

pub fn table_crap(output: &Output, name: &str) -> String {
    table_row(output, name)
        .and_then(|row| row.split_whitespace().nth(4))
        .unwrap_or_default()
        .to_string()
}

pub fn table_header(output: &Output) -> String {
    stdout(output)
        .lines()
        .find(|line| line.starts_with("Function"))
        .unwrap_or_default()
        .to_string()
}

pub fn table_separator(output: &Output) -> String {
    stdout(output)
        .lines()
        .find(|line| line.starts_with("---"))
        .unwrap_or_default()
        .to_string()
}

pub fn snapshot_text(root: &Path) -> String {
    fs::read_to_string(snapshot_path(root)).expect("snapshot written")
}

pub fn write_go_project(root: &Path) {
    write_file(root, "go.mod", "module example.com/gofixture\n\ngo 1.21\n");
    write_file(
        root,
        "calc/calc.go",
        r#"package calc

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
"#,
    );
    write_file(
        root,
        "target/coverage/go/coverage.out",
        "mode: set\nexample.com/gofixture/calc/calc.go:3.25,4.19 1 1\nexample.com/gofixture/calc/calc.go:4.20,5.10 1 1\nexample.com/gofixture/calc/calc.go:6.23,7.10 1 0\nexample.com/gofixture/calc/calc.go:9.2,9.13 1 0\nexample.com/gofixture/calc/calc.go:12.25,13.13 1 1\nexample.com/gofixture/calc/calc.go:14.24,15.10 1 1\nexample.com/gofixture/calc/calc.go:17.2,17.15 1 1\n",
    );
}

pub fn write_java_project(root: &Path) {
    write_file(
        root,
        "src/demo/pkg/Board.java",
        r#"package demo.pkg;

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
"#,
    );
    write_file(
        root,
        "target/site/jacoco/jacoco.xml",
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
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
  </package>
</report>
"#,
    );
}

pub fn write_python_project(root: &Path, source: &str, lcov: &str) {
    write_file(root, "app.py", source);
    write_file(root, "coverage/lcov.info", lcov);
}

pub fn run_existing_basis(root: &Path, rule: Option<&str>) -> Output {
    let mut args = vec!["--use-existing-coverage"];
    if let Some(rule) = rule {
        args.extend(["--coverage-basis", rule]);
    }
    crapper_in(root, &args)
}

pub fn assert_run_ok(output: &Output, root: &Path) {
    assert_eq!(exit_code(output), 0, "stderr was: {}", stderr(output));
    let wrote = format!("Wrote {}", snapshot_path(root).display());
    assert!(stderr(output).contains(&wrote), "{}", stderr(output));
}

pub fn complexity_two_source() -> &'static str {
    "def pick(x):\n    if x > 0:\n        return 1\n    return 0\n"
}

pub fn complexity_four_source() -> &'static str {
    "def pick(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    elif x == 0:\n        return 0\n    return 2\n"
}

pub fn nested_source() -> &'static str {
    "def outer(x):\n    def inner(y):\n        if y > 0:\n            return 1\n        elif y < 0:\n            return -1\n        return 2\n    if x > 0:\n        return inner(x)\n    return 0\n"
}

/// An LCOV record whose lines are all hit, with `records` as `(line, taken)` branch records.
pub fn lcov_with_branch_records(path: &str, line_count: u32, records: &[(u32, u32)]) -> String {
    let mut out = format!("SF:{path}\n");
    for line in 1..=line_count {
        out.push_str(&format!("DA:{line},1\n"));
    }
    for (index, (line, taken)) in records.iter().enumerate() {
        out.push_str(&format!("BRDA:{line},0,{index},{taken}\n"));
    }
    out.push_str("end_of_record\n");
    out
}

pub fn write_form_project(root: &Path) {
    write_file(
        root,
        "src/demo/core.clj",
        "(ns demo.core)\n\n(defn choose [x]\n  (if (pos? x) 1 0))\n",
    );
    write_file(
        root,
        "target/coverage/demo/core.clj.html",
        "<span class=\"pc\" title=\"1 out of 2 forms covered\">   4&nbsp;&nbsp;(if (pos? x) 1 0)</span>",
    );
}
