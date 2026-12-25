// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 real C# checks (AC-45). These tests need `dotnet` and network access for NuGet, and
//! are ignored by a plain `cargo test`.

mod common;

use common::{Out, project, run_env};
use std::fs;
use std::path::Path;
use std::process::Command;

const FOO: &str = "src/Demo/Foo.cs";
const TEST_PROJECT: &str = "tests/Demo.Tests/Demo.Tests.csproj";
const GUESS_LINE: &str = "Matching test first: env DOTNET_CLI_UI_LANGUAGE=en dotnet test --filter 'FullyQualifiedName~Demo.FooTest.'";
const DROPPED: &str = "Matching test dropped: the guessed command ran no test";

struct Sample {
    dir: tempfile::TempDir,
    home: tempfile::TempDir,
}

fn sample() -> Sample {
    let dir = project();
    let home = tempfile::tempdir().expect("dotnet home tempdir");
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mu47")
        .join("csharp");
    let copied = Command::new("cp")
        .arg("-R")
        .arg(from.join("."))
        .arg(dir.path())
        .status()
        .expect("spawn cp");
    assert!(copied.success(), "could not copy the C# fixture");
    Sample { dir, home }
}

fn mutate(sample: &Sample) -> Out {
    let home = sample.home.path().display().to_string();
    run_env(
        sample.dir.path(),
        &["--no-coverage", "--mutate-all", "--max-workers", "1", FOO],
        &[
            ("DOTNET_CLI_HOME", home.as_str()),
            ("DOTNET_CLI_TELEMETRY_OPTOUT", "1"),
            ("DOTNET_SKIP_FIRST_TIME_EXPERIENCE", "1"),
            ("DOTNET_NOLOGO", "1"),
        ],
    )
}

fn guess_line(out: &Out) -> String {
    let found = out
        .stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "));
    found
        .unwrap_or_else(|| panic!("no guess line:\n{}", out.stderr))
        .to_owned()
}

fn has_line(text: &str, wanted: &str) -> bool {
    text.lines().any(|line| line == wanted)
}

fn add_compile_remove(sample: &Sample, relative: &str) {
    let path = sample.dir.path().join(TEST_PROJECT);
    let project = fs::read_to_string(&path).expect("read test project");
    let patched = project.replace(
        "</Project>",
        &format!(
            "  <ItemGroup>\n    <Compile Remove=\"{relative}\" />\n  </ItemGroup>\n</Project>"
        ),
    );
    assert_ne!(patched, project, "test project has no closing tag");
    fs::write(&path, patched).expect("write test project");
}

// MU-47 real dotnet: the matching test kills one mutant and another test kills the second one.
// Both are KILLED, stderr names the guessed command with DOTNET_CLI_UI_LANGUAGE=en, and it
// says that the guess killed one mutant.
#[test]
#[ignore]
fn mu_47_real_csharp_dotnet_both_mutants_killed() {
    let sample = sample();
    let out = mutate(&sample);
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    src/Demo/Foo.cs:7 < -> <=",
        "KILLED    src/Demo/Foo.cs:12 == -> !=",
    ] {
        assert!(
            has_line(&out.stdout, wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert_eq!(guess_line(&out), GUESS_LINE, "stderr:\n{}", out.stderr);
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}

// MU-47 real dotnet: the test project leaves out FooTest.cs, so the full command runs only
// OtherTest and the guess runs no test and is dropped. With FooTest.cs back, the sample gets a
// guess and kills the lt mutant.
#[test]
#[ignore]
fn mu_47_real_csharp_dotnet_left_out_test() {
    let sample = sample();
    add_compile_remove(&sample, "FooTest.cs");
    let out = mutate(&sample);
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "SURVIVED  src/Demo/Foo.cs:7 < -> <=",
        "KILLED    src/Demo/Foo.cs:12 == -> !=",
    ] {
        assert!(
            has_line(&out.stdout, wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert!(has_line(&out.stderr, DROPPED), "stderr:\n{}", out.stderr);
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 0 mutants."),
        "stderr:\n{}",
        out.stderr
    );

    let path = sample.dir.path().join(TEST_PROJECT);
    let project = fs::read_to_string(&path).expect("read test project");
    let restored = project.replace(
        "  <ItemGroup>\n    <Compile Remove=\"FooTest.cs\" />\n  </ItemGroup>\n",
        "",
    );
    assert_ne!(restored, project, "compile remove not found");
    fs::write(&path, restored).expect("restore test project");
    fs::remove_dir_all(sample.dir.path().join(".metrics")).expect("remove metrics");
    let with_guess = mutate(&sample);
    assert_eq!(
        with_guess.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        with_guess.stdout, with_guess.stderr
    );
    assert_eq!(
        guess_line(&with_guess),
        GUESS_LINE,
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

const OTHER_NAMESPACE_TEST: &str = r#"using NUnit.Framework;

namespace Demo.Other
{
    [TestFixture]
    public class FooTest
    {
        [Test, Explicit]
        public void Eq()
        {
            Assert.IsTrue(Foo.Eq(1, 1));
            Assert.IsFalse(Foo.Eq(1, 2));
        }
    }
}
"#;

// MU-47 real dotnet: two test classes have the same name in two namespaces. The full command
// leaves out the explicit test of Demo.Other.FooTest, which is in the test assembly, and the
// guess with the Demo.FooTest filter does not run it either, so eq survives. A wider filter
// would run the explicit test and kill eq.
#[test]
#[ignore]
fn mu_47_real_csharp_dotnet_same_class_name_in_two_namespaces() {
    let sample = sample();
    fs::remove_file(sample.dir.path().join("tests/Demo.Tests/OtherTest.cs"))
        .expect("remove OtherTest");
    fs::create_dir_all(sample.dir.path().join("tests/Demo.Tests/Other"))
        .expect("create Other folder");
    fs::write(
        sample.dir.path().join("tests/Demo.Tests/Other/Other.cs"),
        OTHER_NAMESPACE_TEST,
    )
    .expect("write other namespace test");
    let out = mutate(&sample);
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    src/Demo/Foo.cs:7 < -> <=",
        "SURVIVED  src/Demo/Foo.cs:12 == -> !=",
    ] {
        assert!(
            has_line(&out.stdout, wanted),
            "missing {wanted}:\n{}",
            out.stdout
        );
    }
    assert_eq!(guess_line(&out), GUESS_LINE, "stderr:\n{}", out.stderr);
    assert!(
        out.stderr
            .lines()
            .last()
            .is_some_and(|line| line == "Matching test killed 1 mutants."),
        "stderr:\n{}",
        out.stderr
    );
}
