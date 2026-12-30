// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! CR-51: Blood files, their coverage report, and their skipped output folders.

#[allow(dead_code)]
mod common;

use std::fs;
use std::process::Command;

use common::{
    assert_run_ok, coverage_cell, crapper_in, exit_code, stderr, stdout, table_basis, write_file,
};

fn git(root: &std::path::Path, args: &[&str]) {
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

// CR-51: an LCOV report with an absolute SF path scores a Blood function, and the LCOV basis rules hold.
#[test]
fn cr_51_blood_function_gets_coverage_from_an_absolute_lcov_report() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(
        root,
        "src/demo/app.blood",
        "fn choose(x: u64) -> u64 {\n    if x > 0 { 1 } else { 0 }\n}\n",
    );
    let source = fs::canonicalize(root)
        .expect("canonical root")
        .join("src/demo/app.blood");
    let report = format!(
        "SF:{}\nDA:1,1\nDA:2,1\nDA:3,0\nBRDA:2,0,0,1\nBRDA:2,0,1,0\nend_of_record\n",
        source.display()
    );
    write_file(root, "target/coverage/blood/lcov.info", &report);

    let branch = crapper_in(root, &["--use-existing-coverage"]);
    assert_run_ok(&branch, root);
    assert_eq!(coverage_cell(&branch, "choose"), "50.0%");
    assert_eq!(table_basis(&branch, "choose"), "branch");

    let line = crapper_in(
        root,
        &["--use-existing-coverage", "--coverage-basis", "line"],
    );
    assert_run_ok(&line, root);
    assert_eq!(coverage_cell(&line, "choose"), "66.7%");
    assert_eq!(table_basis(&line, "choose"), "line");
}

// CR-51: Blood files below .blood or .blood-cov are left out of explicit and changed selection.
#[test]
fn cr_51_blood_output_directories_are_left_out_of_explicit_and_changed_selection() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    git(root, &["init", "-q"]);
    write_file(root, "src/app.blood", "fn app() {}\n");
    write_file(root, ".blood-cov/work/copy.blood", "fn copy() {}\n");
    write_file(root, ".blood/hidden.blood", "fn hidden() {}\n");

    let explicit_file = crapper_in(root, &["--no-coverage", ".blood-cov/work/copy.blood"]);
    assert_eq!(exit_code(&explicit_file), 0, "{}", stderr(&explicit_file));
    assert_eq!(stdout(&explicit_file), "No source files to analyze.\n");

    let explicit_dir = crapper_in(root, &["--no-coverage", ".blood"]);
    assert_eq!(exit_code(&explicit_dir), 0, "{}", stderr(&explicit_dir));
    assert_eq!(stdout(&explicit_dir), "No source files to analyze.\n");

    let changed = crapper_in(root, &["--changed", "--no-coverage"]);
    assert_eq!(exit_code(&changed), 0, "{}", stderr(&changed));
    let out = stdout(&changed);
    assert!(out.contains("app"), "{out}");
    assert!(!out.contains("copy"), "{out}");
    assert!(!out.contains("hidden"), "{out}");

    write_file(
        root,
        ".blood-cov/work/helper.py",
        "def helper():\n    return 1\n",
    );
    let walked = crapper_in(root, &["--no-coverage"]);
    let out = stdout(&walked);
    assert!(out.contains("helper"), "{out}");
    assert!(!out.contains("copy"), "{out}");
}
