// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 real Go checks (AC-45). These tests need `go` and are ignored by a plain `cargo test`.

mod common;

use common::{Out, project, run_env};
use std::fs;
use std::path::Path;
use std::process::Command;

const FOO_TEST: &str = "package pkg\n\nimport \"testing\"\n\nfunc TestLt(t *testing.T) {\n\tif !Lt(1, 2) {\n\t\tt.Fatal(\"lt\")\n\t}\n\tif Lt(1, 1) {\n\t\tt.Fatal(\"lt equal\")\n\t}\n}\n";

struct Sample {
    dir: tempfile::TempDir,
    cache: tempfile::TempDir,
}

fn sample(fixture: &str) -> Sample {
    let dir = project();
    let cache = tempfile::tempdir().expect("go cache tempdir");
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
    assert!(copied.success(), "could not copy fixture {fixture}");
    Sample { dir, cache }
}

fn go_run(dir: &Path, args: &[&str], cache: &Path) -> Out {
    let build = cache.join("build");
    let path = cache.join("path");
    let modules = cache.join("modules");
    for folder in [&build, &path, &modules] {
        fs::create_dir_all(folder).expect("create go cache folder");
    }
    let build = build.to_string_lossy().into_owned();
    let path = path.to_string_lossy().into_owned();
    let modules = modules.to_string_lossy().into_owned();
    run_env(
        dir,
        args,
        &[
            ("GOCACHE", &build),
            ("GOPATH", &path),
            ("GOMODCACHE", &modules),
            ("GOFLAGS", ""),
            ("GOTELEMETRY", "off"),
        ],
    )
}

fn mutate(sample: &Sample) -> Out {
    go_run(
        sample.dir.path(),
        &[
            "--no-coverage",
            "--mutate-all",
            "--max-workers",
            "1",
            "pkg/foo.go",
        ],
        sample.cache.path(),
    )
}

fn guess_line(out: &Out) -> &str {
    out.stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "))
        .unwrap_or_else(|| panic!("no guess line:\n{}", out.stderr))
}

// MU-47 real Go: the matching test kills one mutant, and another test kills the second one.
// Both are KILLED, stderr names the guessed command, and it says that the guess killed one
// mutant.
#[test]
#[ignore]
fn mu_47_real_go_go_both_mutants_killed() {
    let sample = sample("go");
    let out = mutate(&sample);
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    pkg/foo.go:4 < -> <=",
        "KILLED    pkg/foo.go:8 == -> !=",
    ] {
        assert!(
            out.stdout.lines().any(|line| line == wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert_eq!(
        guess_line(&out),
        "Matching test first: go test -count=1 ./pkg -run '^(TestLt)$'",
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

// MU-47 real Go: the matching test file has no top level Test function, so the full command
// leaves it out and the guess is refused. The same sample with a Test function put back gets a
// guess and kills the mutant.
#[test]
#[ignore]
fn mu_47_real_go_go_left_out_test() {
    let sample = sample("go_left_out");
    let out = mutate(&sample);
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "SURVIVED  pkg/foo.go:4 < -> <=",
        "KILLED    pkg/foo.go:8 == -> !=",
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
            .any(|line| line
                == "No matching test first: the test file has no top level Test function"),
        "stderr:\n{}",
        out.stderr
    );
    assert!(
        !out.stderr.contains("Matching test first:"),
        "stderr:\n{}",
        out.stderr
    );
    fs::write(sample.dir.path().join("pkg/foo_test.go"), FOO_TEST).expect("put the test back");
    let _ = fs::remove_dir_all(sample.dir.path().join(".metrics"));
    let with_guess = mutate(&sample);
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    assert_eq!(
        guess_line(&with_guess),
        "Matching test first: go test -count=1 ./pkg -run '^(TestLt)$'",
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
