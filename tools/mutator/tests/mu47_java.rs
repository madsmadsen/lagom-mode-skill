// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 Java checks (AC-45): the matching Maven test and the Surefire report proof.

mod common;

mod mu_47_shared_java {
    use super::*;

    use common::{Out, guess_line, logged, run_env, write, write_program};
    use mutator::model::Language;
    use mutator::narrow::{self, CheckResult, Guess, Narrowed, Surefire, TestCheck};
    use mutator::runner::Command;
    use std::fs;
    use std::path::{Path, PathBuf};

    const POM: &str = "<project>\n</project>\n";
    const SOURCE: &str = "package com.example;\npublic class Foo {\n    public static boolean lt(int a, int b) {\n        return a < b;\n    }\n}\n";
    const TEST: &str = "package com.example;\npublic class FooTest {\n}\n";
    const FOO: &str = "src/main/java/com/example/Foo.java";
    const FOO_TEST: &str = "src/test/java/com/example/FooTest.java";
    const DEFAULT_GUESS: &str = "mvn -q test -DexcludeTags=no-mutate -Dtest=com/example/FooTest -Dsurefire.failIfNoSpecifiedTests=false";

    fn sample() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "pom.xml", POM);
        write(root.path(), FOO, SOURCE);
        write(root.path(), FOO_TEST, TEST);
        root
    }

    fn mvn(words: &[&str]) -> Command {
        Command::Argv(words.iter().map(|word| (*word).to_owned()).collect())
    }

    fn java_narrow(root: &Path, cwd: &Path, source: &str, command: &Command) -> Narrowed {
        narrow::narrow(root, cwd, &root.join(source), Language::Java, command)
    }

    fn matching(root: &Path, command: &Command) -> Guess {
        match java_narrow(root, root, FOO, command) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        }
    }

    fn refused(root: &Path, command: &Command) -> String {
        let Narrowed::Refused(reason) = java_narrow(root, root, FOO, command) else {
            panic!("expected a refusal for {command:?}");
        };
        reason
    }

    struct Fixture {
        dir: tempfile::TempDir,
        bin: tempfile::TempDir,
        log: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = sample();
            let bin = tempfile::tempdir().expect("bin");
            let log = bin.path().join("runs.log");
            Fixture { dir, bin, log }
        }

        fn fake_mvn(&self, body: &str) {
            let header = format!(
                "echo \"$PWD|$*\" >> '{}'\ncase \" $* \" in\n  *\" -Dtest=\"*) is_guess=1 ;;\n  *) is_guess=0 ;;\nesac",
                self.log.display()
            );
            write_program(
                self.bin.path(),
                "mvn",
                "#!/bin/sh",
                &format!("{header}\n{body}"),
            );
        }

        fn run(&self, env: &[(&str, &str)]) -> Out {
            let path = format!(
                "{}:{}",
                self.bin.path().display(),
                std::env::var("PATH").unwrap_or_default()
            );
            let root = self.dir.path().display().to_string();
            let mut vars = vec![("PATH", path.as_str()), ("MU47_ROOT", root.as_str())];
            vars.extend_from_slice(env);
            run_env(
                self.dir.path(),
                &["--no-coverage", "--mutate-all", "--max-workers", "1", FOO],
                &vars,
            )
        }

        fn runs(&self) -> Vec<String> {
            logged(&self.log)
        }

        fn guess_runs(&self) -> usize {
            self.runs()
                .iter()
                .filter(|line| {
                    line.split_once('|')
                        .is_some_and(|(_, args)| args.contains("-Dtest="))
                })
                .count()
        }

        fn full_runs(&self) -> usize {
            self.runs()
                .iter()
                .filter(|line| {
                    line.split_once('|')
                        .is_some_and(|(_, args)| !args.contains("-Dtest="))
                })
                .count()
        }
    }

    // R89, R90, R91: FooTest.java in the same package below src/test/java matches, the guess adds
    // -Dtest with the package path and -Dsurefire.failIfNoSpecifiedTests=false, and the allowed
    // flags stay. A test in the default package also matches.
    #[test]
    fn mu_47_java_guessed_command() {
        let root = sample();
        let found = matching(
            root.path(),
            &mvn(&["mvn", "-q", "test", "-DexcludeTags=no-mutate"]),
        );
        assert_eq!(
            found.command,
            mvn(&[
                "mvn",
                "-q",
                "test",
                "-DexcludeTags=no-mutate",
                "-Dtest=com/example/FooTest",
                "-Dsurefire.failIfNoSpecifiedTests=false",
            ])
        );
        assert_eq!(found.check, TestCheck::Maven);
        assert_eq!(found.test_path, PathBuf::from(FOO_TEST));
        assert_eq!(
            found.surefire,
            Some(Surefire {
                class: "com.example.FooTest".to_owned(),
                reports: PathBuf::from("target/surefire-reports"),
            })
        );
        assert_eq!(
            narrow::check_output(TestCheck::Maven, "ignored"),
            CheckResult::NoTest
        );
        let shell = Command::Shell(
            "  MAVEN_OPTS=-Xmx1g mvn test -q -o -B -DexcludeTags=slow,fast  ".to_owned(),
        );
        let found = matching(root.path(), &shell);
        assert_eq!(
        found.command,
        Command::Shell(
            "MAVEN_OPTS=-Xmx1g mvn test -q -o -B -DexcludeTags=slow,fast -Dtest=com/example/FooTest -Dsurefire.failIfNoSpecifiedTests=false".to_owned(),
        )
    );
        let flat = tempfile::tempdir().expect("tempdir");
        write(flat.path(), "pom.xml", POM);
        write(flat.path(), "src/main/java/Plain.java", "class Plain {}\n");
        write(
            flat.path(),
            "src/test/java/PlainTest.java",
            "class PlainTest {}\n",
        );
        let found = match java_narrow(
            flat.path(),
            flat.path(),
            "src/main/java/Plain.java",
            &mvn(&["mvn", "test"]),
        ) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            mvn(&[
                "mvn",
                "test",
                "-Dtest=PlainTest",
                "-Dsurefire.failIfNoSpecifiedTests=false",
            ])
        );
        assert_eq!(
            found.surefire,
            Some(Surefire {
                class: "PlainTest".to_owned(),
                reports: PathBuf::from("target/surefire-reports"),
            })
        );
    }

    // R89: FooTests.java is left out, and a symlink, a folder, or a source outside src/main/java
    // gives no matching test.
    #[test]
    fn mu_47_java_foo_tests_no_guess() {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "pom.xml", POM);
        write(root.path(), FOO, SOURCE);
        write(root.path(), "src/test/java/com/example/FooTests.java", TEST);
        assert_eq!(
            java_narrow(root.path(), root.path(), FOO, &mvn(&["mvn", "test"])),
            Narrowed::NoMatch
        );
        write(root.path(), "other/FooTest.java", TEST);
        std::os::unix::fs::symlink(
            root.path().join("other/FooTest.java"),
            root.path().join(FOO_TEST),
        )
        .expect("link");
        assert_eq!(
            java_narrow(root.path(), root.path(), FOO, &mvn(&["mvn", "test"])),
            Narrowed::NoMatch
        );
        fs::remove_file(root.path().join(FOO_TEST)).expect("remove link");
        fs::create_dir_all(root.path().join(FOO_TEST)).expect("mkdir");
        assert_eq!(
            java_narrow(root.path(), root.path(), FOO, &mvn(&["mvn", "test"])),
            Narrowed::NoMatch
        );
        fs::remove_dir(root.path().join(FOO_TEST)).expect("rmdir");
        write(root.path(), "Foo.java", SOURCE);
        assert_eq!(
            java_narrow(root.path(), root.path(), "Foo.java", &mvn(&["mvn", "test"])),
            Narrowed::NoMatch
        );
    }

    const REPORTS: &str = "mkdir -p target/surefire-reports";
    const KILL_MUTANT: &str = "grep -q 'a < b' src/main/java/com/example/Foo.java";

    // R93: the Surefire reports are compared by class and method name, and the nested classes of
    // FooTest count. A test case that only the guess runs drops the guess.
    #[test]
    fn mu_47_java_test_case_only_guess_runs() {
        let fx = Fixture::new();
        fx.fake_mvn(&format!(
        "{REPORTS}\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\" classname=\"com.example.FooTest\"/></testsuite>\nXML\ncat > 'target/surefire-reports/TEST-com.example.FooTest$Inner.xml' <<'XML'\n<testsuite name=\"com.example.FooTest$Inner\"><testcase name=\"nested\" classname=\"com.example.FooTest$Inner\"/></testsuite>\nXML\n{KILL_MUTANT}"
    ));
        let out = fx.run(&[]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert!(out.stdout.contains("KILLED"), "stdout:\n{}", out.stdout);
        assert_eq!(
            guess_line(&out),
            format!("Matching test first: {DEFAULT_GUESS}")
        );
        assert!(
            out.stderr
                .lines()
                .last()
                .is_some_and(|line| line == "Matching test killed 1 mutants."),
            "stderr:\n{}",
            out.stderr
        );
        assert_eq!(fx.guess_runs(), 4, "runs: {:?}", fx.runs());
        assert_eq!(fx.full_runs(), 1, "runs: {:?}", fx.runs());

        let fx = Fixture::new();
        fx.fake_mvn(&format!(
        "{REPORTS}\nif [ \"$is_guess\" = 1 ]; then\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\" classname=\"com.example.FooTest\"/><testcase name=\"only\" classname=\"com.example.FooTest$Inner\"/></testsuite>\nXML\nelse\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\" classname=\"com.example.FooTest\"/><testcase name=\"only\" classname=\"com.example.FooTest\"/></testsuite>\nXML\nfi\n{KILL_MUTANT}"
    ));
        let out = fx.run(&[]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert!(
        out.stderr.lines().any(|line| line
            == "Matching test dropped: the guessed command runs a test that the full command leaves out"),
        "stderr:\n{}",
        out.stderr
    );
        assert_eq!(fx.guess_runs(), 2, "runs: {:?}", fx.runs());
    }

    // R93, R94: no report drops the guess, and old guess reports are deleted before the full run.
    #[test]
    fn mu_47_java_no_report() {
        let fx = Fixture::new();
        fx.fake_mvn(KILL_MUTANT);
        let out = fx.run(&[]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert!(
            out.stderr
                .lines()
                .any(|line| line == "Matching test dropped: the guessed command ran no test"),
            "stderr:\n{}",
            out.stderr
        );
        assert_eq!(fx.guess_runs(), 1, "runs: {:?}", fx.runs());

        let fx = Fixture::new();
        fx.fake_mvn(&format!(
        "if [ \"$is_guess\" = 1 ]; then\n{REPORTS}\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\" classname=\"com.example.FooTest\"/></testsuite>\nXML\nfi\n{KILL_MUTANT}"
    ));
        let out = fx.run(&[]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert!(
        out.stderr.lines().any(|line| line
            == "Matching test dropped: the guessed command runs a test that the full command leaves out"),
        "stderr:\n{}",
        out.stderr
    );
        assert_eq!(fx.guess_runs(), 2, "runs: {:?}", fx.runs());
    }

    // R94: a test method that the full run leaves out drops the guess.
    #[test]
    fn mu_47_java_excluded_method() {
        let fx = Fixture::new();
        fx.fake_mvn(&format!(
        "{REPORTS}\nif [ \"$is_guess\" = 1 ]; then\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\" classname=\"com.example.FooTest\"/><testcase name=\"eq\" classname=\"com.example.FooTest\"/></testsuite>\nXML\nelse\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\" classname=\"com.example.FooTest\"/></testsuite>\nXML\nfi\n{KILL_MUTANT}"
    ));
        let out = fx.run(&[]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert!(
        out.stderr.lines().any(|line| line
            == "Matching test dropped: the guessed command runs a test that the full command leaves out"),
        "stderr:\n{}",
        out.stderr
    );
    }

    // R94: only skipped test cases count as no test, and an unreadable report drops the guess.
    #[test]
    fn mu_47_java_only_skipped_cases() {
        let fx = Fixture::new();
        fx.fake_mvn(&format!(
        "{REPORTS}\nif [ \"$is_guess\" = 1 ]; then\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\" classname=\"com.example.FooTest\"><skipped message=\"skip\"/></testcase></testsuite>\nXML\nelse\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\" classname=\"com.example.FooTest\" skipped=\"true\"/></testsuite>\nXML\nfi\n{KILL_MUTANT}"
    ));
        let out = fx.run(&[]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert!(
            out.stderr
                .lines()
                .any(|line| line == "Matching test dropped: the guessed command ran no test"),
            "stderr:\n{}",
            out.stderr
        );

        let fx = Fixture::new();
        fx.fake_mvn(&format!(
        "{REPORTS}\ncat > target/surefire-reports/TEST-com.example.FooTest.xml <<'XML'\n<testsuite name=\"com.example.FooTest\"><testcase name=\"lt\"/></testsuite>\nXML\n{KILL_MUTANT}"
    ));
        let out = fx.run(&[]);
        assert!(
            out.stderr.lines().any(|line| line
                == "Matching test dropped: a Surefire test case has no class or method name"),
            "stderr:\n{}",
            out.stderr
        );

        let fx = Fixture::new();
        fx.fake_mvn(&format!(
        "{REPORTS}\nprintf '\\377' > target/surefire-reports/TEST-com.example.FooTest.xml\n{KILL_MUTANT}"
    ));
        let out = fx.run(&[]);
        assert!(
            out.stderr
                .lines()
                .any(|line| line == "Matching test dropped: a Surefire report cannot be read"),
            "stderr:\n{}",
            out.stderr
        );
    }

    // R92: another module below the command folder holds a test class with the same package and
    // name, so there is no guess.
    #[test]
    fn mu_47_java_same_class_in_another_module() {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "pom.xml", POM);
        let source = "mod-a/src/main/java/com/example/Foo.java";
        let test_a = "mod-a/src/test/java/com/example/FooTest.java";
        let test_b = "mod-b/src/test/java/com/example/FooTest.java";
        write(root.path(), source, SOURCE);
        write(root.path(), test_a, TEST);
        let found = match java_narrow(root.path(), root.path(), source, &mvn(&["mvn", "test"])) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.surefire,
            Some(Surefire {
                class: "com.example.FooTest".to_owned(),
                reports: PathBuf::from("mod-a/target/surefire-reports"),
            })
        );
        write(root.path(), test_b, TEST);
        let reason = match java_narrow(root.path(), root.path(), source, &mvn(&["mvn", "test"])) {
            Narrowed::Refused(reason) => reason,
            other => panic!("expected a refusal, got {other:?}"),
        };
        assert_eq!(
            reason,
            "another module below the command folder holds a test class with the same package and name"
        );
        fs::remove_file(root.path().join(test_a)).expect("remove own test");
        assert_eq!(
            java_narrow(root.path(), root.path(), source, &mvn(&["mvn", "test"])),
            Narrowed::NoMatch
        );
        let same_class = "another module below the command folder holds a test class with the same package and name";
        let tree = java_tree(&[
            ("mod-a/src/main/java/com/example/Foo.java", SOURCE),
            ("mod-a/src/test/java/com/example/FooTest.java", TEST),
        ]);
        let nested = |path: &str| format!("{path}/src/test/java/com/example/FooTest.java");
        for path in [
            nested("mod-b/.hidden"),
            nested("mod-b/node_modules"),
            nested("mod-b/venv"),
        ] {
            write(tree.path(), &path, TEST);
        }
        write(tree.path(), "mod-b/venv/pyvenv.cfg", "home = /usr/bin\n");
        assert!(matches!(
            java_narrow(tree.path(), tree.path(), source, &mvn(&["mvn", "test"])),
            Narrowed::Guess(_)
        ));
        write(
            tree.path(),
            "mod-b/src/test/java/org/com/example/FooTest.java",
            TEST,
        );
        assert_eq!(
            java_narrow(tree.path(), tree.path(), source, &mvn(&["mvn", "test"])),
            Narrowed::Refused(same_class.to_owned())
        );
        let tree = java_tree(&[
            ("mod-a/src/main/java/com/example/Foo.java", SOURCE),
            ("mod-a/src/test/java/com/example/FooTest.java", TEST),
            ("build/src/test/java/com/example/FooTest.java", TEST),
            ("out/src/test/java/com/example/FooTest.java", TEST),
        ]);
        assert_eq!(
            java_narrow(tree.path(), tree.path(), source, &mvn(&["mvn", "test"])),
            Narrowed::Refused(same_class.to_owned())
        );
        let tree = java_tree(&[
            ("mod-a/src/main/java/com/example/build/Foo.java", SOURCE),
            ("mod-a/src/test/java/com/example/build/FooTest.java", TEST),
            ("mod-b/src/test/java/com/example/build/FooTest.java", TEST),
        ]);
        let source = "mod-a/src/main/java/com/example/build/Foo.java";
        assert_eq!(
            java_narrow(tree.path(), tree.path(), source, &mvn(&["mvn", "test"])),
            Narrowed::Refused(same_class.to_owned())
        );
        let tree = java_tree(&[
            ("src/main/java/Plain.java", "class Plain {}\n"),
            ("src/test/java/PlainTest.java", "class PlainTest {}\n"),
        ]);
        assert!(matches!(
            java_narrow(
                tree.path(),
                tree.path(),
                "src/main/java/Plain.java",
                &mvn(&["mvn", "test"])
            ),
            Narrowed::Guess(_)
        ));
        write(
            tree.path(),
            "src/test/java/org/PlainTest.java",
            "class PlainTest {}\n",
        );
        assert_eq!(
            java_narrow(
                tree.path(),
                tree.path(),
                "src/main/java/Plain.java",
                &mvn(&["mvn", "test"])
            ),
            Narrowed::Refused(same_class.to_owned())
        );
        let tree = java_tree(&[
            (FOO, SOURCE),
            (FOO_TEST, TEST),
            ("src/test/java/com/example/FooTestExtra.java", TEST),
            ("src/test/java/org/other/FooTest.java", TEST),
        ]);
        assert!(matches!(
            java_narrow(tree.path(), tree.path(), FOO, &mvn(&["mvn", "test"])),
            Narrowed::Guess(_)
        ));
    }

    fn java_tree(files: &[(&str, &str)]) -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "pom.xml", POM);
        for (path, text) in files {
            write(root.path(), path, text);
        }
        root
    }

    // R92: -Dtest in the command, MAVEN_ARGS, MAVEN_OPTS or .mvn/maven.config makes no guess.
    #[test]
    fn mu_47_java_dtest_in_environment() {
        let root = sample();
        for (command, reason) in [
            (
                mvn(&["mvn", "test", "-Dtest=com.example.Other"]),
                "the command has -Dtest",
            ),
            (mvn(&["mvn", "test", "-Dtest"]), "the command has -Dtest"),
            (
                mvn(&["MAVEN_ARGS=-Dtest=com.example.Other", "mvn", "test"]),
                "MAVEN_ARGS has -Dtest",
            ),
            (
                mvn(&["MAVEN_ARGS=-Xmx1g -Dtest com.example.Other", "mvn", "test"]),
                "MAVEN_ARGS has -Dtest",
            ),
            (
                mvn(&["MAVEN_OPTS=-Xmx1g -Dtest=com.example.Other", "mvn", "test"]),
                "MAVEN_OPTS has -Dtest",
            ),
        ] {
            assert_eq!(refused(root.path(), &command), reason, "{command:?}");
        }
        write(
            root.path(),
            ".mvn/maven.config",
            "-Dtest=com.example.Other\n",
        );
        assert_eq!(
            refused(root.path(), &mvn(&["mvn", "test"])),
            ".mvn/maven.config has -Dtest"
        );
        write(root.path(), ".mvn/maven.config", "-q\n-o\n");
        assert!(matches!(
            java_narrow(root.path(), root.path(), FOO, &mvn(&["mvn", "test"])),
            Narrowed::Guess(_)
        ));
        fs::remove_file(root.path().join(".mvn/maven.config")).expect("remove config");
        write(
            root.path(),
            ".mvn/maven.config",
            "-Dtest=com.example.Other\n",
        );
        let nested = root.path().join("mod");
        write(&nested, "src/main/java/com/example/Foo.java", SOURCE);
        write(&nested, "src/test/java/com/example/FooTest.java", TEST);
        assert_eq!(
            narrow::narrow(
                root.path(),
                &nested,
                &nested.join("src/main/java/com/example/Foo.java"),
                Language::Java,
                &mvn(&["mvn", "test"]),
            ),
            Narrowed::Refused(".mvn/maven.config has -Dtest".to_owned())
        );
        fs::remove_file(root.path().join(".mvn/maven.config")).expect("remove config");

        let fx = Fixture::new();
        fx.fake_mvn(KILL_MUTANT);
        let out = fx.run(&[("MAVEN_ARGS", "-Dtest=com.example.Other")]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert!(
            out.stderr
                .lines()
                .any(|line| line == "No matching test first: MAVEN_ARGS has -Dtest"),
            "stderr:\n{}",
            out.stderr
        );
        assert!(
            !out.stderr.contains("Matching test first:"),
            "stderr:\n{}",
            out.stderr
        );
    }

    // R91: refused command forms make no guess, and every allowed flag is accepted.
    #[test]
    fn mu_47_java_refused_form() {
        let root = sample();
        for command in [
            mvn(&["gradle", "test"]),
            mvn(&["mvn"]),
            mvn(&["mvn", "-q"]),
            mvn(&["mvn", "verify"]),
            mvn(&["mvn", "clean", "test"]),
            mvn(&["mvn", "test", "test"]),
            mvn(&["mvn", "test", "-X"]),
            mvn(&["mvn", "--batch-mode", "test"]),
            mvn(&["mvn", "test", "--"]),
            mvn(&["mvn", "test", "extra"]),
            mvn(&["mvn", "test", "-DexcludeTags="]),
            mvn(&["mvn", "test", "-DexcludeTags"]),
            mvn(&["mvn", "test", "-DexcludeTagsx=a"]),
            mvn(&["mvn", "test", "-Dtestx=a"]),
            Command::Shell("mvn test && true".to_owned()),
            Command::Shell("mvn test | cat".to_owned()),
            Command::Shell("mvn test 'x'".to_owned()),
            Command::Shell("mvn test \"x\"".to_owned()),
        ] {
            assert!(
                matches!(
                    java_narrow(root.path(), root.path(), FOO, &command),
                    Narrowed::Refused(_)
                ),
                "{command:?}"
            );
        }
        let okay = mvn(&["mvn", "-B", "-o", "-q", "test", "-DexcludeTags=slow"]);
        assert!(matches!(
            java_narrow(root.path(), root.path(), FOO, &okay),
            Narrowed::Guess(_)
        ));
        let unsafe_root = tempfile::tempdir().expect("tempdir");
        write(unsafe_root.path(), "pom.xml", POM);
        let source = "src/main/java/com/my pkg/Foo.java";
        write(unsafe_root.path(), source, SOURCE);
        write(
            unsafe_root.path(),
            "src/test/java/com/my pkg/FooTest.java",
            TEST,
        );
        assert_eq!(
            java_narrow(
                unsafe_root.path(),
                unsafe_root.path(),
                source,
                &mvn(&["mvn", "test"])
            ),
            Narrowed::Refused("the test class path is not safe in a command".to_owned())
        );
    }

    // R89: a source in a module subfolder finds the test in the same package of that module, and the
    // report folder lies in the module.
    #[test]
    fn mu_47_java_subfolder() {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "pom.xml", POM);
        let source = "module/src/main/java/com/example/Foo.java";
        write(root.path(), source, SOURCE);
        write(
            root.path(),
            "module/src/test/java/com/example/FooTest.java",
            TEST,
        );
        let found = match java_narrow(root.path(), root.path(), source, &mvn(&["mvn", "test"])) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.test_path,
            PathBuf::from("module/src/test/java/com/example/FooTest.java")
        );
        assert_eq!(
            found.surefire,
            Some(Surefire {
                class: "com.example.FooTest".to_owned(),
                reports: PathBuf::from("module/target/surefire-reports"),
            })
        );
        assert_eq!(
            found.command,
            mvn(&[
                "mvn",
                "test",
                "-Dtest=com/example/FooTest",
                "-Dsurefire.failIfNoSpecifiedTests=false",
            ])
        );
        let module = root.path().join("module");
        let found = match narrow::narrow(
            root.path(),
            &module,
            &module.join("src/main/java/com/example/Foo.java"),
            Language::Java,
            &mvn(&["mvn", "test"]),
        ) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.test_path,
            PathBuf::from("src/test/java/com/example/FooTest.java")
        );
        assert_eq!(
            found.surefire,
            Some(Surefire {
                class: "com.example.FooTest".to_owned(),
                reports: PathBuf::from("target/surefire-reports"),
            })
        );
    }

    // R95: the report folder or a report file in the worker is a link into the project, and mutator
    // never deletes a file through a link.
    #[test]
    fn mu_47_java_report_behind_link_is_not_deleted() {
        let folder = Fixture::new();
        write(
            folder.dir.path(),
            "linked/TEST-com.example.FooTest.xml",
            "keep",
        );
        folder.fake_mvn(&format!(
            "mkdir -p target\nln -s \"$MU47_ROOT/linked\" target/surefire-reports\n{KILL_MUTANT}"
        ));
        let out = folder.run(&[]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert_eq!(
            fs::read_to_string(
                folder
                    .dir
                    .path()
                    .join("linked/TEST-com.example.FooTest.xml")
            )
            .expect("linked folder report"),
            "keep"
        );

        let file = Fixture::new();
        write(
            file.dir.path(),
            "linked/TEST-com.example.FooTest.xml",
            "keep",
        );
        file.fake_mvn(&format!(
        "mkdir -p target/surefire-reports\nln -s \"$MU47_ROOT/linked/TEST-com.example.FooTest.xml\" target/surefire-reports/TEST-com.example.FooTest.xml\n{KILL_MUTANT}"
    ));
        let out = file.run(&[]);
        assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
        assert_eq!(
            fs::read_to_string(file.dir.path().join("linked/TEST-com.example.FooTest.xml"))
                .expect("linked file report"),
            "keep"
        );
    }
}
