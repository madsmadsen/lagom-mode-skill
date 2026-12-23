// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 real Python checks (AC-45). These tests need `python3` and network access to install
//! pytest into a virtual environment, and are ignored by a plain `cargo test`.

mod common;

use common::{project, run};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn copy_fixture(name: &str, to: &Path) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mu47")
        .join(name);
    copy_tree(&from, to);
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create dir");
    for entry in fs::read_dir(from).expect("read fixture dir") {
        let entry = entry.expect("dir entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy fixture file");
        }
    }
}

fn make_venv(dir: &Path, pytest: bool) -> PathBuf {
    let venv = dir.join(".venv");
    let status = Command::new("python3")
        .args(["-m", "venv"])
        .arg(&venv)
        .current_dir(dir)
        .status()
        .expect("make a virtual environment");
    assert!(status.success(), "python3 -m venv failed");
    let python = venv.join("bin").join("python");
    if pytest {
        let status = Command::new(&python)
            .args(["-m", "pip", "install", "-q", "pytest"])
            .current_dir(dir)
            .status()
            .expect("install pytest");
        assert!(status.success(), "pip install pytest failed");
    }
    python
}

fn sample(fixture: &str, pytest: bool) -> (tempfile::TempDir, PathBuf) {
    let dir = project();
    copy_fixture(fixture, dir.path());
    let python = make_venv(dir.path(), pytest);
    (dir, python)
}

fn base_args() -> [&'static str; 5] {
    [
        "--no-coverage",
        "--mutate-all",
        "--max-workers",
        "1",
        "pkg/foo.py",
    ]
}

fn assert_same_interpreter(line: &str, suffix: &str, python: &Path) {
    let prefix = line
        .strip_prefix("Matching test first: ")
        .unwrap_or_else(|| panic!("not a guess line: {line}"));
    let shown = prefix
        .strip_suffix(suffix)
        .unwrap_or_else(|| panic!("wrong guessed command: {line}"));
    assert_eq!(
        Path::new(shown).canonicalize().expect("shown interpreter"),
        python.canonicalize().expect("interpreted python"),
        "{line}"
    );
}

// MU-47 real pytest: the matching test kills one mutant and another test kills the second one.
// Both are KILLED, stderr names the guessed command with the virtual environment interpreter,
// and it says that the guess killed one mutant.
#[test]
#[ignore]
fn mu_47_real_python_pytest_both_mutants_killed() {
    let (dir, python) = sample("python_pytest", true);
    let out = run(dir.path(), &base_args());
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    pkg/foo.py:2 < -> <=",
        "KILLED    pkg/foo.py:6 == -> !=",
    ] {
        assert!(
            out.stdout.lines().any(|line| line == wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    let line = out
        .stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "))
        .unwrap_or_else(|| panic!("no guess line:\n{}", out.stderr));
    assert_same_interpreter(line, " -m pytest -x pkg/test_foo.py", &python);
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}

// MU-47 real pytest: a full command whose discovery leaves out the matching test is dropped by
// the collection check, and the same sample with the test put back gets a guess.
#[test]
#[ignore]
fn mu_47_real_python_pytest_left_out_test() {
    let (dir, python) = sample("python_pytest_left_out", true);
    let out = run(dir.path(), &base_args());
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr.lines().any(|line| line
            == "Matching test dropped: the guessed command collects a test that the full command leaves out"),
        "stderr:\n{}",
        out.stderr
    );
    let _ = fs::remove_dir_all(dir.path().join(".metrics"));
    fs::write(dir.path().join("pytest.ini"), "[pytest]\n").expect("put the test back");
    let with_guess = run(dir.path(), &base_args());
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    let line = with_guess
        .stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "))
        .unwrap_or_else(|| panic!("no guess line:\n{}", with_guess.stderr));
    assert_same_interpreter(line, " -m pytest -x pkg/test_foo.py", &python);
}

// MU-47 real unittest: the matching test kills one mutant and another test kills the second
// one. Both are KILLED, stderr names the guessed command with the virtual environment
// interpreter, and it says that the guess killed one mutant.
#[test]
#[ignore]
fn mu_47_real_python_unittest_both_mutants_killed() {
    let (dir, python) = sample("python_unittest", false);
    let out = run(dir.path(), &base_args());
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    pkg/foo.py:2 < -> <=",
        "KILLED    pkg/foo.py:6 == -> !=",
    ] {
        assert!(
            out.stdout.lines().any(|line| line == wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    let line = out
        .stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "))
        .unwrap_or_else(|| panic!("no guess line:\n{}", out.stderr));
    assert_same_interpreter(line, " -m unittest discover -p test_foo.py", &python);
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}

// MU-47 real unittest: a full command that leaves out the matching test is refused, and the
// same sample with the default command gets a guess.
#[test]
#[ignore]
fn mu_47_real_python_unittest_left_out_test() {
    let (dir, python) = sample("python_unittest", false);
    let command = format!("{} -m unittest discover -p test_other.py", python.display());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            &command,
            "pkg/foo.py",
        ],
    );
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line == "No matching test first: the command has -p or -k"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test first:"),
        "stderr:\n{}",
        out.stderr
    );
    let _ = fs::remove_dir_all(dir.path().join(".metrics"));
    let with_guess = run(dir.path(), &base_args());
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    let line = with_guess
        .stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "))
        .unwrap_or_else(|| panic!("no guess line:\n{}", with_guess.stderr));
    assert_same_interpreter(line, " -m unittest discover -p test_foo.py", &python);
}
