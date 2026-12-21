// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! CR-49: under `--coverage-basis auto`, sparse branch data uses line coverage.

#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use common::{
    assert_run_ok, complexity_four_source, coverage_cell, crapper_in, lcov_record,
    lcov_with_branch_records, nested_source, run_existing_basis, snapshot_text, stdout,
    table_basis, table_crap, write_file, write_project, write_python_project, CHOOSE_SOURCE,
    FORM_PROJECT, GO_PROJECT, JAVA_PROJECT,
};

fn run_auto(root: &Path) -> std::process::Output {
    run_existing_basis(root, None)
}

fn assert_no_basis_effect(root: &Path, name: &str, expected_basis: &str) {
    let mut baseline_stdout = None;
    let mut baseline_snapshot = None;
    for rule in ["auto", "line", "branch"] {
        let output = crapper_in(root, &["--use-existing-coverage", "--coverage-basis", rule]);
        assert_run_ok(&output, root);
        let text = snapshot_text(root);
        if let (Some(expected_stdout), Some(expected_snapshot)) =
            (&baseline_stdout, &baseline_snapshot)
        {
            assert_eq!(&stdout(&output), expected_stdout, "rule {rule}");
            assert_eq!(&text, expected_snapshot, "rule {rule}");
        } else {
            baseline_stdout = Some(stdout(&output));
            baseline_snapshot = Some(text);
        }
        assert_eq!(table_basis(&output, name), expected_basis, "rule {rule}");
    }
}

// CR-49: fewer branch records than decision points use line coverage under auto.
#[test]
fn cr_49_fewer_branch_records_than_decision_points_use_line_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        complexity_four_source(),
        &lcov_with_branch_records("app.py", 8, &[(2, 1), (4, 0)]),
    );

    let output = run_auto(root);
    assert_run_ok(&output, root);
    assert_eq!(coverage_cell(&output, "pick"), "100.0%");
    assert_eq!(table_crap(&output, "pick"), "4.0");
    assert_eq!(table_basis(&output, "pick"), "line");
    assert!(snapshot_text(root).contains(":crap 4.0"));
}

// CR-49: the issue case, complexity 3 with one unhit branch arm, scores 3.0 under auto.
#[test]
fn cr_49_the_issue_case_complexity_3_with_one_unhit_arm_scores_3_0() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        CHOOSE_SOURCE,
        &lcov_with_branch_records("app.py", 6, &[(2, 0)]),
    );

    let output = run_auto(root);
    assert_run_ok(&output, root);
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert_eq!(table_crap(&output, "choose"), "3.0");
    assert_eq!(table_basis(&output, "choose"), "line");
    assert!(snapshot_text(root).contains(":crap 3.0"));
}

// CR-49: enough branch records keep branch coverage.
#[test]
fn cr_49_enough_branch_records_keep_branch_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        complexity_four_source(),
        &lcov_with_branch_records("app.py", 8, &[(2, 1), (2, 0), (4, 1), (4, 0)]),
    );

    let output = run_auto(root);
    assert_run_ok(&output, root);
    assert_eq!(coverage_cell(&output, "pick"), "50.0%");
    assert_eq!(table_crap(&output, "pick"), "6.0");
    assert_eq!(table_basis(&output, "pick"), "branch");
    assert!(snapshot_text(root).contains(":crap 6.0"));
}

// CR-49: exactly complexity minus one branch records keep branch coverage.
#[test]
fn cr_49_exactly_complexity_minus_one_records_keep_branch_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        complexity_four_source(),
        &lcov_with_branch_records("app.py", 8, &[(2, 1), (2, 0), (4, 1)]),
    );

    let output = run_auto(root);
    assert_run_ok(&output, root);
    assert_eq!(coverage_cell(&output, "pick"), "66.7%");
    assert_eq!(table_crap(&output, "pick"), "4.6");
    assert_eq!(table_basis(&output, "pick"), "branch");
    assert!(snapshot_text(root).contains(":crap 4.5926"));
}

// CR-49, CR-39: branch records in a nested function span do not count for the outer function.
#[test]
fn cr_49_arms_and_lines_of_nested_functions_are_left_out_before_the_count() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        nested_source(),
        &lcov_with_branch_records("app.py", 10, &[(3, 1), (5, 0)]),
    );

    let output = run_auto(root);
    assert_run_ok(&output, root);
    assert_eq!(coverage_cell(&output, "outer"), "100.0%");
    assert_eq!(table_crap(&output, "outer"), "2.0");
    assert_eq!(table_basis(&output, "outer"), "line");
    assert_eq!(coverage_cell(&output, "outer.inner"), "50.0%");
    assert_eq!(table_crap(&output, "outer.inner"), "4.1");
    assert_eq!(table_basis(&output, "outer.inner"), "branch");
    assert!(snapshot_text(root).contains(":crap 4.125"));
}

// CR-49: a span with no branch record keeps line coverage.
#[test]
fn cr_49_a_span_with_no_branch_record_keeps_line_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, CHOOSE_SOURCE, &lcov_record("app.py", 6, 1));

    let output = run_auto(root);
    assert_run_ok(&output, root);
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert_eq!(table_crap(&output, "choose"), "3.0");
    assert_eq!(table_basis(&output, "choose"), "line");
    assert!(snapshot_text(root).contains(":crap 3.0"));
}

// CR-49: the rule does not apply to Go, JaCoCo, or Cloverage form coverage.
#[test]
fn cr_49_the_rule_does_not_apply_to_go_jacoco_or_form_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let go = temp.path().join("go");
    write_project(&go, GO_PROJECT);
    assert_no_basis_effect(&go, "Grade", "statement");

    let java = temp.path().join("java");
    write_project(&java, JAVA_PROJECT);
    assert_no_basis_effect(&java, "place", "instruction");

    let form = temp.path().join("form");
    write_project(&form, FORM_PROJECT);
    assert_no_basis_effect(&form, "choose", "form");
}

// CR-49: the stored typescript parity fixture keeps its scores under auto.
#[test]
fn cr_49_the_typescript_fixture_keeps_its_scores() {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("parity/fixtures/typescript");
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    let source = fs::read_to_string(fixture.join("src/api/users.ts")).expect("fixture source");
    let lcov = fs::read_to_string(fixture.join("coverage/lcov.info")).expect("fixture report");
    write_file(root, "src/api/users.ts", &source);
    write_file(root, "coverage/lcov.info", &lcov);

    let output = run_auto(root);
    assert_run_ok(&output, root);
    assert_eq!(coverage_cell(&output, "find"), "0.0%");
    assert_eq!(table_crap(&output, "find"), "12.0");
    assert_eq!(table_basis(&output, "find"), "line");
    assert_eq!(coverage_cell(&output, "pick"), "25.0%");
    assert_eq!(table_crap(&output, "pick"), "6.8");
    assert_eq!(table_basis(&output, "pick"), "branch");
    assert_eq!(coverage_cell(&output, "userName"), "100.0%");
    assert_eq!(table_crap(&output, "userName"), "3.0");
    assert_eq!(table_basis(&output, "userName"), "line");
    let report = stdout(&output);
    let route = report
        .lines()
        .find(|line| line.starts_with("GET /users"))
        .expect("route row");
    let cells: Vec<&str> = route.split_whitespace().collect();
    assert_eq!(cells[4], "0.0%");
    assert_eq!(cells[5], "2.0");
    assert_eq!(cells[6], "line");
    let snapshot = snapshot_text(root);
    assert!(snapshot.contains(":name \"find\""), "{snapshot}");
    assert!(snapshot.contains(":name \"pick\""), "{snapshot}");
}
