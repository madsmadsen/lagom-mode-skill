// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-47: the guessed command that runs the matching test first.
//!
//! It reads files and runs no process, so its unit tests need no toolchain.

use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::model::Language;
use crate::runner::Command;

/// How mutator sees that a guessed run ran at least one test.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestCheck {
    /// Cargo: a `running N tests` line with N above 0.
    RunningTests,
}

/// What mutator saw in the output of a checked run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckResult {
    /// At least one test ran.
    Ran,
    /// The run showed no test.
    NoTest,
    /// The output held a line that mutator cannot read.
    Unreadable,
}

/// A guessed command and the check that a test ran.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Guess {
    /// The full command with the narrowing arguments.
    pub command: Command,
    /// How to see that the guessed run ran at least one test.
    pub check: TestCheck,
    /// The matching test file, relative to the folder of the test command.
    pub test_path: PathBuf,
}

/// What the matching test search and the checks give.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Narrowed {
    /// A guessed command that mutator can prove.
    Guess(Guess),
    /// A matching file exists, and a condition refuses a guess. The text is the reason.
    Refused(String),
    /// No matching test file below the folder of the test command.
    NoMatch,
}

/// The guessed command of `command` for `source`, or why there is none. The paths are
/// resolved first, so the result does not depend on the current working directory.
pub fn narrow(
    root: &Path,
    cwd: &Path,
    source: &Path,
    language: Language,
    command: &Command,
) -> Narrowed {
    match language {
        Language::Rust => rust::narrow(root, cwd, source, command),
        _ => Narrowed::NoMatch,
    }
}

/// Reads the output of a checked guessed run.
pub fn check_output(check: TestCheck, output: &str) -> CheckResult {
    match check {
        TestCheck::RunningTests => running_tests(output),
    }
}

/// Reads Cargo's `running N tests` lines. A valid line with a number above 0 shows that a test
/// ran. A line that starts with `running ` but does not hold a number and a test word makes the
/// output unreadable, unless another line shows that a test ran.
fn running_tests(output: &str) -> CheckResult {
    let mut ran = false;
    let mut unreadable = false;
    for line in output.lines() {
        let Some(rest) = line.trim().strip_prefix("running ") else {
            continue;
        };
        let Some((count, word)) = rest.split_once(' ') else {
            unreadable = true;
            continue;
        };
        if word != "tests" && word != "test" {
            unreadable = true;
            continue;
        }
        match count.parse::<usize>() {
            Ok(number) if number > 0 => ran = true,
            Ok(_) => {}
            Err(_) => unreadable = true,
        }
    }
    if ran {
        CheckResult::Ran
    } else if unreadable {
        CheckResult::Unreadable
    } else {
        CheckResult::NoTest
    }
}

fn absolute(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// The Rust rules of MU-47.
mod rust {
    use super::*;

    const RUNNER: [&str; 2] = ["cargo", "test"];

    /// The boolean flags of the Rust table.
    const FLAGS: [&str; 7] = [
        "--all-features",
        "--no-default-features",
        "--release",
        "--locked",
        "--offline",
        "--frozen",
        "-q",
    ];

    /// The flags of the Rust table that take a value of their own.
    const VALUE_FLAGS: [&str; 4] = ["-p", "--package", "--features", "-j"];

    enum FoundTest {
        None,
        One(PathBuf),
        Refused(String),
    }

    pub(super) fn narrow(root: &Path, cwd: &Path, source: &Path, command: &Command) -> Narrowed {
        let root = absolute(root);
        let cwd = absolute(cwd);
        let source = absolute(source);
        let Some(stem) = source.file_stem().and_then(OsStr::to_str) else {
            return Narrowed::NoMatch;
        };
        let package = package_dir(&root, &source);
        let test = match find_test(&root, &cwd, stem, package.as_deref()) {
            FoundTest::None => return Narrowed::NoMatch,
            FoundTest::One(path) => path,
            FoundTest::Refused(reason) => return Narrowed::Refused(reason),
        };
        let test_path = test.strip_prefix(&cwd).unwrap_or(&test).to_path_buf();
        let package = match package {
            Some(package) => package,
            None => {
                return Narrowed::Refused("the source file is not in a Cargo package".to_owned());
            }
        };
        if !is_direct_package_test(&package, &test) {
            return Narrowed::Refused(format!(
                "the matching test {stem}.rs is not in the package tests folder"
            ));
        }
        if let Some(reason) = source_problem(&source, &package, stem) {
            return Narrowed::Refused(reason);
        }
        if !safe_test_name(stem) {
            return Narrowed::Refused(
                "the test name is not made of ASCII letters, digits, _ and -".to_owned(),
            );
        }
        if let Err(reason) = validate_command(command, &package, &cwd) {
            return Narrowed::Refused(reason);
        }
        Narrowed::Guess(Guess {
            command: with_test(command, stem),
            check: TestCheck::RunningTests,
            test_path,
        })
    }

    /// Checks the command and the package rules of the Rust table.
    fn validate_command(command: &Command, package: &Path, cwd: &Path) -> Result<(), String> {
        let parsed = parse_words(command)?;
        let Some(name) = package_name(package) else {
            return Err("the package has no name in Cargo.toml".to_owned());
        };
        package_allows(&parsed, &name, package, cwd)
    }

    /// The exactly one matching test file below `cwd`, or why there is no guess.
    fn find_test(root: &Path, cwd: &Path, stem: &str, package: Option<&Path>) -> FoundTest {
        let tests = matching_tests(root, cwd, stem, package);
        match tests.len() {
            0 => FoundTest::None,
            1 => FoundTest::One(tests[0].clone()),
            count => FoundTest::Refused(format!("{count} matching test files")),
        }
    }

    /// The source shape and target conditions of the Rust table.
    fn source_problem(source: &Path, package: &Path, stem: &str) -> Option<String> {
        if let Err(reason) = check_source(source, package) {
            return Some(reason);
        }
        target_has_no_tests(package, stem).then(|| format!("the target {stem} has test = false"))
    }

    /// The package condition of the Rust table.
    fn package_allows(
        parsed: &Parsed,
        name: &str,
        package: &Path,
        cwd: &Path,
    ) -> Result<(), String> {
        match &parsed.package {
            Some(selected) if selected != name => {
                Err("the command names another package".to_owned())
            }
            Some(_) => Ok(()),
            None if package != cwd => {
                Err("the package of the file is not in the folder of the command".to_owned())
            }
            None => Ok(()),
        }
    }

    /// A test name that is safe as a flag value and adds nothing to a shell command.
    fn safe_test_name(name: &str) -> bool {
        !name.starts_with('-')
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
    }

    /// The full command with `--test <stem>` at its end.
    fn with_test(command: &Command, stem: &str) -> Command {
        match command {
            Command::Shell(text) => Command::Shell(format!("{} --test {stem}", text.trim())),
            Command::Argv(parts) => {
                let mut guessed = parts.clone();
                guessed.push("--test".to_owned());
                guessed.push(stem.to_owned());
                Command::Argv(guessed)
            }
        }
    }

    /// The Cargo package folder of `source`: the nearest ancestor up to `root` with Cargo.toml.
    fn package_dir(root: &Path, source: &Path) -> Option<PathBuf> {
        let mut current = source.parent()?.to_path_buf();
        loop {
            if current.join("Cargo.toml").is_file() {
                return Some(current);
            }
            if current == root {
                return None;
            }
            let parent = current.parent()?;
            if !parent.starts_with(root) {
                return None;
            }
            current = parent.to_path_buf();
        }
    }

    /// The source path shape of the Rust table: `<package>/src/<name>.rs`.
    fn check_source(source: &Path, package: &Path) -> Result<(), String> {
        let name = source_name(source)?;
        let relative = source
            .strip_prefix(package)
            .map_err(|_| "the source file is outside its Cargo package".to_owned())?;
        check_source_path(relative, name)
    }

    fn source_name(source: &Path) -> Result<&str, String> {
        let name = source
            .file_name()
            .and_then(OsStr::to_str)
            .ok_or_else(|| "the source file has no name".to_owned())?;
        if name == "lib.rs" || name == "main.rs" {
            return Err(format!("the source file is {name}"));
        }
        Ok(name)
    }

    fn check_source_path(relative: &Path, name: &str) -> Result<(), String> {
        let parts: Vec<&str> = relative
            .components()
            .filter_map(|part| match part {
                Component::Normal(name) => name.to_str(),
                _ => None,
            })
            .collect();
        if parts.first().copied() != Some("src") {
            return Err("the source file is not src/<name>.rs".to_owned());
        }
        if matches!(parts.as_slice(), ["src", file] if *file == name) {
            return Ok(());
        }
        Err("the source file is in a subfolder of src".to_owned())
    }

    /// The matching test files below `cwd`: a file `<stem>.rs` in a folder named `tests` of
    /// the package of the source file. Hidden folders, virtual environments, node_modules and
    /// build output are not entered.
    fn matching_tests(root: &Path, cwd: &Path, stem: &str, package: Option<&Path>) -> Vec<PathBuf> {
        let wanted = format!("{stem}.rs");
        let mut found = Vec::new();
        let mut pending = vec![cwd.to_path_buf()];
        while let Some(current) = pending.pop() {
            let Ok(entries) = fs::read_dir(&current) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    pending.extend(dir_to_visit(&path));
                } else if kind.is_file()
                    && entry.file_name() == wanted.as_str()
                    && is_package_test(root, &path, package)
                {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    /// The folder to search next: a directory that the search enters.
    fn dir_to_visit(path: &Path) -> Option<PathBuf> {
        let name = path.file_name()?.to_str()?;
        (!skipped_dir(name)).then(|| path.to_path_buf())
    }

    /// True for a `<stem>.rs` file in a `tests` folder whose nearest Cargo package is the package
    /// of the source file.
    fn is_package_test(root: &Path, path: &Path, package: Option<&Path>) -> bool {
        let in_tests = path
            .parent()
            .and_then(Path::file_name)
            .and_then(OsStr::to_str)
            == Some("tests");
        let own = match package {
            Some(package) => package_dir(root, path).as_deref() == Some(package),
            None => true,
        };
        in_tests && own
    }

    /// True when a single matching file is directly `<package>/tests/<stem>.rs`.
    fn is_direct_package_test(package: &Path, path: &Path) -> bool {
        path.parent() == Some(package.join("tests").as_path())
    }

    /// True for a folder that the search does not enter (MU-47 rule 42).
    fn skipped_dir(name: &str) -> bool {
        name.starts_with('.')
            || matches!(
                name,
                "venv" | "env" | "node_modules" | "target" | "dist" | "build" | "out" | "coverage"
            )
    }

    /// The section name of a header line, without an inline comment.
    fn section_name(line: &str) -> String {
        line.split('#').next().unwrap_or("").trim().to_owned()
    }

    /// Reads the `name` value of the `[package]` section of Cargo.toml.
    fn package_name(package: &Path) -> Option<String> {
        let text = fs::read_to_string(package.join("Cargo.toml")).ok()?;
        let mut section = String::new();
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = section_name(line);
                continue;
            }
            if section == "[package]" {
                if let Some(value) = value_of(line, "name") {
                    return Some(value);
                }
            }
        }
        None
    }

    /// True when a `[[test]]` target with the name `stem` sets `test = false`.
    pub(super) fn target_has_no_tests(package: &Path, stem: &str) -> bool {
        let Ok(text) = fs::read_to_string(package.join("Cargo.toml")) else {
            return false;
        };
        let mut section = String::new();
        let mut name: Option<String> = None;
        let mut test: Option<String> = None;
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                if block_disabled(
                    section == "[[test]]",
                    &name,
                    test.as_deref() == Some("false"),
                    stem,
                ) {
                    return true;
                }
                section = section_name(line);
                name = None;
                test = None;
            } else if section == "[[test]]" {
                if let Some(value) = value_of(line, "name") {
                    name = Some(value);
                } else if let Some(value) = word_of(line, "test") {
                    test = Some(value);
                }
            }
        }
        block_disabled(
            section == "[[test]]",
            &name,
            test.as_deref() == Some("false"),
            stem,
        )
    }

    fn block_disabled(is_test: bool, name: &Option<String>, disabled: bool, stem: &str) -> bool {
        is_test && name.as_deref() == Some(stem) && disabled
    }

    /// The quoted value of `key = "value"` on one line.
    fn value_of(line: &str, key: &str) -> Option<String> {
        let (found, value) = line.split_once('=')?;
        if found.trim() != key {
            return None;
        }
        let value = value.trim();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let rest = &value[1..];
        let end = rest.find(quote)?;
        Some(rest[..end].to_owned())
    }

    /// The unquoted word of `key = value` on one line.
    fn word_of(line: &str, key: &str) -> Option<String> {
        let (found, value) = line.split_once('=')?;
        if found.trim() != key {
            return None;
        }
        let word = value
            .trim()
            .split(|c: char| c.is_whitespace() || c == '#')
            .next()?;
        (!word.is_empty()).then(|| word.to_owned())
    }

    /// A parsed Rust test command.
    struct Parsed {
        package: Option<String>,
    }

    /// Parses the words of a Rust test command against the table of MU-47.
    fn parse_words(command: &Command) -> Result<Parsed, String> {
        let words = match command {
            Command::Shell(text) => {
                shell_problem(text)?;
                text.split_whitespace().map(str::to_owned).collect()
            }
            Command::Argv(parts) => parts.clone(),
        };
        let words = strip_env(words);
        if words.first().map(String::as_str) != Some(RUNNER[0])
            || words.get(1).map(String::as_str) != Some(RUNNER[1])
        {
            return Err("the test command is not cargo test".to_owned());
        }
        parse_flags(&words[2..])
    }

    fn parse_flags(words: &[String]) -> Result<Parsed, String> {
        let mut parsed = Parsed { package: None };
        let mut iter = words.iter();
        while let Some(word) = iter.next() {
            parse_flag(&mut parsed, word, &mut iter)?;
        }
        Ok(parsed)
    }

    fn parse_flag(
        parsed: &mut Parsed,
        word: &str,
        iter: &mut std::slice::Iter<'_, String>,
    ) -> Result<(), String> {
        if word == "--" {
            return Err("`--` is not allowed".to_owned());
        }
        if let Some(value) = word.strip_prefix("--package=") {
            return package_value(parsed, value);
        }
        if let Some(value) = word.strip_prefix("--features=") {
            return feature_value(value);
        }
        if let Some(value) = word.strip_prefix("-j") {
            return j_value(iter, word, value);
        }
        if VALUE_FLAGS.contains(&word) {
            return next_value(parsed, iter, word);
        }
        flag_only(word)
    }

    fn package_value(parsed: &mut Parsed, value: &str) -> Result<(), String> {
        if parsed.package.is_some() || value.is_empty() {
            return Err("the command has a bad package flag".to_owned());
        }
        parsed.package = Some(value.to_owned());
        Ok(())
    }

    fn feature_value(value: &str) -> Result<(), String> {
        if value.is_empty() {
            return Err("--features needs a value".to_owned());
        }
        Ok(())
    }

    fn j_value(
        iter: &mut std::slice::Iter<'_, String>,
        word: &str,
        value: &str,
    ) -> Result<(), String> {
        if !value.is_empty() {
            return value
                .bytes()
                .all(|byte| byte.is_ascii_digit())
                .then_some(())
                .ok_or_else(|| format!("the flag {word} is not allowed"));
        }
        let next = iter.next().ok_or_else(|| "-j needs a value".to_owned())?;
        if next.starts_with('-') {
            return Err("-j needs a value".to_owned());
        }
        Ok(())
    }

    fn next_value(
        parsed: &mut Parsed,
        iter: &mut std::slice::Iter<'_, String>,
        word: &str,
    ) -> Result<(), String> {
        let value = iter
            .next()
            .ok_or_else(|| format!("the flag {word} needs a value"))?;
        if value.starts_with('-') {
            return Err(format!("the flag {word} needs a value"));
        }
        if word == "-p" || word == "--package" {
            if parsed.package.is_some() {
                return Err("the command has more than one package flag".to_owned());
            }
            parsed.package = Some(value.clone());
        }
        Ok(())
    }

    fn flag_only(word: &str) -> Result<(), String> {
        if FLAGS.contains(&word) {
            return Ok(());
        }
        if word.starts_with('-') {
            return Err(format!("the flag {word} is not allowed"));
        }
        Err(format!("the test filter {word} is not allowed"))
    }

    /// Removes the leading `NAME=value` environment words.
    fn strip_env(words: Vec<String>) -> Vec<String> {
        words
            .into_iter()
            .skip_while(|word| env_name(word).is_some())
            .collect()
    }

    /// True for `NAME=value` with a shell name before the first '='.
    fn env_name(word: &str) -> Option<&str> {
        let (name, _) = word.split_once('=')?;
        let mut chars = name.chars();
        let first = chars.next()?;
        if !(first.is_ascii_alphabetic() || first == '_') {
            return None;
        }
        chars
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
            .then_some(name)
    }

    /// A shell operator, quote, backslash, or newline refuses a guess.
    pub(super) fn shell_problem(text: &str) -> Result<(), String> {
        if text.chars().any(|c| c == '\'' || c == '"' || c == '\\') {
            return Err("a quote is not allowed".to_owned());
        }
        if text.chars().any(|c| "|&;<>()$`*?[]{}#!\n".contains(c)) {
            return Err("a shell operator is not allowed".to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runner::Command;
    use tempfile::tempdir;

    const CARGO: &str = "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n";
    const SOURCE: &str = "pub fn lt(a: i32, b: i32) -> bool {\n    a < b\n}\n";
    const TEST: &str = "#[test]\nfn t() {}\n";

    struct Sample {
        root: tempfile::TempDir,
        source: PathBuf,
    }

    fn write(root: &Path, relative: &str, text: &str) {
        let path = root.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("mkdir");
        }
        fs::write(path, text).expect("write");
    }

    fn sample() -> Sample {
        let root = tempdir().expect("tempdir");
        write(root.path(), "Cargo.toml", CARGO);
        write(root.path(), "src/foo.rs", SOURCE);
        write(root.path(), "tests/foo.rs", TEST);
        let source = root.path().join("src/foo.rs");
        Sample { root, source }
    }

    fn argv(words: &[&str]) -> Command {
        Command::Argv(words.iter().map(|word| (*word).to_owned()).collect())
    }

    fn narrow_arg(sample: &Sample, command: &Command) -> Narrowed {
        narrow(
            sample.root.path(),
            sample.root.path(),
            &sample.source,
            Language::Rust,
            command,
        )
    }

    fn guess(sample: &Sample, command: &Command) -> Guess {
        match narrow_arg(sample, command) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        }
    }

    fn refused(sample: &Sample, command: &Command) -> String {
        match narrow_arg(sample, command) {
            Narrowed::Refused(reason) => reason,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    fn matched(sample: &Sample) -> Guess {
        guess(sample, &argv(&["cargo", "test"]))
    }

    // R41, R59, R60: a source in src has the matching test in tests, and the guess adds
    // `--test foo`.
    #[test]
    fn mu_47_rust_guessed_command() {
        let sample = sample();
        let found = matched(&sample);
        assert_eq!(found.command, argv(&["cargo", "test", "--test", "foo"]));
        assert_eq!(found.check, TestCheck::RunningTests);
        assert_eq!(found.test_path, PathBuf::from("tests/foo.rs"));
    }

    // R62: lib.rs, main.rs and a file in a subfolder of src give no guess.
    #[test]
    fn mu_47_rust_lib_main_and_subfolders_no_guess() {
        let sample = sample();
        for (relative, stem) in [
            ("src/lib.rs", "lib"),
            ("src/main.rs", "main"),
            ("src/sub/foo.rs", "foo"),
            ("other/foo.rs", "foo"),
        ] {
            write(sample.root.path(), relative, SOURCE);
            write(sample.root.path(), &format!("tests/{stem}.rs"), TEST);
            let source = sample.root.path().join(relative);
            let result = narrow(
                sample.root.path(),
                sample.root.path(),
                &source,
                Language::Rust,
                &argv(&["cargo", "test"]),
            );
            assert!(
                matches!(result, Narrowed::Refused(_)),
                "{relative}: {result:?}"
            );
        }
    }

    // R62: a test target with `test = false` gives no guess.
    #[test]
    fn mu_47_rust_test_target_false_no_guess() {
        let sample = sample();
        write(
            sample.root.path(),
            "Cargo.toml",
            "[package]\nname = \"demo\"\n\n[[test]]\nname = \"foo\"\ntest = false\n",
        );
        let reason = refused(&sample, &argv(&["cargo", "test"]));
        assert!(reason.contains("test = false"), "{reason}");
    }

    // R61, R62: a target flag or a name filter gives no guess.
    #[test]
    fn mu_47_rust_target_flag_and_filter_no_guess() {
        let sample = sample();
        for command in [
            argv(&["cargo", "test", "--lib"]),
            argv(&["cargo", "test", "--bin", "foo"]),
            argv(&["cargo", "test", "--test", "foo"]),
            argv(&["cargo", "test", "--tests"]),
            argv(&["cargo", "test", "--doc"]),
            argv(&["cargo", "test", "--workspace"]),
            argv(&["cargo", "test", "foo"]),
        ] {
            let result = narrow_arg(&sample, &command);
            assert!(
                matches!(result, Narrowed::Refused(_)),
                "{command:?}: {result:?}"
            );
        }
    }

    // R62: a command that names another package gives no guess, and the same package gets one.
    #[test]
    fn mu_47_rust_another_package_no_guess() {
        let sample = sample();
        let result = narrow_arg(&sample, &argv(&["cargo", "test", "-p", "other"]));
        assert!(matches!(result, Narrowed::Refused(_)), "{result:?}");
        let found = guess(&sample, &argv(&["cargo", "test", "--package", "demo"]));
        assert_eq!(
            found.command,
            argv(&["cargo", "test", "--package", "demo", "--test", "foo"])
        );
    }

    // R62: no `-p` and the package is not in the folder of the command gives no guess.
    #[test]
    fn mu_47_rust_no_package_flag_outside_the_folder_no_guess() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "pkg/Cargo.toml", CARGO);
        write(root.path(), "pkg/src/foo.rs", SOURCE);
        write(root.path(), "pkg/tests/foo.rs", TEST);
        let source = root.path().join("pkg/src/foo.rs");
        let result = narrow(
            root.path(),
            root.path(),
            &source,
            Language::Rust,
            &argv(&["cargo", "test"]),
        );
        assert!(matches!(result, Narrowed::Refused(_)), "{result:?}");
    }

    // R55: a custom command of NAME=value words, cargo test, and permitted flags gets a guess.
    #[test]
    fn mu_47_rust_allowed_form_with_env_and_flags() {
        let sample = sample();
        let command = Command::Shell(
            "RUST_LOG=info cargo test --release -q --features all -j 2 --locked".to_owned(),
        );
        let found = guess(&sample, &command);
        assert_eq!(
            found.command,
            Command::Shell(
                "RUST_LOG=info cargo test --release -q --features all -j 2 --locked --test foo"
                    .to_owned()
            )
        );
    }

    // R47: a test name that a shell could interpret, or that looks like a flag, gives no guess.
    #[test]
    fn mu_47_rust_shell_unsafe_test_name_no_guess() {
        for name in ["foo;id", "foo$(id)", "foo bar", "-foo"] {
            let root = tempdir().expect("tempdir");
            write(root.path(), "Cargo.toml", CARGO);
            write(root.path(), &format!("src/{name}.rs"), SOURCE);
            write(root.path(), &format!("tests/{name}.rs"), TEST);
            let source = root.path().join(format!("src/{name}.rs"));
            for command in [
                Command::Shell("cargo test".to_owned()),
                argv(&["cargo", "test"]),
            ] {
                let result = narrow(
                    root.path(),
                    root.path(),
                    &source,
                    Language::Rust,
                    &command,
                );
                assert!(
                    matches!(result, Narrowed::Refused(_)),
                    "{name}: {command:?}: {result:?}"
                );
            }
        }
        let root = tempdir().expect("tempdir");
        write(root.path(), "Cargo.toml", CARGO);
        write(root.path(), "src/Foo_bar-1.rs", SOURCE);
        write(root.path(), "tests/Foo_bar-1.rs", TEST);
        let source = root.path().join("src/Foo_bar-1.rs");
        let found = narrow(
            root.path(),
            root.path(),
            &source,
            Language::Rust,
            &argv(&["cargo", "test"]),
        );
        assert!(matches!(found, Narrowed::Guess(_)), "{found:?}");
    }

    // R61: every flag in the Rust table is accepted.
    #[test]
    fn mu_47_rust_all_allowed_flags() {
        let sample = sample();
        for words in [
            vec!["cargo", "test", "-p", "demo"],
            vec!["cargo", "test", "--all-features"],
            vec!["cargo", "test", "--no-default-features"],
            vec!["cargo", "test", "--release"],
            vec!["cargo", "test", "--locked"],
            vec!["cargo", "test", "--offline"],
            vec!["cargo", "test", "--frozen"],
            vec!["cargo", "test", "-q"],
            vec!["cargo", "test", "-j", "4"],
            vec!["cargo", "test", "--features=extra"],
            vec!["cargo", "test", "-j4"],
            vec!["cargo", "test", "--features", "extra"],
        ] {
            let command = argv(&words);
            let result = narrow_arg(&sample, &command);
            assert!(
                matches!(result, Narrowed::Guess(_)),
                "{words:?}: {result:?}"
            );
        }
    }

    // R55: a shell operator, a quote, or `--` refuses a guess.
    #[test]
    fn mu_47_rust_refused_command_forms() {
        let sample = sample();
        for text in [
            "cargo test && true",
            "cargo test | cat",
            "cargo test > /dev/null",
            "cargo test --features 'x y'",
            "cargo test --features \"x y\"",
            "cargo test -- foo",
            "cargo test --bogus",
            "cargo test --features",
            "cargo test -p",
            "cargo test -p a -p b",
            "cargo test -x",
            "cargo test --jobs 2",
            "sh check.sh",
            "FOO=1 sh check.sh",
        ] {
            let command = Command::Shell(text.to_owned());
            let result = narrow_arg(&sample, &command);
            assert!(matches!(result, Narrowed::Refused(_)), "{text}: {result:?}");
        }
    }

    // R42: the match is found below the command folder, and its path is relative to that folder.
    #[test]
    fn mu_47_rust_subfolder_match_is_relative() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "pkg/Cargo.toml", CARGO);
        write(root.path(), "pkg/src/foo.rs", SOURCE);
        write(root.path(), "pkg/tests/foo.rs", TEST);
        let source = root.path().join("pkg/src/foo.rs");
        let command = argv(&["cargo", "test", "-p", "demo"]);
        let found = match narrow(root.path(), root.path(), &source, Language::Rust, &command) {
            Narrowed::Guess(found) => found,
            other => panic!("{other:?}"),
        };
        assert_eq!(found.test_path, PathBuf::from("pkg/tests/foo.rs"));
        assert_eq!(
            found.command,
            argv(&["cargo", "test", "-p", "demo", "--test", "foo"])
        );
    }

    // R42: hidden folders, virtual environments, node_modules and build output are not searched.
    #[test]
    fn mu_47_rust_skipped_folders_no_match() {
        for folder in [
            ".hidden",
            "venv",
            "node_modules",
            "target",
            "dist",
            "build",
            "out",
            "coverage",
        ] {
            let root = tempdir().expect("tempdir");
            write(root.path(), "Cargo.toml", CARGO);
            write(root.path(), "src/foo.rs", SOURCE);
            write(root.path(), &format!("{folder}/tests/foo.rs"), TEST);
            let source = root.path().join("src/foo.rs");
            let result = narrow(
                root.path(),
                root.path(),
                &source,
                Language::Rust,
                &argv(&["cargo", "test"]),
            );
            assert_eq!(result, Narrowed::NoMatch, "{folder}");
        }
    }

    // R41, R63: the output check accepts a running line above 0 and refuses 0 and unreadable text.
    #[test]
    fn mu_47_rust_check_output() {
        for (text, wanted) in [
            ("running 1 test\ntest a ... ok\n", CheckResult::Ran),
            ("running 3 tests\ntest a ... ok\n", CheckResult::Ran),
            ("running 0 tests\n", CheckResult::NoTest),
            ("test result: ok. 0 passed\n", CheckResult::NoTest),
            ("running many tests\n", CheckResult::Unreadable),
            ("running 2 specs\n", CheckResult::Unreadable),
            ("running\n", CheckResult::NoTest),
            ("running 2\n", CheckResult::Unreadable),
        ] {
            assert_eq!(
                check_output(TestCheck::RunningTests, text),
                wanted,
                "{text:?}"
            );
        }
    }

    // R56: no matching file or more than one gives no guess.
    #[test]
    fn mu_47_rust_no_match_and_two_matches_no_guess() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "Cargo.toml", CARGO);
        write(root.path(), "src/foo.rs", SOURCE);
        let source = root.path().join("src/foo.rs");
        let command = argv(&["cargo", "test"]);
        assert_eq!(
            narrow(root.path(), root.path(), &source, Language::Rust, &command),
            Narrowed::NoMatch
        );
        write(root.path(), "tests/foo.rs", TEST);
        write(root.path(), "other/tests/foo.rs", TEST);
        let result = narrow(root.path(), root.path(), &source, Language::Rust, &command);
        assert_eq!(
            result,
            Narrowed::Refused("2 matching test files".to_owned())
        );
    }

    // R41: other languages make no guess in this step.
    #[test]
    fn mu_47_rust_other_language_no_match() {
        let sample = sample();
        assert_eq!(
            narrow(
                sample.root.path(),
                sample.root.path(),
                &sample.source,
                Language::Python,
                &argv(&["cargo", "test"]),
            ),
            Narrowed::NoMatch
        );
    }

    // R41: a source without a Cargo package is refused when a matching test file exists.
    #[test]
    fn mu_47_rust_packageless_source_refused() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "src/foo.rs", SOURCE);
        write(root.path(), "tests/foo.rs", TEST);
        let source = root.path().join("src/foo.rs");
        let result = narrow(
            root.path(),
            root.path(),
            &source,
            Language::Rust,
            &argv(&["cargo", "test"]),
        );
        assert_eq!(
            result,
            Narrowed::Refused("the source file is not in a Cargo package".to_owned())
        );
    }

    // R42: a root match survives a skipped child folder.
    #[test]
    fn mu_47_rust_root_match_survives_skipped_children() {
        let sample = sample();
        write(sample.root.path(), ".cache/tests/foo.rs", TEST);
        let found = matched(&sample);
        assert_eq!(found.test_path, PathBuf::from("tests/foo.rs"));
    }

    // R62: value flags need a value, and a package flag appears once.
    #[test]
    fn mu_47_rust_flags_need_values() {
        let sample = sample();
        for words in [
            vec!["cargo", "test", "--features"],
            vec!["cargo", "test", "--features="],
            vec!["cargo", "test", "-j"],
            vec!["cargo", "test", "-j", "--release"],
            vec!["cargo", "test", "-jabc"],
            vec!["cargo", "test", "--package="],
            vec!["cargo", "test", "-p", "-q"],
            vec!["cargo", "test", "--package=other"],
        ] {
            let command = argv(&words);
            let result = narrow_arg(&sample, &command);
            assert!(
                matches!(result, Narrowed::Refused(_)),
                "{words:?}: {result:?}"
            );
        }
    }

    // R62: `--package=NAME` is accepted, and single quotes in Cargo.toml are read.
    #[test]
    fn mu_47_rust_package_value_forms() {
        let sample = sample();
        let found = guess(&sample, &argv(&["cargo", "test", "--package=demo"]));
        assert_eq!(
            found.command,
            argv(&["cargo", "test", "--package=demo", "--test", "foo"])
        );
        write(
            sample.root.path(),
            "Cargo.toml",
            "[package]\nname = 'demo' # comment\n",
        );
        let found = guess(&sample, &argv(&["cargo", "test"]));
        assert_eq!(found.command, argv(&["cargo", "test", "--test", "foo"]));
    }

    // R62: Cargo.toml sections are read, and a target with test = true is allowed.
    #[test]
    fn mu_47_rust_cargo_toml_sections_are_read() {
        let sample = sample();
        write(
            sample.root.path(),
            "Cargo.toml",
            "[dependencies]\nfoo = \"1\"\n\n[package]\nname = \"demo\"\n\n[[test]]\nname = \"bar\"\ntest = false\n",
        );
        let found = guess(&sample, &argv(&["cargo", "test"]));
        assert_eq!(found.command, argv(&["cargo", "test", "--test", "foo"]));
        write(
            sample.root.path(),
            "Cargo.toml",
            "[package]\nname = \"demo\"\n\n[[test]]\nname = \"foo\"\ntest = true\n",
        );
        let found = guess(&sample, &argv(&["cargo", "test"]));
        assert_eq!(found.test_path, PathBuf::from("tests/foo.rs"));
    }

    // R41: an unreadable Cargo.toml gives no package name, and a directory named foo.rs is not a
    // matching test file.
    #[test]
    fn mu_47_rust_missing_package_name_and_odd_paths() {
        let sample = sample();
        write(
            sample.root.path(),
            "Cargo.toml",
            "[package]\nversion = \"0.1.0\"\n",
        );
        assert_eq!(
            narrow_arg(&sample, &argv(&["cargo", "test"])),
            Narrowed::Refused("the package has no name in Cargo.toml".to_owned())
        );
        let root = tempdir().expect("tempdir");
        write(root.path(), "Cargo.toml", CARGO);
        write(root.path(), "src/foo.rs", SOURCE);
        fs::create_dir_all(root.path().join("tests/foo.rs")).expect("mkdir");
        let source = root.path().join("src/foo.rs");
        assert_eq!(
            narrow(
                root.path(),
                root.path(),
                &source,
                Language::Rust,
                &argv(&["cargo", "test"]),
            ),
            Narrowed::NoMatch
        );
    }

    // R41: a symlink file is skipped in the test search.
    #[test]
    fn mu_47_rust_link_entries_are_skipped() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "Cargo.toml", CARGO);
        write(root.path(), "src/foo.rs", SOURCE);
        write(root.path(), "tests/bar.rs", TEST);
        std::os::unix::fs::symlink(
            root.path().join("tests/bar.rs"),
            root.path().join("tests/foo.rs"),
        )
        .expect("link");
        let source = root.path().join("src/foo.rs");
        let result = narrow(
            root.path(),
            root.path(),
            &source,
            Language::Rust,
            &argv(&["cargo", "test"]),
        );
        assert_eq!(result, Narrowed::NoMatch);
    }

    // R42: another test file in the tests folder does not count as a matching file.
    #[test]
    fn mu_47_rust_other_test_file_is_not_a_match() {
        let sample = sample();
        write(sample.root.path(), "tests/bar.rs", TEST);
        let found = matched(&sample);
        assert_eq!(found.test_path, PathBuf::from("tests/foo.rs"));
    }

    // R55: an environment name with a leading underscore is accepted, and a lone cargo word is
    // not a cargo test command.
    #[test]
    fn mu_47_rust_underscore_env_and_incomplete_runner() {
        let sample = sample();
        let command = Command::Shell("_RUST_LOG=info cargo test".to_owned());
        let found = guess(&sample, &command);
        assert_eq!(
            found.command,
            Command::Shell("_RUST_LOG=info cargo test --test foo".to_owned())
        );
        for command in [argv(&["cargo"]), argv(&["echo", "test"])] {
            let result = narrow_arg(&sample, &command);
            assert!(matches!(result, Narrowed::Refused(_)), "{result:?}");
        }
    }

    // R62: a package flag appears once, even with the same package name twice.
    #[test]
    fn mu_47_rust_duplicate_package_refused() {
        let sample = sample();
        let command = argv(&["cargo", "test", "--package=demo", "--package=demo"]);
        let result = narrow_arg(&sample, &command);
        assert!(matches!(result, Narrowed::Refused(_)), "{result:?}");
    }

    // R55: each quote and the backslash raises the quote refusal.
    #[test]
    fn mu_47_rust_each_quote_and_backslash_refused() {
        for text in [
            "cargo test --features 'x y'",
            "cargo test --features \"x y\"",
            "cargo test --features x\\y",
        ] {
            assert_eq!(
                rust::shell_problem(text),
                Err("a quote is not allowed".to_owned()),
                "{text}"
            );
        }
    }

    // R62: Cargo.toml test target rules read missing files, implicit tests, comments, and
    // sections after a disabled target.
    #[test]
    fn mu_47_rust_test_target_table_rules() {
        let empty = tempdir().expect("tempdir");
        assert!(!rust::target_has_no_tests(empty.path(), "foo"));
        let root = tempdir().expect("tempdir");
        write(
            root.path(),
            "Cargo.toml",
            "[package]\nname = \"demo\"\n\n[[test]]\nname = \"foo\"\n",
        );
        assert!(!rust::target_has_no_tests(root.path(), "foo"));
        write(
            root.path(),
            "Cargo.toml",
            "[package]\nname = \"demo\"\n\n[[test]]\nname = \"foo\"\ntest = false # note\n\n[features]\nx = []\n",
        );
        assert!(rust::target_has_no_tests(root.path(), "foo"));
        write(
            root.path(),
            "Cargo.toml",
            "[package]\nname = \"demo\"\n\n[[test]]\nname = \"other\"\ntest = false\n\n[features]\nx = []\n\n[[test]]\nname = \"foo\"\n",
        );
        assert!(!rust::target_has_no_tests(root.path(), "foo"));
        write(
            root.path(),
            "Cargo.toml",
            "[package]\nname = \"demo\"\n\n[[test]] # slow\nname = \"foo\"\ntest = false\n",
        );
        assert!(rust::target_has_no_tests(root.path(), "foo"));
    }

    // R59: a matching test in another package does not count for this source file.
    #[test]
    fn mu_47_rust_other_package_match_is_ignored() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "a/Cargo.toml", "[package]\nname = \"a\"\n");
        write(root.path(), "a/src/foo.rs", SOURCE);
        write(root.path(), "b/Cargo.toml", "[package]\nname = \"b\"\n");
        write(root.path(), "b/tests/foo.rs", TEST);
        let source = root.path().join("a/src/foo.rs");
        let command = argv(&["cargo", "test", "-p", "a"]);
        assert_eq!(
            narrow(root.path(), root.path(), &source, Language::Rust, &command),
            Narrowed::NoMatch
        );
        write(root.path(), "a/tests/foo.rs", TEST);
        let found = match narrow(root.path(), root.path(), &source, Language::Rust, &command) {
            Narrowed::Guess(found) => found,
            other => panic!("{other:?}"),
        };
        assert_eq!(found.test_path, PathBuf::from("a/tests/foo.rs"));
    }

    // R59: a single file in a nested tests folder is not the package test file, so no guess.
    #[test]
    fn mu_47_rust_single_match_outside_package_tests_no_guess() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "Cargo.toml", CARGO);
        write(root.path(), "src/foo.rs", SOURCE);
        write(root.path(), "other/tests/foo.rs", TEST);
        let source = root.path().join("src/foo.rs");
        let result = narrow(
            root.path(),
            root.path(),
            &source,
            Language::Rust,
            &argv(&["cargo", "test"]),
        );
        assert_eq!(
            result,
            Narrowed::Refused(
                "the matching test foo.rs is not in the package tests folder".to_owned()
            )
        );
    }

    // R63: a valid running line wins over an unrelated line that starts with running.
    #[test]
    fn mu_47_rust_check_output_ignores_other_running_lines() {
        assert_eq!(
            check_output(
                TestCheck::RunningTests,
                "running migrations now\nrunning 2 tests\n",
            ),
            CheckResult::Ran
        );
    }
}
