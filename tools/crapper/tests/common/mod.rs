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
