// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 real Rust checks (AC-45). These tests need a Rust toolchain and are ignored by a plain
//! `cargo test`.

mod common;

use common::{project, run, write};

const CARGO: &str = "[package]\nname = \"sample\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
const LIB: &str = "pub mod foo;\n";
const FOO: &str = "pub fn lt(a: i32, b: i32) -> bool {\n    a < b\n}\n\npub fn eq(a: i32, b: i32) -> bool {\n    a == b\n}\n";
const FOO_TEST: &str = "use sample::foo::lt;\n\n#[test]\nfn lt_works() {\n    assert!(lt(1, 2));\n    assert!(!lt(1, 1));\n}\n";
const OTHER_TEST: &str = "use sample::foo::eq;\n\n#[test]\nfn eq_works() {\n    assert!(eq(1, 1));\n    assert!(!eq(1, 2));\n}\n";

fn sample() -> tempfile::TempDir {
    let dir = project();
    write(dir.path(), "Cargo.toml", CARGO);
    write(dir.path(), "src/lib.rs", LIB);
    write(dir.path(), "src/foo.rs", FOO);
    write(dir.path(), "tests/foo.rs", FOO_TEST);
    write(dir.path(), "tests/other.rs", OTHER_TEST);
    dir
}

// MU-47 real Rust: the matching test kills one mutant, and another test kills the second one.
// Both are KILLED, stderr names the guessed command, and it says the guess killed one mutant.
#[test]
#[ignore]
fn mu_47_real_rust_both_mutants_killed() {
    let dir = sample();
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "src/foo.rs",
        ],
    );
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    src/foo.rs:2 < -> <=",
        "KILLED    src/foo.rs:6 == -> !=",
    ] {
        assert!(
            out.stdout.lines().any(|line| line == wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert!(
        out.stderr
            .lines()
            .any(|line| line == "Matching test first: cargo test --test foo"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}

// MU-47 real Rust: a full command that leaves out the matching test is refused, and the same
// sample with the default command gets a guess.
#[test]
#[ignore]
fn mu_47_real_rust_left_out_test_is_refused() {
    let dir = sample();
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--test-command",
            "cargo test --lib",
            "src/foo.rs",
        ],
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line.starts_with("No matching test first:") && line.contains("--lib")),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test first:"),
        "stderr:\n{}",
        out.stderr
    );
    let _ = std::fs::remove_dir_all(dir.path().join(".metrics"));
    let with_guess = run(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "--lines",
            "2",
            "src/foo.rs",
        ],
    );
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    assert!(
        with_guess
            .stderr
            .lines()
            .any(|line| line == "Matching test first: cargo test --test foo"),
        "stderr:\n{}",
        with_guess.stderr
    );
}
