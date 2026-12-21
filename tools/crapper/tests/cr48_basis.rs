// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! CR-48: `--coverage-basis line|branch|auto` sets the coverage rule of LCOV rows.

#[allow(dead_code)]
mod common;

use std::path::Path;
use std::process::Output;

use common::{
    assert_no_snapshot, assert_run_ok, complexity_two_source, coverage_cell, crapper_in, exit_code,
    lcov_record, lcov_with_branch_records, run_existing_basis, snapshot_text, stderr, stdout,
    table_basis, table_crap, write_file, write_project, write_python_project, CHOOSE_SOURCE,
    FORM_PROJECT, GO_PROJECT, JAVA_PROJECT,
};

fn run_basis(root: &Path, rule: Option<&str>) -> Output {
    run_existing_basis(root, rule)
}

// CR-48: line basis ignores a single unhit branch arm on a complexity 2 function;
// auto keeps the branch rule of CR-49 for one branch record and one decision point.
#[test]
fn cr_48_line_basis_ignores_a_single_branch_arm() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        complexity_two_source(),
        &lcov_with_branch_records("app.py", 4, &[(2, 0)]),
    );

    let auto = run_basis(root, None);
    assert_run_ok(&auto, root);
    assert_eq!(coverage_cell(&auto, "pick"), "0.0%");
    assert_eq!(table_crap(&auto, "pick"), "6.0");
    assert_eq!(table_basis(&auto, "pick"), "branch");
    assert!(snapshot_text(root).contains(":crap 6.0"));

    let line = run_basis(root, Some("line"));
    assert_run_ok(&line, root);
    assert_eq!(coverage_cell(&line, "pick"), "100.0%");
    assert_eq!(table_crap(&line, "pick"), "2.0");
    assert_eq!(table_basis(&line, "pick"), "line");
    assert!(snapshot_text(root).contains(":crap 2.0"));
}

// CR-48: the default rule is auto, and auto uses the sparse-branch rule of CR-49.
#[test]
fn cr_48_auto_uses_the_rule_of_cr_49() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        CHOOSE_SOURCE,
        &lcov_with_branch_records("app.py", 6, &[(2, 0)]),
    );

    let default = run_basis(root, None);
    assert_run_ok(&default, root);
    let default_stdout = stdout(&default);
    let default_snapshot = snapshot_text(root);
    assert_eq!(coverage_cell(&default, "choose"), "100.0%");
    assert_eq!(table_crap(&default, "choose"), "3.0");
    assert_eq!(table_basis(&default, "choose"), "line");

    let auto = run_basis(root, Some("auto"));
    assert_run_ok(&auto, root);
    assert_eq!(stdout(&auto), default_stdout);
    assert_eq!(snapshot_text(root), default_snapshot);
}

// CR-48: branch basis keeps the rule of the original: branch coverage when the span has a BRDA record.
#[test]
fn cr_48_branch_basis_keeps_the_rule_of_the_original() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        CHOOSE_SOURCE,
        &lcov_with_branch_records("app.py", 6, &[(2, 0)]),
    );

    let branch = run_basis(root, Some("branch"));
    assert_run_ok(&branch, root);
    assert_eq!(coverage_cell(&branch, "choose"), "0.0%");
    assert_eq!(table_crap(&branch, "choose"), "12.0");
    assert_eq!(table_basis(&branch, "choose"), "branch");
    assert!(snapshot_text(root).contains(":crap 12.0"));

    for rule in [Some("auto"), Some("line")] {
        let output = run_basis(root, rule);
        assert_run_ok(&output, root);
        assert_eq!(coverage_cell(&output, "choose"), "100.0%");
        assert_eq!(table_crap(&output, "choose"), "3.0");
        assert_eq!(table_basis(&output, "choose"), "line");
        assert!(snapshot_text(root).contains(":crap 3.0"));
    }
}

// CR-48: any other value exits 1 with the message and the help text, and writes no snapshot.
#[test]
fn cr_48_a_bad_value_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let output = crapper_in(
        root,
        &["--use-existing-coverage", "--coverage-basis", "other"],
    );
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert!(
        err.contains("--coverage-basis requires line, branch, or auto"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
    assert_no_snapshot(root);
}

// CR-48: the option has no effect on Go coverage.
#[test]
fn cr_48_line_basis_has_no_effect_on_go_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_project(root, GO_PROJECT);

    let baseline = run_basis(root, Some("line"));
    assert_run_ok(&baseline, root);
    let baseline_stdout = stdout(&baseline);
    let baseline_snapshot = snapshot_text(root);
    assert_eq!(coverage_cell(&baseline, "Grade"), "50.0%");
    assert_eq!(table_basis(&baseline, "Grade"), "statement");
    for rule in ["branch", "auto"] {
        let output = run_basis(root, Some(rule));
        assert_run_ok(&output, root);
        assert_eq!(stdout(&output), baseline_stdout);
        assert_eq!(snapshot_text(root), baseline_snapshot);
    }
}

// CR-48: the option has no effect on JaCoCo coverage.
#[test]
fn cr_48_line_basis_has_no_effect_on_jacoco_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_project(root, JAVA_PROJECT);

    let baseline = run_basis(root, Some("line"));
    assert_run_ok(&baseline, root);
    let baseline_stdout = stdout(&baseline);
    let baseline_snapshot = snapshot_text(root);
    assert_eq!(coverage_cell(&baseline, "place"), "40.0%");
    assert_eq!(table_basis(&baseline, "place"), "instruction");
    for rule in ["branch", "auto"] {
        let output = run_basis(root, Some(rule));
        assert_run_ok(&output, root);
        assert_eq!(stdout(&output), baseline_stdout);
        assert_eq!(snapshot_text(root), baseline_snapshot);
    }
}

// CR-48: the option has no effect on Cloverage form coverage.
#[test]
fn cr_48_line_basis_has_no_effect_on_form_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_project(root, FORM_PROJECT);

    let baseline = run_basis(root, Some("line"));
    assert_run_ok(&baseline, root);
    let baseline_stdout = stdout(&baseline);
    let baseline_snapshot = snapshot_text(root);
    assert_eq!(coverage_cell(&baseline, "choose"), "50.0%");
    assert_eq!(table_basis(&baseline, "choose"), "form");
    for rule in ["branch", "auto"] {
        let output = run_basis(root, Some(rule));
        assert_run_ok(&output, root);
        assert_eq!(stdout(&output), baseline_stdout);
        assert_eq!(snapshot_text(root), baseline_snapshot);
    }
}

// CR-48: the option has no effect with --no-coverage.
#[test]
fn cr_48_line_basis_has_no_effect_with_no_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let mut baseline_stdout = None;
    let mut baseline_snapshot = None;
    for rule in ["line", "branch", "auto"] {
        let output = crapper_in(root, &["--no-coverage", "--coverage-basis", rule]);
        assert_run_ok(&output, root);
        let text = snapshot_text(root);
        assert!(text.contains(":coverage nil, :crap nil"));
        if let (Some(expected_stdout), Some(expected_snapshot)) =
            (&baseline_stdout, &baseline_snapshot)
        {
            assert_eq!(&stdout(&output), expected_stdout);
            assert_eq!(&text, expected_snapshot);
        } else {
            baseline_stdout = Some(stdout(&output));
            baseline_snapshot = Some(text);
        }
        assert_eq!(coverage_cell(&output, "choose"), "N/A");
        assert_eq!(table_crap(&output, "choose"), "N/A");
        assert_eq!(table_basis(&output, "choose"), "none");
    }
}

// CR-48: the option has no effect with --coverage-only, which scores nothing.
#[test]
fn cr_48_line_basis_has_no_effect_with_coverage_only() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);
    let command = "mkdir -p coverage && cp report.txt coverage/lcov.info";
    write_file(root, "report.txt", &lcov_record("app.py", 6, 1));

    let mut baseline_stdout = None;
    for rule in ["line", "branch", "auto"] {
        let output = crapper_in(
            root,
            &[
                "--coverage-only",
                "--coverage-command",
                command,
                "--coverage-basis",
                rule,
            ],
        );
        assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
        assert_no_snapshot(root);
        if let Some(expected) = &baseline_stdout {
            assert_eq!(&stdout(&output), expected);
        } else {
            baseline_stdout = Some(stdout(&output));
        }
        assert_eq!(stdout(&output).lines().count(), 1);
        assert!(stdout(&output).contains("coverage/lcov.info"));
    }
}
