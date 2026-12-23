// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 real TypeScript and JavaScript checks (AC-45). These tests need `node`, `npm` and
//! network access to install Vitest or Jest, and are ignored by a plain `cargo test`.

mod common;

use common::{Out, project, run_env};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn npm_cache() -> PathBuf {
    let path = PathBuf::from("/tmp/mu47-npm-cache");
    fs::create_dir_all(&path).expect("create npm cache");
    path
}

fn sample(fixture: &str) -> (tempfile::TempDir, PathBuf) {
    let dir = project();
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/mu47")
        .join(fixture);
    let status = Command::new("cp")
        .arg("-R")
        .arg(format!("{}/.", from.display()))
        .arg(dir.path())
        .status()
        .expect("copy fixture");
    assert!(status.success(), "copying fixture {fixture} failed");
    let cache = npm_cache();
    let installed = Command::new("npm")
        .args(["ci", "--no-audit", "--no-fund", "--cache"])
        .arg(&cache)
        .current_dir(dir.path())
        .status()
        .expect("run npm ci");
    assert!(installed.success(), "npm ci failed for {fixture}");
    (dir, cache)
}

fn mutate(dir: &Path, file: &str, cache: &Path) -> Out {
    run_env(
        dir,
        &["--no-coverage", "--mutate-all", "--max-workers", "1", file],
        &[("npm_config_cache", cache.to_str().expect("cache path"))],
    )
}

fn guess_line(out: &Out) -> &str {
    out.stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "))
        .unwrap_or_else(|| panic!("no guess line:\n{}", out.stderr))
}

fn assert_both_killed(out: &Out, file: &str, command: &str) {
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        format!("KILLED    {file}:2 < -> <="),
        format!("KILLED    {file}:6 == -> !="),
    ] {
        assert!(
            out.stdout.lines().any(|line| line == wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    let expected = format!("Matching test first: {command}");
    assert_eq!(guess_line(out), expected, "stderr:\n{}", out.stderr);
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}

const SCRIPT_REFUSAL: &str =
    "No matching test first: the test script is not vitest run, vitest --run, jest or node --test";

// MU-47 real Vitest: the matching test kills one mutant and another test kills the second one.
#[test]
#[ignore]
fn mu_47_real_typescript_vitest_both_mutants_killed() {
    let (dir, cache) = sample("typescript_vitest");
    let out = mutate(dir.path(), "pkg/foo.ts", &cache);
    assert_both_killed(&out, "pkg/foo.ts", "npm test -- pkg/foo.test.ts");
}

// MU-47 real Vitest: the full command leaves out the matching test, the guess is refused, and
// the same sample with the test put back in the script gets a guess.
#[test]
#[ignore]
fn mu_47_real_typescript_vitest_left_out_test() {
    let (dir, cache) = sample("typescript_vitest_left_out");
    let out = mutate(dir.path(), "pkg/foo.ts", &cache);
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr.lines().any(|line| line == SCRIPT_REFUSAL),
        "stderr:\n{}",
        out.stderr
    );
    let path = dir.path().join("package.json");
    let text = fs::read_to_string(&path).expect("read package.json");
    fs::write(
        &path,
        text.replace("vitest run tests/other.test.ts", "vitest run"),
    )
    .expect("write package.json");
    let _ = fs::remove_dir_all(dir.path().join(".metrics"));
    let with_guess = mutate(dir.path(), "pkg/foo.ts", &cache);
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    assert_eq!(
        guess_line(&with_guess),
        "Matching test first: npm test -- pkg/foo.test.ts",
        "stderr:\n{}",
        with_guess.stderr
    );
}

// MU-47 real Jest: the matching test kills one mutant and another test kills the second one.
#[test]
#[ignore]
fn mu_47_real_typescript_jest_both_mutants_killed() {
    let (dir, cache) = sample("typescript_jest");
    let out = mutate(dir.path(), "pkg/foo.js", &cache);
    assert_both_killed(&out, "pkg/foo.js", "npm test -- 'pkg/foo\\.test\\.js'");
}

// MU-47 real Jest: the full command leaves out the matching test, the guess is refused, and
// the same sample with the test put back in the script gets a guess.
#[test]
#[ignore]
fn mu_47_real_typescript_jest_left_out_test() {
    let (dir, cache) = sample("typescript_jest_left_out");
    let out = mutate(dir.path(), "pkg/foo.js", &cache);
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr.lines().any(|line| line == SCRIPT_REFUSAL),
        "stderr:\n{}",
        out.stderr
    );
    let path = dir.path().join("package.json");
    let text = fs::read_to_string(&path).expect("read package.json");
    fs::write(&path, text.replace("jest tests/other.test.js", "jest")).expect("write package.json");
    let _ = fs::remove_dir_all(dir.path().join(".metrics"));
    let with_guess = mutate(dir.path(), "pkg/foo.js", &cache);
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    assert_eq!(
        guess_line(&with_guess),
        "Matching test first: npm test -- 'pkg/foo\\.test\\.js'",
        "stderr:\n{}",
        with_guess.stderr
    );
}

// MU-47 real node --test: the matching test kills one mutant and another test kills the second.
#[test]
#[ignore]
fn mu_47_real_typescript_node_both_mutants_killed() {
    let (dir, cache) = sample("typescript_node");
    let out = mutate(dir.path(), "pkg/foo.js", &cache);
    assert_both_killed(&out, "pkg/foo.js", "npm test -- pkg/foo.test.js");
}

// MU-47 real node --test: a `.spec.` matching test is refused because the full command leaves
// it out, and the same sample with the test renamed to `.test.` gets a guess.
#[test]
#[ignore]
fn mu_47_real_typescript_node_left_out_test() {
    let (dir, cache) = sample("typescript_node_left_out");
    let out = mutate(dir.path(), "pkg/foo.js", &cache);
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr.lines().any(
            |line| line == "No matching test first: node --test does not run the matching test"
        ),
        "stderr:\n{}",
        out.stderr
    );
    fs::rename(
        dir.path().join("pkg/foo.spec.js"),
        dir.path().join("pkg/foo.test.js"),
    )
    .expect("rename test");
    let _ = fs::remove_dir_all(dir.path().join(".metrics"));
    let with_guess = mutate(dir.path(), "pkg/foo.js", &cache);
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    assert_eq!(
        guess_line(&with_guess),
        "Matching test first: npm test -- pkg/foo.test.js",
        "stderr:\n{}",
        with_guess.stderr
    );
}
