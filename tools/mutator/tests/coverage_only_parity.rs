// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-35, MU-36, MU-37: `--coverage-only` (T2) and `--coverage-report` (T3) must agree
//! with a normal `--coverage-command` run. A parity case runs the normal flow, the T2 flow,
//! and the T3 flow on a second copy of the project, then compares the exit code and the
//! `.metrics` snapshots. The cases follow step 10 of
//! `docs/plans/completed/coverage-only-and-named-reports.md`.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use common::{Out, project, run, run_env, snapshots, write};
use mutator::edn::{self, Value};

const PY_SOURCE: &str = "def ge(a, b): return a >= b\n";
const PY_TEST: &str = "grep -q 'a >= b' src/m.py";

const JAVA_SOURCE: &str =
    "class A {\n    boolean f(int a, int b) {\n        return a >= b;\n    }\n}\n";

const GO_SOURCE: &str = "package a\n\nfunc f(a, b int) bool {\n\treturn a >= b\n}\n";

/// A Go package whose namespace does not clash with the Java class `A` on a case-insensitive
/// file system, where `A.edn` and `a.edn` are the same snapshot file.
const GO_Z_SOURCE: &str = "package z\n\nfunc f(a, b int) bool {\n\treturn a >= b\n}\n";
const GO_TEST: &str = "grep -q 'return a >= b' src/a.go";

const ALL_TEST: &str = "grep -q 'a >= b' src/m.py && \
    grep -q 'return a >= b' src/A.java && grep -q 'return a >= b' src/a.go";

const JAVA_GO_TEST: &str = "grep -q 'return a >= b' src/A.java && grep -q 'return a >= b' src/a.go";

/// Writes LCOV, Go, and JaCoCo reports, each in a place that a normal run discovers. Every
/// report covers the one mutable site of its language.
const WRITE_ALL_REPORTS: &str = "mkdir -p coverage target/coverage/go target/site/jacoco; \
    printf 'SF:src/m.py\\nDA:1,1\\nend_of_record\\n' > coverage/lcov.info; \
    printf 'mode: set\\nsrc/a.go:4.9,4.20 1 1\\n' > target/coverage/go/coverage.out; \
    printf '<report><package name=\"\"><sourcefile name=\"A.java\"><line nr=\"3\" mi=\"0\" ci=\"1\" mb=\"0\" cb=\"0\"/></sourcefile></package></report>\\n' > target/site/jacoco/jacoco.xml";

/// Three LCOV files in the discovery places. Only the last one has a zero hit for the line,
/// so the normal merge order (target/coverage first, then coverage) leaves the site uncovered.
const WRITE_THREE_LCOV: &str = "mkdir -p target/coverage/x target/coverage/y coverage; \
    printf 'SF:src/m.py\\nDA:1,1\\nend_of_record\\n' > target/coverage/x/lcov.info; \
    printf 'SF:src/m.py\\nDA:1,1\\nend_of_record\\n' > target/coverage/y/lcov.info; \
    printf 'SF:src/m.py\\nDA:1,0\\nend_of_record\\n' > coverage/lcov.info";

/// Two LCOV files that both cover the line, one under target/coverage and one under coverage.
const WRITE_TWO_LCOV: &str = "mkdir -p target/coverage/a coverage; \
    printf 'SF:src/m.py\\nDA:1,1\\nend_of_record\\n' > target/coverage/a/lcov.info; \
    printf 'SF:src/m.py\\nDA:1,1\\nend_of_record\\n' > coverage/lcov.info";

/// One exact `SF:src/m.py` record (covered) and one suffix `SF:m.py` record (uncovered).
const WRITE_OVERLAP: &str = "mkdir -p target/coverage/a coverage; \
    printf 'SF:src/m.py\\nDA:1,1\\nend_of_record\\n' > target/coverage/a/lcov.info; \
    printf 'SF:m.py\\nDA:1,0\\nend_of_record\\n' > coverage/lcov.info";

/// A Go profile with a malformed segment line. mutator skips the whole profile.
const WRITE_MALFORMED_GO: &str = "mkdir -p target/coverage/go; \
    printf 'mode: set\\nsrc/a.go:not-a-segment\\n' > target/coverage/go/coverage.out";

/// A covering Go profile and a covering JaCoCo report, with no LCOV file.
const WRITE_JACOCO_GO: &str = "mkdir -p target/coverage/go target/site/jacoco; \
    printf 'mode: set\\nsrc/a.go:4.9,4.20 1 1\\n' > target/coverage/go/coverage.out; \
    printf '<report><package name=\"\"><sourcefile name=\"A.java\"><line nr=\"3\" mi=\"0\" ci=\"1\" mb=\"0\" cb=\"0\"/></sourcefile></package></report>\\n' > target/site/jacoco/jacoco.xml";

/// An LCOV file that marks the Java and the Go site covered. Both languages must ignore it.
const LCOV_JAVA_GO: &str =
    "SF:src/A.java\nDA:3,1\nend_of_record\nSF:src/a.go\nDA:4,1\nend_of_record\n";

fn project_with(sources: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = project();
    for (rel, text) in sources {
        write(dir.path(), rel, text);
    }
    dir
}

fn ge_project() -> tempfile::TempDir {
    project_with(&[("src/m.py", PY_SOURCE)])
}

/// A second copy of the project without `.git` and `.metrics`, so the T3 flow starts fresh.
fn copy_project(from: &Path) -> tempfile::TempDir {
    let to = project();
    copy_children(from, to.path());
    to
}

fn copy_children(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).expect("read project dir") {
        let entry = entry.expect("dir entry");
        let name = entry.file_name();
        if name == ".git" || name == ".metrics" {
            continue;
        }
        let target = to.join(&name);
        if entry.file_type().expect("file type").is_dir() {
            fs::create_dir_all(&target).expect("create dir");
            copy_children(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

/// The canonical project root, as the tool resolves it.
fn stdout_for(dir: &Path, rels: &[&str]) -> String {
    let root = fs::canonicalize(dir).expect("canonical project root");
    rels.iter()
        .map(|rel| format!("{}\n", root.join(rel).display()))
        .collect()
}

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_string()).collect()
}

fn with_files(mut args: Vec<String>, files: &[&str]) -> Vec<String> {
    args.extend(files.iter().map(|file| (*file).to_string()));
    args
}

fn run_argv(dir: &Path, args: &[String]) -> Out {
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    run(dir, &borrowed)
}

fn run_env_argv(dir: &Path, args: &[String], env: &[(&str, &str)]) -> Out {
    let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
    run_env(dir, &borrowed, env)
}

fn normal_argv(command: &str, test_command: &str, files: &[&str]) -> Vec<String> {
    with_files(
        argv(&[
            "--coverage-command",
            command,
            "--max-workers",
            "2",
            "--test-command",
            test_command,
        ]),
        files,
    )
}

fn only_argv(command: &str, files: &[&str]) -> Vec<String> {
    with_files(
        argv(&["--coverage-only", "--coverage-command", command]),
        files,
    )
}

fn report_argv(reports: &[PathBuf], test_command: &str, files: &[&str]) -> Vec<String> {
    let mut args = Vec::new();
    for report in reports {
        args.push("--coverage-report".to_string());
        args.push(report.to_string_lossy().into_owned());
    }
    args.extend(argv(&[
        "--max-workers",
        "2",
        "--test-command",
        test_command,
    ]));
    with_files(args, files)
}

fn printed_paths(out: &Out) -> Vec<PathBuf> {
    out.stdout.lines().map(PathBuf::from).collect()
}

fn failure_line(out: &Out) -> String {
    out.stderr
        .lines()
        .find(|line| line.starts_with("Coverage command failed:"))
        .unwrap_or_else(|| panic!("no failure line; stderr: {}", out.stderr))
        .to_string()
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

/// The three runs of one parity case.
struct Flows {
    normal: (tempfile::TempDir, Out),
    only: (tempfile::TempDir, Out),
    t3: (tempfile::TempDir, Out),
}

/// Runs the normal flow, the T2 flow, and the T3 flow (in a fresh copy of the project) for
/// one command and one source layout.
fn flows(sources: &[(&str, &str)], command: &str, test_command: &str, files: &[&str]) -> Flows {
    let normal_dir = project_with(sources);
    let normal = run_argv(
        normal_dir.path(),
        &normal_argv(command, test_command, files),
    );

    let only_dir = project_with(sources);
    let only = run_argv(only_dir.path(), &only_argv(command, files));
    assert_eq!(
        only.code, 0,
        "the coverage-only flow failed; stderr: {}",
        only.stderr
    );

    let t3_dir = copy_project(only_dir.path());
    let reports = printed_paths(&only);
    let t3 = run_argv(t3_dir.path(), &report_argv(&reports, test_command, files));

    Flows {
        normal: (normal_dir, normal),
        only: (only_dir, only),
        t3: (t3_dir, t3),
    }
}

/// MU-35, MU-36, MU-37: the T3 flow gives the exit code and the snapshots of the normal flow.
fn assert_parity(flows: &Flows) {
    let normal = &flows.normal.1;
    let t3 = &flows.t3.1;
    assert_eq!(
        t3.code, normal.code,
        "exit codes; normal stderr: {}\nt3 stderr: {}",
        normal.stderr, t3.stderr
    );
    assert_eq!(
        snapshots(flows.t3.0.path()),
        snapshots(flows.normal.0.path()),
        "snapshots; normal stderr: {}\nt3 stderr: {}",
        normal.stderr,
        t3.stderr
    );
}

/// MU-36, MU-37: three languages, three reports. T2 lists Go, JaCoCo, and LCOV in the order
/// of the normal run, and T3 gives its snapshot and exit code.
#[test]
fn mu_parity_case_01_three_languages() {
    let sources = [
        ("src/m.py", PY_SOURCE),
        ("src/A.java", JAVA_SOURCE),
        ("src/a.go", GO_Z_SOURCE),
    ];
    let files = ["src/m.py", "src/A.java", "src/a.go"];
    let flows = flows(&sources, WRITE_ALL_REPORTS, ALL_TEST, &files);
    assert_parity(&flows);
    assert_eq!(
        flows.only.1.stdout,
        stdout_for(
            flows.only.0.path(),
            &[
                "target/coverage/go/coverage.out",
                "target/site/jacoco/jacoco.xml",
                "coverage/lcov.info",
            ],
        )
    );
    assert!(
        form_total(&snapshots(flows.normal.0.path()), "killed") > 0,
        "the reports must cover the three sites: {:?}",
        snapshots(flows.normal.0.path())
    );
}

/// MU-36, MU-37: three LCOV files in different discovery places. T2 lists them in the merge
/// order of the normal run, and T3 gives the same snapshot and exit code.
#[test]
fn mu_parity_case_01_three_lcov_files() {
    let flows = flows(
        &[("src/m.py", PY_SOURCE)],
        WRITE_THREE_LCOV,
        PY_TEST,
        &["src/m.py"],
    );
    assert_parity(&flows);
    assert_eq!(
        flows.only.1.stdout,
        stdout_for(
            flows.only.0.path(),
            &[
                "target/coverage/x/lcov.info",
                "target/coverage/y/lcov.info",
                "coverage/lcov.info",
            ],
        )
    );
    let snaps = snapshots(flows.normal.0.path());
    assert!(
        form_total(&snaps, "uncovered") > 0,
        "the last file must leave the site uncovered: {snaps:?}"
    );
    assert_eq!(
        form_total(&snaps, "killed"),
        0,
        "the last file must leave the site uncovered: {snaps:?}"
    );
}

/// MU-35, MU-36: a command that exits 1, 2, or 3 stops the normal run and the T2 flow with
/// exit 4 and the identical failure line.
#[test]
fn mu_parity_case_02_command_exit_codes() {
    for code in [1, 2, 3] {
        let dir = ge_project();
        let command = format!("exit {code}");
        let normal = run_argv(dir.path(), &normal_argv(&command, PY_TEST, &["src/m.py"]));
        let only = run_argv(dir.path(), &only_argv(&command, &["src/m.py"]));
        assert_eq!(
            normal.code, 4,
            "exit {code}, normal; stdout: {}\nstderr: {}",
            normal.stdout, normal.stderr
        );
        assert_eq!(
            only.code, 4,
            "exit {code}, coverage-only; stdout: {}\nstderr: {}",
            only.stdout, only.stderr
        );
        let expected = format!("Coverage command failed: exited with code {code}");
        assert_eq!(failure_line(&normal), expected, "exit {code}, normal");
        assert_eq!(
            failure_line(&only),
            failure_line(&normal),
            "exit {code}: the failure lines differ"
        );
        assert!(
            snapshots(dir.path()).is_empty(),
            "exit {code}: a snapshot was written"
        );
    }
}

/// MU-35, MU-36: a command that kills its own `sh` stops the normal run and the T2 flow with
/// the same signal line.
#[test]
fn mu_parity_case_03_signal_death() {
    let dir = ge_project();
    let normal = run_argv(
        dir.path(),
        &normal_argv("kill -9 $$", PY_TEST, &["src/m.py"]),
    );
    let only = run_argv(dir.path(), &only_argv("kill -9 $$", &["src/m.py"]));
    assert_eq!(
        normal.code, 4,
        "normal; stdout: {}\nstderr: {}",
        normal.stdout, normal.stderr
    );
    assert_eq!(
        only.code, 4,
        "coverage-only; stdout: {}\nstderr: {}",
        only.stdout, only.stderr
    );
    let expected = "Coverage command failed: killed by signal 9";
    assert_eq!(failure_line(&normal), expected);
    assert_eq!(failure_line(&only), expected);
}

/// MU-35, MU-36: `sh -c` reports a missing program as exit 127, in the normal run and in the
/// T2 flow.
#[test]
fn mu_parity_case_04_missing_program() {
    let dir = ge_project();
    let command = "mutator-parity-missing-program";
    let normal = run_argv(dir.path(), &normal_argv(command, PY_TEST, &["src/m.py"]));
    let only = run_argv(dir.path(), &only_argv(command, &["src/m.py"]));
    assert_eq!(
        normal.code, 4,
        "normal; stdout: {}\nstderr: {}",
        normal.stdout, normal.stderr
    );
    assert_eq!(
        only.code, 4,
        "coverage-only; stdout: {}\nstderr: {}",
        only.stdout, only.stderr
    );
    let expected = "Coverage command failed: exited with code 127";
    assert_eq!(failure_line(&normal), expected);
    assert_eq!(failure_line(&only), expected);
}

/// MU-35, MU-36: an empty `PATH` keeps `sh` from starting, in the normal run and in the T2
/// flow alike.
#[test]
fn mu_parity_case_04_empty_path() {
    let dir = ge_project();
    let empty = tempfile::tempdir().expect("empty path dir");
    let path = empty.path().to_str().expect("utf-8 path");
    let normal = run_env_argv(
        dir.path(),
        &normal_argv("true", PY_TEST, &["src/m.py"]),
        &[("PATH", path)],
    );
    let only = run_env_argv(
        dir.path(),
        &only_argv("true", &["src/m.py"]),
        &[("PATH", path)],
    );
    assert_eq!(
        normal.code, 4,
        "normal; stdout: {}\nstderr: {}",
        normal.stdout, normal.stderr
    );
    assert_eq!(
        only.code, 4,
        "coverage-only; stdout: {}\nstderr: {}",
        only.stdout, only.stderr
    );
    for out in [&normal, &only] {
        assert!(
            failure_line(out).starts_with("Coverage command failed: could not start:"),
            "stderr: {}",
            out.stderr
        );
    }
}

/// MU-36, MU-37: an empty `--coverage-command` is a usage error, in the normal run and in the
/// T2 flow alike.
#[test]
fn mu_parity_case_05_empty_command() {
    let dir = ge_project();
    let normal = run_argv(dir.path(), &argv(&["--coverage-command", "", "src/m.py"]));
    let only = run_argv(
        dir.path(),
        &argv(&["--coverage-only", "--coverage-command", "", "src/m.py"]),
    );
    for (label, out) in [("normal", &normal), ("coverage-only", &only)] {
        assert_eq!(out.code, 1, "{label}: stderr {}", out.stderr);
        assert!(
            out.stderr.contains("--coverage-command requires a value"),
            "{label}: stderr {}",
            out.stderr
        );
        assert!(
            out.stderr.contains("Usage: mutator"),
            "{label}: stderr {}",
            out.stderr
        );
        assert!(out.stdout.is_empty(), "{label}: stdout {}", out.stdout);
    }
}

/// MU-36: a command that exits 0 and writes no report gives empty stdout and exit 0.
#[test]
fn mu_parity_case_06_no_report() {
    let dir = ge_project();
    let out = run_argv(dir.path(), &only_argv("true", &["src/m.py"]));
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
    assert!(
        snapshots(dir.path()).is_empty(),
        "the coverage-only flow wrote a snapshot"
    );
}

/// MU-36, MU-37: a stale `lcov.info` that the command does not touch is listed by T2, read by
/// T3, and read by the normal run.
#[test]
fn mu_parity_case_07_stale_report_is_read() {
    let stale = "SF:src/m.py\nDA:1,1\nend_of_record\n";

    let only_dir = ge_project();
    write(only_dir.path(), "target/coverage/lcov.info", stale);
    let only = run_argv(only_dir.path(), &only_argv("true", &["src/m.py"]));
    assert_eq!(only.code, 0, "stderr: {}", only.stderr);
    assert_eq!(
        only.stdout,
        stdout_for(only_dir.path(), &["target/coverage/lcov.info"])
    );

    let normal_dir = ge_project();
    write(normal_dir.path(), "target/coverage/lcov.info", stale);
    let normal = run_argv(
        normal_dir.path(),
        &normal_argv("true", PY_TEST, &["src/m.py"]),
    );

    let t3_dir = copy_project(only_dir.path());
    let t3 = run_argv(
        t3_dir.path(),
        &report_argv(&printed_paths(&only), PY_TEST, &["src/m.py"]),
    );

    assert_eq!(
        t3.code, normal.code,
        "exit codes; normal stderr: {}\nt3 stderr: {}",
        normal.stderr, t3.stderr
    );
    assert_eq!(
        snapshots(t3_dir.path()),
        snapshots(normal_dir.path()),
        "the stale report must give the same coverage"
    );
    assert!(
        form_total(&snapshots(normal_dir.path()), "killed") > 0,
        "the stale report must cover the site"
    );
}

/// MU-37: copies of the printed reports in directories outside the checkout give the same T3
/// result as the originals.
#[test]
fn mu_parity_case_08_copied_reports() {
    let flows = flows(
        &[("src/m.py", PY_SOURCE)],
        WRITE_TWO_LCOV,
        PY_TEST,
        &["src/m.py"],
    );
    assert_parity(&flows);
    assert!(
        form_total(&snapshots(flows.normal.0.path()), "killed") > 0,
        "the reports must cover the site"
    );

    let originals = printed_paths(&flows.only.1);
    assert_eq!(originals.len(), 2, "stdout: {}", flows.only.1.stdout);

    let mut copies: Vec<(tempfile::TempDir, PathBuf)> = Vec::new();
    for report in &originals {
        let dir = tempfile::tempdir().expect("report copy dir");
        let target = dir
            .path()
            .join(report.file_name().expect("report file name"));
        fs::copy(report, &target).expect("copy report");
        copies.push((dir, target));
    }
    let copied_paths: Vec<PathBuf> = copies.iter().map(|(_, path)| path.clone()).collect();

    let originals_dir = copy_project(flows.only.0.path());
    let originals_out = run_argv(
        originals_dir.path(),
        &report_argv(&originals, PY_TEST, &["src/m.py"]),
    );
    let copies_dir = copy_project(flows.only.0.path());
    let copies_out = run_argv(
        copies_dir.path(),
        &report_argv(&copied_paths, PY_TEST, &["src/m.py"]),
    );

    assert_eq!(
        copies_out.code, originals_out.code,
        "exit codes; originals stderr: {}\ncopies stderr: {}",
        originals_out.stderr, copies_out.stderr
    );
    assert_eq!(
        snapshots(copies_dir.path()),
        snapshots(originals_dir.path()),
        "the copies must give the same snapshot"
    );
    assert!(
        form_total(&snapshots(copies_dir.path()), "killed") > 0,
        "the copies must cover the site"
    );
}

/// MU-37: naming an `.html` report is refused before any work, and no snapshot appears.
#[test]
fn mu_parity_case_09_html_report() {
    let reports = tempfile::tempdir().expect("report dir");
    let outside = reports.path().join("index.html");
    fs::write(&outside, "<html></html>\n").expect("write html");

    for report in [PathBuf::from("index.html"), outside] {
        let dir = ge_project();
        let out = run_argv(
            dir.path(),
            &report_argv(std::slice::from_ref(&report), PY_TEST, &["src/m.py"]),
        );
        assert_eq!(out.code, 1, "{report:?}: stderr {}", out.stderr);
        assert!(
            out.stderr.contains("Report type is not supported"),
            "{report:?}: stderr {}",
            out.stderr
        );
        assert!(out.stdout.is_empty(), "{report:?}: stdout {}", out.stdout);
        assert!(
            snapshots(dir.path()).is_empty(),
            "{report:?}: a snapshot was written"
        );
    }
}

/// MU-37: two reports that name one source file with different `SF:` spellings give the same
/// result on every run, and that result equals the normal run.
#[test]
fn mu_parity_case_10_overlapping_records() {
    let flows = flows(
        &[("src/m.py", PY_SOURCE)],
        WRITE_OVERLAP,
        PY_TEST,
        &["src/m.py"],
    );
    assert_parity(&flows);
    let reports = printed_paths(&flows.only.1);
    assert_eq!(reports.len(), 2, "stdout: {}", flows.only.1.stdout);

    let normal_snaps = snapshots(flows.normal.0.path());
    assert_eq!(
        form_total(&normal_snaps, "killed"),
        1,
        "the exact spelling must cover the site: {normal_snaps:?}"
    );

    for run in 0..3 {
        let dir = copy_project(flows.only.0.path());
        let out = run_argv(dir.path(), &report_argv(&reports, PY_TEST, &["src/m.py"]));
        assert_eq!(
            out.code, flows.normal.1.code,
            "run {run}: exit codes; stderr: {}",
            out.stderr
        );
        assert_eq!(
            snapshots(dir.path()),
            normal_snaps,
            "run {run}: the result must not change between runs"
        );
    }
}

/// MU-36, MU-37: one real file reached by two paths is printed once by T2, with the first
/// path, and T3 with both paths gives the same snapshot as with one.
#[test]
fn mu_parity_case_11_symlinked_report() {
    let covered = "SF:src/m.py\nDA:1,1\nend_of_record\n";

    let symlink_project = || {
        let dir = ge_project();
        write(dir.path(), "coverage/lcov.info", covered);
        let real = dir.path().join("coverage/lcov.info");
        let link = dir.path().join("target/coverage/lcov.info");
        fs::create_dir_all(link.parent().expect("link parent")).expect("create link dir");
        std::os::unix::fs::symlink(&real, &link).expect("create symlink");
        dir
    };

    let only_dir = symlink_project();
    let only = run_argv(only_dir.path(), &only_argv("true", &["src/m.py"]));
    assert_eq!(only.code, 0, "stderr: {}", only.stderr);
    assert_eq!(
        only.stdout,
        stdout_for(only_dir.path(), &["target/coverage/lcov.info"]),
        "the real file must be listed once, with the first path"
    );

    let first = only_dir.path().join("target/coverage/lcov.info");
    let second = only_dir.path().join("coverage/lcov.info");

    let once_dir = copy_project(only_dir.path());
    let once = run_argv(
        once_dir.path(),
        &report_argv(std::slice::from_ref(&first), PY_TEST, &["src/m.py"]),
    );
    let twice_dir = copy_project(only_dir.path());
    let twice = run_argv(
        twice_dir.path(),
        &report_argv(&[first, second], PY_TEST, &["src/m.py"]),
    );

    assert_eq!(
        twice.code, once.code,
        "exit codes; once stderr: {}\ntwice stderr: {}",
        once.stderr, twice.stderr
    );
    assert_eq!(
        snapshots(twice_dir.path()),
        snapshots(once_dir.path()),
        "both paths must read the real file once"
    );
    assert!(
        form_total(&snapshots(once_dir.path()), "killed") > 0,
        "the report must cover the site"
    );
}

/// MU-36: with no source files the command does not run, stdout is empty, the note is on
/// stderr, and the exit is 0.
#[test]
fn mu_parity_case_12_no_source_files() {
    let dir = project();
    let out = run_argv(dir.path(), &only_argv("touch RAN; exit 3", &[]));
    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stdout.is_empty(), "stdout: {}", out.stdout);
    assert!(
        out.stderr
            .contains("No source files. The coverage command did not run."),
        "stderr: {}",
        out.stderr
    );
    assert!(
        !dir.path().join("RAN").exists(),
        "the coverage command ran; stderr: {}",
        out.stderr
    );
}

/// MU-36: `--max-workers` and `--test-command` do not change the T2 stdout, and no baseline
/// runs.
#[test]
fn mu_parity_case_12_flags_do_not_change_stdout() {
    let dir = ge_project();
    let plain = run_argv(dir.path(), &only_argv(WRITE_TWO_LCOV, &["src/m.py"]));
    let flagged = run_argv(
        dir.path(),
        &with_files(
            argv(&[
                "--coverage-only",
                "--coverage-command",
                WRITE_TWO_LCOV,
                "--max-workers",
                "2",
                "--test-command",
                "touch BASELINE",
            ]),
            &["src/m.py"],
        ),
    );
    assert_eq!(plain.code, 0, "stderr: {}", plain.stderr);
    assert_eq!(flagged.code, 0, "stderr: {}", flagged.stderr);
    assert_eq!(flagged.stdout, plain.stdout);
    assert!(
        !dir.path().join("BASELINE").exists(),
        "the baseline ran; stderr: {}",
        flagged.stderr
    );
}

/// MU-36: `--use-existing-coverage`, `--no-coverage`, and `--scan` conflict with the T2 mode.
#[test]
fn mu_parity_case_12_conflicts() {
    for flag in ["--use-existing-coverage", "--no-coverage", "--scan"] {
        let dir = ge_project();
        let args = with_files(
            argv(&["--coverage-only", "--coverage-command", "touch RAN", flag]),
            &["src/m.py"],
        );
        let out = run_argv(dir.path(), &args);
        assert_eq!(out.code, 1, "{flag}: stderr {}", out.stderr);
        assert!(
            out.stderr
                .contains(&format!("--coverage-only cannot be combined with {flag}")),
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
            !dir.path().join("RAN").exists(),
            "{flag}: the coverage command ran; stderr {}",
            out.stderr
        );
        assert!(
            snapshots(dir.path()).is_empty(),
            "{flag}: a snapshot was written"
        );
    }
}

/// MU-37: a malformed Go profile is skipped in the normal run and in the T3 flow alike, so
/// both leave the site uncovered.
#[test]
fn mu_parity_case_13_malformed_go_profile() {
    let flows = flows(
        &[("src/a.go", GO_SOURCE)],
        WRITE_MALFORMED_GO,
        GO_TEST,
        &["src/a.go"],
    );
    assert_parity(&flows);
    let snaps = snapshots(flows.normal.0.path());
    assert!(!snaps.is_empty(), "the normal run wrote no snapshot");
    assert!(
        form_total(&snaps, "uncovered") > 0,
        "a skipped profile gives no coverage: {snaps:?}"
    );
    assert_eq!(
        form_total(&snaps, "killed"),
        0,
        "a skipped profile must not run a mutant: {snaps:?}"
    );
    assert!(
        !flows.normal.1.stderr.contains("panicked"),
        "stderr: {}",
        flows.normal.1.stderr
    );
}

/// MU-37: a Java file reads only JaCoCo and a Go file only the Go profile. An LCOV file that
/// covers both sites is ignored.
#[test]
fn mu_parity_case_13_language_reports() {
    let sources = [("src/A.java", JAVA_SOURCE), ("src/a.go", GO_Z_SOURCE)];
    let files = ["src/A.java", "src/a.go"];

    let flows = flows(&sources, WRITE_JACOCO_GO, JAVA_GO_TEST, &files);
    assert_parity(&flows);
    assert_eq!(
        flows.only.1.stdout,
        stdout_for(
            flows.only.0.path(),
            &[
                "target/coverage/go/coverage.out",
                "target/site/jacoco/jacoco.xml",
            ],
        )
    );
    let covered = snapshots(flows.normal.0.path());
    assert_eq!(
        form_total(&covered, "killed"),
        2,
        "JaCoCo and the Go profile must cover the two sites: {covered:?}"
    );

    // The same sources with an LCOV file that covers both sites. Java and Go ignore LCOV.
    let lcov_only = project_with(&sources);
    write(lcov_only.path(), "coverage/lcov.info", LCOV_JAVA_GO);
    let t3_dir = copy_project(lcov_only.path());
    let t3 = run_argv(
        t3_dir.path(),
        &report_argv(
            &[lcov_only.path().join("coverage/lcov.info")],
            JAVA_GO_TEST,
            &files,
        ),
    );
    assert_eq!(t3.code, 0, "stderr: {}", t3.stderr);
    let ignored = snapshots(t3_dir.path());
    assert_eq!(
        form_total(&ignored, "killed"),
        0,
        "Java and Go must ignore LCOV: {ignored:?}"
    );
    assert!(
        form_total(&ignored, "uncovered") > 0,
        "the sites must stay uncovered: {ignored:?}"
    );
}

/// MU-37: a selected Clojure file makes T3 exit 1, because a normal run reads Cloverage HTML.
#[test]
fn mu_parity_case_13_clojure_refused() {
    let dir = project();
    write(dir.path(), "src/a.clj", "(ns a)\n(defn f [x] (> x 1))\n");
    let reports = tempfile::tempdir().expect("report dir");
    let report = reports.path().join("lcov.info");
    fs::write(&report, "SF:src/a.clj\nDA:2,1\nend_of_record\n").expect("write report");

    let out = run_argv(dir.path(), &report_argv(&[report], "true", &["src/a.clj"]));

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
