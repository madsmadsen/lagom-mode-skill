// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: tests/test_cli.py, tests/test_edges.py

//! Black-box tests of the `crapper` binary's command-line behavior.

use std::fs;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::Path;
use std::process::{Command, Output, Stdio};

const CHOOSE_SOURCE: &str = "def choose(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    return 0\n";

fn dial_source() -> String {
    let mut source = String::from("def dial(x):\n");
    for n in 1..=9 {
        source.push_str(&format!("    if x == {n}:\n        return {n}\n"));
    }
    source.push_str("    return 0\n");
    source
}

fn crapper(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(args)
        .output()
        .expect("crapper binary runs")
}

fn crapper_in(root: &Path, args: &[&str]) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut full = vec!["--root", root];
    full.extend_from_slice(args);
    crapper(&full)
}

fn crapper_with_path(root: &Path, path: &Path, args: &[&str]) -> Output {
    let root = root.to_str().expect("utf-8 temp path");
    let mut full = vec!["--root", root];
    full.extend_from_slice(args);
    Command::new(env!("CARGO_BIN_EXE_crapper"))
        .env("PATH", path)
        .args(&full)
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

fn write_lcov(root: &Path, records: &str) {
    write_file(root, "target/coverage/python/lcov.info", records);
}

fn git(root: &Path, args: &[&str]) {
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

// CR-1, AC-13
#[test]
fn cr_1_ac_13_help_exits_zero_and_prints_usage() {
    let output = crapper(&["--help"]);
    assert_eq!(exit_code(&output), 0);
    assert!(stdout(&output).contains("Usage: crapper [options] [path-or-filter ...]"));
}

// CR-52, fix version-option: --version is the only argument. It prints the version from
// Cargo.toml and a line end on stdout, prints nothing on stderr, and exits 0.
#[test]
fn cr_52_version_only_argument_prints_version_and_exits_zero() {
    let output = crapper(&["--version"]);
    assert_eq!(exit_code(&output), 0);
    assert_eq!(
        stdout(&output),
        format!("crapper {} (rust)\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(stderr(&output), "");
}

// CR-3: --version does not panic when stdout cannot be written.
#[test]
fn cr_3_version_stdout_write_error_exits_zero_without_panic() {
    let (reader, writer) = std::io::pipe().expect("pipe");
    drop(reader);
    let child = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .arg("--version")
        .stdout(Stdio::from(writer))
        .stderr(Stdio::piped())
        .spawn()
        .expect("crapper binary starts");
    let output = child.wait_with_output().expect("crapper binary ends");
    assert_eq!(output.status.code(), Some(0));
}

// CR-52: --version as the only argument writes no file.
#[test]
fn cr_52_version_only_argument_writes_no_file() {
    let dir = tempfile::tempdir().expect("tempdir");
    let count = || fs::read_dir(dir.path()).expect("read dir").count();
    assert_eq!(count(), 0);
    let output = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .arg("--version")
        .current_dir(dir.path())
        .output()
        .expect("crapper binary runs");
    assert_eq!(exit_code(&output), 0);
    assert_eq!(count(), 0);
}

// CR-52: the help text lists --version.
#[test]
fn cr_52_help_lists_version_option() {
    let output = crapper(&["--help"]);
    assert_eq!(exit_code(&output), 0);
    assert!(
        stdout(&output).contains("  --version                     Print the version and exit."),
        "stdout: {}",
        stdout(&output)
    );
}

// CR-52, R50: --explain --version still treats --version as a function name.
#[test]
fn cr_52_version_next_to_another_argument_keeps_today_behavior() {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();
    write_file(root, "app.py", CHOOSE_SOURCE);
    let output = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .current_dir(root)
        .args(["--no-coverage", "--explain", "--version"])
        .output()
        .expect("crapper binary runs");
    assert_eq!(exit_code(&output), 0, "stderr: {}", stderr(&output));
    assert!(
        !stdout(&output).contains("crapper "),
        "stdout: {}",
        stdout(&output)
    );
    assert!(
        stderr(&output).contains("No function named --version in the table"),
        "stderr: {}",
        stderr(&output)
    );
}

// CR-2, AC-9
#[test]
fn cr_2_ac_9_unknown_flag_exits_1_with_help_on_stderr() {
    let output = crapper(&["--bogus"]);
    assert_eq!(exit_code(&output), 1);
    let err = stderr(&output);
    assert!(err.contains("Unknown option: --bogus"));
    assert!(err.contains("Usage: crapper"));
}

// CR-2, AC-9
#[test]
fn cr_2_ac_9_flag_missing_its_value_exits_1() {
    let output = crapper(&["--root"]);
    assert_eq!(exit_code(&output), 1);
    assert!(stderr(&output).contains("--root requires a value"));
}

// CR-36, CR-2, AC-9
#[test]
fn cr_2_ac_9_empty_coverage_command_exits_1() {
    let output = crapper(&["--coverage-command", ""]);
    assert_eq!(exit_code(&output), 1);
    assert!(stderr(&output).contains("--coverage-command requires a value"));
}

// CR-36, CR-2, AC-9
#[test]
fn cr_2_ac_9_coverage_command_value_starting_with_dash_exits_1() {
    let output = crapper(&["--coverage-command", "-x"]);
    assert_eq!(exit_code(&output), 1);
    assert!(stderr(&output).contains("--coverage-command requires a value"));
}

// CR-2, AC-9
#[test]
fn cr_2_ac_9_bad_threshold_exits_1() {
    let output = crapper(&["--threshold", "abc"]);
    assert_eq!(exit_code(&output), 1);
    assert!(stderr(&output).contains("--threshold requires a number"));
}

// CR-2, AC-9
#[test]
fn cr_2_ac_9_no_coverage_with_coverage_command_exits_1() {
    let output = crapper(&["--no-coverage", "--coverage-command", "true"]);
    assert_eq!(exit_code(&output), 1);
}

// CR-17, AC-3
#[test]
fn cr_17_ac_3_threshold_below_worst_score_exits_2() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("src/app.py", 6, 0));

    let output = crapper_in(root, &["--use-existing-coverage", "--threshold", "10"]);
    assert_eq!(exit_code(&output), 2);
    assert!(stderr(&output).contains("CRAP threshold exceeded: 12.0 > 10.0"));
}

// CR-17, AC-3
#[test]
fn cr_17_ac_3_threshold_at_worst_score_exits_0() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("src/app.py", 6, 0));

    let output = crapper_in(root, &["--use-existing-coverage", "--threshold", "12"]);
    assert_eq!(exit_code(&output), 0);
}

// CR-17, AC-3
#[test]
fn cr_17_ac_3_exact_score_10_0_exceeds_9_99_and_passes_10() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/dial.py", &dial_source());
    write_lcov(root, &lcov_record("src/dial.py", 21, 1));

    let exceeded = crapper_in(root, &["--use-existing-coverage", "--threshold", "9.99"]);
    assert_eq!(exit_code(&exceeded), 2);
    assert!(stderr(&exceeded).contains("CRAP threshold exceeded: 10.0 > 10.0"));

    let passes = crapper_in(root, &["--use-existing-coverage", "--threshold", "10"]);
    assert_eq!(exit_code(&passes), 0);
}

// CR-7, AC-4
#[test]
fn cr_7_ac_4_changed_selects_modified_staged_and_untracked() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    git(root, &["init", "-q"]);
    write_file(root, "committed.py", "def kept_fn(x):\n    return x\n");
    write_file(root, "modified.py", "def before_fn(x):\n    return x\n");
    git(root, &["add", "."]);
    git(root, &["commit", "-q", "-m", "init"]);

    write_file(root, "modified.py", "def changed_fn(x):\n    return x\n");
    write_file(root, "staged.py", "def staged_fn(x):\n    return x\n");
    git(root, &["add", "staged.py"]);
    write_file(root, "untracked.py", "def untracked_fn(x):\n    return x\n");

    let output = crapper_in(root, &["--changed", "--no-coverage"]);
    assert_eq!(exit_code(&output), 0);
    let out = stdout(&output);
    assert!(out.contains("changed_fn"));
    assert!(out.contains("staged_fn"));
    assert!(out.contains("untracked_fn"));
    assert!(!out.contains("kept_fn"));
    assert!(!out.contains("before_fn"));
}

// CR-20, AC-29
#[test]
fn cr_20_ac_29_changed_ignores_git_variables_of_another_repository() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    let other = temp.path().join("other");
    fs::create_dir_all(&root).expect("mkdir project");
    fs::create_dir_all(&other).expect("mkdir other");
    git(&root, &["init", "-q"]);
    git(&other, &["init", "-q"]);
    write_file(&root, "committed.py", "def kept_fn(x):\n    return x\n");
    git(&root, &["add", "."]);
    git(&root, &["commit", "-q", "-m", "init"]);
    write_file(
        &root,
        "untracked.py",
        "def untracked_fn(x):\n    return x\n",
    );

    let root_text = root.to_str().expect("utf-8 temp path");
    let output = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(["--root", root_text, "--changed", "--no-coverage"])
        .env("GIT_DIR", other.join(".git"))
        .env("GIT_INDEX_FILE", other.join(".git/index"))
        .output()
        .expect("crapper binary runs");
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    let out = stdout(&output);
    assert!(out.contains("untracked_fn"), "stdout was: {out}");
    assert!(!out.contains("kept_fn"));
}

// CR-3
#[test]
fn cr_3_no_source_files_prints_message_and_exits_0() {
    let temp = tempfile::tempdir().expect("tempdir");
    let output = crapper_in(temp.path(), &["--no-coverage"]);
    assert_eq!(exit_code(&output), 0);
    assert_eq!(stdout(&output), "No source files to analyze.\n");
}

// CR-25, AC-34
#[test]
fn cr_25_ac_34_rust_test_code_is_left_out_of_the_report() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(
        root,
        "Cargo.toml",
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n",
    );
    let source = "pub fn keep(x: i32) -> i32 { if x > 0 { 1 } else { 0 } }\n#[cfg(test)]\nmod unit_tests {\n    #[test]\n    fn unit_check() { if true {} }\n}\n#[test]\nfn plain_check() {}\n#[cfg(test)]\nfn test_helper() {}\n";
    write_file(root, "src/lib.rs", source);

    let output = crapper_in(root, &["--no-coverage"]);
    assert_eq!(exit_code(&output), 0);
    let report = stdout(&output);
    assert!(report.contains("keep"), "{report}");
    for hidden in ["unit_check", "plain_check", "test_helper"] {
        assert!(
            !report.contains(hidden),
            "{hidden} is in the report:\n{report}"
        );
    }
}

// CR-4
#[test]
fn cr_4_snapshot_written_at_root_metrics_crap_edn() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("src/app.py", 6, 0));

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_eq!(exit_code(&output), 0);
    assert!(root.join(".metrics/crap.edn").is_file());
}

// CR-NFR-1, AC-10
#[test]
fn cr_nfr_1_ac_10_two_runs_write_identical_snapshots() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "src/dial.py", &dial_source());
    write_lcov(
        root,
        &format!(
            "{}{}",
            lcov_record("src/app.py", 6, 0),
            lcov_record("src/dial.py", 21, 1)
        ),
    );

    crapper_in(root, &["--use-existing-coverage"]);
    let first = fs::read(root.join(".metrics/crap.edn")).expect("first snapshot");
    crapper_in(root, &["--use-existing-coverage"]);
    let second = fs::read(root.join(".metrics/crap.edn")).expect("second snapshot");
    assert_eq!(first, second);
}

// CR-16
#[test]
fn cr_16_report_first_row_is_worst_score() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "src/dial.py", &dial_source());
    write_lcov(
        root,
        &format!(
            "{}{}",
            lcov_record("src/app.py", 6, 0),
            lcov_record("src/dial.py", 21, 1)
        ),
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_eq!(exit_code(&output), 0);
    let out = stdout(&output);
    let first_row = out
        .lines()
        .skip_while(|line| !line.starts_with("---"))
        .nth(1)
        .expect("report has a first data row");
    assert!(
        first_row.starts_with("choose"),
        "first row was: {first_row}"
    );
    assert_eq!(
        first_row.split_whitespace().nth(4),
        Some("12.0"),
        "first row was: {first_row}"
    );
}

// CR-7, AC-4
#[test]
fn cr_7_ac_4_changed_with_root_skips_outside_deleted_and_non_source() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path();
    git(repo, &["init", "-q"]);
    write_file(repo, "sub/app.py", "def app_before(x):\n    return x\n");
    write_file(repo, "sub/gone.py", "def gone_fn(x):\n    return x\n");
    write_file(
        repo,
        "sub/test_x.py",
        "def test_x_before(x):\n    return x\n",
    );
    write_file(repo, "sub/README.md", "old\n");
    write_file(
        repo,
        "other/outside.py",
        "def outside_before(x):\n    return x\n",
    );
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", "init"]);

    write_file(repo, "sub/app.py", "def app_fn(x):\n    return x\n");
    write_file(repo, "sub/test_x.py", "def test_x_fn(x):\n    return x\n");
    write_file(repo, "sub/README.md", "new\n");
    write_file(
        repo,
        "other/outside.py",
        "def outside_fn(x):\n    return x\n",
    );
    fs::remove_file(repo.join("sub/gone.py")).expect("delete file");

    let output = crapper_in(&repo.join("sub"), &["--changed", "--no-coverage"]);
    assert_eq!(exit_code(&output), 0);
    let out = stdout(&output);
    assert!(out.contains("app_fn"), "output was: {out}");
    assert!(!out.contains("outside_fn"), "output was: {out}");
    assert!(!out.contains("test_x_fn"), "output was: {out}");
    assert!(!out.contains("gone_fn"), "output was: {out}");
}

// CR-7, AC-4
#[test]
fn cr_7_ac_4_changed_ignores_deleted_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path();
    git(repo, &["init", "-q"]);
    write_file(repo, "sub/gone.py", "def gone_fn(x):\n    return x\n");
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", "init"]);
    fs::remove_file(repo.join("sub/gone.py")).expect("delete file");

    let output = crapper_in(&repo.join("sub"), &["--changed", "--no-coverage"]);
    assert_eq!(exit_code(&output), 0);
    assert_eq!(stdout(&output), "No source files to analyze.\n");
}

// CR-7, AC-4
#[test]
fn cr_7_ac_4_changed_ignores_files_outside_root() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path();
    git(repo, &["init", "-q"]);
    write_file(repo, "sub/notes.txt", "notes\n");
    write_file(
        repo,
        "other/outside.py",
        "def outside_before(x):\n    return x\n",
    );
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", "init"]);
    write_file(
        repo,
        "other/outside.py",
        "def outside_fn(x):\n    return x\n",
    );

    let output = crapper_in(&repo.join("sub"), &["--changed", "--no-coverage"]);
    assert_eq!(exit_code(&output), 0);
    assert_eq!(stdout(&output), "No source files to analyze.\n");
}

// CR-7, AC-4
#[test]
fn cr_7_ac_4_changed_ignores_non_source_and_test_files() {
    let temp = tempfile::tempdir().expect("tempdir");
    let repo = temp.path();
    git(repo, &["init", "-q"]);
    write_file(repo, "sub/README.md", "old\n");
    write_file(
        repo,
        "sub/test_x.py",
        "def test_x_before(x):\n    return x\n",
    );
    git(repo, &["add", "."]);
    git(repo, &["commit", "-q", "-m", "init"]);
    write_file(repo, "sub/README.md", "new\n");
    write_file(repo, "sub/test_x.py", "def test_x_fn(x):\n    return x\n");

    let output = crapper_in(&repo.join("sub"), &["--changed", "--no-coverage"]);
    assert_eq!(exit_code(&output), 0);
    assert_eq!(stdout(&output), "No source files to analyze.\n");
}

// CR-3, CR-7
#[test]
fn cr_3_changed_without_git_on_path_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    let output = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .env("PATH", root)
        .args([
            "--root",
            root.to_str().expect("utf-8 temp path"),
            "--changed",
            "--no-coverage",
        ])
        .output()
        .expect("crapper binary runs");
    assert_eq!(exit_code(&output), 1);
}

// CR-3, CR-4
#[test]
fn cr_3_unwritable_metrics_location_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, ".metrics", "a file, not a directory\n");

    let output = crapper_in(root, &["--no-coverage"]);
    assert_eq!(exit_code(&output), 1);
}

fn choose_row(out: &str) -> String {
    out.lines()
        .find(|line| line.starts_with("choose"))
        .expect("report has a choose row")
        .to_string()
}

// CR-22, AC-31, CR-26, CR-39: a nested-only line still scores both containing functions, and the outer function leaves out the nested lines.
#[test]
fn cr_22_ac_31_nested_body_can_fail_the_threshold() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(
        root,
        "app.py",
        "def outer():\n    def inner(x):\n        if x and x > 1:\n            return 1\n        return 0\n    return inner\n\ndef unrelated():\n    return 1\n",
    );
    write_lcov(
        root,
        "SF:app.py\nDA:1,1\nDA:2,0\nDA:3,0\nDA:4,0\nDA:5,0\nDA:6,1\nend_of_record\n",
    );

    let filtered = crapper_in(
        root,
        &[
            "--use-existing-coverage",
            "--threshold",
            "10",
            "--lines",
            "4",
            "app.py",
        ],
    );
    let report = stdout(&filtered);
    assert_eq!(exit_code(&filtered), 2, "{report}");
    assert!(report.contains("outer.inner"), "{report}");
    let snapshot = fs::read_to_string(root.join(".metrics/crap.edn")).expect("snapshot");
    assert_eq!(
        snapshot,
        concat!(
        "{:entries [\n",
        "  {:name \"outer.inner\", :namespace \"app\", :complexity 3, :coverage 0.0, :crap 12.0}\n",
        "  {:name \"outer\", :namespace \"app\", :complexity 1, :coverage 100.0, :crap 1.0}\n",
        "]}\n",
    )
    );
}

// CR-36, CR-13, CR-3
#[test]
fn cr_13_cr_3_failed_coverage_command_status_3_exits_4_no_table_no_snapshot() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("src/app.py", 6, 1));

    let output = crapper_in(root, &["--coverage-command", "exit 3"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 4, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    let echo = err
        .lines()
        .position(|line| line.contains("+ (") && line.contains("exit 3"))
        .unwrap_or_else(|| panic!("no command echo on stderr: {err}"));
    let failure = err
        .lines()
        .position(|line| line.contains("Coverage command failed: exited with code 3"))
        .unwrap_or_else(|| panic!("no failure line on stderr: {err}"));
    assert!(echo < failure, "failure line before echo: {err}");
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-36, CR-13, CR-3
#[test]
fn cr_13_cr_3_failed_coverage_command_status_1_exits_4_no_table_no_snapshot() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("src/app.py", 6, 1));

    let output = crapper_in(root, &["--coverage-command", "exit 1"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 4, "stderr was: {err}");
    assert_eq!(stdout(&output), "");
    let echo = err
        .lines()
        .position(|line| line.contains("+ (") && line.contains("exit 1"))
        .unwrap_or_else(|| panic!("no command echo on stderr: {err}"));
    let failure = err
        .lines()
        .position(|line| line.contains("Coverage command failed: exited with code 1"))
        .unwrap_or_else(|| panic!("no failure line on stderr: {err}"));
    assert!(echo < failure, "failure line before echo: {err}");
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-13, CR-3
#[test]
fn cr_13_cr_3_successful_coverage_command_reads_reports() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("src/app.py", 6, 1));

    let output = crapper_in(root, &["--coverage-command", "true"]);
    assert_eq!(exit_code(&output), 0);
    let row = choose_row(&stdout(&output));
    assert!(row.contains("100.0%"), "row was: {row}");
}

// CR-36, CR-13
#[test]
fn cr_36_normal_run_passes_the_command_stdout_through() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("src/app.py", 6, 1));

    let output = crapper_in(root, &["--coverage-command", "echo from-command"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert!(
        stdout(&output).contains("from-command"),
        "stdout did not carry the command output: {:?}",
        stdout(&output)
    );
    let err = stderr(&output);
    // The command echo names the command, so skip it: only the child output is a leak.
    let leaked = err
        .lines()
        .filter(|line| !line.starts_with("+ ("))
        .any(|line| line.contains("from-command"));
    assert!(!leaked, "stderr carried the command output: {err:?}");
}

// CR-13, CR-3
#[test]
fn cr_13_cr_3_successful_coverage_command_without_reports_exits_0() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--coverage-command", "true"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
}

// CR-36, CR-13, CR-3
#[test]
fn cr_13_cr_3_failed_coverage_command_exits_4_before_a_threshold_failure() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--threshold", "1", "--coverage-command", "exit 1"]);
    assert_eq!(exit_code(&output), 4, "stderr was: {}", stderr(&output));
}

// CR-36, CR-13, CR-3
#[test]
fn cr_13_cr_3_coverage_command_killed_by_signal_exits_4() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);

    let output = crapper_in(root, &["--coverage-command", "kill -9 $$"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 4, "stderr was: {err}");
    assert!(
        err.contains("Coverage command failed: killed by signal 9"),
        "stderr was: {err}"
    );
}

// CR-13, CR-3
#[test]
fn cr_13_cr_3_use_existing_coverage_does_not_run_a_failing_command() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_lcov(root, &lcov_record("src/app.py", 6, 1));

    let output = crapper_in(
        root,
        &[
            "--use-existing-coverage",
            "--coverage-command",
            "touch RAN; exit 3",
        ],
    );
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert!(!root.join("RAN").exists(), "coverage command ran");
}

// CR-36, CR-13, CR-3
#[test]
fn cr_13_cr_3_coverage_command_that_cannot_start_exits_4() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    fs::create_dir_all(&root).expect("mkdir project");
    write_file(&root, "src/app.py", CHOOSE_SOURCE);
    let empty_path = temp.path().join("empty-path");
    fs::create_dir_all(&empty_path).expect("mkdir empty path");

    let output = crapper_with_path(&root, &empty_path, &["--coverage-command", "true"]);
    let err = stderr(&output);
    assert_eq!(exit_code(&output), 4, "stderr was: {err}");
    assert!(
        err.contains("Coverage command failed: could not start:"),
        "stderr was: {err}"
    );
}

// CR-15
#[test]
fn cr_15_c8_download_is_announced_on_stderr_before_it_runs() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path().join("project");
    let bin = temp.path().join("bin");
    fs::create_dir_all(&bin).expect("mkdir bin");
    write_file(
        &root,
        "package.json",
        r#"{"scripts":{"test":"node --test"}}"#,
    );
    write_file(&root, "src/app.ts", "export function f() { return 1 }\n");

    let log = temp.path().join("npx.log");
    let npx = bin.join("npx");
    fs::write(
        &npx,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> \"{}\"\n",
            log.display()
        ),
    )
    .expect("write fake npx");
    fs::set_permissions(&npx, fs::Permissions::from_mode(0o755)).expect("chmod npx");

    let output = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .env("PATH", &bin)
        .args(["--root", root.to_str().expect("utf-8 temp path")])
        .output()
        .expect("crapper binary runs");

    let err = stderr(&output);
    let notice = err
        .lines()
        .position(|line| line.contains("Installing c8"))
        .unwrap_or_else(|| panic!("no install notice on stderr: {err}"));
    let start = err
        .lines()
        .position(|line| line.contains("npx --yes c8"))
        .unwrap_or_else(|| panic!("no c8 command on stderr: {err}"));
    assert!(notice < start, "notice not before the run: {err}");

    let ran = fs::read_to_string(&log).expect("fake npx ran");
    assert!(ran.contains("c8"), "npx log was: {ran}");
}

// CR-10, AC-25
#[test]
fn cr_10_ac_25_function_missing_from_the_report_scores_coverage_0_0() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "src/other.py", "def other():\n    return 1\n");
    write_lcov(root, &lcov_record("src/other.py", 2, 1));

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_eq!(exit_code(&output), 0);

    let snapshot = fs::read_to_string(root.join(".metrics/crap.edn")).expect("snapshot written");
    assert_eq!(
        snapshot,
        "{:entries [\n  {:name \"choose\", :namespace \"app\", :complexity 3, :coverage 0.0, :crap 12.0}\n  {:name \"other\", :namespace \"other\", :complexity 1, :coverage 100.0, :crap 1.0}\n]}\n"
    );
    assert!(!snapshot.contains("nil"), "snapshot was: {snapshot}");

    let row = choose_row(&stdout(&output));
    assert!(row.contains("  0.0%"), "row was: {row}");
}

fn assert_crash_exit_1(output: &Output, root: &Path, needle: &str) {
    assert_eq!(exit_code(output), 1, "stderr was: {}", stderr(output));
    assert_eq!(stdout(output), "");
    let err = stderr(output);
    assert_eq!(err.trim_end().lines().count(), 1, "stderr was: {err}");
    assert!(err.contains(needle), "stderr was: {err}");
    assert!(!err.contains("panicked"), "stderr was: {err}");
    assert!(!root.join(".metrics/crap.edn").exists());
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_broken_symlink_source_exits_1_with_one_stderr_line() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    symlink("/nonexistent/missing.py", root.join("src/broken.py")).expect("symlink");

    let output = crapper_in(root, &["--no-coverage"]);
    assert_crash_exit_1(&output, root, "broken.py");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_source_file_without_read_permission_exits_1_with_one_stderr_line() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, "src/secret.py", CHOOSE_SOURCE);
    fs::set_permissions(
        root.join("src/secret.py"),
        fs::Permissions::from_mode(0o000),
    )
    .expect("chmod");
    // Root ignores permission bits, so an unreadable file is still readable here.
    if fs::read(root.join("src/secret.py")).is_ok() {
        return;
    }

    let output = crapper_in(root, &["--no-coverage"]);
    fs::set_permissions(
        root.join("src/secret.py"),
        fs::Permissions::from_mode(0o644),
    )
    .expect("restore mode");
    assert_crash_exit_1(&output, root, "secret.py");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_symlink_loop_source_exits_1_with_one_stderr_line() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    symlink("loop.py", root.join("src/loop.py")).expect("symlink");

    let output = crapper_in(root, &["--no-coverage"]);
    assert_crash_exit_1(&output, root, "loop.py");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_go_profile_with_a_wrong_field_count_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/go/coverage.out",
        "mode: set\nsrc/app.py:1.1,2.2 1\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_crash_exit_1(&output, root, "coverage.out");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_go_profile_with_a_non_integer_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/go/coverage.out",
        "mode: set\nsrc/app.py:a.1,2.2 1 1\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_crash_exit_1(&output, root, "coverage.out");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_go_profile_block_without_a_comma_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/go/coverage.out",
        "mode: set\nsrc/app.py:1.1 1 1\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_crash_exit_1(&output, root, "coverage.out");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_go_profile_line_without_a_colon_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/go/coverage.out",
        "mode: set\nsrc/app.py 1 1\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_crash_exit_1(&output, root, "coverage.out");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_jacoco_report_that_is_not_well_formed_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/site/jacoco/jacoco.xml",
        "<report><class name=\"a/B\"",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_crash_exit_1(&output, root, "jacoco.xml");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_jacoco_counter_that_is_not_a_number_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/site/jacoco/jacoco.xml",
        "<report><package><class name=\"a/B\"><method name=\"f\" line=\"1\"><counter type=\"INSTRUCTION\" missed=\"x\" covered=\"1\"/></method></class></package></report>",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_crash_exit_1(&output, root, "jacoco.xml");
}

fn assert_unreadable_report_exits_1(relative: &str, content: &str, needle: &str) {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(root, relative, content);
    fs::set_permissions(root.join(relative), fs::Permissions::from_mode(0o000)).expect("chmod");
    // Root ignores permission bits, so an unreadable report is still readable here.
    if fs::read(root.join(relative)).is_ok() {
        return;
    }

    let output = crapper_in(root, &["--use-existing-coverage"]);
    fs::set_permissions(root.join(relative), fs::Permissions::from_mode(0o644))
        .expect("restore mode");
    assert_crash_exit_1(&output, root, needle);
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_an_unreadable_lcov_report_exits_1() {
    assert_unreadable_report_exits_1(
        "target/coverage/python/lcov.info",
        "SF:src/app.py\nDA:1,1\nend_of_record\n",
        "lcov.info",
    );
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_an_unreadable_go_profile_exits_1() {
    assert_unreadable_report_exits_1(
        "target/coverage/go/coverage.out",
        "mode: set\nsrc/app.py:1.1,2.2 1 1\n",
        "coverage.out",
    );
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_an_unreadable_jacoco_report_exits_1() {
    assert_unreadable_report_exits_1("target/site/jacoco/jacoco.xml", "<report/>", "jacoco.xml");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_an_unreadable_cloverage_html_exits_1() {
    assert_unreadable_report_exits_1(
        "target/coverage/app.html",
        "<span title=\"1 out of 2 forms covered\">1&nbsp;",
        "app.html",
    );
}

// CR-3
#[test]
fn cr_3_a_go_profile_with_python_style_integers_is_accepted() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/go/coverage.out",
        "mode: set\nsrc/app.py:1_0.1,+2.2 1_0 +1\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert!(root.join(".metrics/crap.edn").is_file());
}

// CR-3
#[test]
fn cr_3_a_go_profile_with_integers_beyond_64_bits_is_accepted() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/go/coverage.out",
        "mode: set\nsrc/app.py:1.1,2.2 99999999999999999999999 99999999999999999999999\nsrc/app.py:3.1,4.2 1 99999999999999999999999\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert!(root.join(".metrics/crap.edn").is_file());
}

// CR-3
#[test]
fn cr_3_a_jacoco_report_with_python_style_integers_is_accepted() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/site/jacoco/jacoco.xml",
        "<report><package><class name=\"app\"><method name=\"f\" line=\"+0_1\"><counter type=\"INSTRUCTION\" missed=\"1_0\" covered=\"99999999999999999999999\"/></method></class></package></report>",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert!(root.join(".metrics/crap.edn").is_file());
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_go_profile_with_a_misplaced_underscore_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/coverage/go/coverage.out",
        "mode: set\nsrc/app.py:1.1,2.2 1_ 1\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_crash_exit_1(&output, root, "coverage.out");
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_python_package_outside_the_root_exits_1_with_one_stderr_line() {
    let temp = tempfile::tempdir().expect("tempdir");
    let parent = temp.path();
    write_file(parent, "aaa-ext/app.py", "def f(x):\n    return x\n");
    write_file(
        parent,
        "aaa-ext/pyproject.toml",
        "[project]\nname = \"ext\"\n",
    );

    let root = parent.join("root");
    fs::create_dir_all(root.join("src")).expect("mkdir");
    symlink(parent.join("aaa-ext/app.py"), root.join("src/ext_app.py")).expect("symlink");

    let output = crapper_in(&root, &[]);
    assert_crash_exit_1(&output, &root, "is not in the subpath of");
}

// CR-3
#[test]
fn cr_3_a_jacoco_report_with_garbage_in_the_doctype_is_accepted() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/site/jacoco/jacoco.xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE r\"&\\=2eport PUBLIC \"x\">\n<report/>\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_eq!(exit_code(&output), 0, "stderr was: {}", stderr(&output));
    assert!(root.join(".metrics/crap.edn").is_file());
}

// CR-3, AC-26
#[test]
fn cr_3_ac_26_a_jacoco_xml_declaration_with_a_bad_standalone_value_exits_1() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "src/app.py", CHOOSE_SOURCE);
    write_file(
        root,
        "target/site/jacoco/jacoco.xml",
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yeses\"?>\n<report/>\n",
    );

    let output = crapper_in(root, &["--use-existing-coverage"]);
    assert_crash_exit_1(&output, root, "jacoco.xml");
}

// Lines 1 to 6 hold `choose` (CRAP 12 with no coverage). Lines 8 and 9 hold `ok` (CRAP 2).
const LINES_SOURCE: &str = "def choose(x):\n    if x > 0:\n        return 1\n    elif x < 0:\n        return -1\n    return 0\n\ndef ok():\n    return 1\n";

fn lines_project() -> tempfile::TempDir {
    let temp = tempfile::tempdir().expect("tempdir");
    write_file(temp.path(), "src/app.py", LINES_SOURCE);
    write_lcov(temp.path(), &lcov_record("src/app.py", 9, 0));
    temp
}

fn reported_names(report: &str) -> Vec<&str> {
    report
        .lines()
        .skip_while(|line| !line.starts_with("---"))
        .skip(1)
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

// CR-26, AC-35
#[test]
fn cr_26_ac_35_lines_scores_only_the_functions_that_hold_a_listed_line() {
    let temp = lines_project();
    let root = temp.path();

    let inside = crapper_in(root, &["--use-existing-coverage", "--lines", "9"]);
    assert_eq!(exit_code(&inside), 0, "stderr: {}", stderr(&inside));
    assert_eq!(reported_names(&stdout(&inside)), ["ok"]);

    let first_line = crapper_in(root, &["--use-existing-coverage", "--lines", "1"]);
    assert_eq!(reported_names(&stdout(&first_line)), ["choose"]);
    let last_line = crapper_in(root, &["--use-existing-coverage", "--lines", "6"]);
    assert_eq!(reported_names(&stdout(&last_line)), ["choose"]);

    let both = crapper_in(root, &["--use-existing-coverage", "--lines", "3, 8"]);
    assert_eq!(reported_names(&stdout(&both)), ["choose", "ok"]);
}

// CR-26, AC-35
#[test]
fn cr_26_ac_35_lines_on_no_function_gives_an_empty_report_and_snapshot() {
    let temp = lines_project();
    let root = temp.path();

    let output = crapper_in(root, &["--use-existing-coverage", "--lines", "7,10"]);
    assert_eq!(exit_code(&output), 0, "stderr: {}", stderr(&output));
    assert!(reported_names(&stdout(&output)).is_empty());
    let snapshot = fs::read_to_string(root.join(".metrics/crap.edn")).expect("snapshot written");
    assert_eq!(snapshot, "{:entries []}\n");
}

// CR-26, AC-35
#[test]
fn cr_26_ac_35_snapshot_has_only_the_scored_functions() {
    let temp = lines_project();
    let root = temp.path();

    let output = crapper_in(root, &["--use-existing-coverage", "--lines", "8"]);
    assert_eq!(exit_code(&output), 0, "stderr: {}", stderr(&output));
    let snapshot = fs::read_to_string(root.join(".metrics/crap.edn")).expect("snapshot written");
    assert!(snapshot.contains(":name \"ok\""), "{snapshot}");
    assert!(!snapshot.contains("choose"), "{snapshot}");
}

// CR-26, AC-35
#[test]
fn cr_26_ac_35_threshold_exit_status_depends_only_on_the_scored_functions() {
    let temp = lines_project();
    let root = temp.path();

    let all = crapper_in(root, &["--use-existing-coverage", "--threshold", "10"]);
    assert_eq!(exit_code(&all), 2);
    let other = crapper_in(
        root,
        &[
            "--use-existing-coverage",
            "--threshold",
            "10",
            "--lines",
            "9",
        ],
    );
    assert_eq!(exit_code(&other), 0, "stderr: {}", stderr(&other));
    let same = crapper_in(
        root,
        &[
            "--use-existing-coverage",
            "--threshold",
            "10",
            "--lines",
            "3",
        ],
    );
    assert_eq!(exit_code(&same), 2);
    assert!(stderr(&same).contains("CRAP threshold exceeded: 12.0 > 10.0"));
}

// CR-26, AC-35
#[test]
fn cr_26_ac_35_lines_applies_to_every_selected_file() {
    let temp = lines_project();
    let root = temp.path();
    write_file(
        root,
        "src/other.py",
        "def lone():\n    return 2\n\ndef pair():\n    return 3\n",
    );
    write_lcov(
        root,
        &format!(
            "{}{}",
            lcov_record("src/app.py", 9, 0),
            lcov_record("src/other.py", 5, 0)
        ),
    );

    let output = crapper_in(root, &["--use-existing-coverage", "--lines", "2"]);
    assert_eq!(exit_code(&output), 0, "stderr: {}", stderr(&output));
    assert_eq!(reported_names(&stdout(&output)), ["choose", "lone"]);
}

// CR-26, AC-35
#[test]
fn cr_26_ac_35_bad_lines_values_exit_1() {
    let temp = lines_project();
    let root = temp.path();
    for (value, message) in [
        ("0", "--lines requires positive line numbers"),
        ("1,x", "--lines requires positive line numbers"),
        ("1.5", "--lines requires positive line numbers"),
        (",", "--lines requires a line number"),
        (" ", "--lines requires a line number"),
    ] {
        let output = crapper_in(root, &["--no-coverage", "--lines", value]);
        assert_eq!(exit_code(&output), 1, "value {value:?}");
        assert!(
            stderr(&output).starts_with(message),
            "value {value:?}: {}",
            stderr(&output)
        );
        assert_eq!(stdout(&output), "");
    }
    let missing = crapper_in(root, &["--no-coverage", "--lines"]);
    assert_eq!(exit_code(&missing), 1);
    assert!(stderr(&missing).starts_with("--lines requires a value"));
}

// CR-26, AC-35
#[test]
fn cr_26_ac_35_help_lists_the_lines_option() {
    let output = crapper(&["--help"]);
    assert!(stdout(&output).contains("--lines <n,n,...>"));
}
