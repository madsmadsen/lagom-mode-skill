// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 real Clojure checks (AC-45). These tests need `clj` with a JDK and network access for
//! the first dependency download, and are ignored by a plain `cargo test`.

mod common;

use common::{Out, project, run_env};
use std::env;
use std::fs;
use std::path::Path;
use std::process::Command;

const SPECLJ_GUESS: &str =
    "Matching test first: clj -M:spec --tag '~no-mutate' spec/a/foo_spec.clj";
const COGNITECT_GUESS: &str = "Matching test first: clj -M:test -n a.foo-test";
const DROPPED: &str = "Matching test dropped: the guessed command ran no test";
const FOO_SPEC: &str = "(ns a.foo-spec\n  (:require [speclj.core :refer :all]\n            [a.foo :as foo]))\n\n(describe \"foo\"\n  (it \"lt\"\n    (should (foo/lt 1 2))\n    (should-not (foo/lt 1 1))))\n";
const FOO_TEST: &str = "(ns a.foo-test\n  (:require [clojure.test :refer :all]\n            [a.foo :as foo]))\n\n(deftest lt-test\n  (is (foo/lt 1 2))\n  (is (not (foo/lt 1 1))))\n";

fn sample(fixture: &str) -> tempfile::TempDir {
    let dir = project();
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mu47")
        .join(fixture);
    let copied = Command::new("cp")
        .arg("-R")
        .arg(from.join("."))
        .arg(dir.path())
        .status()
        .expect("spawn cp");
    assert!(copied.success(), "could not copy the {fixture} fixture");
    dir
}

/// Homebrew's openjdk is keg-only, so macOS `/usr/bin/java` cannot find it without
/// `JAVA_HOME`. The clojure launcher honors `JAVA_CMD`.
fn java_env() -> Vec<(&'static str, &'static str)> {
    const HOMEBREW_JAVA: &str = "/opt/homebrew/opt/openjdk/bin/java";
    if env::var_os("JAVA_HOME").is_none() && Path::new(HOMEBREW_JAVA).is_file() {
        vec![("JAVA_CMD", HOMEBREW_JAVA)]
    } else {
        vec![]
    }
}

fn mutate(dir: &Path) -> Out {
    run_env(
        dir,
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "src/a/foo.clj",
        ],
        &java_env(),
    )
}

fn guess_line(out: &Out) -> &str {
    out.stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "))
        .unwrap_or_else(|| panic!("no guess line:\n{}", out.stderr))
}

fn has_line(text: &str, wanted: &str) -> bool {
    text.lines().any(|line| line == wanted)
}

// MU-47 real Speclj: the matching spec kills one mutant and another spec kills the second one.
// Both are KILLED, stderr names the guessed command, and it says that the guess killed one
// mutant.
#[test]
#[ignore]
fn mu_47_real_clojure_speclj_both_mutants_killed() {
    let dir = sample("clojure_speclj");
    let out = mutate(dir.path());
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    src/a/foo.clj:4 < -> <=",
        "KILLED    src/a/foo.clj:7 = -> not=",
    ] {
        assert!(
            has_line(&out.stdout, wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert_eq!(guess_line(&out), SPECLJ_GUESS, "stderr:\n{}", out.stderr);
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}

// MU-47 real Speclj: the tag of the default full command leaves out the matching spec, so the
// guess runs no test and is dropped. With the tag removed, the sample gets a guess and kills
// both mutants.
#[test]
#[ignore]
fn mu_47_real_clojure_speclj_left_out_test() {
    let dir = sample("clojure_speclj_left_out");
    let out = mutate(dir.path());
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "SURVIVED  src/a/foo.clj:4 < -> <=",
        "KILLED    src/a/foo.clj:7 = -> not=",
    ] {
        assert!(
            has_line(&out.stdout, wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert!(has_line(&out.stderr, DROPPED), "stderr:\n{}", out.stderr);
    let _ = fs::remove_dir_all(dir.path().join(".metrics"));
    fs::write(dir.path().join("spec/a/foo_spec.clj"), FOO_SPEC).expect("put the spec back");
    let with_guess = mutate(dir.path());
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    assert_eq!(
        guess_line(&with_guess),
        SPECLJ_GUESS,
        "stderr:\n{}",
        with_guess.stderr
    );
    assert!(
        with_guess
            .stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        with_guess.stderr
    );
}

// MU-47 real Cognitect: the matching test kills one mutant and another test kills the second
// one. Both are KILLED, stderr names the guessed command, and it says that the guess killed one
// mutant.
#[test]
#[ignore]
fn mu_47_real_clojure_cognitect_both_mutants_killed() {
    let dir = sample("clojure_cognitect");
    let out = mutate(dir.path());
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    src/a/foo.clj:4 < -> <=",
        "KILLED    src/a/foo.clj:7 = -> not=",
    ] {
        assert!(
            has_line(&out.stdout, wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert_eq!(guess_line(&out), COGNITECT_GUESS, "stderr:\n{}", out.stderr);
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}

// MU-47 real Cognitect: the namespace of the matching test does not end in `-test`, so the
// full command leaves it out and the guess runs no test. With the test put back, the sample
// gets a guess and kills both mutants.
#[test]
#[ignore]
fn mu_47_real_clojure_cognitect_left_out_test() {
    let dir = sample("clojure_cognitect_left_out");
    let out = mutate(dir.path());
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "SURVIVED  src/a/foo.clj:4 < -> <=",
        "KILLED    src/a/foo.clj:7 = -> not=",
    ] {
        assert!(
            has_line(&out.stdout, wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert!(has_line(&out.stderr, DROPPED), "stderr:\n{}", out.stderr);
    let _ = fs::remove_dir_all(dir.path().join(".metrics"));
    fs::write(dir.path().join("test/a/foo_test.clj"), FOO_TEST).expect("put the test back");
    let with_guess = mutate(dir.path());
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    assert_eq!(
        guess_line(&with_guess),
        COGNITECT_GUESS,
        "stderr:\n{}",
        with_guess.stderr
    );
    assert!(
        with_guess
            .stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        with_guess.stderr
    );
}

// MU-47 rule R1: a real-runner run with its tool missing fails and does not skip. With no `clj`
// on PATH, the baseline fails with exit code 2, as a real test does.
#[test]
fn mu_47_clojure_missing_tool_fails() {
    let dir = sample("clojure_speclj");
    let empty = tempfile::tempdir().expect("empty PATH dir");
    let path = empty.path().display().to_string();
    let out = run_env(
        dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "src/a/foo.clj",
        ],
        &[("PATH", path.as_str())],
    );
    assert_eq!(
        out.code, 2,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr.contains("Baseline failed for src/a/foo.clj"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(!out.stderr.contains("skipped"), "stderr:\n{}", out.stderr);
}
