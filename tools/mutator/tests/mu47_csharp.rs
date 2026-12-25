// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47 C# checks (AC-45): the matching dotnet test, the filter, and the refusal conditions.

mod common;

mod mu_47_shared_csharp {
    use super::*;

    use common::{project, run_env, write};
    use mutator::model::Language;
    use mutator::narrow::{self, CheckResult, Guess, Narrowed, TestCheck};
    use mutator::runner::Command;
    use std::fs;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};

    const APP_PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n</Project>\n";
    const TEST_PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n  </ItemGroup>\n</Project>\n";
    const MSTEST_PROJECT: &str = "<Project Sdk=\"MSTest.Sdk/4.5.2\">\n</Project>\n";
    const SLNX: &str = "<Solution>\n  <Project Path=\"src/App/App.csproj\" />\n  <Project Path=\"tests/App.Tests/App.Tests.csproj\" />\n</Solution>\n";
    const SOURCE: &str = "namespace App;\npublic class Foo\n{\n    public static bool Lt(int a, int b) => a < b;\n}\n";
    const TEST: &str = "namespace App;\npublic class FooTest\n{\n}\n";
    const SOURCE_PATH: &str = "src/App/Foo.cs";
    const TEST_PATH: &str = "tests/App.Tests/FooTest.cs";
    const FILTER_TEST: &str = "FullyQualifiedName~App.FooTest.";

    fn argv(words: &[&str]) -> Command {
        Command::Argv(words.iter().map(|word| (*word).to_owned()).collect())
    }

    fn sample() -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("tempdir");
        let files = [
            ("Demo.slnx", SLNX),
            ("src/App/App.csproj", APP_PROJECT),
            ("tests/App.Tests/App.Tests.csproj", TEST_PROJECT),
            (SOURCE_PATH, SOURCE),
            (TEST_PATH, TEST),
        ];
        for (path, text) in files {
            write(root.path(), path, text);
        }
        root
    }

    fn csharp_narrow(root: &Path, cwd: &Path, source: &str, command: &Command) -> Narrowed {
        narrow::narrow(root, cwd, &root.join(source), Language::CSharp, command)
    }

    fn matching(root: &Path, command: &Command) -> Guess {
        match csharp_narrow(root, root, SOURCE_PATH, command) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        }
    }

    fn refused(root: &Path, command: &Command) -> String {
        let outcome = csharp_narrow(root, root, SOURCE_PATH, command);
        if let Narrowed::Refused(reason) = outcome {
            return reason;
        }
        panic!("expected a refusal for {command:?}, got {outcome:?}");
    }

    fn guess_words() -> Vec<String> {
        [
            "env",
            "DOTNET_CLI_UI_LANGUAGE=en",
            "dotnet",
            "test",
            "--filter",
            FILTER_TEST,
        ]
        .iter()
        .map(|word| (*word).to_owned())
        .collect()
    }

    // R97, R98, R99: FooTest.cs in a test project of the solution matches, and the guess adds
    // --filter "FullyQualifiedName~Ns.FooTest." and sets DOTNET_CLI_UI_LANGUAGE=en. The allowed
    // command words stay. FooTests.cs matches with the other class name.
    #[test]
    fn mu_47_csharp_guessed_command() {
        let root = sample();
        let found = matching(root.path(), &argv(&["dotnet", "test"]));
        assert_eq!(found.command, Command::Argv(guess_words()));
        assert_eq!(found.check, TestCheck::Dotnet);
        assert_eq!(found.test_path, PathBuf::from(TEST_PATH));
        assert_eq!(found.surefire, None);

        let full = argv(&[
            "dotnet",
            "test",
            "Demo.slnx",
            "-c",
            "Release",
            "--no-restore",
            "-p:TreatWarningsAsErrors=false",
            "-p:WarningsAsErrors=",
        ]);
        let found = matching(root.path(), &full);
        let mut words = vec!["env", "DOTNET_CLI_UI_LANGUAGE=en"];
        words.extend([
            "dotnet",
            "test",
            "Demo.slnx",
            "-c",
            "Release",
            "--no-restore",
            "-p:TreatWarningsAsErrors=false",
            "-p:WarningsAsErrors=",
            "--filter",
            FILTER_TEST,
        ]);
        assert_eq!(found.command, argv(&words));

        let shell = Command::Shell("  dotnet test --no-restore  ".to_owned());
        let found = matching(root.path(), &shell);
        assert_eq!(
        found.command,
        Command::Shell(
            "DOTNET_CLI_UI_LANGUAGE=en dotnet test --no-restore --filter FullyQualifiedName~App.FooTest."
                .to_owned()
        )
    );

        let shell =
            Command::Shell("DOTNET_CLI_UI_LANGUAGE=fr FOO=bar dotnet test -c Release".to_owned());
        let found = matching(root.path(), &shell);
        assert_eq!(
        found.command,
        Command::Shell(
            "FOO=bar DOTNET_CLI_UI_LANGUAGE=en dotnet test -c Release --filter FullyQualifiedName~App.FooTest."
                .to_owned()
        )
    );

        let env_argv = argv(&["FOO=bar", "dotnet", "test"]);
        let found = matching(root.path(), &env_argv);
        assert_eq!(
            found.command,
            argv(&[
                "env",
                "FOO=bar",
                "DOTNET_CLI_UI_LANGUAGE=en",
                "dotnet",
                "test",
                "--filter",
                FILTER_TEST,
            ])
        );

        write(
            root.path(),
            "tests/App.Tests/Extra.cs",
            "namespace App;\npublic partial class FooTest\n{\n}\n",
        );
        fs::remove_file(root.path().join(TEST_PATH)).expect("remove FooTest");
        write(
            root.path(),
            "tests/App.Tests/FooTests.cs",
            "namespace NUnit.App {\n    public class FooTests { }\n}\n",
        );
        let found = matching(root.path(), &argv(&["dotnet", "test"]));
        assert_eq!(
            found.test_path,
            PathBuf::from("tests/App.Tests/FooTests.cs")
        );
        let expected = [
            "env",
            "DOTNET_CLI_UI_LANGUAGE=en",
            "dotnet",
            "test",
            "--filter",
            "FullyQualifiedName~NUnit.App.FooTests.",
        ];
        assert_eq!(found.command, argv(&expected));

        let root = sample();
        write(
            root.path(),
            TEST_PATH,
            "namespace Outer { namespace Inner { public class FooTest { } } }\n",
        );
        let found = matching(root.path(), &argv(&["dotnet", "test"]));
        let expected = [
            "env",
            "DOTNET_CLI_UI_LANGUAGE=en",
            "dotnet",
            "test",
            "--filter",
            "FullyQualifiedName~Outer.Inner.FooTest.",
        ];
        assert_eq!(found.command, argv(&expected));
    }

    // R101: the port reads the dotnet test summary total. A total above 0 shows a test; zero,
    // missing or unreadable totals show no test or unreadable output.
    #[test]
    fn mu_47_csharp_summary_total() {
        let passed = "Passed!  - Failed:     0, Passed:     2, Skipped:     0, Total:     2, Duration: 10 ms - Demo.dll (net11.0)\n";
        assert_eq!(check_output_dotnet(passed), CheckResult::Ran);
        let failed = "  Failed!  - Failed:     1, Passed:     0, Skipped:     0, Total:     1, Duration: 1 ms - Demo.dll\n";
        assert_eq!(check_output_dotnet(failed), CheckResult::Ran);
        let zero = "Passed!  - Failed:     0, Passed:     0, Skipped:     0, Total:     0, Duration: 1 ms - Demo.dll\n";
        assert_eq!(check_output_dotnet(zero), CheckResult::NoTest);
        let unreadable =
            "Passed!  - Failed:     0, Passed:     none, Total:     x, Duration: 1 ms\n";
        assert_eq!(check_output_dotnet(unreadable), CheckResult::Unreadable);
        let no_total = "Passed!  - Failed:     0, Passed:     1, Skipped:     0\n";
        assert_eq!(check_output_dotnet(no_total), CheckResult::NoTest);
        let bare = "Total: 3\n";
        assert_eq!(check_output_dotnet(bare), CheckResult::NoTest);
        assert_eq!(check_output_dotnet(""), CheckResult::NoTest);
    }

    fn check_output_dotnet(output: &str) -> CheckResult {
        narrow::check_output(TestCheck::Dotnet, output)
    }

    // R31: check_output reads each test check of MU-47.
    #[test]
    fn mu_47_csharp_check_output_dispatch() {
        assert_eq!(
            narrow::check_output(TestCheck::RunningTests, "running 1 test"),
            CheckResult::Ran
        );
        assert_eq!(
            narrow::check_output(TestCheck::Pytest, "1 passed"),
            CheckResult::Ran
        );
        assert_eq!(
            narrow::check_output(TestCheck::Unittest, "Ran 1 test"),
            CheckResult::Ran
        );
        assert_eq!(
            narrow::check_output(TestCheck::Summary, "Tests: 1 passed, 1 total"),
            CheckResult::Ran
        );
        assert_eq!(
            narrow::check_output(TestCheck::Go, "ok pkg 0.1s"),
            CheckResult::Ran
        );
        assert_eq!(
            narrow::check_output(TestCheck::Maven, "ignored"),
            CheckResult::NoTest
        );
    }

    // R97, R100: the class has no namespace, the file declares no such class, or it declares the
    // class in two namespaces, and the guess is refused.
    #[test]
    fn mu_47_csharp_no_namespace() {
        let root = sample();
        write(root.path(), TEST_PATH, "public class FooTest\n{\n}\n");
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "the test class has no namespace"
        );

        for text in [
            "namespace App;\npublic class Other\n{\n}\n",
            "namespace App;\npublic class Holder\n{\n    public class FooTest { }\n}\n",
            "// FooTest\nnamespace App;\npublic class Other { }\n",
            "",
        ] {
            write(root.path(), TEST_PATH, text);
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "the matching test file declares no class FooTest",
                "{text:?}"
            );
        }

        write(
            root.path(),
            TEST_PATH,
            "namespace App { public class FooTest { } }\nnamespace Other { public class FooTest { } }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "the matching test file declares the class in more than one namespace"
        );
    }

    // R98, R100: a namespace that is not a dotted name of identifier characters refuses the guess,
    // also when the namespace holds a comment with shell syntax or spaces, in a file-scoped or a
    // block namespace and for argv or shell commands (F125).
    #[test]
    fn mu_47_csharp_namespace_characters() {
        for text in [
            "namespace App/* $(touch pwned) */.Tests;\npublic class FooTest { }\n",
            "namespace App . Tests;\npublic class FooTest { }\n",
            "namespace App/* $(touch pwned) */.Tests { public class FooTest { } }\n",
            "namespace App . Tests { public class FooTest { } }\n",
        ] {
            for command in [
                argv(&["dotnet", "test"]),
                Command::Shell("dotnet test --no-restore".to_owned()),
            ] {
                let root = sample();
                write(root.path(), TEST_PATH, text);
                assert_eq!(
                    refused(root.path(), &command),
                    "the test class namespace is not a dotted name of identifier characters",
                    "{text:?} {command:?}"
                );
            }
        }
    }

    // R100: a declaration of the solution whose namespace holds a space or a comment, or whose
    // class name holds an at sign or a Unicode escape, refuses the guess (F126, F127, F128).
    #[test]
    fn mu_47_csharp_declaration_name_characters() {
        let namespace_refusal = "a class declaration in the solution has a namespace that is not a dotted name of \
         identifier characters";
        let class_refusal = "a class declaration in the solution has a name that is not made of identifier characters";
        for (test_text, part_text, reason) in [
            (
                "namespace App.Tests;\npublic partial class FooTest\n{\n}\n",
                "namespace App . Tests;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
                namespace_refusal,
            ),
            (
                "namespace App.Tests;\npublic partial class FooTest\n{\n}\n",
                "namespace App/* note */.Tests;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
                namespace_refusal,
            ),
            (
                "namespace App;\npublic partial class FooTest\n{\n}\n",
                "namespace App;\npublic partial class @FooTest\n{\n    /* Explicit */\n}\n",
                class_refusal,
            ),
            (
                "namespace App.Tests;\npublic partial class FooTest\n{\n}\n",
                "namespace App.Tests;\npublic partial class F\\u006foTest\n{\n    /* Explicit */\n}\n",
                class_refusal,
            ),
            (
                "namespace App.Tests;\npublic partial class FooTest\n{\n}\n",
                "namespace App.Tests;\npublic partial class \\U00000046ooTest\n{\n    /* Explicit */\n}\n",
                class_refusal,
            ),
        ] {
            let root = sample();
            write(root.path(), TEST_PATH, test_text);
            write(root.path(), "tests/App.Tests/Part.cs", part_text);
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                reason,
                "{part_text:?}"
            );
        }
    }

    // R100: the word Explicit in a file that declares the test class, or a part of it, refuses the
    // guess. A longer word that holds it keeps the guess.
    #[test]
    fn mu_47_csharp_explicit() {
        let root = sample();
        write(
            root.path(),
            TEST_PATH,
            "namespace App;\n[Explicit]\npublic class FooTest\n{\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );

        let root = sample();
        write(
            root.path(),
            TEST_PATH,
            "namespace App;\npublic partial class FooTest\n{\n}\n",
        );
        write(
            root.path(),
            "tests/App.Tests/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    void Call() { var value = 1; /* Explicit */ }\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );

        let root = sample();
        for text in [
            "namespace App;\npublic class FooTest\n{\n    public bool Explicitly() => true;\n}\n",
            "namespace App;\npublic class FooTest\n{\n    public bool MyExplicit() => true;\n}\n",
            "namespace App;\npublic class FooTest\n{\n    public bool Explicit_() => true;\n}\n",
        ] {
            write(root.path(), TEST_PATH, text);
            assert!(
                matches!(
                    csharp_narrow(
                        root.path(),
                        root.path(),
                        SOURCE_PATH,
                        &argv(&["dotnet", "test"])
                    ),
                    Narrowed::Guess(_)
                ),
                "{text:?}"
            );
        }
    }

    // R100: a base class on the test class, or on a partial part of it, refuses the guess.
    #[test]
    fn mu_47_csharp_base_class() {
        let root = sample();
        write(
            root.path(),
            TEST_PATH,
            "namespace App;\npublic class FooTest : Base\n{\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "the test class has a base class or interface"
        );

        let root = sample();
        write(
            root.path(),
            TEST_PATH,
            "namespace App;\npublic partial class FooTest\n{\n}\n",
        );
        write(
            root.path(),
            "tests/App.Tests/Part.cs",
            "namespace App;\npublic partial class FooTest : System.IDisposable\n{\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "the test class has a base class or interface"
        );
    }

    // R100: another test project of the solution holds the same namespace and class name, and the
    // guess is refused. A class in another namespace keeps the guess.
    #[test]
    fn mu_47_csharp_same_name_in_another_test_project() {
        let root = sample();
        let other = "<Solution>\n  <Project Path=\"src/App/App.csproj\" />\n  <Project Path=\"tests/App.Tests/App.Tests.csproj\" />\n  <Project Path=\"tests/Other.Tests/Other.Tests.csproj\" />\n</Solution>\n";
        write(root.path(), "Demo.slnx", other);
        write(
            root.path(),
            "tests/Other.Tests/Other.Tests.csproj",
            TEST_PROJECT,
        );
        write(
            root.path(),
            "tests/Other.Tests/Duplicate.cs",
            "namespace App;\npublic class FooTest { }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "another test project of the solution holds the same namespace and class name"
        );

        write(
            root.path(),
            "tests/Other.Tests/Duplicate.cs",
            "namespace Other;\npublic class FooTest { }\n",
        );
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R100: another class in the solution has a full name that ends in App.FooTest. A class in a
    // different namespace or the global namespace keeps the guess.
    #[test]
    fn mu_47_csharp_longer_name_ends_same() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/Other.cs",
            "namespace MyApp;\npublic class FooTest { }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "another class in the solution has a full name that ends in App.FooTest"
        );

        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/Other.cs",
            "namespace MyApp.FooTest;\npublic class Slow { }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "another namespace in the solution ends in App.FooTest or holds it before a dot"
        );

        let root = sample();
        write(
            root.path(),
            "src/App/Other.cs",
            "namespace MyApp;\npublic class FooTest { }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "another class in the solution has a full name that ends in App.FooTest"
        );

        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/Other.cs",
            "namespace Other;\npublic class FooTest { }\n",
        );
        write(
            root.path(),
            "tests/App.Tests/Global.cs",
            "public class FooTest { }\n",
        );
        write(
            root.path(),
            "tests/App.Tests/Alien.cs",
            "namespace Alien;\n// Explicit\npublic class FooTest : System.IDisposable { }\n",
        );
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R100: a .runsettings file in the solution or the test project refuses the guess.
    #[test]
    fn mu_47_csharp_runsettings() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/test.runsettings",
            "<RunSettings/>\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "the project has a .runsettings file"
        );

        let root = sample();
        write(root.path(), ".runsettings", "<RunSettings/>\n");
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "the project has a .runsettings file"
        );

        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/bin/test.runsettings",
            "<RunSettings/>\n",
        );
        write(
            root.path(),
            "tests/App.Tests/test.runsettings.txt",
            "<RunSettings/>\n",
        );
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R100: a project file, Directory.Build.props or Directory.Build.targets sets a test filter or
    // run settings property, and the guess is refused.
    #[test]
    fn mu_47_csharp_filter_property() {
        for property in [
            "VSTestTestCaseFilter",
            "RunSettingsFilePath",
            "RunSettingsFile",
        ] {
            let root = sample();
            let project = format!(
                "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <{property}>x</{property}>\n  </PropertyGroup>\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n  </ItemGroup>\n</Project>\n"
            );
            write(root.path(), "tests/App.Tests/App.Tests.csproj", &project);
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a project file sets a test filter or run settings property",
                "{property}"
            );
        }

        let root = sample();
        write(
            root.path(),
            "src/App/App.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <RunSettingsFilePath>x</RunSettingsFilePath>\n  </PropertyGroup>\n</Project>\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a project file sets a test filter or run settings property"
        );

        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/Directory.Build.props",
            "<Project><PropertyGroup><VSTestTestCaseFilter>x</VSTestTestCaseFilter></PropertyGroup></Project>\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a project file sets a test filter or run settings property"
        );

        let root = sample();
        write(
            root.path(),
            "Directory.Build.targets",
            "<Project><PropertyGroup><RunSettingsFile>x</RunSettingsFile></PropertyGroup></Project>\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a project file sets a test filter or run settings property"
        );

        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Project=\"..\\..\\eng\\Test.props\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "eng/Test.props",
            "<Project><PropertyGroup><VSTestTestCaseFilter>TestCategory!=Slow</VSTestTestCaseFilter></PropertyGroup></Project>\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a project file sets a test filter or run settings property"
        );

        let root = sample();
        write(
            root.path(),
            "Directory.Build.props",
            "<Project><PropertyGroup><Other>x</Other></PropertyGroup></Project>\n",
        );
        write(
            root.path(),
            "Directory.Build.targets",
            "<Project><PropertyGroup><Other>x</Other></PropertyGroup></Project>\n",
        );
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R100: the command has --filter or --settings, and the guess is refused.
    #[test]
    fn mu_47_csharp_command_filter_or_settings() {
        let root = sample();
        for command in [
            argv(&["dotnet", "test", "--filter", "X"]),
            argv(&["dotnet", "test", "--filter=X"]),
            argv(&["dotnet", "test", "--settings", "x.runsettings"]),
            argv(&["dotnet", "test", "Demo.slnx", "--settings=x.runsettings"]),
        ] {
            assert_eq!(
                refused(root.path(), &command),
                "the command has --filter or --settings",
                "{command:?}"
            );
        }
    }

    // R99: refused command forms make no guess, and every allowed form is accepted.
    #[test]
    fn mu_47_csharp_refused_form() {
        let root = sample();
        for (command, reason) in [
            (
                argv(&["mvn", "test"]),
                "the test command is not dotnet test",
            ),
            (argv(&["dotnet"]), "the test command is not dotnet test"),
            (
                argv(&["dotnet", "build"]),
                "the test command is not dotnet test",
            ),
            (
                argv(&["dotnet", "test", "-q"]),
                "the flag -q is not allowed",
            ),
            (
                argv(&["dotnet", "test", "-p:TreatWarningsAsErrors=true"]),
                "the flag -p:TreatWarningsAsErrors=true is not allowed",
            ),
            (
                argv(&["dotnet", "test", "-p:WarningsAsErrors=true"]),
                "the flag -p:WarningsAsErrors=true is not allowed",
            ),
            (
                argv(&["dotnet", "test", "--"]),
                "the flag -- is not allowed",
            ),
            (
                argv(&["dotnet", "test", "extra"]),
                "the argument extra is not allowed",
            ),
            (argv(&["dotnet", "test", "-c"]), "-c needs a value"),
            (
                argv(&["dotnet", "test", "-c", "--no-restore"]),
                "-c needs a value",
            ),
            (
                argv(&["dotnet", "test", "Demo.slnx", "Other.slnx"]),
                "the command has more than one solution path",
            ),
            (
                Command::Shell("dotnet test \"x\"".to_owned()),
                "a quote is not allowed",
            ),
            (
                Command::Shell("dotnet test && true".to_owned()),
                "a shell operator is not allowed",
            ),
        ] {
            assert_eq!(refused(root.path(), &command), reason, "{command:?}");
        }
        let allowed = argv(&[
            "dotnet",
            "test",
            "-c",
            "Debug",
            "--no-restore",
            "-p:TreatWarningsAsErrors=false",
            "-p:WarningsAsErrors=",
        ]);
        assert!(matches!(
            csharp_narrow(root.path(), root.path(), SOURCE_PATH, &allowed),
            Narrowed::Guess(_)
        ));

        let empty = tempfile::tempdir().expect("tempdir");
        let no_stem = csharp_narrow(empty.path(), empty.path(), "/", &argv(&["dotnet", "test"]));
        assert_eq!(no_stem, Narrowed::NoMatch);
        let no_solution = csharp_narrow(
            empty.path(),
            empty.path(),
            "Foo.cs",
            &argv(&["dotnet", "test"]),
        );
        assert_eq!(no_solution, Narrowed::NoMatch);
        let missing_solution = csharp_narrow(
            empty.path(),
            empty.path(),
            "Foo.cs",
            &argv(&["dotnet", "test", "Missing.slnx"]),
        );
        assert_eq!(missing_solution, Narrowed::NoMatch);
        fs::write(empty.path().join("FooTest.cs"), TEST).expect("write test");
        write(
            empty.path(),
            "tests/App.Tests/App.Tests.csproj",
            TEST_PROJECT,
        );
        write(empty.path(), "One.slnx", SLNX);
        write(empty.path(), "Two.slnx", SLNX);
        write(empty.path(), "src/App/Foo.cs", SOURCE);
        write(empty.path(), TEST_PATH, TEST);
        let two_solutions = csharp_narrow(
            empty.path(),
            empty.path(),
            SOURCE_PATH,
            &argv(&["dotnet", "test"]),
        );
        assert_eq!(two_solutions, Narrowed::NoMatch);
        let two_solutions = csharp_narrow(
            empty.path(),
            empty.path(),
            SOURCE_PATH,
            &argv(&["dotnet", "test", "One.slnx"]),
        );
        assert!(matches!(two_solutions, Narrowed::Guess(_)));
        let two_candidates = {
            write(empty.path(), "tests/App.Tests/FooTests.cs", TEST);
            csharp_narrow(
                empty.path(),
                empty.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test", "One.slnx"]),
            )
        };
        assert_eq!(
            two_candidates,
            Narrowed::Refused("2 matching test files".to_owned())
        );
    }

    // R97: both a .sln file and a .slnx file give the projects of the solution, and malformed
    // project entries are left out.
    #[test]
    fn mu_47_csharp_solution_formats() {
        for (solution, text) in [
            (
                "Demo.slnx",
                "<Solution>\n  <Project Path=\"tests/App.Tests/App.Tests.csproj\" />\n  <Project Path=\"broken>\n</Solution>\n",
            ),
            (
                "Demo.sln",
                "Microsoft Visual Studio Solution File, Format Version 12.00\n\
             Project(\"{2150E333-8FDC-42A3-9474-1A3956D46DE8}\") = \"folder\", \"folder\", \"{00000000-0000-0000-0000-000000000001}\"\n\
             EndProject\n\
             Project(\"{FAE04EC0-301F-11D3-BF4B-00C04F79EFBC}\") = \"App.Tests\", \"tests\\App.Tests\\App.Tests.csproj\", \"{00000000-0000-0000-0000-000000000002}\"\n\
             EndProject\n\
             Project(\"malformed\n\
             EndProject\n",
            ),
        ] {
            let root = tempfile::tempdir().expect("tempdir");
            write(root.path(), solution, text);
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                TEST_PROJECT,
            );
            write(root.path(), SOURCE_PATH, SOURCE);
            write(root.path(), TEST_PATH, TEST);
            assert!(
                matches!(
                    csharp_narrow(
                        root.path(),
                        root.path(),
                        SOURCE_PATH,
                        &argv(&["dotnet", "test"])
                    ),
                    Narrowed::Guess(_)
                ),
                "{solution}"
            );
        }
    }

    // R97: the solution and its projects may lie below the folder of the source, and a solution path
    // argument is relative to the folder of the test command.
    #[test]
    fn mu_47_csharp_subfolder() {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "sub/Demo.slnx", SLNX);
        write(root.path(), "sub/src/App/App.csproj", APP_PROJECT);
        write(
            root.path(),
            "sub/tests/App.Tests/App.Tests.csproj",
            TEST_PROJECT,
        );
        write(root.path(), "sub/src/App/Foo.cs", SOURCE);
        write(root.path(), "sub/tests/App.Tests/FooTest.cs", TEST);
        let sub = root.path().join("sub");
        let source = "sub/src/App/Foo.cs";
        let found = match narrow::narrow(
            root.path(),
            &sub,
            &root.path().join(source),
            Language::CSharp,
            &argv(&["dotnet", "test"]),
        ) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(found.test_path, PathBuf::from("tests/App.Tests/FooTest.cs"));
        assert_eq!(found.command, Command::Argv(guess_words()));
        let found = match narrow::narrow(
            root.path(),
            root.path(),
            &root.path().join(source),
            Language::CSharp,
            &argv(&["dotnet", "test", "sub/Demo.slnx"]),
        ) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.test_path,
            PathBuf::from("sub/tests/App.Tests/FooTest.cs")
        );
    }

    // R97: a test project that names MSTest.Sdk is a test project, and a missing project file is not.
    #[test]
    fn mu_47_csharp_mstest_sdk_project() {
        let root = tempfile::tempdir().expect("tempdir");
        write(root.path(), "Demo.slnx", SLNX);
        write(root.path(), "src/App/App.csproj", APP_PROJECT);
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            MSTEST_PROJECT,
        );
        write(root.path(), "src/App/Foo.cs", SOURCE);
        write(root.path(), "tests/App.Tests/FooTest.cs", TEST);
        write(root.path(), "tests/App.Tests/Missing.csproj", TEST_PROJECT);
        let slnx = "<Solution>\n  <Project Path=\"src/App/App.csproj\" />\n  <Project Path=\"tests/App.Tests/App.Tests.csproj\" />\n  <Project Path=\"tests/Missing/Missing.csproj\" />\n</Solution>\n";
        write(root.path(), "Demo.slnx", slnx);
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R42, R97, R100: the matching test and .runsettings walks skip hidden folders, virtual
    // environments, node_modules, TestResults and the output folders; the conflicting class search
    // skips hidden folders and only the direct bin and obj folders of a project (F100, F105).
    #[test]
    fn mu_47_csharp_skipped_folders() {
        let root = sample();
        for folder in [".hidden", "Features/.hidden", "bin", "obj"] {
            write(
                root.path(),
                &format!("tests/App.Tests/{folder}/FooTest.cs"),
                TEST,
            );
        }
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
        for folder in [
            "node_modules",
            "TestResults",
            "Features/bin",
            "Features/obj",
        ] {
            let root = sample();
            write(
                root.path(),
                &format!("tests/App.Tests/{folder}/Other.cs"),
                "namespace MyApp;\npublic class FooTest { }\n",
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "another class in the solution has a full name that ends in App.FooTest",
                "{folder}"
            );
        }
        for folder in ["TestResults", "node_modules"] {
            let root = sample();
            fs::remove_file(root.path().join(TEST_PATH)).expect("remove test");
            write(
                root.path(),
                &format!("tests/App.Tests/{folder}/FooTest.cs"),
                TEST,
            );
            assert_eq!(
                csharp_narrow(
                    root.path(),
                    root.path(),
                    SOURCE_PATH,
                    &argv(&["dotnet", "test"])
                ),
                Narrowed::NoMatch,
                "{folder}"
            );
            let root = sample();
            write(
                root.path(),
                &format!("tests/App.Tests/{folder}/FooTest.cs"),
                TEST,
            );
            let found = matching(root.path(), &argv(&["dotnet", "test"]));
            assert_eq!(found.test_path, PathBuf::from(TEST_PATH), "{folder}");
        }
        for folder in ["bin", "obj"] {
            let root = sample();
            write(
                root.path(),
                &format!("tests/App.Tests/{folder}/Other.cs"),
                "namespace MyApp;\npublic class FooTest { }\n",
            );
            assert!(
                matches!(
                    csharp_narrow(
                        root.path(),
                        root.path(),
                        SOURCE_PATH,
                        &argv(&["dotnet", "test"])
                    ),
                    Narrowed::Guess(_)
                ),
                "{folder}"
            );
        }
        let root = sample();
        fs::remove_file(root.path().join(TEST_PATH)).expect("remove test");
        write(root.path(), "tests/App.Tests/Unit/FooTest.cs", TEST);
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
        let root = sample();
        let linked = root.path().join("tests/App.Tests/Linked");
        fs::create_dir_all(&linked).expect("mkdir");
        std::os::unix::fs::symlink(root.path().join(TEST_PATH), linked.join("FooTest.cs"))
            .expect("link file");
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R97: a loose solution item in a .slnx file is not a project, so it adds no second reading
    // of the test file and no second test project (F81).
    #[test]
    fn mu_47_csharp_solution_loose_items() {
        let root = sample();
        let slnx = "<Solution>\n  <Folder Name=\"/Solution Items/\">\n    <File Path=\"README.md\" />\n    <File Path=\"Directory.Packages.props\" />\n  </Folder>\n  <Project Path=\"src/App/App.csproj\" />\n  <Project Path=\"tests/App.Tests/App.Tests.csproj\" />\n</Solution>\n";
        write(root.path(), "Demo.slnx", slnx);
        write(root.path(), "README.md", "# Demo\n");
        write(
            root.path(),
            "Directory.Packages.props",
            "<Project><ItemGroup><PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" /></ItemGroup></Project>\n",
        );
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R97: a project folder that contains a nested test project reads each source file once, for
    // the deepest project (F82).
    #[test]
    fn mu_47_csharp_nested_project_folders() {
        let root = tempfile::tempdir().expect("tempdir");
        let slnx = "<Solution>\n  <Project Path=\"App.csproj\" />\n  <Project Path=\"Tests/App.Tests.csproj\" />\n</Solution>\n";
        write(root.path(), "Demo.slnx", slnx);
        write(root.path(), "App.csproj", APP_PROJECT);
        write(root.path(), "Tests/App.Tests.csproj", TEST_PROJECT);
        write(root.path(), "src/App/Foo.cs", SOURCE);
        write(root.path(), "Tests/FooTest.cs", TEST);
        let found = matching(root.path(), &argv(&["dotnet", "test"]));
        assert_eq!(found.test_path, PathBuf::from("Tests/FooTest.cs"));
        assert_eq!(found.command, Command::Argv(guess_words()));

        write(
            root.path(),
            "Tests/Other.cs",
            "namespace MyApp;\npublic class FooTest { }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "another class in the solution has a full name that ends in App.FooTest"
        );
    }

    // R46, R100: a filter or run settings property in the environment of the command or in the
    // inherited process environment refuses the guess (F89).
    #[test]
    fn mu_47_csharp_environment_filter_property() {
        let root = sample();
        for command in [
            argv(&["VSTestTestCaseFilter=TestCategory=Fast", "dotnet", "test"]),
            argv(&["RunSettingsFilePath=x.runsettings", "dotnet", "test"]),
            argv(&["RunSettingsFile=x.runsettings", "dotnet", "test"]),
            argv(&["vstesttestcasefilter=TestCategory=Fast", "dotnet", "test"]),
            Command::Shell("VSTestTestCaseFilter=TestCategory=Fast dotnet test".to_owned()),
        ] {
            assert_eq!(
                refused(root.path(), &command),
                "the environment sets a test filter or run settings property",
                "{command:?}"
            );
        }

        let root = project();
        write(root.path(), "Demo.slnx", SLNX);
        write(root.path(), "src/App/App.csproj", APP_PROJECT);
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            TEST_PROJECT,
        );
        write(root.path(), SOURCE_PATH, SOURCE);
        write(root.path(), TEST_PATH, TEST);
        let bin = tempfile::tempdir().expect("bin");
        let dotnet = bin.path().join("dotnet");
        fs::write(
        &dotnet,
        "#!/bin/sh\necho 'Passed!  - Failed: 0, Passed: 1, Skipped: 0, Total: 1, Duration: 1 ms - App.dll'\n",
    )
    .expect("write fake dotnet");
        let mut permissions = fs::metadata(&dotnet).expect("meta").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&dotnet, permissions).expect("chmod fake dotnet");
        let path = format!(
            "{}:{}",
            bin.path().display(),
            std::env::var("PATH").unwrap_or_default()
        );
        for (name, value) in [
            ("VSTestTestCaseFilter", "TestCategory=Fast"),
            ("vstesttestcasefilter", "TestCategory=Fast"),
            ("RunSettingsFilePath", "x.runsettings"),
            ("RunSettingsFile", "x.runsettings"),
        ] {
            let out = run_env(
                root.path(),
                &[
                    "--no-coverage",
                    "--mutate-all",
                    "--max-workers",
                    "1",
                    SOURCE_PATH,
                ],
                &[("PATH", path.as_str()), (name, value)],
            );
            assert!(
            out.stderr.lines().any(|line| line
                == "No matching test first: the environment sets a test filter or run settings property"),
            "{name}:\n{}",
            out.stderr
        );
            assert!(
                !out.stderr.contains("Matching test first:"),
                "{name}:\n{}",
                out.stderr
            );
        }
    }

    // R100: the filter ignores letter case, so another class whose full name ends in the suffix
    // with other capital letters refuses the guess (F90).
    #[test]
    fn mu_47_csharp_case_insensitive_filter() {
        for (namespace, class) in [
            ("Webapp", "FooTest"),
            ("App", "Footest"),
            ("app", "FooTest"),
        ] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/Other.cs",
                &format!("namespace {namespace};\npublic class {class} {{ }}\n"),
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "another class in the solution has a full name that ends in App.FooTest",
                "{namespace}.{class}"
            );
        }
    }

    // R46, R100: a source file, part file or build file with bytes that are not UTF-8 still
    // refuses the guess (F91), also when it is UTF-16 with a byte order mark (F96).
    #[test]
    fn mu_47_csharp_non_utf8_files() {
        let root = sample();
        write(
            root.path(),
            TEST_PATH,
            "namespace App;\npublic partial class FooTest\n{\n}\n",
        );
        let part = root.path().join("tests/App.Tests/Part.cs");
        fs::write(
            &part,
            b"namespace App;\n// caf\xe9\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        )
        .expect("write part");
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );

        let root = sample();
        let props = root.path().join("Directory.Build.props");
        fs::write(
        &props,
        b"<Project><PropertyGroup><VSTestTestCaseFilter>x</VSTestTestCaseFilter><!-- caf\xe9 --></PropertyGroup></Project>\n",
    )
    .expect("write props");
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a project file sets a test filter or run settings property"
        );

        let part_text = "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n";
        for bytes in [utf16(part_text, false), utf16(part_text, true)] {
            let root = sample();
            write(
                root.path(),
                TEST_PATH,
                "namespace App;\npublic partial class FooTest\n{\n}\n",
            );
            let part = root.path().join("tests/App.Tests/Part.cs");
            fs::write(&part, bytes).expect("write part");
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a file that declares the test class holds Explicit"
            );
        }

        let props_text = "<Project><PropertyGroup><VSTestTestCaseFilter>x</VSTestTestCaseFilter></PropertyGroup></Project>\n";
        for bytes in [utf16(props_text, false), utf16(props_text, true)] {
            let root = sample();
            let props = root.path().join("Directory.Build.props");
            fs::write(&props, bytes).expect("write props");
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a project file sets a test filter or run settings property"
            );
        }
    }

    fn utf16(text: &str, big_endian: bool) -> Vec<u8> {
        let mut bytes = if big_endian {
            vec![0xFE, 0xFF]
        } else {
            vec![0xFF, 0xFE]
        };
        for unit in text.encode_utf16() {
            if big_endian {
                bytes.extend_from_slice(&unit.to_be_bytes());
            } else {
                bytes.extend_from_slice(&unit.to_le_bytes());
            }
        }
        bytes
    }

    // R100: the property names of the build tool ignore letter case (F92).
    #[test]
    fn mu_47_csharp_filter_property_case() {
        for (file, text) in [
            (
                "tests/App.Tests/App.Tests.csproj",
                "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <vstesttestcasefilter>x</vstesttestcasefilter>\n  </PropertyGroup>\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n  </ItemGroup>\n</Project>\n",
            ),
            (
                "Directory.Build.props",
                "<Project><PropertyGroup><RUNSETTINGSFILEPATH>x</RUNSETTINGSFILEPATH></PropertyGroup></Project>\n",
            ),
            (
                "Directory.Build.targets",
                "<Project><PropertyGroup><RunSettingsFile>x</RunSettingsFile></PropertyGroup></Project>\n",
            ),
        ] {
            let root = sample();
            write(root.path(), file, text);
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a project file sets a test filter or run settings property",
                "{file}"
            );
        }
    }

    // R46, R100: another namespace in the solution holds a part that the filter matches, also when
    // the matching name is in the middle of the namespace (F97).
    #[test]
    fn mu_47_csharp_deeper_namespace_filter_conflict() {
        for namespace in ["MyApp.FooTest.Slow", "App.FooTest.Slow"] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/Other.cs",
                &format!("namespace {namespace};\npublic class Cases {{ }}\n"),
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "another namespace in the solution ends in App.FooTest or holds it before a dot",
                "{namespace}"
            );
        }
    }

    // R100: the .runsettings walk enters subfolders and skips hidden folders.
    #[test]
    fn mu_47_csharp_runsettings_folders() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/sub/test.runsettings",
            "<RunSettings/>\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "the project has a .runsettings file"
        );
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/.hidden/test.runsettings",
            "<RunSettings/>\n",
        );
        write(
            root.path(),
            "tests/App.Tests/sub/.hidden/test.runsettings",
            "<RunSettings/>\n",
        );
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }
    // R100: a filter property in Directory.Build.props or Directory.Build.targets above the root
    // of the run refuses the guess (F102).
    #[test]
    fn mu_47_csharp_filter_property_above_root() {
        for name in ["Directory.Build.props", "Directory.Build.targets"] {
            let outer = tempfile::tempdir().expect("tempdir");
            write(
                outer.path(),
                name,
                "<Project><PropertyGroup><VSTestTestCaseFilter>x</VSTestTestCaseFilter></PropertyGroup></Project>\n",
            );
            let root = outer.path().join("sub");
            write(&root, "Demo.slnx", SLNX);
            write(&root, "src/App/App.csproj", APP_PROJECT);
            write(&root, "tests/App.Tests/App.Tests.csproj", TEST_PROJECT);
            write(&root, "src/App/Foo.cs", SOURCE);
            write(&root, "tests/App.Tests/FooTest.cs", TEST);
            assert_eq!(
                refused(&root, &argv(&["dotnet", "test"])),
                "a project file sets a test filter or run settings property",
                "{name}"
            );
        }
    }

    // R100: a record is a class too, so it conflicts by a longer class name or by its namespace,
    // and a nested class or record is not a top level class (F103).
    #[test]
    fn mu_47_csharp_record_conflicts() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/Other.cs",
            "namespace MyApp;\npublic record FooTest { }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "another class in the solution has a full name that ends in App.FooTest"
        );
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/Other.cs",
            "namespace MyApp.FooTest.Slow;\npublic record Cases { }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "another namespace in the solution ends in App.FooTest or holds it before a dot"
        );
        for text in [
            "namespace MyApp;\npublic class Outer { public record FooTest { } }\n",
            "namespace MyApp;\npublic record Outer { public class FooTest { } }\n",
        ] {
            let root = sample();
            write(root.path(), "tests/App.Tests/Other.cs", text);
            assert!(matches!(
                csharp_narrow(
                    root.path(),
                    root.path(),
                    SOURCE_PATH,
                    &argv(&["dotnet", "test"])
                ),
                Narrowed::Guess(_)
            ));
        }
    }

    // R97, R100: a test project that adds C# files from a folder outside the project with a
    // Compile Include item is searched for class parts and conflicting classes (F104).
    #[test]
    fn mu_47_csharp_compile_include() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"..\\Shared\\**\\*.cs;\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Deep/Nested/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"..\\Shared\\F*o*.cs\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Foo.cs",
            "namespace MyApp;\npublic class FooTest { }\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "another class in the solution has a full name that ends in App.FooTest"
        );
        for (pattern, decoy) in [
            ("..\\Shared\\Foo*.cs", "Xoo.cs"),
            ("..\\Shared\\Foo*Tests.cs", "FooTest.cs"),
            ("..\\Shared\\F*o*.cs", "Fbar.cs"),
        ] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"{pattern}\" />\n  </ItemGroup>\n</Project>\n"
                ),
            );
            write(
                root.path(),
                &format!("tests/Shared/{decoy}"),
                "namespace MyApp;\npublic class FooTest { }\n",
            );
            assert!(
                matches!(
                    csharp_narrow(
                        root.path(),
                        root.path(),
                        SOURCE_PATH,
                        &argv(&["dotnet", "test"])
                    ),
                    Narrowed::Guess(_)
                ),
                "{pattern}"
            );
        }
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <compile include='..\\Extra\\Only.cs' />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Extra/Only.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Remove=\"..\\Shared\\Part.cs\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R97, R100: a Compile Include value with a property reference, an item reference or a `?`
    // wildcard cannot be resolved, so it refuses the guess (F104).
    #[test]
    fn mu_47_csharp_compile_include_unresolved() {
        for pattern in [
            "..\\Shared\\$(SharedDir)\\Part.cs",
            "..\\Shared\\@(SharedTests)",
            "..\\Shared\\Foo?.cs",
        ] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"{pattern}\" />\n  </ItemGroup>\n</Project>\n"
                ),
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a project file has a Compile Include value that cannot be resolved",
                "{pattern}"
            );
        }
    }

    // R97, R100: a Compile Include pattern that ends in `**` takes every file below that folder,
    // and a `>` inside an attribute value before Include does not hide the Include (F104).
    #[test]
    fn mu_47_csharp_compile_include_glob_and_condition() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"..\\Shared\\**\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Deep/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Condition=\"'$(N)' > '1'\" Include=\"..\\Extra\\Only.cs\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Extra/Only.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"..\\Shared\\Fo*\\Part.cs\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Foo/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        write(root.path(), "tests/Shared/Foo.txt", "not C#\n");
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );
    }

    // R97, R100: a Directory.Build.props or an imported shared items file that adds C# files from
    // another folder is searched, and an import cycle stops (F108).
    #[test]
    fn mu_47_csharp_shared_build_compile_includes() {
        for file in [
            "tests/Directory.Build.props",
            "tests/Directory.Build.targets",
        ] {
            let root = sample();
            write(
                root.path(),
                file,
                "<Project>\n  <ItemGroup>\n    <Compile Include=\"..\\Shared\\Part.cs\" />\n  </ItemGroup>\n</Project>\n",
            );
            write(
                root.path(),
                "tests/Shared/Part.cs",
                "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a file that declares the test class holds Explicit",
                "{file}"
            );
        }
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Condition=\"'1'=='1'\" Project='..\\Shared\\Shared.projitems' />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Shared.projitems",
            "<Project>\n  <Import Project=\"Shared.projitems\" />\n  <ItemGroup>\n    <Compile Include=\"..\\Shared\\Part.cs\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Project=\"..\\Shared\\Shared.projitems\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Shared.projitems",
            "<Project>\n  <ItemGroup>\n    <Compile Include=\"$(MSBuildThisFileDirectory)Part.cs\" />\n  </ItemGroup>\n</Project>\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a project file has a Compile Include value that cannot be resolved"
        );
    }

    // R42: a Python virtual environment folder below a test project is not searched for the
    // matching test or a `.runsettings` file (F105).
    #[test]
    fn mu_47_csharp_virtualenv_folder() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/venv/pyvenv.cfg",
            "home = /usr/bin\n",
        );
        write(
            root.path(),
            "tests/App.Tests/venv/FooTest.cs",
            "namespace App;\npublic class FooTest { }\n",
        );
        write(
            root.path(),
            "tests/App.Tests/venv/test.runsettings",
            "<RunSettings/>\n",
        );
        let found = matching(root.path(), &argv(&["dotnet", "test"]));
        assert_eq!(found.test_path, PathBuf::from(TEST_PATH));
    }

    // R97, R100: a Compile Include recursive glob does not follow a folder link cycle (F109).
    #[test]
    fn mu_47_csharp_compile_include_link_cycle() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"..\\Shared\\**\\*.cs\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Shared/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        let loop_path = root.path().join("tests/Shared/loop");
        std::os::unix::fs::symlink(root.path().join("tests/Shared"), &loop_path).expect("link dir");
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"..\\Shared\\**\\*.cs\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "tests/Outside/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        let shared = root.path().join("tests/Shared");
        fs::create_dir_all(&shared).expect("shared folder");
        std::os::unix::fs::symlink(root.path().join("tests/Outside"), shared.join("Linked"))
            .expect("link dir");
        assert!(
            matches!(
                csharp_narrow(
                    root.path(),
                    root.path(),
                    SOURCE_PATH,
                    &argv(&["dotnet", "test"])
                ),
                Narrowed::Guess(_)
            ),
            "the search follows a folder link to a file that holds Explicit"
        );
    }

    // R97, R100: an Import value with a star wildcard or a semicolon list is searched (F115).
    #[test]
    fn mu_47_csharp_import_wildcard_and_list() {
        for (import, second) in [
            ("..\\Shared\\*.projitems", None),
            (
                "..\\Shared\\A.projitems;..\\Shared\\B.projitems",
                Some("<Project />\n"),
            ),
        ] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Project=\"{import}\" />\n  </ItemGroup>\n</Project>\n"
                ),
            );
            if let Some(text) = second {
                write(root.path(), "tests/Shared/A.projitems", text);
            }
            let name = if second.is_some() {
                "B.projitems"
            } else {
                "Shared.projitems"
            };
            write(
                root.path(),
                &format!("tests/Shared/{name}"),
                "<Project>\n  <ItemGroup>\n    <Compile Include=\"..\\Shared\\Part.cs\" />\n  </ItemGroup>\n</Project>\n",
            );
            write(
                root.path(),
                "tests/Shared/Part.cs",
                "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a file that declares the test class holds Explicit",
                "{import}"
            );
        }
    }

    // R97, R100: an Import value with a property reference, an item reference or a `?` wildcard
    // refuses the guess (F110).
    #[test]
    fn mu_47_csharp_import_unresolved() {
        for import in [
            "..\\Shared\\$(SharedDir)\\Shared.projitems",
            "..\\Shared\\@(SharedImports)",
            "..\\Shared\\Shared?.projitems",
            "..\\Shared\\$(Dir)\\Directory.Build.props",
            "$([MSBuild]::GetPathOfFileAbove('Other.props', '$(MSBuildThisFileDirectory)../'))",
            "$([MSBuild]::GetPathOfFileAbove('Directory.Build.props)",
            "$([MSBuild]::GetPathOfFileAbove(Directory.Build.props))",
            "$([MSBuild]::GetPathOfFileAbove())",
        ] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Project=\"{import}\" />\n  </ItemGroup>\n</Project>\n"
                ),
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a project file has an Import value that cannot be resolved",
                "{import}"
            );
        }
    }

    // R97, R100: the documented GetPathOfFileAbove import of Directory.Build.props resolves,
    // because the port already reads shared build files above the project (F116).
    #[test]
    fn mu_47_csharp_import_above_chain() {
        for name in ["Directory.Build.props", "Directory.Build.targets"] {
            let chain = format!(
                "<Import Project=\"$([MSBuild]::GetPathOfFileAbove('{name}', '$(MSBuildThisFileDirectory)../'))\" />"
            );
            let project = |value: &str| {
                format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    {value}\n  </ItemGroup>\n</Project>\n"
                )
            };
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &project(&chain),
            );
            assert!(
                matches!(
                    csharp_narrow(
                        root.path(),
                        root.path(),
                        SOURCE_PATH,
                        &argv(&["dotnet", "test"])
                    ),
                    Narrowed::Guess(_)
                ),
                "the chain import refuses the guess for {name}"
            );
            let root = sample();
            write(
                root.path(),
                &format!("tests/{name}"),
                "<Project><PropertyGroup><VSTestTestCaseFilter>x</VSTestTestCaseFilter></PropertyGroup></Project>\n",
            );
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &project(&chain),
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a project file sets a test filter or run settings property",
                "{name}"
            );
        }
    }

    // R97, R100: an unresolved GetPathOfFileAbove import is skipped only when the project file or
    // a Directory.Build.props or Directory.Build.targets file above the project holds it, and the
    // file name argument is exactly Directory.Build.props or Directory.Build.targets (F120).
    #[test]
    fn mu_47_csharp_import_shared_build_closed() {
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Project=\"..\\..\\build\\sub\\common.props\" />\n  </ItemGroup>\n</Project>\n",
        );
        write(
            root.path(),
            "build/sub/common.props",
            "<Project>\n  <Import Project=\"$([MSBuild]::GetPathOfFileAbove('Directory.Build.props', '$(MSBuildThisFileDirectory)../'))\" />\n</Project>\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a project file has an Import value that cannot be resolved"
        );
        for import in [
            "$([MSBuild]::GetPathOfFileAbove('Directory.Build.props', '$(MSBuildThisFileDirectory)../../build/sub'))",
            "$([System.IO.Path]::GetDirectoryName($([MSBuild]::GetPathOfFileAbove('Directory.Build.props', '$(MSBuildThisFileDirectory)../'))))/eng/Shared.props",
            "$([MSBuild]::GetPathOfFileAbove('Directory.Build.props', '../'))",
            "$([MSBuild]::GetPathOfFileAbove('Directory.Build.props'))",
        ] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Project=\"{import}\" />\n  </ItemGroup>\n</Project>\n"
                ),
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a project file has an Import value that cannot be resolved",
                "{import}"
            );
        }
        for name in [
            "My.Directory.Build.props",
            "Directory.Build.props.extra",
            "Directory.Build.targets.extra",
        ] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Project=\"$([MSBuild]::GetPathOfFileAbove('{name}', '$(MSBuildThisFileDirectory)../'))\" />\n  </ItemGroup>\n</Project>\n"
                ),
            );
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a project file has an Import value that cannot be resolved",
                "{name}"
            );
        }
        for name in ["Directory.Build.props", "Directory.Build.targets"] {
            let root = sample();
            write(
                root.path(),
                &format!("tests/{name}"),
                &format!(
                    "<Project>\n  <Import Project=\"$([MSBuild]::GetPathOfFileAbove('{name}', '$(MSBuildThisFileDirectory)../'))\" />\n</Project>\n"
                ),
            );
            assert!(
                matches!(
                    csharp_narrow(
                        root.path(),
                        root.path(),
                        SOURCE_PATH,
                        &argv(&["dotnet", "test"])
                    ),
                    Narrowed::Guess(_)
                ),
                "the shared build file {name} above the project refuses the guess"
            );
        }
        let root = sample();
        write(
            root.path(),
            "tests/App.Tests/App.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Import Project='$([MSBuild]::GetPathOfFileAbove( \"Directory.Build.props\", \"$(MSBuildThisFileDirectory)../\"))' />\n  </ItemGroup>\n</Project>\n",
        );
        assert!(matches!(
            csharp_narrow(
                root.path(),
                root.path(),
                SOURCE_PATH,
                &argv(&["dotnet", "test"])
            ),
            Narrowed::Guess(_)
        ));
    }

    // R97, R100: a Compile Include wildcard finds a source file that is a link (F117).
    #[test]
    fn mu_47_csharp_compile_include_link_file() {
        for pattern in ["..\\Shared\\*.cs", "..\\Shared\\**"] {
            let root = sample();
            write(
                root.path(),
                "tests/App.Tests/App.Tests.csproj",
                &format!(
                    "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.12.0\" />\n    <Compile Include=\"{pattern}\" />\n  </ItemGroup>\n</Project>\n"
                ),
            );
            let outside = root.path().join("Outside.cs");
            fs::write(
                &outside,
                "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
            )
            .expect("write linked file");
            let shared = root.path().join("tests/Shared");
            fs::create_dir_all(&shared).expect("shared folder");
            std::os::unix::fs::symlink(&outside, shared.join("Linked.cs")).expect("link file");
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a file that declares the test class holds Explicit",
                "{pattern}"
            );
        }
    }

    // R97, R100: a linked source file directly in a project folder is searched (F123).
    #[test]
    fn mu_47_csharp_linked_source_file() {
        let root = sample();
        write(
            root.path(),
            "shared/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    /* Explicit */\n}\n",
        );
        let target = root.path().join("shared/Part.cs");
        let link = root.path().join("tests/App.Tests/Part.cs");
        std::os::unix::fs::symlink(target, link).expect("link file");
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );
    }

    // R100: the long form `ExplicitAttribute` and Unicode escapes in the name refuse the guess
    // (F131). A longer word or a different escape keeps the guess.
    #[test]
    fn mu_47_csharp_explicit_long_and_escaped() {
        for text in [
            "namespace App;\n[ExplicitAttribute]\npublic class FooTest\n{\n}\n",
            "namespace App;\n[System.Runtime.Serialization.ExplicitAttribute]\npublic class FooTest\n{\n}\n",
            "namespace App;\n[\\u0045xplicit]\npublic class FooTest\n{\n}\n",
            "namespace App;\n[Exp\\u006Cicit]\npublic class FooTest\n{\n}\n",
            "namespace App;\n[\\U00000045xplicit]\npublic class FooTest\n{\n}\n",
            "namespace App;\n[ExplicitAttr\\u0069bute]\npublic class FooTest\n{\n}\n",
            "namespace App;\n[\\u0045xplicitAttribute]\npublic class FooTest\n{\n}\n",
            "namespace App;\npublic class FooTest\n{\n    /* \\u0045xplicit */\n}\n",
        ] {
            let root = sample();
            write(root.path(), TEST_PATH, text);
            assert_eq!(
                refused(root.path(), &argv(&["dotnet", "test"])),
                "a file that declares the test class holds Explicit",
                "{text:?}"
            );
        }

        let root = sample();
        write(
            root.path(),
            TEST_PATH,
            "namespace App;\npublic partial class FooTest\n{\n}\n",
        );
        write(
            root.path(),
            "tests/App.Tests/Part.cs",
            "namespace App;\npublic partial class FooTest\n{\n    void Call() { var value = 1; /* \\u0045xplicitAttribute */ }\n}\n",
        );
        assert_eq!(
            refused(root.path(), &argv(&["dotnet", "test"])),
            "a file that declares the test class holds Explicit"
        );

        let root = sample();
        for text in [
            "namespace App;\npublic class FooTest\n{\n    public bool ExplicitAttributeThing() => true;\n}\n",
            "namespace App;\npublic class FooTest\n{\n    public bool MyExplicitAttribute() => true;\n}\n",
            "namespace App;\npublic class FooTest\n{\n    // \\u0045xplicitly\n}\n",
            "namespace App;\npublic class FooTest\n{\n    // My\\u0045xplicit\n}\n",
            "namespace App;\npublic class FooTest\n{\n    // \\x45xplicit \\u12 \\U0001 \\q \\uD800\n}\n",
            "namespace App;\npublic class FooTest\n{\n}\n// \\",
        ] {
            write(root.path(), TEST_PATH, text);
            assert!(
                matches!(
                    csharp_narrow(
                        root.path(),
                        root.path(),
                        SOURCE_PATH,
                        &argv(&["dotnet", "test"])
                    ),
                    Narrowed::Guess(_)
                ),
                "{text:?}"
            );
        }
    }
}
