// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! CR-47: `--explain <function>` prints on stderr how the coverage of each matching
//! row was found, and prints the entries of the selected files for an unknown name.

#[allow(dead_code)]
mod common;

use common::{
    assert_no_snapshot, assert_run_ok, canonical, complexity_two_source, crapper_in, exit_code,
    lcov_record, lcov_with_branch_records, nested_source, snapshot_text, stderr, stdout,
    write_file, write_project, write_python_project, CHOOSE_SOURCE, FORM_PROJECT, GO_PROJECT,
    JAVA_PROJECT,
};

const CLOJURE_MAIN: &str = "(ns demo.core)\n\n(defn -main [& args]\n  (if (seq args) 1 0))\n";

const TWO_FUNCTIONS: &str = "def alpha():\n    return 1\n\ndef beta():\n    return 2\n";

fn line_index(err: &str, prefix: &str) -> usize {
    err.lines()
        .position(|line| line.starts_with(prefix))
        .unwrap_or_else(|| panic!("no line starts with {prefix:?} in:\n{err}"))
}

fn assert_in_order(err: &str, labels: &[&str]) {
    let indices: Vec<usize> = labels.iter().map(|label| line_index(err, label)).collect();
    assert!(
        indices.windows(2).all(|pair| pair[0] < pair[1]),
        "labels out of order {labels:?} in:\n{err}"
    );
}

// CR-47, R20: a name that starts with a dash is accepted, and -h still prints the help.
#[test]
fn cr_47_explain_accepts_a_name_that_starts_with_a_dash() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/demo/core.clj", CLOJURE_MAIN);

    let output = crapper_in(root, &["--no-coverage", "--explain", "-main"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "Explain -main",
            "  file: src/demo/core.clj 3-4 (clojure)",
            "  chosen: no match",
            "  basis: none 0/0",
            "  branches: 0 records, 1 decision points",
        ],
    );

    let help = crapper_in(root, &["--explain", "-h"]);
    assert_eq!(exit_code(&help), 0, "{}", stderr(&help));
    let out = stdout(&help);
    assert!(out.contains("Usage: crapper"), "stdout was: {out}");
    assert!(out.contains("--explain <function>"), "stdout was: {out}");
    assert!(out.contains("--coverage-basis <rule>"), "stdout was: {out}");
    assert!(out.contains("  5  coverage report incomplete or in conflict"));
    assert!(out.contains("  6  no row to check against --threshold"));
    assert!(!stderr(&help).contains("Explain -h"), "{}", stderr(&help));
    assert!(
        !stderr(&help).contains("No function named -h"),
        "{}",
        stderr(&help)
    );
}

// CR-47: with --no-coverage the basis is none and the counts are zero.
#[test]
fn cr_47_the_basis_is_none_with_no_coverage() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--no-coverage", "--explain", "choose"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "Explain choose",
            "  file: app.py 1-6 (python)",
            "  chosen: no match",
            "  basis: none 0/0",
            "  branches: 0 records, 2 decision points",
        ],
    );
    assert!(!err.contains("  reports:"), "stderr was: {err}");
    assert!(!err.contains("  matched:"), "stderr was: {err}");
}

// CR-47: the option may repeat, and each given name gets its block in the order given.
#[test]
fn cr_47_a_repeated_option_prints_each_name() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", TWO_FUNCTIONS);

    let output = crapper_in(
        root,
        &["--no-coverage", "--explain", "alpha", "--explain", "beta"],
    );
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "Explain alpha",
            "  file: app.py 1-2 (python)",
            "Explain beta",
            "  file: app.py 4-5 (python)",
        ],
    );

    let twice = crapper_in(
        root,
        &["--no-coverage", "--explain", "alpha", "--explain", "alpha"],
    );
    assert_run_ok(&twice, root);
    assert_eq!(stderr(&twice).matches("Explain alpha").count(), 2);
}

// CR-47: --explain has no effect with --coverage-only.
#[test]
fn cr_47_explain_has_no_effect_with_coverage_only() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);
    write_file(root, "report.txt", &lcov_record("app.py", 6, 1));
    let command = "mkdir -p coverage && cp report.txt coverage/lcov.info";

    let plain = crapper_in(root, &["--coverage-only", "--coverage-command", command]);
    assert_eq!(exit_code(&plain), 0, "{}", stderr(&plain));
    let explained = crapper_in(
        root,
        &[
            "--coverage-only",
            "--coverage-command",
            command,
            "--explain",
            "choose",
        ],
    );
    assert_eq!(exit_code(&explained), 0, "{}", stderr(&explained));
    assert_no_snapshot(root);
    assert_eq!(stdout(&explained), stdout(&plain));
    assert_eq!(stdout(&explained).lines().count(), 1);
    assert!(
        !stderr(&explained).contains("Explain"),
        "{}",
        stderr(&explained)
    );
    assert!(
        !stderr(&explained).contains("No function named"),
        "{}",
        stderr(&explained)
    );
}

// CR-47: the option does not change the exit code, whether it is 0 or 2.
#[test]
fn cr_47_explain_does_not_change_the_exit_code() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, CHOOSE_SOURCE, &lcov_record("app.py", 6, 0));

    let plain = crapper_in(root, &["--use-existing-coverage", "--threshold", "1"]);
    let explained = crapper_in(
        root,
        &[
            "--use-existing-coverage",
            "--threshold",
            "1",
            "--explain",
            "choose",
        ],
    );
    assert_eq!(exit_code(&plain), 2, "{}", stderr(&plain));
    assert_eq!(exit_code(&explained), 2, "{}", stderr(&explained));
    assert!(stderr(&explained).contains("Explain choose"));

    let ok = crapper_in(
        root,
        &[
            "--use-existing-coverage",
            "--threshold",
            "100",
            "--explain",
            "choose",
        ],
    );
    assert_eq!(exit_code(&ok), 0, "{}", stderr(&ok));
}

// CR-47, AC-60: --explain as the last word is a usage error.
#[test]
fn cr_47_explain_as_the_last_word_is_a_usage_error() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--explain"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
    assert!(
        err.contains("--explain requires a value"),
        "stderr was: {err}"
    );
    assert!(err.contains("Usage: crapper"), "stderr was: {err}");
}

// CR-47, AC-60: an empty value is a usage error.
#[test]
fn cr_47_an_empty_value_is_a_usage_error() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--explain", ""]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 1, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    assert_no_snapshot(root);
    assert!(
        err.contains("--explain requires a value"),
        "stderr was: {err}"
    );
}

// CR-47: the block of a Go row names the profile key and counts statements, with no branches line.
#[test]
fn cr_47_the_block_of_a_go_row_names_the_profile_key_and_statements() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_project(root, GO_PROJECT);

    let output = crapper_in(root, &["--use-existing-coverage", "--explain", "Grade"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    let report = canonical(root).join("target/coverage/go/coverage.out");
    let expected_report = format!("  reports: {}", report.display());
    assert_in_order(
        &err,
        &[
            "Explain Grade",
            "  file: calc/calc.go 3-10 (go)",
            &expected_report,
            "  matched: example.com/gofixture/calc/calc.go",
            "  chosen: example.com/gofixture/calc/calc.go",
            "  basis: statement 2/4",
        ],
    );
    assert!(!err.contains("  branches:"), "stderr was: {err}");
    assert!(!err.contains(" records"), "stderr was: {err}");
}

// CR-47: the block of a JaCoCo row names the class and counts instructions, with no matched line.
#[test]
fn cr_47_the_block_of_a_jacoco_row_names_the_class_and_instructions() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_project(root, JAVA_PROJECT);

    let output = crapper_in(root, &["--use-existing-coverage", "--explain", "place"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    let report = canonical(root).join("target/site/jacoco/jacoco.xml");
    let expected_report = format!("  reports: {}", report.display());
    assert_in_order(
        &err,
        &[
            "Explain place",
            "  file: src/demo/pkg/Board.java 4-12 (java)",
            &expected_report,
            "  chosen: demo.pkg.Board",
            "  basis: instruction 4/10",
        ],
    );
    assert!(!err.contains("  matched:"), "stderr was: {err}");
    assert!(!err.contains("  branches:"), "stderr was: {err}");
}

// CR-47: the block names the matched report records and the chosen report key.
#[test]
fn cr_47_explain_names_the_matched_report_and_key() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, CHOOSE_SOURCE, &lcov_record("app.py", 6, 1));

    let output = crapper_in(root, &["--use-existing-coverage", "--explain", "choose"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    let report = canonical(root).join("coverage/lcov.info");
    let expected_report = format!("  reports: {} 1 records", report.display());
    assert_in_order(
        &err,
        &[
            "Explain choose",
            "  file: app.py 1-6 (python)",
            &expected_report,
            "  matched: app.py",
            "  chosen: app.py",
            "  basis: line 6/6",
            "  branches: 0 records, 2 decision points",
        ],
    );
    assert!(!err.contains("No function named"), "stderr was: {err}");
}

// CR-47: a branch row names the branch basis and its covered/total branches.
#[test]
fn cr_47_explain_names_the_branch_basis_and_the_counts() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        complexity_two_source(),
        &lcov_with_branch_records("app.py", 4, &[(2, 0)]),
    );

    let output = crapper_in(root, &["--use-existing-coverage", "--explain", "pick"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "Explain pick",
            "  file: app.py 1-4 (python)",
            "  matched: app.py",
            "  chosen: app.py",
            "  basis: branch 0/1",
            "  branches: 1 records, 1 decision points",
        ],
    );
}

// CR-47: the block names the lines left out for nested functions.
#[test]
fn cr_47_explain_names_the_lines_left_out_for_nested_functions() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, nested_source(), &lcov_record("app.py", 10, 1));

    let output = crapper_in(root, &["--use-existing-coverage", "--explain", "outer"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "Explain outer",
            "  file: app.py 1-10 (python)",
            "  matched: app.py",
            "  chosen: app.py",
            "  basis: line 4/4",
            "  branches: 0 records, 1 decision points",
            "  left out: 2-7",
        ],
    );
}

// CR-47: each LCOV report is listed with its number of SF: records.
#[test]
fn cr_47_explain_lists_each_report_with_its_record_count() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/lcov.info",
        &lcov_record("app.py", 6, 1),
    );
    let two = format!(
        "{}{}",
        lcov_record("app.py", 6, 1),
        lcov_record("other.py", 1, 1)
    );
    write_file(root, "coverage/lcov.info", &two);

    let output = crapper_in(root, &["--use-existing-coverage", "--explain", "choose"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    let first = canonical(root).join("target/coverage/lcov.info");
    let second = canonical(root).join("coverage/lcov.info");
    assert_in_order(
        &err,
        &[
            "Explain choose",
            &format!("  reports: {} 1 records", first.display()),
            &format!("  reports: {} 2 records", second.display()),
            "  matched: app.py",
            "  chosen: app.py",
        ],
    );
}

// CR-47: every report key that matched a candidate spelling is listed.
#[test]
fn cr_47_explain_lists_every_key_that_matched_a_candidate() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    let report = format!(
        "{}{}",
        lcov_record("src/app.py", 6, 1),
        lcov_record("x/src/app.py", 6, 1)
    );
    write_file(root, "coverage/lcov.info", &report);

    let output = crapper_in(root, &["--use-existing-coverage", "--explain", "choose"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "Explain choose",
            "  file: src/app.py 1-6 (python)",
            "  matched: src/app.py",
            "  matched: x/src/app.py",
            "  chosen: src/app.py",
        ],
    );
}

// CR-47: a name that matches no row lists every entry of the selected files, also one that --lines removed.
#[test]
fn cr_47_an_unknown_name_lists_the_entries_of_the_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", TWO_FUNCTIONS);

    let output = crapper_in(
        root,
        &["--no-coverage", "--lines", "1", "--explain", "missing"],
    );
    assert_run_ok(&output, root);
    let out = stdout(&output);
    assert!(out.lines().any(|line| line.starts_with("alpha")));
    assert!(!out.lines().any(|line| line.starts_with("beta")));
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "No function named missing in the table",
            "app.py: alpha 1-2 (5 lines)",
            "app.py: beta 4-5 (5 lines)",
        ],
    );
}

// CR-47: two rows with one name each print a block, in table order.
#[test]
fn cr_47_two_rows_with_one_name_print_two_blocks() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    let source = complexity_two_source().replace("pick", "choose");
    write_file(root, "a.py", &source);
    write_file(root, "b.py", &source);

    let output = crapper_in(root, &["--no-coverage", "--explain", "choose"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_eq!(err.matches("Explain choose").count(), 2);
    let first = err
        .lines()
        .position(|line| line == "  file: a.py 1-4 (python)")
        .unwrap_or_else(|| panic!("no a.py block in:\n{err}"));
    let second = err
        .lines()
        .position(|line| line == "  file: b.py 1-4 (python)")
        .unwrap_or_else(|| panic!("no b.py block in:\n{err}"));
    assert!(first < second, "stderr was: {err}");
}

// CR-47: the block names the basis of each format.
#[test]
fn cr_47_explain_names_the_basis_of_each_format() {
    let line = tempfile::tempdir().expect("tempdir");
    write_python_project(line.path(), CHOOSE_SOURCE, &lcov_record("app.py", 6, 1));
    let output = crapper_in(
        line.path(),
        &["--use-existing-coverage", "--explain", "choose"],
    );
    assert_run_ok(&output, line.path());
    assert!(
        stderr(&output).contains("  basis: line 6/6"),
        "stderr was: {}",
        stderr(&output)
    );

    let branch = tempfile::tempdir().expect("tempdir");
    write_python_project(
        branch.path(),
        complexity_two_source(),
        &lcov_with_branch_records("app.py", 4, &[(2, 0)]),
    );
    let output = crapper_in(
        branch.path(),
        &["--use-existing-coverage", "--explain", "pick"],
    );
    assert_run_ok(&output, branch.path());
    assert!(
        stderr(&output).contains("  basis: branch 0/1"),
        "stderr was: {}",
        stderr(&output)
    );

    let go = tempfile::tempdir().expect("tempdir");
    write_project(go.path(), GO_PROJECT);
    let output = crapper_in(
        go.path(),
        &["--use-existing-coverage", "--explain", "Grade"],
    );
    assert_run_ok(&output, go.path());
    assert!(
        stderr(&output).contains("  basis: statement 2/4"),
        "stderr was: {}",
        stderr(&output)
    );

    let java = tempfile::tempdir().expect("tempdir");
    write_project(java.path(), JAVA_PROJECT);
    let output = crapper_in(
        java.path(),
        &["--use-existing-coverage", "--explain", "place"],
    );
    assert_run_ok(&output, java.path());
    assert!(
        stderr(&output).contains("  basis: instruction 4/10"),
        "stderr was: {}",
        stderr(&output)
    );

    let form = tempfile::tempdir().expect("tempdir");
    write_project(form.path(), FORM_PROJECT);
    let output = crapper_in(
        form.path(),
        &["--use-existing-coverage", "--explain", "choose"],
    );
    assert_run_ok(&output, form.path());
    let err = stderr(&output);
    let html = canonical(form.path()).join("target/coverage/demo/core.clj.html");
    assert_in_order(
        &err,
        &[
            "Explain choose",
            "  file: src/demo/core.clj 3-4 (clojure)",
            &format!("  reports: {}", html.display()),
            "  matched: demo/core.clj",
            "  chosen: demo/core.clj",
            "  basis: form 1/2",
        ],
    );
}

// CR-47: the option does not change stdout or the snapshot.
#[test]
fn cr_47_explain_does_not_change_stdout() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(root, CHOOSE_SOURCE, &lcov_record("app.py", 6, 1));

    let plain = crapper_in(root, &["--use-existing-coverage"]);
    assert_run_ok(&plain, root);
    let plain_stdout = stdout(&plain);
    let plain_snapshot = snapshot_text(root);
    assert!(!stderr(&plain).contains("Explain choose"));

    let explained = crapper_in(root, &["--use-existing-coverage", "--explain", "choose"]);
    assert_run_ok(&explained, root);
    assert_eq!(stdout(&explained), plain_stdout);
    assert_eq!(snapshot_text(root), plain_snapshot);
    assert_eq!(exit_code(&explained), exit_code(&plain));
    assert!(stderr(&explained).contains("Explain choose"));
}

// CR-47: under --coverage-basis line the block names the line basis and the branch records.
#[test]
fn cr_47_explain_names_the_line_basis_under_coverage_basis_line() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        CHOOSE_SOURCE,
        &lcov_with_branch_records("app.py", 6, &[(2, 0)]),
    );

    let output = crapper_in(
        root,
        &[
            "--use-existing-coverage",
            "--coverage-basis",
            "line",
            "--explain",
            "choose",
        ],
    );
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "Explain choose",
            "  chosen: app.py",
            "  basis: line 6/6",
            "  branches: 1 records, 2 decision points",
        ],
    );
}

// CR-47: the LCOV block names the branch records and the decision points of the row.
#[test]
fn cr_47_explain_names_the_branch_records_and_the_decision_points() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_python_project(
        root,
        CHOOSE_SOURCE,
        &lcov_with_branch_records("app.py", 6, &[(2, 0)]),
    );

    let output = crapper_in(root, &["--use-existing-coverage", "--explain", "choose"]);
    assert_run_ok(&output, root);
    let err = stderr(&output);
    assert_in_order(
        &err,
        &[
            "Explain choose",
            "  basis: line 6/6",
            "  branches: 1 records, 2 decision points",
        ],
    );
}
