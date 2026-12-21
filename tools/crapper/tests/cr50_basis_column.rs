// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! CR-50: the table has a last `Basis` column, and the snapshot keeps the original keys.

#[allow(dead_code)]
mod common;

use std::fs;
use std::path::Path;

use common::{
    assert_run_ok, coverage_cell, crapper_in, exit_code, lcov_record, lcov_with_branch_records,
    snapshot_path, snapshot_text, stderr, table_basis, table_crap, table_line, table_row,
    write_file, write_project, write_python_project, CHOOSE_SOURCE, FORM_PROJECT, GO_PROJECT,
    JAVA_PROJECT,
};

fn run_existing(root: &Path) -> std::process::Output {
    crapper_in(root, &["--use-existing-coverage"])
}

fn assert_basis_field(output: &std::process::Output, name: &str, basis: &str) {
    let row = table_row(output, name).unwrap_or_else(|| panic!("no row for {name}"));
    assert!(row.ends_with(&format!(" {basis:<11}")), "row was: {row:?}");
    assert_eq!(table_basis(output, name), basis);
}

// CR-50: the table has a last 11-wide Basis column with one space before it.
#[test]
fn cr_50_the_table_has_a_basis_column_at_the_end() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, CHOOSE_SOURCE, &lcov_record("app.py", 6, 1));

    let output = run_existing(root);
    assert_run_ok(&output, root);
    let header = table_line(&output, "Function");
    assert_eq!(header.chars().count(), 100, "header was: {header:?}");
    assert!(header.ends_with(" Basis      "), "header was: {header:?}");
    assert_eq!(header.split_whitespace().last(), Some("Basis"));
    let separator = table_line(&output, "---");
    assert_eq!(separator, "-".repeat(header.len()));
    let row = table_row(&output, "choose").expect("choose row");
    assert!(row.ends_with(" line       "), "row was: {row:?}");
    assert_eq!(row[row.len() - 11..], *"line       ");
}

// CR-50: the header and the separator both include the Basis column.
#[test]
fn cr_50_the_header_and_the_separator_include_the_column() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--no-coverage"]);
    assert_run_ok(&output, root);
    let header = "Function                       Namespace                             CC    Cov%     CRAP Basis      ";
    assert_eq!(table_line(&output, "Function"), header);
    assert_eq!(table_line(&output, "---"), "-".repeat(header.len()));
}

// CR-50: the columns before Basis keep their widths and places.
#[test]
fn cr_50_the_other_columns_keep_their_places() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, CHOOSE_SOURCE, &lcov_record("app.py", 6, 1));

    let output = run_existing(root);
    assert_run_ok(&output, root);
    let old_header =
        "Function                       Namespace                             CC    Cov%     CRAP";
    let header = table_line(&output, "Function");
    assert_eq!(&header[..old_header.len()], old_header);
    assert_eq!(&header[old_header.len()..], " Basis      ");
    let old_row = format!(
        "{:<30} {:<35} {:>4} {} {}",
        "choose", "app", 3, "100.0%", "     3.0"
    );
    let row = table_row(&output, "choose").expect("choose row");
    assert_eq!(&row[..old_row.len()], old_row.as_str());
    assert_eq!(&row[old_row.len()..], " line       ");
}

// CR-50: an LCOV row scored on lines shows line.
#[test]
fn cr_50_a_line_row_shows_line() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, CHOOSE_SOURCE, &lcov_record("app.py", 6, 1));

    let output = run_existing(root);
    assert_run_ok(&output, root);
    assert_basis_field(&output, "choose", "line");
    assert_eq!(coverage_cell(&output, "choose"), "100.0%");
    assert_eq!(table_crap(&output, "choose"), "3.0");
}

// CR-50: an LCOV row scored on branches shows branch.
#[test]
fn cr_50_a_branch_row_shows_branch() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        CHOOSE_SOURCE,
        &lcov_with_branch_records("app.py", 6, &[(2, 1), (2, 0)]),
    );

    let output = run_existing(root);
    assert_run_ok(&output, root);
    assert_basis_field(&output, "choose", "branch");
    assert_eq!(coverage_cell(&output, "choose"), "50.0%");
    assert_eq!(table_crap(&output, "choose"), "4.1");
}

// CR-50: Go, JaCoCo, and form rows show statement, instruction, and form.
#[test]
fn cr_50_go_jacoco_and_form_rows_show_their_basis() {
    let temp = tempfile::tempdir().expect("tempdir");
    let go = temp.path().join("go");
    write_project(&go, GO_PROJECT);
    let output = run_existing(&go);
    assert_run_ok(&output, &go);
    assert_basis_field(&output, "Grade", "statement");

    let java = temp.path().join("java");
    write_project(&java, JAVA_PROJECT);
    let output = run_existing(&java);
    assert_run_ok(&output, &java);
    assert_basis_field(&output, "place", "instruction");

    let form = temp.path().join("form");
    write_project(&form, FORM_PROJECT);
    let output = run_existing(&form);
    assert_run_ok(&output, &form);
    assert_basis_field(&output, "choose", "form");
}

// CR-50: --no-coverage shows none.
#[test]
fn cr_50_no_coverage_shows_none() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--no-coverage"]);
    assert_run_ok(&output, root);
    assert_basis_field(&output, "choose", "none");
    assert_eq!(coverage_cell(&output, "choose"), "N/A");
    assert_eq!(table_crap(&output, "choose"), "N/A");
    let snapshot = snapshot_text(root);
    assert!(snapshot.contains(":coverage nil, :crap nil"), "{snapshot}");
    assert!(!snapshot.contains(":basis"), "{snapshot}");
}

// CR-50: a function with no coverage record shows none and scores 0%.
#[test]
fn cr_50_a_function_with_no_record_shows_none() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);
    write_file(root, "coverage/lcov.info", &lcov_record("other.py", 2, 1));

    let output = run_existing(root);
    assert_run_ok(&output, root);
    assert_basis_field(&output, "choose", "none");
    assert_eq!(coverage_cell(&output, "choose"), "0.0%");
    assert_eq!(table_crap(&output, "choose"), "12.0");
    assert!(snapshot_text(root).contains(":crap 12.0"));
}

// CR-50: the snapshot keeps the keys of the original and has no basis key.
#[test]
fn cr_50_the_snapshot_keeps_the_keys_of_the_original() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, CHOOSE_SOURCE, &lcov_record("app.py", 6, 1));

    let output = run_existing(root);
    assert_run_ok(&output, root);
    assert_eq!(
        snapshot_text(root),
        "{:entries [\n  {:name \"choose\", :namespace \"app\", :complexity 3, :coverage 100.0, :crap 3.0}\n]}\n"
    );
}

// CR-50: two runs on the same input write byte-identical snapshots.
#[test]
fn cr_50_two_runs_write_identical_snapshots() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        CHOOSE_SOURCE,
        &lcov_with_branch_records("app.py", 6, &[(2, 1), (2, 0)]),
    );

    let first = run_existing(root);
    assert_run_ok(&first, root);
    let first_snapshot = fs::read(snapshot_path(root)).expect("first snapshot");
    let second = run_existing(root);
    assert_run_ok(&second, root);
    let second_snapshot = fs::read(snapshot_path(root)).expect("second snapshot");
    assert_eq!(first_snapshot, second_snapshot);
    assert!(!first_snapshot.is_empty());
    assert_eq!(stderr(&second), stderr(&first));
    assert_eq!(exit_code(&second), 0);
}
