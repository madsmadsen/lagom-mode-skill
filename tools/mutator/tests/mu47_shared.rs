// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 shared rules 1 to 11: the guessed matching test, without a toolchain.
//!
//! A fake `cargo` in `PATH` logs each command and decides its exit code. The sample project
//! holds one Rust source file with a matching test file below `tests/`.

mod common;

use common::{Out, logged, project, run_env, snapshots, write};
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Instant;

const CARGO: &str = "[package]\nname = \"sample\"\nversion = \"0.1.0\"\nedition = \"2021\"\n";
const ONE: &str = "pub fn lt(a: i32, b: i32) -> bool {\n    a < b\n}\n";
const TWO: &str = "pub fn lt(a: i32, b: i32) -> bool {\n    a < b\n}\n\npub fn eq(a: i32, b: i32) -> bool {\n    a == b\n}\n";
const TEST: &str = "#[test]\nfn t() {}\n";
const ORIGINAL: &str = "grep -q 'a < b' src/foo.rs";
const ORIGINAL_TWO: &str = "grep -q 'a < b' src/foo.rs && grep -q 'a == b' src/foo.rs";

struct Fixture {
    dir: tempfile::TempDir,
    bin: tempfile::TempDir,
    scratch: tempfile::TempDir,
    log: PathBuf,
}

fn setup(source: &str, tests: &[(&str, &str)]) -> Fixture {
    let dir = project();
    write(dir.path(), "Cargo.toml", CARGO);
    write(dir.path(), "src/foo.rs", source);
    for (path, text) in tests {
        write(dir.path(), path, text);
    }
    let bin = tempfile::tempdir().expect("bin tempdir");
    let scratch = tempfile::tempdir().expect("scratch tempdir");
    let log = scratch.path().join("runs.log");
    Fixture {
        dir,
        bin,
        scratch,
        log,
    }
}

fn write_program(bin: &Path, name: &str, header: &str, body: &str) {
    let path = bin.join(name);
    let script = format!("{header}\n{body}\n");
    fs::write(&path, script).expect("write fake program");
    let mut permissions = fs::metadata(&path).expect("meta").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).expect("chmod fake program");
}

impl Fixture {
    fn fake_cargo(&self, body: &str) {
        write_program(self.bin.path(), "cargo", "#!/bin/sh", body);
    }

    fn run(&self, args: &[&str]) -> Out {
        let path = format!(
            "{}:{}",
            self.bin.path().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let log = self.log.display().to_string();
        let root = self.dir.path().display().to_string();
        let scratch = self.scratch.path().display().to_string();
        run_env(
            self.dir.path(),
            args,
            &[
                ("PATH", &path),
                ("MU47_LOG", &log),
                ("MU47_ROOT", &root),
                ("MU47_SCRATCH", &scratch),
            ],
        )
    }

    fn log_lines(&self) -> Vec<String> {
        logged(&self.log)
    }

    fn count(&self, text: &str) -> usize {
        self.log_lines().iter().filter(|line| line == &text).count()
    }
}

fn base_args<'a>(extra: &'a [&'a str]) -> Vec<&'a str> {
    let mut args: Vec<&'a str> = vec!["--no-coverage", "--max-workers", "1"];
    args.extend_from_slice(extra);
    args
}

fn count_phrase(haystack: &str, needle: &str) -> usize {
    haystack.matches(needle).count()
}

// R3: a guess that fails on the unchanged code is dropped, and the run passes with the
// outcomes of the full command.
#[test]
fn mu_47_shared_failing_guess_is_dropped() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    let body = r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  exit 1
fi
echo full >> "$MU47_LOG"
grep -q 'a < b' src/foo.rs"#;
    fx.fake_cargo(body);
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line.starts_with("KILLED") && line.contains("src/foo.rs:2 < -> <=")),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(
        count_phrase(&out.stderr, "Matching test dropped:"),
        1,
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line.starts_with("Matching test dropped: exit code 1")),
        "stderr:\n{}",
        out.stderr
    );
    assert_eq!(fx.count("guess"), 1, "runs: {:?}", fx.log_lines());
    assert_eq!(fx.count("full"), 2, "runs: {:?}", fx.log_lines());
}

struct RunOutput {
    code: i32,
    stdout: String,
    snapshots: std::collections::BTreeMap<String, String>,
}

// R4: a guess that runs no test is dropped.
#[test]
fn mu_47_shared_guess_with_no_test_is_dropped() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  echo "nothing here"
  exit 0
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(
        count_phrase(&out.stderr, "Matching test dropped:"),
        1,
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line.starts_with("Matching test dropped:") && line.contains("no test")),
        "stderr:\n{}",
        out.stderr
    );
    assert_eq!(fx.count("guess"), 1);
    assert_eq!(fx.count("full"), 2);
}

// R5: a guess that passes once and fails the second time is dropped.
#[test]
fn mu_47_shared_second_guess_fails_is_dropped() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  if [ -e "$MU47_SCRATCH/second" ]; then
    exit 3
  fi
  : > "$MU47_SCRATCH/second"
  echo "running 1 test"
  exit 0
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(count_phrase(&out.stderr, "Matching test dropped:"), 1);
    assert!(
        out.stderr.contains("Matching test dropped: exit code 3"),
        "stderr:\n{}",
        out.stderr
    );
    assert_eq!(fx.count("guess"), 2, "runs: {:?}", fx.log_lines());
    assert_eq!(fx.count("full"), 2, "runs: {:?}", fx.log_lines());
}

// R12: a guess that passes twice and fails only after the full run left state is dropped.
#[test]
fn mu_47_shared_third_guess_fails_is_dropped() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  if [ -e "$MU47_SCRATCH/after-full" ]; then
    exit 3
  fi
  echo "running 1 test"
  exit 0
fi
echo full >> "$MU47_LOG"
: > "$MU47_SCRATCH/after-full"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line.starts_with("KILLED") && line.contains("src/foo.rs:2 < -> <=")),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(
        count_phrase(&out.stderr, "Matching test dropped:"),
        1,
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stderr.contains("Matching test dropped: exit code 3"),
        "stderr:\n{}",
        out.stderr
    );
    assert_eq!(fx.count("guess"), 3, "runs: {:?}", fx.log_lines());
    assert!(fx.count("full") >= 2, "runs: {:?}", fx.log_lines());
}

// R6, R51: a guess that breaks the full command is dropped by rule 5. New worker folders are
// made, the second baseline passes, and the outcomes are those of the full command.
#[test]
fn mu_47_shared_guess_that_breaks_full_is_dropped() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  : > "$PWD/break"
  echo "running 1 test"
  exit 0
fi
echo "full $PWD" >> "$MU47_LOG"
if [ -e "$PWD/break" ]; then
  exit 1
fi
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line.starts_with("KILLED") && line.contains("src/foo.rs:2 < -> <=")),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(
        count_phrase(&out.stderr, "Matching test dropped:"),
        1,
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line.starts_with("Matching test dropped:")
                && line.contains("full command failed")),
        "stderr:\n{}",
        out.stderr
    );
    let dirs: Vec<String> = fx
        .log_lines()
        .iter()
        .filter_map(|line| line.strip_prefix("full "))
        .map(str::to_owned)
        .collect();
    assert!(dirs.len() >= 3, "full runs: {:?}", fx.log_lines());
    assert_ne!(dirs[0], dirs[1], "new worker folders: {:?}", fx.log_lines());
    assert_eq!(
        dirs[1],
        dirs[2],
        "the mutants use the new folders: {:?}",
        fx.log_lines()
    );
    assert_eq!(fx.count("guess"), 2, "runs: {:?}", fx.log_lines());
}

// R7: a guessed run of a mutant that goes over the memory limit goes on to the full command.
#[test]
fn mu_47_shared_memory_kill_of_mutant_guess_goes_to_full() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    let grow = "s=$(head -c 10485760 /dev/zero | tr '\\0' a); i=0; while [ $i -lt 5 ]; do s=$s$s; i=$((i+1)); done";
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  if {ORIGINAL}; then
    echo "running 1 test"
    exit 0
  fi
  {grow}
  sleep 30
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#,
    ));
    let out = fx.run(&base_args(&["--max-memory-mb", "32"]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line.starts_with("KILLED") && line.contains("src/foo.rs:2 < -> <=")),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(fx.count("full"), 2, "runs: {:?}", fx.log_lines());
    assert_eq!(fx.count("guess"), 4, "runs: {:?}", fx.log_lines());
}

// R8, R43: `--fast-test-command` replaces the guess, and no guess line appears on stderr.
#[test]
fn mu_47_shared_user_fast_command_replaces_guess() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"echo full >> "$MU47_LOG"
if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  exit 1
fi
{ORIGINAL}"#
    ));
    let fast = format!(
        "echo fast >> '{}'; grep -q 'a < b' src/foo.rs",
        fx.log.display()
    );
    let out = fx.run(&base_args(&["--fast-test-command", &fast]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test first"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test dropped"),
        "stderr:\n{}",
        out.stderr
    );
    assert_eq!(fx.count("guess"), 0, "runs: {:?}", fx.log_lines());
    assert!(fx.count("fast") > 0, "runs: {:?}", fx.log_lines());
    assert!(
        !out.stderr.contains("Matching test killed"),
        "stderr:\n{}",
        out.stderr
    );
}

// R9, R56: two matching files give no guess, and the line names the reason.
#[test]
fn mu_47_shared_two_matching_files_give_no_guess() {
    let fx = setup(
        ONE,
        &[
            ("tests/foo.rs", TEST),
            ("tests/other.rs", TEST),
            ("other/tests/foo.rs", TEST),
        ],
    );
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  exit 1
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(
        out.stderr
            .lines()
            .find(|line| line.starts_with("No matching test first:"))
            .map(str::to_owned),
        Some("No matching test first: 2 matching test files".to_owned()),
        "stderr:\n{}",
        out.stderr
    );
    assert_eq!(fx.count("guess"), 0);
    assert_eq!(fx.count("full"), 2);
}

// R43, R58: without `--fast-test-command` mutator makes a guess, and the first stderr line names
// it.
#[test]
fn mu_47_shared_no_fast_command_makes_a_guess() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  echo "running 1 test"
  exit 0
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line == "Matching test first: cargo test --test foo"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test dropped"),
        "stderr:\n{}",
        out.stderr
    );
}

// R58: a refused command form prints `No matching test first:` with its reason.
#[test]
fn mu_47_shared_refused_command_prints_no_matching_reason() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"echo "full $*" >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&["--test-command", "cargo test --lib"]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    let line = out
        .stderr
        .lines()
        .find(|line| line.starts_with("No matching test first:"))
        .unwrap_or_else(|| panic!("stderr:\n{}", out.stderr));
    assert!(
        line.contains("--lib") || line.contains("test command"),
        "line: {line}"
    );
    assert!(
        !out.stderr.contains("Matching test first:"),
        "stderr:\n{}",
        out.stderr
    );
}

// R45, R48: the proof of one worker runs guess, guess, full, guess in that order.
#[test]
fn mu_47_shared_proof_order_one_worker() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo "guess $PWD" >> "$MU47_LOG"
  echo "running 1 test"
  exit 0
fi
echo "full $PWD" >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    let runs = fx.log_lines();
    let kinds: Vec<&str> = runs
        .iter()
        .take(4)
        .map(|line| line.split_whitespace().next().unwrap_or(""))
        .collect();
    assert_eq!(kinds, ["guess", "guess", "full", "guess"], "runs: {runs:?}");
    let dirs: Vec<&str> = runs
        .iter()
        .take(4)
        .filter_map(|l| l.split_whitespace().nth(1))
        .collect();
    assert!(dirs.iter().all(|dir| *dir == dirs[0]), "runs: {runs:?}");
}

// R45, R48: with several workers each worker runs the proof at the same time, in the same order.
#[test]
fn mu_47_shared_proof_runs_at_the_same_time_in_several_workers() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    if cores < 4 {
        eprintln!("SKIP: needs 4 cores");
        return;
    }
    let fx = setup(TWO, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  if {ORIGINAL_TWO}; then
    worker=$(basename "$PWD")
    echo "guess proof-$worker" >> "$MU47_LOG"
    : > "$MU47_SCRATCH/entered-$worker"
    n=0
    while [ "$(ls "$MU47_SCRATCH"/entered-* 2>/dev/null | wc -l)" -lt 2 ] && [ "$n" -lt 100 ]; do
      sleep 0.05
      n=$((n+1))
    done
    [ "$(ls "$MU47_SCRATCH"/entered-* 2>/dev/null | wc -l)" -ge 2 ] || exit 1
    echo "running 1 test"
    exit 0
  fi
  echo "guess mutant" >> "$MU47_LOG"
  echo "running 1 test"
  exit 0
fi
if {ORIGINAL_TWO}; then
  echo "full proof-$PWD" >> "$MU47_LOG"
else
  echo "full mutant-$PWD" >> "$MU47_LOG"
fi
{ORIGINAL_TWO}"#
    ));
    let out = fx.run(&base_args(&["--max-workers", "2"]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test dropped"),
        "stderr:\n{}",
        out.stderr
    );
    let runs = fx.log_lines();
    let workers: Vec<&str> = runs
        .iter()
        .filter_map(|line| line.strip_prefix("guess proof-"))
        .collect();
    assert!(!workers.is_empty(), "runs: {runs:?}");
    let first = workers[0];
    let proof_guess = runs
        .iter()
        .filter(|line| line.as_str() == format!("guess proof-{first}"))
        .count();
    let proof_full = runs
        .iter()
        .filter(|line| line.starts_with("full proof-") && line.ends_with(first))
        .count();
    assert_eq!(proof_guess, 3, "one worker proof guesses: {runs:?}");
    assert_eq!(proof_full, 1, "one worker proof full: {runs:?}");
    assert_eq!(
        workers.iter().filter(|w| **w == first).count(),
        3,
        "runs: {runs:?}"
    );
}

// R52: with several workers the guessed proof runs use the timeout of the root baseline.
#[test]
fn mu_47_shared_several_workers_proof_uses_root_timeout() {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    if cores < 4 {
        eprintln!("SKIP: needs 4 cores");
        return;
    }
    let fx = setup(TWO, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo "guess $PWD" >> "$MU47_LOG"
  sleep 30
fi
echo "full $PWD" >> "$MU47_LOG"
if [ "$PWD" = "$MU47_ROOT" ]; then
  sleep 1
  exit 0
fi
{ORIGINAL_TWO}"#
    ));
    let started = Instant::now();
    let out = fx.run(&base_args(&["--max-workers", "2", "--timeout-factor", "1"]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(
        count_phrase(&out.stderr, "Matching test dropped:"),
        1,
        "stderr:\n{}",
        out.stderr
    );
    assert!(out.stderr.contains("timed out"), "stderr:\n{}", out.stderr);
    assert!(
        started.elapsed().as_secs() < 15,
        "the proof timeout did not kill the guess"
    );
}

// R49: a guessed proof run that goes over the memory limit drops the guess with one notice.
#[test]
fn mu_47_shared_guess_over_memory_limit_is_dropped() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    let grow = "s=$(head -c 10485760 /dev/zero | tr '\\0' a); i=0; while [ $i -lt 5 ]; do s=$s$s; i=$((i+1)); done";
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  {grow}
  sleep 30
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&["--max-memory-mb", "32"]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(
        count_phrase(&out.stderr, "Matching test dropped:"),
        1,
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line.starts_with("Matching test dropped:") && line.contains("memory limit")),
        "stderr:\n{}",
        out.stderr
    );
}

// R49: a guessed proof run whose output cannot be read drops the guess with one notice.
#[test]
fn mu_47_shared_guess_output_unreadable_is_dropped() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  echo "running many tests"
  exit 0
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(count_phrase(&out.stderr, "Matching test dropped:"), 1);
    assert!(
        out.stderr.contains("could not be read"),
        "stderr:\n{}",
        out.stderr
    );
}

// R51: when the second baseline fails too, the run exits 2.
#[test]
fn mu_47_shared_guess_breaks_second_baseline_exits_two() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  : > "$MU47_SCRATCH/break"
  echo "running 1 test"
  exit 0
fi
echo full >> "$MU47_LOG"
if [ -e "$MU47_SCRATCH/break" ]; then
  exit 1
fi
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 2,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .contains("Baseline failed for src/foo.rs in worker 0: cargo test"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line.starts_with("Matching test dropped:")
                && line.contains("full command failed")),
        "stderr:\n{}",
        out.stderr
    );
    assert!(!out.stdout.contains("KILLED"), "stdout:\n{}", out.stdout);
    assert_eq!(
        out.stderr.lines().last(),
        Some("Matching test killed 0 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}

// R53: with one worker the proof runs have no timeout, so a slow guessed run is not killed.
#[test]
fn mu_47_shared_one_worker_proof_has_no_timeout() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  if {ORIGINAL}; then
    if [ ! -e "$MU47_SCRATCH/slow" ]; then
      : > "$MU47_SCRATCH/slow"
      sleep 2.5
    fi
  fi
  echo "running 1 test"
  exit 0
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&["--timeout-factor", "1"]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test dropped"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stdout.lines().any(|line| line.starts_with("KILLED")),
        "stdout:\n{}",
        out.stdout
    );
}

// R54: a guessed mutant run that times out gets the second run of MU-21.
#[test]
fn mu_47_shared_timed_out_guessed_mutant_gets_second_run() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  if {ORIGINAL}; then
    echo "running 1 test"
    exit 0
  fi
  echo mutant-guess >> "$MU47_LOG"
  if [ ! -e "$MU47_SCRATCH/count" ]; then
    : > "$MU47_SCRATCH/count"
    sleep 30
  fi
  echo "running 1 test"
  exit 1
fi
echo full >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&["--timeout-factor", "1"]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stdout
            .lines()
            .any(|line| line.starts_with("KILLED") && line.contains("src/foo.rs:2 < -> <=")),
        "stdout:\n{}",
        out.stdout
    );
    assert_eq!(fx.count("mutant-guess"), 2, "runs: {:?}", fx.log_lines());
    assert_eq!(fx.count("full"), 1, "runs: {:?}", fx.log_lines());
}

// R10: with one worker the mutant timeout is not shorter than the first guessed run plus the
// full run, multiplied by the timeout factor. This case keeps the guess.
#[test]
fn mu_47_shared_one_worker_timeout_kept() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  if {ORIGINAL}; then
    if [ ! -e "$MU47_SCRATCH/first" ]; then
      : > "$MU47_SCRATCH/first"
      echo "running 1 test"
      sleep 1
      exit 0
    fi
    echo "running 1 test"
    exit 0
  fi
  echo slow-guess-start >> "$MU47_LOG"
  sleep 2.5
  echo slow-guess-end >> "$MU47_LOG"
  echo "running 1 test"
  exit 0
fi
if {ORIGINAL}; then
  if [ ! -e "$MU47_SCRATCH/full" ]; then
    : > "$MU47_SCRATCH/full"
    sleep 0.5
  fi
  exit 0
fi
exit 0"#
    ));
    let out = fx.run(&base_args(&["--timeout-factor", "2"]));
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(
        fx.count("slow-guess-start"),
        1,
        "runs: {:?}",
        fx.log_lines()
    );
    assert_eq!(fx.count("slow-guess-end"), 1, "runs: {:?}", fx.log_lines());
}

// R10: the same timeout holds when rule 4 drops the guess.
#[test]
fn mu_47_shared_one_worker_timeout_dropped() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  if [ ! -e "$MU47_SCRATCH/first" ]; then
    : > "$MU47_SCRATCH/first"
    echo "running 1 test"
    sleep 1
    exit 1
  fi
  echo "running 1 test"
  exit 0
fi
if {ORIGINAL}; then
  if [ ! -e "$MU47_SCRATCH/full" ]; then
    : > "$MU47_SCRATCH/full"
    sleep 0.5
  fi
  exit 0
fi
echo slow-full-start >> "$MU47_LOG"
sleep 2.5
echo slow-full-end >> "$MU47_LOG"
exit 0"#
    ));
    let out = fx.run(&base_args(&["--timeout-factor", "2"]));
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(
        count_phrase(&out.stderr, "Matching test dropped:"),
        1,
        "stderr:\n{}",
        out.stderr
    );
    assert_eq!(fx.count("slow-full-start"), 1, "runs: {:?}", fx.log_lines());
    assert_eq!(fx.count("slow-full-end"), 1, "runs: {:?}", fx.log_lines());
}

// R11: stdout, exit code and snapshot are the same with and without the guess.
struct Compare {
    with: RunOutput,
    without: RunOutput,
}

fn compare_guess_off() -> Compare {
    let script = r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  echo "running 1 test"
  if grep -q 'a <= b' src/foo.rs; then
    exit 1
  fi
  exit 0
fi
echo full >> "$MU47_LOG"
grep -q 'a < b' src/foo.rs && grep -q 'a == b' src/foo.rs"#;
    let with_fx = setup(TWO, &[("tests/foo.rs", TEST)]);
    with_fx.fake_cargo(script);
    let with = with_fx.run(&base_args(&[]));
    let without_fx = setup(TWO, &[("tests/foo.rs", TEST)]);
    without_fx.fake_cargo(script);
    let without = without_fx.run(&base_args(&["--fast-test-command", "true"]));
    assert_eq!(
        with.code, 0,
        "with stdout:\n{}\nstderr:\n{}",
        with.stdout, with.stderr
    );
    assert_eq!(
        without.code, 0,
        "without stdout:\n{}\nstderr:\n{}",
        without.stdout, without.stderr
    );
    let with_tex = RunOutput {
        code: with.code,
        stdout: with.stdout,
        snapshots: snapshots(with_fx.dir.path()),
    };
    let without_tex = RunOutput {
        code: without.code,
        stdout: without.stdout,
        snapshots: snapshots(without_fx.dir.path()),
    };
    Compare {
        with: with_tex,
        without: without_tex,
    }
}

#[test]
fn mu_47_shared_same_stdout() {
    let compare = compare_guess_off();
    assert_eq!(compare.with.stdout, compare.without.stdout);
}

#[test]
fn mu_47_shared_same_exit_code() {
    let compare = compare_guess_off();
    assert_eq!(compare.with.code, compare.without.code);
}

#[test]
fn mu_47_shared_same_snapshot() {
    let compare = compare_guess_off();
    assert_eq!(compare.with.snapshots, compare.without.snapshots);
}

// R56: a sample with no matching test file makes no guess and runs the full command.
#[test]
fn mu_47_shared_no_matching_file_gives_no_guess() {
    let fx = setup(ONE, &[]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo guess >> "$MU47_LOG"
  exit 1
fi
echo "full $*" >> "$MU47_LOG"
{ORIGINAL}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test first"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("No matching test first"),
        "stderr:\n{}",
        out.stderr
    );
    assert_eq!(fx.log_lines().len(), 2, "runs: {:?}", fx.log_lines());
}

// R58: the last stderr line gives the number of mutants that the guess killed.
#[test]
fn mu_47_shared_last_line_counts_guess_kills() {
    let fx = setup(TWO, &[("tests/foo.rs", TEST)]);
    fx.fake_cargo(&format!(
        r#"if [ "$2" = "--test" ]; then
  echo "running 1 test"
  if grep -q 'a < b' src/foo.rs; then
    exit 0
  fi
  exit 1
fi
echo full >> "$MU47_LOG"
{ORIGINAL_TWO}"#
    ));
    let out = fx.run(&base_args(&[]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert_eq!(
        count_phrase(&out.stdout, "KILLED"),
        2,
        "stdout:\n{}",
        out.stdout
    );
    let last = out.stderr.lines().last().unwrap_or("");
    assert_eq!(
        last, "Matching test killed 1 mutants.",
        "stderr:\n{}",
        out.stderr
    );
}

// R41: a command that is not `cargo test` gives no guess when a matching test exists.
#[test]
fn mu_47_shared_foreign_command_prints_no_matching_reason() {
    let fx = setup(ONE, &[("tests/foo.rs", TEST)]);
    write(
        fx.dir.path(),
        "check.sh",
        "#!/bin/sh\ngrep -q 'a < b' src/foo.rs\n",
    );
    let out = fx.run(&base_args(&["--test-command", "sh check.sh"]));
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    assert!(
        out.stderr
            .lines()
            .any(|line| line == "No matching test first: the test command is not cargo test"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        out.stdout.lines().any(|line| line.starts_with("KILLED")),
        "stdout:\n{}",
        out.stdout
    );
}

mod mu_47_rust_shared {
    use super::*;

    // R47: the guessed command runs in the same folder as the full command. The source is in a
    // package below the project root.
    #[test]
    fn mu_47_shared_guess_runs_in_the_command_folder() {
        let dir = project();
        write(dir.path(), "pkg/Cargo.toml", CARGO);
        write(dir.path(), "pkg/src/foo.rs", ONE);
        write(dir.path(), "pkg/tests/foo.rs", TEST);
        let bin = tempfile::tempdir().expect("bin");
        let scratch = tempfile::tempdir().expect("scratch");
        let log = scratch.path().join("runs.log");
        let path = bin.path().join("cargo");
        let script = format!(
            "#!/bin/sh\nif [ \"$2\" = \"--test\" ]; then\n  echo \"guess $PWD\" >> '{}'\n  echo \"running 1 test\"\n  exit 0\nfi\necho \"full $PWD\" >> '{}'\n{}\n",
            log.display(),
            log.display(),
            ORIGINAL
        );
        fs::write(&path, script).expect("write");
        let mut permissions = fs::metadata(&path).expect("meta").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&path, permissions).expect("chmod");
        let env_path = format!(
            "{}:{}",
            bin.path().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let out = run_env(
            dir.path(),
            &["--no-coverage", "--max-workers", "1"],
            &[("PATH", &env_path)],
        );
        assert_eq!(
            out.code, 0,
            "stdout:\n{}\nstderr:\n{}",
            out.stdout, out.stderr
        );
        let runs = logged(&log);
        assert!(!runs.is_empty(), "runs: {runs:?}");
        let folders: Vec<&str> = runs
            .iter()
            .filter_map(|line| line.split_whitespace().nth(1))
            .collect();
        assert!(
            folders.iter().all(|folder| folder.ends_with("/pkg")),
            "runs: {runs:?}"
        );
        assert!(
            folders.windows(2).all(|pair| pair[0] == pair[1]),
            "runs: {runs:?}"
        );
    }
}

mod mu_47_python_shared {
    use super::*;
    use common::{logged, project, run_env, write};

    const PY_SOURCE: &str =
        "def lt(a, b):\n    return a < b\n\n\ndef eq(a, b):\n    return a == b\n";
    const PY_TEST: &str = "def test_lt():\n    pass\n";

    struct PyFixture {
        dir: tempfile::TempDir,
        bin: tempfile::TempDir,
        log: PathBuf,
    }

    fn py_setup() -> PyFixture {
        let dir = project();
        write(dir.path(), "pytest.ini", "[pytest]\n");
        write(dir.path(), "pkg/foo.py", PY_SOURCE);
        write(dir.path(), "pkg/test_foo.py", PY_TEST);
        write(
            dir.path(),
            "tests/test_other.py",
            "def test_other():\n    pass\n",
        );
        let bin = tempfile::tempdir().expect("bin");
        let log = bin.path().join("runs.log");
        PyFixture { dir, bin, log }
    }

    impl PyFixture {
        fn fake_python3(&self, full_collect: &str) {
            self.fake_python3_script(&format!(
                r#"case " $* " in
  *" --collect-only "*)
    case " $* " in
      *" -x "*) echo "pkg/test_foo.py::test_lt" ;;
      *)
{full_collect}
        ;;
    esac
    exit 0
    ;;
esac
if [ "$2" = "pytest" ] && [ "$3" = "-x" ]; then
  echo "1 passed in 0.01s"
else
  echo "2 passed in 0.01s"
fi
if grep -q -e 'a <= b' -e 'a != b' pkg/foo.py 2>/dev/null; then
  exit 1
fi
exit 0"#
            ));
        }

        fn fake_python3_script(&self, body: &str) {
            let log = self.log.display();
            let header = format!("#!/bin/sh\necho \"$PWD|$*\" >> '{log}'");
            write_program(self.bin.path(), "python3", &header, body);
        }

        fn run(&self, workers: &str) -> Out {
            let path = format!(
                "{}:{}",
                self.bin.path().display(),
                std::env::var("PATH").unwrap_or_default()
            );
            run_env(
                self.dir.path(),
                &[
                    "--no-coverage",
                    "--mutate-all",
                    "--max-workers",
                    workers,
                    "pkg/foo.py",
                ],
                &[("PATH", &path)],
            )
        }

        fn runs(&self) -> Vec<String> {
            logged(&self.log)
        }

        fn matching(&self, needle: &str) -> Vec<String> {
            self.runs()
                .into_iter()
                .filter(|line| {
                    let args = line.split_once('|').map(|(_, args)| args).unwrap_or("");
                    args.contains(needle)
                })
                .collect()
        }
    }

    // R44, R75: the collection check runs the full and guessed commands with
    // `--collect-only --verbosity=-1` in the worker, once each, and drops a guess that
    // collects a test outside the full list.
    #[test]
    fn mu_47_shared_python_collection_check_drops_guess() {
        let fx = py_setup();
        fx.fake_python3(r#"        echo "tests/test_other.py::test_other""#);
        let out = fx.run("1");
        assert_eq!(
            out.code, 0,
            "stdout:\n{}\nstderr:\n{}",
            out.stdout, out.stderr
        );
        assert!(
            out.stderr
                .lines()
                .any(|line| line == "Matching test first: python3 -m pytest -x pkg/test_foo.py"),
            "stderr:\n{}",
            out.stderr
        );
        assert!(
            out.stderr.lines().any(|line| line
                == "Matching test dropped: the guessed command collects a test that the full command leaves out"),
            "stderr:\n{}",
            out.stderr
        );
        assert!(
            out.stderr
                .lines()
                .last()
                .is_some_and(|line| line == "Matching test killed 0 mutants."),
            "stderr:\n{}",
            out.stderr
        );
        let collects = fx.matching("--collect-only");
        assert_eq!(collects.len(), 2, "runs: {:?}", fx.runs());
        assert_eq!(
            collects
                .iter()
                .filter(|line| {
                    line.split_once('|')
                        .is_some_and(|(_, args)| args.contains("-x pkg/test_foo.py"))
                })
                .count(),
            1,
            "runs: {:?}",
            fx.runs()
        );
        assert!(
            collects
                .iter()
                .all(|line| line.contains("mutation-workers")),
            "runs: {:?}",
            fx.runs()
        );
        assert!(
            collects.iter().all(|line| line
                .split_once('|')
                .is_some_and(|(_, args)| { args.ends_with("--collect-only --verbosity=-1") })),
            "runs: {:?}",
            fx.runs()
        );
        assert_eq!(
            fx.matching("-x pkg/test_foo.py")
                .iter()
                .filter(|line| !line.contains("--collect-only"))
                .count(),
            0,
            "runs: {:?}",
            fx.runs()
        );
        assert!(
            fx.matching("pytest")
                .iter()
                .filter(|line| !line.contains("--collect-only"))
                .count()
                >= 2,
            "runs: {:?}",
            fx.runs()
        );
    }

    // R44, R75: a passing collection check keeps the guess and the guess kills the mutant.
    #[test]
    fn mu_47_shared_python_collection_check_passes() {
        let fx = py_setup();
        fx.fake_python3(
            "        echo \"pkg/test_foo.py::test_lt\"\n        echo \"tests/test_other.py::test_other\"",
        );
        let out = fx.run("2");
        assert_eq!(
            out.code, 0,
            "stdout:\n{}\nstderr:\n{}",
            out.stdout, out.stderr
        );
        assert!(
            !out.stderr.contains("Matching test dropped"),
            "stderr:\n{}",
            out.stderr
        );
        assert!(
            out.stdout
                .lines()
                .any(|line| line.starts_with("KILLED") && line.contains("pkg/foo.py:2")),
            "stdout:\n{}",
            out.stdout
        );
        assert!(
            out.stdout
                .lines()
                .any(|line| line.starts_with("KILLED") && line.contains("pkg/foo.py:6")),
            "stdout:\n{}",
            out.stdout
        );
        assert!(
            out.stderr
                .lines()
                .last()
                .is_some_and(|line| line == "Matching test killed 2 mutants."),
            "stderr:\n{}",
            out.stderr
        );
        assert_eq!(
            fx.matching("--collect-only").len(),
            2,
            "runs: {:?}",
            fx.runs()
        );
        assert_eq!(
            fx.matching("-x pkg/test_foo.py")
                .iter()
                .filter(|line| !line.contains("--collect-only"))
                .count(),
            8,
            "runs: {:?}",
            fx.runs()
        );
        assert!(
            fx.matching("-m pytest")
                .iter()
                .filter(|line| {
                    !line.contains("--collect-only") && !line.contains("-x pkg/test_foo.py")
                })
                .count()
                >= 2,
            "runs: {:?}",
            fx.runs()
        );
    }

    // R46: a guessed mutant run that exits with code 5 ran no test, and the full command
    // decides the mutant.
    #[test]
    fn mu_47_shared_python_no_test_exit_goes_to_full() {
        let fx = py_setup();
        fx.fake_python3_script(
            r#"case " $* " in
  *" --collect-only "*)
    case " $* " in
      *" -x "*) echo "pkg/test_foo.py::test_lt" ;;
      *) echo "pkg/test_foo.py::test_lt"; echo "tests/test_other.py::test_other" ;;
    esac
    exit 0
    ;;
esac
if [ "$2" = "pytest" ] && [ "$3" = "-x" ]; then
  if grep -q 'a <= b' pkg/foo.py 2>/dev/null; then
    echo "no tests ran in 0.01s"
    exit 5
  fi
  echo "1 passed in 0.01s"
  exit 0
fi
if grep -q 'a != b' pkg/foo.py 2>/dev/null; then
  echo "1 failed in 0.01s"
  exit 1
fi
echo "2 passed in 0.01s"
exit 0"#,
        );
        let out = fx.run("1");
        assert_eq!(
            out.code, 3,
            "stdout:\n{}\nstderr:\n{}",
            out.stdout, out.stderr
        );
        assert!(
            out.stdout
                .lines()
                .any(|line| line == "SURVIVED  pkg/foo.py:2 < -> <="),
            "stdout:\n{}",
            out.stdout
        );
        assert!(
            out.stdout
                .lines()
                .any(|line| line == "KILLED    pkg/foo.py:6 == -> !="),
            "stdout:\n{}",
            out.stdout
        );
        assert!(
            out.stderr
                .lines()
                .last()
                .is_some_and(|line| line == "Matching test killed 0 mutants."),
            "stderr:\n{}",
            out.stderr
        );
    }
}
