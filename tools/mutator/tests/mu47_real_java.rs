// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 real Maven checks (AC-45). These tests need `mvn` with a JDK and are ignored by a
//! plain `cargo test`.

mod common;

use common::{Out, project, run};
use std::fs;
use std::path::Path;
use std::process::Command;

const GUESS_LINE: &str = "Matching test first: mvn -q test -DexcludeTags=no-mutate -Dtest=com/example/FooTest -Dsurefire.failIfNoSpecifiedTests=false";
const DROPPED: &str =
    "Matching test dropped: the guessed command runs a test that the full command leaves out";
const FOO: &str = "src/main/java/com/example/Foo.java";
const POM_VERSION: &str = "        <version>3.2.5</version>\n";
const EXCLUDE_CONFIG: &str = "        <configuration>\n          <excludes>\n            <exclude>**/FooTest.java</exclude>\n          </excludes>\n        </configuration>\n";
const OTHER_EXCLUDE_CONFIG: &str = "        <configuration>\n          <excludes>\n            <exclude>**/org/other/FooTest.java</exclude>\n          </excludes>\n        </configuration>\n";
const TWO_METHOD_TEST: &str = r#"package com.example;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

public class FooTest {
    @Test
    public void lt() {
        assertTrue(Foo.lt(1, 2));
        assertFalse(Foo.lt(1, 1));
    }

    @Test
    public void eq() {
        assertTrue(Foo.eq(1, 1));
        assertFalse(Foo.eq(1, 2));
    }
}
"#;
const OTHER_PACKAGE_TEST: &str = r#"package org.other;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import com.example.Foo;
import org.junit.Test;

public class FooTest {
    @Test
    public void eq() {
        assertTrue(Foo.eq(1, 1));
        assertFalse(Foo.eq(1, 2));
    }
}
"#;
const METHOD_PROFILE: &str = r#"  <profiles>
    <profile>
      <id>leave-out-method</id>
      <activation>
        <property>
          <name>!test</name>
        </property>
      </activation>
      <build>
        <plugins>
          <plugin>
            <groupId>org.apache.maven.plugins</groupId>
            <artifactId>maven-surefire-plugin</artifactId>
            <configuration>
              <test>com/example/FooTest#lt</test>
            </configuration>
          </plugin>
        </plugins>
      </build>
    </profile>
  </profiles>
</project>
"#;

fn sample() -> tempfile::TempDir {
    let dir = project();
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("mu47")
        .join("java");
    let copied = Command::new("cp")
        .arg("-R")
        .arg(from.join("."))
        .arg(dir.path())
        .status()
        .expect("spawn cp");
    assert!(copied.success(), "could not copy the Java fixture");
    dir
}

fn mutate(dir: &Path) -> Out {
    run(
        dir,
        &["--no-coverage", "--mutate-all", "--max-workers", "1", FOO],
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

// MU-47 real Maven: the matching test kills one mutant and another test kills the second one.
// Both are KILLED, stderr names the guessed command, and it says that the guess killed one
// mutant. The proof reads the Surefire report, whose test case was not skipped.
#[test]
#[ignore]
fn mu_47_real_java_maven_both_mutants_killed() {
    let dir = sample();
    let out = mutate(dir.path());
    assert_eq!(
        out.code, 0,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    src/main/java/com/example/Foo.java:5 < -> <=",
        "KILLED    src/main/java/com/example/Foo.java:9 == -> !=",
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

// MU-47 real Maven: the full command leaves out FooTest through the pom, so its report is
// missing and the guess is dropped. With the exclude removed, the sample gets a guess.
#[test]
#[ignore]
fn mu_47_real_java_maven_left_out_test() {
    let dir = sample();
    let pom_path = dir.path().join("pom.xml");
    let clean_pom = fs::read_to_string(&pom_path).expect("pom");
    let excluded = clean_pom.replace(POM_VERSION, &format!("{POM_VERSION}{EXCLUDE_CONFIG}"));
    assert_ne!(excluded, clean_pom, "pom has no surefire version");
    fs::write(&pom_path, excluded).expect("write pom");
    let out = mutate(dir.path());
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "SURVIVED  src/main/java/com/example/Foo.java:5 < -> <=",
        "KILLED    src/main/java/com/example/Foo.java:9 == -> !=",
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
    fs::write(&pom_path, clean_pom).expect("restore pom");
    fs::remove_dir_all(dir.path().join(".metrics")).expect("remove metrics");
    let with_guess = mutate(dir.path());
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

// MU-47 real Maven: two test classes have the same name in two packages. The full command leaves
// out org.other.FooTest through the pom, and the guess with the package path does not run it
// either, so eq survives.
#[test]
#[ignore]
fn mu_47_real_java_maven_same_class_name_in_two_packages() {
    let dir = sample();
    let other = dir.path().join("src/test/java/org/other/FooTest.java");
    fs::create_dir_all(other.parent().expect("parent")).expect("create package");
    fs::write(other, OTHER_PACKAGE_TEST).expect("write other package test");
    fs::remove_file(dir.path().join("src/test/java/com/example/OtherTest.java"))
        .expect("remove OtherTest");
    let pom_path = dir.path().join("pom.xml");
    let clean_pom = fs::read_to_string(&pom_path).expect("pom");
    let excluded = clean_pom.replace(POM_VERSION, &format!("{POM_VERSION}{OTHER_EXCLUDE_CONFIG}"));
    assert_ne!(excluded, clean_pom, "pom has no surefire version");
    fs::write(&pom_path, excluded).expect("write pom");
    let out = mutate(dir.path());
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    src/main/java/com/example/Foo.java:5 < -> <=",
        "SURVIVED  src/main/java/com/example/Foo.java:9 == -> !=",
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

// MU-47 real Maven: the pom leaves out one method of the matching class, and -Dtest runs it
// anyway. The guessed report has a test case that the full report lacks, so the guess is dropped.
#[test]
#[ignore]
fn mu_47_real_java_maven_excluded_method_drops_guess() {
    let dir = sample();
    fs::write(
        dir.path().join("src/test/java/com/example/FooTest.java"),
        TWO_METHOD_TEST,
    )
    .expect("write two method test");
    let pom_path = dir.path().join("pom.xml");
    let pom = fs::read_to_string(&pom_path).expect("pom");
    let patched = pom.replace("</project>", METHOD_PROFILE);
    assert_ne!(patched, pom, "profile tail missing");
    fs::write(&pom_path, patched).expect("write pom");
    let out = mutate(dir.path());
    assert_eq!(
        out.code, 3,
        "stdout:\n{}\nstderr:\n{}",
        out.stdout, out.stderr
    );
    for wanted in [
        "KILLED    src/main/java/com/example/Foo.java:5 < -> <=",
        "SURVIVED  src/main/java/com/example/Foo.java:9 == -> !=",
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
}
