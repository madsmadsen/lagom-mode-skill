// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 real Rust checks (AC-45). These tests need a Rust toolchain and are ignored by a plain
//! `cargo test`.

mod common;

use common::{project, run};
use std::path::Path;
use std::process::Command;

fn sample() -> tempfile::TempDir {
    let dir = project();
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mu47")
        .join("rust");
    let copied = Command::new("cp")
        .arg("-R")
        .arg(from.join("."))
        .arg(dir.path())
        .status()
        .expect("spawn cp");
    assert!(copied.success(), "could not copy the Rust fixture");
    dir
}

// MU-47 real Rust: the matching test kills one mutant, and another test kills the second one.
// Both are KILLED, stderr names the guessed command, and it says the guess killed one mutant.
#[test]
#[ignore]
fn mu_47_real_rust_cargo_both_mutants_killed() {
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
fn mu_47_real_rust_cargo_left_out_test_is_refused() {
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
