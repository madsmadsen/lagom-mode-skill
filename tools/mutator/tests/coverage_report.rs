// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-37: `--coverage-report <path>` names the coverage input of a run. The option is
//! repeatable, the named files are read in the given order, and no coverage tool or coverage
//! command runs. Each test names the rule it checks.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use common::{Out, project, run, snapshots, write};
use mutator::edn::{self, Value};

const GE_SOURCE: &str = "def ge(a, b): return a >= b\n";
const PY_TEST: &str = "grep -q 'a >= b' src/m.py";
const LCOV_COVERED: &str = "SF:src/m.py\nDA:1,1\nend_of_record\n";
const LCOV_UNCOVERED: &str = "SF:src/m.py\nDA:1,0\nend_of_record\n";

const JAVA_SOURCE: &str =
    "class A {\n    boolean f(int a, int b) {\n        return a >= b;\n    }\n}\n";
const JAVA_TEST: &str = "grep -q 'return a >= b' src/A.java";
const JACOCO_COVERED: &str = "<report><package name=\"\"><sourcefile name=\"A.java\"><line nr=\"3\" mi=\"0\" ci=\"1\" mb=\"0\" cb=\"0\"/></sourcefile></package></report>\n";

const GO_SOURCE: &str = "package a\n\nfunc f(a, b int) bool {\n\treturn a >= b\n}\n";
const GO_TEST: &str = "grep -q 'return a >= b' src/a.go";
const GO_PROFILE_COVERED: &str = "mode: set\nsrc/a.go:4.9,4.20 1 1\n";

/// A project with one Python file that has a single `a >= b` comparison.
fn ge_project() -> tempfile::TempDir {
    let dir = project();
    write(dir.path(), "src/m.py", GE_SOURCE);
    dir
}

fn java_project() -> tempfile::TempDir {
    let dir = project();
    write(dir.path(), "src/A.java", JAVA_SOURCE);
    dir
}

fn go_project() -> tempfile::TempDir {
    let dir = project();
    write(dir.path(), "src/a.go", GO_SOURCE);
    dir
}

/// A report outside any project, with the file name that fixes its type.
fn report_outside(name: &str, text: &str) -> (tempfile::TempDir, String) {
    let dir = tempfile::tempdir().expect("report dir");
    let path = dir.path().join(name);
    fs::write(&path, text).expect("write report");
    (dir, path.to_str().expect("utf-8 path").to_string())
}

/// Sums one per-form count over every snapshot file.
fn form_total(snaps: &BTreeMap<String, String>, key: &str) -> i64 {
    let mut total = 0;
    for text in snaps.values() {
        let snapshot = edn::parse(text).expect("snapshot parses");
        if let Some(forms) = snapshot.get("forms").and_then(Value::as_vec) {
            for form in forms {
                total += form.get(key).and_then(Value::as_i64).unwrap_or(0);
            }
        }
    }
    total
}

/// MU-37 rule 7: a run with `--coverage-report <copy>` matches the run that finds the report
/// at its normal place: same exit code, same stdout, same snapshots.
fn assert_same_run(dir_a: &Path, out_a: &Out, dir_b: &Path, out_b: &Out, note: &str) {
    assert_eq!(
        out_a.code, out_b.code,
        "{note}: exit codes\nA stderr: {}\nB stderr: {}",
        out_a.stderr, out_b.stderr
    );
    assert_eq!(out_a.stdout, out_b.stdout, "{note}: stdout");
    assert_eq!(snapshots(dir_a), snapshots(dir_b), "{note}: snapshots");
}

/// MU-37 rule 7: an LCOV copy outside the project gives the same run as the discovered
/// `coverage/lcov.info`, and the report covers the line so mutants are killed.
#[test]
fn mu_37_lcov_parity_with_use_existing_coverage() {
    let discovered = ge_project();
    write(discovered.path(), "coverage/lcov.info", LCOV_COVERED);

    let named = ge_project();
    let (_reports, report) = report_outside("lcov.info", LCOV_COVERED);

    let discovered_out = run(
        discovered.path(),
        &[
            "--use-existing-coverage",
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );
    let named_out = run(
        named.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );

    assert_eq!(discovered_out.code, 0, "stderr: {}", discovered_out.stderr);
    assert_eq!(named_out.code, 0, "stderr: {}", named_out.stderr);
    assert_same_run(
        discovered.path(),
        &discovered_out,
        named.path(),
        &named_out,
        "LCOV parity",
    );
    let snaps = snapshots(discovered.path());
    assert!(
        form_total(&snaps, "killed") > 0,
        "the covering LCOV must kill mutants: {snaps:?}"
    );
}

/// MU-37 rules 2 and 7: a named `jacoco.xml` gives the same Java run as the discovered
/// `target/site/jacoco/jacoco.xml`.
#[test]
fn mu_37_java_parity_with_use_existing_coverage() {
    let discovered = java_project();
    write(
        discovered.path(),
        "target/site/jacoco/jacoco.xml",
        JACOCO_COVERED,
    );

    let named = java_project();
    let (_reports, report) = report_outside("jacoco.xml", JACOCO_COVERED);

    let discovered_out = run(
        discovered.path(),
        &[
            "--use-existing-coverage",
            "--max-workers",
            "2",
            "--test-command",
            JAVA_TEST,
            "src/A.java",
        ],
    );
    let named_out = run(
        named.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            JAVA_TEST,
            "src/A.java",
        ],
    );

    assert_eq!(discovered_out.code, 0, "stderr: {}", discovered_out.stderr);
    assert_eq!(named_out.code, 0, "stderr: {}", named_out.stderr);
    assert_same_run(
        discovered.path(),
        &discovered_out,
        named.path(),
        &named_out,
        "Java parity",
    );
    let snaps = snapshots(discovered.path());
    assert!(
        form_total(&snaps, "killed") > 0,
        "the covering JaCoCo report must kill mutants: {snaps:?}"
    );
}

/// MU-37 rules 2 and 7: a named `coverage.out` gives the same Go run as the discovered
/// `target/coverage/go/coverage.out`.
#[test]
fn mu_37_go_parity_with_use_existing_coverage() {
    let discovered = go_project();
    write(
        discovered.path(),
        "target/coverage/go/coverage.out",
        GO_PROFILE_COVERED,
    );

    let named = go_project();
    let (_reports, report) = report_outside("coverage.out", GO_PROFILE_COVERED);

    let discovered_out = run(
        discovered.path(),
        &[
            "--use-existing-coverage",
            "--max-workers",
            "2",
            "--test-command",
            GO_TEST,
            "src/a.go",
        ],
    );
    let named_out = run(
        named.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            GO_TEST,
            "src/a.go",
        ],
    );

    assert_eq!(discovered_out.code, 0, "stderr: {}", discovered_out.stderr);
    assert_eq!(named_out.code, 0, "stderr: {}", named_out.stderr);
    assert_same_run(
        discovered.path(),
        &discovered_out,
        named.path(),
        &named_out,
        "Go parity",
    );
    let snaps = snapshots(discovered.path());
    assert!(
        form_total(&snaps, "killed") > 0,
        "the covering Go profile must kill mutants: {snaps:?}"
    );
}

/// MU-37 rule 9: a Python source reads only LCOV. Named JaCoCo and Go files are ignored,
/// so the run equals the run with the LCOV file alone.
#[test]
fn mu_37_python_reads_only_the_named_lcov() {
    let reports = tempfile::tempdir().expect("report dir");
    let lcov = reports.path().join("lcov.info");
    let jacoco = reports.path().join("jacoco.xml");
    let go = reports.path().join("coverage.out");
    fs::write(&lcov, LCOV_COVERED).expect("write lcov");
    fs::write(&jacoco, JACOCO_COVERED).expect("write jacoco");
    fs::write(&go, GO_PROFILE_COVERED).expect("write go");

    let all = ge_project();
    let all_out = run(
        all.path(),
        &[
            "--coverage-report",
            lcov.to_str().expect("utf-8 path"),
            "--coverage-report",
            jacoco.to_str().expect("utf-8 path"),
            "--coverage-report",
            go.to_str().expect("utf-8 path"),
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );

    let lcov_only = ge_project();
    let lcov_out = run(
        lcov_only.path(),
        &[
            "--coverage-report",
            lcov.to_str().expect("utf-8 path"),
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );

    assert_eq!(all_out.code, 0, "stderr: {}", all_out.stderr);
    assert_eq!(lcov_out.code, 0, "stderr: {}", lcov_out.stderr);
    assert_same_run(
        all.path(),
        &all_out,
        lcov_only.path(),
        &lcov_out,
        "Python language rule",
    );
    let snaps = snapshots(lcov_only.path());
    assert!(
        form_total(&snaps, "killed") > 0,
        "the LCOV line must be covered: {snaps:?}"
    );
}

/// MU-37 rule 9: a Java source reads only JaCoCo. A named `lcov.info` that covers the line
/// is ignored, so the site is uncovered and no mutant runs.
#[test]
fn mu_37_java_reads_only_named_jacoco() {
    let dir = java_project();
    let (_reports, report) = report_outside("lcov.info", "SF:src/A.java\nDA:3,1\nend_of_record\n");

    let out = run(
        dir.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            JAVA_TEST,
            "src/A.java",
        ],
    );

    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let snaps = snapshots(dir.path());
    assert!(!snaps.is_empty(), "no snapshot: {}", out.stderr);
    assert!(
        form_total(&snaps, "uncovered") > 0,
        "the Java site must be uncovered: {snaps:?}"
    );
    assert_eq!(
        form_total(&snaps, "killed"),
        0,
        "no mutant may run without JaCoCo: {snaps:?}"
    );
}

/// Runs one order of named reports in its own project. The project holds `a/lcov.info`
/// (covers the line) and `b/lcov.info` (does not).
fn ordered_run(order: &[&str]) -> (tempfile::TempDir, Out) {
    let dir = ge_project();
    write(dir.path(), "a/lcov.info", LCOV_COVERED);
    write(dir.path(), "b/lcov.info", LCOV_UNCOVERED);
    let mut args = vec!["--max-workers", "2", "--test-command", PY_TEST];
    for path in order {
        args.push("--coverage-report");
        args.push(path);
    }
    args.push("src/m.py");
    let out = run(dir.path(), &args);
    (dir, out)
}

/// MU-37 rules 4 and 5: the files are read in the given order, the later record wins, and
/// each order equals the run with the last file alone. A discovered report does not exist.
#[test]
fn mu_37_named_reports_are_read_in_order() {
    let (ab_dir, ab) = ordered_run(&["a/lcov.info", "b/lcov.info"]);
    let (ba_dir, ba) = ordered_run(&["b/lcov.info", "a/lcov.info"]);
    let (b_dir, b_only) = ordered_run(&["b/lcov.info"]);
    let (a_dir, a_only) = ordered_run(&["a/lcov.info"]);

    assert_eq!(ab.code, 0, "stderr: {}", ab.stderr);
    assert_eq!(ba.code, 0, "stderr: {}", ba.stderr);
    assert_eq!(b_only.code, 0, "stderr: {}", b_only.stderr);
    assert_eq!(a_only.code, 0, "stderr: {}", a_only.stderr);

    assert_eq!(ab.stdout, b_only.stdout, "a then b must equal b alone");
    assert_eq!(
        snapshots(ab_dir.path()),
        snapshots(b_dir.path()),
        "a then b must equal b alone"
    );
    assert_eq!(ba.stdout, a_only.stdout, "b then a must equal a alone");
    assert_eq!(
        snapshots(ba_dir.path()),
        snapshots(a_dir.path()),
        "b then a must equal a alone"
    );

    assert_ne!(
        snapshots(ab_dir.path()),
        snapshots(ba_dir.path()),
        "the order must change the result"
    );
    assert!(
        form_total(&snapshots(a_dir.path()), "killed") > 0,
        "the covering file must kill mutants"
    );
    assert!(
        form_total(&snapshots(b_dir.path()), "uncovered") > 0,
        "the zero-hit file must leave the site uncovered"
    );
}

/// MU-37 rule 4: the named files are the only coverage input, so a discovered full report
/// is not read next to a named zero-hit report.
#[test]
fn mu_37_discovered_report_is_not_read_with_named_files() {
    let dir = ge_project();
    write(dir.path(), "coverage/lcov.info", LCOV_COVERED);
    let (_reports, report) = report_outside("lcov.info", LCOV_UNCOVERED);

    let out = run(
        dir.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );

    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let snaps = snapshots(dir.path());
    assert!(
        form_total(&snaps, "uncovered") > 0,
        "the named zero-hit file must win: {snaps:?}"
    );
    assert_eq!(
        form_total(&snaps, "killed"),
        0,
        "the discovered report must not be read: {snaps:?}"
    );
}

/// MU-37 rule 2: the type comes from the file name, and a name of another type is rejected
/// before any work, with the path as the caller gave it.
#[test]
fn mu_37_unsupported_report_names_exit_1() {
    let dir = project();
    for name in ["report.txt", "lcov.out", "coverage.xml", "index.html"] {
        let out = run(dir.path(), &["--coverage-report", name]);
        assert_eq!(out.code, 1, "{name}: stderr {}", out.stderr);
        assert!(
            out.stderr
                .contains(&format!("Report type is not supported: {name}")),
            "{name}: stderr {}",
            out.stderr
        );
        assert!(
            out.stderr.contains("Usage: mutator"),
            "{name}: stderr {}",
            out.stderr
        );
        assert!(out.stdout.is_empty(), "{name}: stdout {}", out.stdout);
        assert!(
            snapshots(dir.path()).is_empty(),
            "{name}: a snapshot was written"
        );
    }
}

/// MU-37 rule 3: `--coverage-report` conflicts with each coverage flag and with `--scan`.
/// Exit 1, the message names the other flag, the help follows, and no command runs.
#[test]
fn mu_37_conflicts_exit_1_with_message_and_help() {
    let cases: &[(&[&str], &str, bool)] = &[
        (
            &["--coverage-command", "touch RAN; true"],
            "--coverage-command",
            true,
        ),
        (
            &["--use-existing-coverage"],
            "--use-existing-coverage",
            false,
        ),
        (&["--no-coverage"], "--no-coverage", false),
        (
            &["--coverage-only", "--coverage-command", "touch RAN; true"],
            "--coverage-only",
            true,
        ),
        (&["--scan"], "--scan", false),
    ];
    for (extra, flag, runs_command) in cases {
        let dir = ge_project();
        let mut args = vec!["--coverage-report", "lcov.info"];
        args.extend(extra.iter().copied());
        let out = run(dir.path(), &args);
        assert_eq!(out.code, 1, "{flag}: stderr {}", out.stderr);
        assert!(
            out.stderr
                .contains(&format!("--coverage-report cannot be combined with {flag}")),
            "{flag}: stderr {}",
            out.stderr
        );
        assert!(
            out.stderr.contains("Usage: mutator"),
            "{flag}: stderr {}",
            out.stderr
        );
        assert!(out.stdout.is_empty(), "{flag}: stdout {}", out.stdout);
        assert!(
            snapshots(dir.path()).is_empty(),
            "{flag}: a snapshot was written"
        );
        if *runs_command {
            assert!(
                !dir.path().join("RAN").exists(),
                "{flag}: the coverage command ran"
            );
        }
    }
}

/// MU-37 rule 9: a selected Clojure file is refused, because Cloverage coverage is not a
/// named report.
#[test]
fn mu_37_clojure_is_refused() {
    let dir = project();
    write(dir.path(), "src/a.clj", "(ns a)\n(defn f [x] (> x 1))\n");
    let (_reports, report) = report_outside("lcov.info", "SF:src/a.clj\nDA:2,1\nend_of_record\n");

    let out = run(
        dir.path(),
        &["--coverage-report", report.as_str(), "src/a.clj"],
    );

    assert_eq!(out.code, 1, "stderr: {}", out.stderr);
    assert!(
        out.stderr
            .contains("--coverage-report is not supported for Clojure files"),
        "stderr: {}",
        out.stderr
    );
    assert!(
        snapshots(dir.path()).is_empty(),
        "a snapshot was written: {:?}",
        snapshots(dir.path())
    );
}

/// MU-37 rule 6: a named file that is missing or empty gives no coverage and no error, so
/// the sites are uncovered and the run exits 0.
#[test]
fn mu_37_missing_and_empty_reports_give_no_coverage() {
    let missing = ge_project();
    let empty_dir = tempfile::tempdir().expect("report dir");
    let missing_report = empty_dir.path().join("missing").join("lcov.info");
    let out = run(
        missing.path(),
        &[
            "--coverage-report",
            missing_report.to_str().expect("utf-8 path"),
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(
        !out.stderr.contains("Report type is not supported"),
        "stderr: {}",
        out.stderr
    );
    let snaps = snapshots(missing.path());
    assert!(!snaps.is_empty(), "no snapshot: {}", out.stderr);
    assert!(
        form_total(&snaps, "uncovered") > 0,
        "a missing report gives no coverage: {snaps:?}"
    );

    let empty = ge_project();
    let (_reports, empty_report) = report_outside("lcov.info", "");
    let out = run(
        empty.path(),
        &[
            "--coverage-report",
            empty_report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    let snaps = snapshots(empty.path());
    assert!(!snaps.is_empty(), "no snapshot: {}", out.stderr);
    assert!(
        form_total(&snaps, "uncovered") > 0,
        "an empty report gives no coverage: {snaps:?}"
    );
}

/// MU-37 rule 6: a malformed Go profile is skipped, so the run still exits 0 and the sites
/// are uncovered.
#[test]
fn mu_37_malformed_go_profile_is_skipped() {
    let dir = go_project();
    let (_reports, report) = report_outside("coverage.out", "mode: set\nsrc/a.go:not-a-segment\n");

    let out = run(
        dir.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            GO_TEST,
            "src/a.go",
        ],
    );

    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(!out.stderr.contains("panicked"), "stderr: {}", out.stderr);
    let snaps = snapshots(dir.path());
    assert!(!snaps.is_empty(), "no snapshot: {}", out.stderr);
    assert!(
        form_total(&snaps, "uncovered") > 0,
        "a skipped profile gives no coverage: {snaps:?}"
    );
}

/// MU-37 rule 4: one real file reached by two paths is read once, so the run equals the run
/// that names it once.
#[test]
fn mu_37_symlinked_duplicate_report_reads_once() {
    let reports = tempfile::tempdir().expect("report dir");
    let real = reports.path().join("lcov.info");
    fs::write(&real, LCOV_COVERED).expect("write report");
    let link = reports.path().join("link").join("lcov.info");
    fs::create_dir_all(link.parent().expect("link parent")).expect("create link dir");
    std::os::unix::fs::symlink(&real, &link).expect("create symlink");

    let once = ge_project();
    let once_out = run(
        once.path(),
        &[
            "--coverage-report",
            real.to_str().expect("utf-8 path"),
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );

    let twice = ge_project();
    let twice_out = run(
        twice.path(),
        &[
            "--coverage-report",
            real.to_str().expect("utf-8 path"),
            "--coverage-report",
            link.to_str().expect("utf-8 path"),
            "--max-workers",
            "2",
            "--test-command",
            PY_TEST,
            "src/m.py",
        ],
    );

    assert_eq!(once_out.code, 0, "stderr: {}", once_out.stderr);
    assert_eq!(twice_out.code, 0, "stderr: {}", twice_out.stderr);
    assert_same_run(once.path(), &once_out, twice.path(), &twice_out, "symlink");
    assert!(
        form_total(&snapshots(once.path()), "killed") > 0,
        "the report must cover the line"
    );
}

/// MU-37 rule: the rest of the run is normal. A failing baseline still exits 2.
#[test]
fn mu_37_baseline_failure_still_exits_2() {
    let dir = ge_project();
    let (_reports, report) = report_outside("lcov.info", LCOV_COVERED);

    let out = run(
        dir.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            "false",
            "src/m.py",
        ],
    );

    assert_eq!(
        out.code, 2,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
}

/// MU-37 rule: the rest of the run is normal. A surviving mutant still exits 3.
#[test]
fn mu_37_surviving_mutant_still_exits_3() {
    let dir = ge_project();
    let (_reports, report) = report_outside("lcov.info", LCOV_COVERED);

    let out = run(
        dir.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--max-workers",
            "2",
            "--test-command",
            "true",
            "src/m.py",
        ],
    );

    assert_eq!(
        out.code, 3,
        "stdout: {}\nstderr: {}",
        out.stdout, out.stderr
    );
    assert!(
        form_total(&snapshots(dir.path()), "survived") > 0,
        "the mutant must survive"
    );
}

/// MU-37 rule: with named coverage, no coverage tool and no coverage command runs. With
/// `--verbose` no command is echoed, and the project gets no `target` directory. The named
/// report has no hit, so the normal run has nothing to test and writes the uncovered form.
#[test]
fn mu_37_no_coverage_tool_or_command_runs() {
    let dir = ge_project();
    let (_reports, report) = report_outside("lcov.info", LCOV_UNCOVERED);

    let out = run(
        dir.path(),
        &[
            "--coverage-report",
            report.as_str(),
            "--verbose",
            "--max-workers",
            "2",
            "src/m.py",
        ],
    );

    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(
        out.stderr.lines().all(|line| !line.starts_with("+ ")),
        "a command was echoed: {}",
        out.stderr
    );
    assert!(
        !dir.path().join("target").exists(),
        "the project got a coverage target directory: {}",
        out.stderr
    );
    assert!(
        form_total(&snapshots(dir.path()), "uncovered") > 0,
        "the normal run must record the uncovered site"
    );
}
