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
    /// pytest: a `passed` count above 0.
    Pytest,
    /// unittest: a `Ran N tests` line with N above 0.
    Unittest,
    /// Vitest, Jest or `node --test`: the test count of the summary is above 0.
    Summary,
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
        Language::Python => python::narrow(root, cwd, source, command),
        Language::TypeScript => typescript::narrow(root, cwd, source, command),
        _ => Narrowed::NoMatch,
    }
}

/// Reads the output of a checked guessed run.
pub fn check_output(check: TestCheck, output: &str) -> CheckResult {
    match check {
        TestCheck::RunningTests => running_tests(output),
        TestCheck::Pytest => pytest_passed(output),
        TestCheck::Unittest => unittest_ran(output),
        TestCheck::Summary => summary_tests(output),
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

/// Files below `cwd` that `accept` takes, in sorted order. The walk does not enter skipped
/// folders or links.
fn matching_files(cwd: &Path, accept: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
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
                pending.extend(rust::dir_to_visit(&path));
            } else if kind.is_file() && accept(&path) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The command with the pytest collection check words at its end.
pub fn collect_command(command: &Command) -> Command {
    const WORDS: [&str; 2] = ["--collect-only", "--verbosity=-1"];
    match command {
        Command::Shell(text) => Command::Shell(format!("{} {}", text.trim(), WORDS.join(" "))),
        Command::Argv(parts) => {
            let mut words = parts.clone();
            words.extend(WORDS.map(str::to_owned));
            Command::Argv(words)
        }
    }
}

/// Why the collection check drops the guess, or None when every collected guess test is in the
/// full list.
pub fn collection_problem(full_output: &str, guessed_output: &str) -> Option<String> {
    let guessed = collected_tests(guessed_output);
    if guessed.is_empty() {
        return Some("the collection check collected no tests".to_owned());
    }
    let full = collected_tests(full_output);
    if guessed.iter().any(|test| !full.contains(test)) {
        return Some(
            "the guessed command collects a test that the full command leaves out".to_owned(),
        );
    }
    None
}

/// The pytest node ids that a collection run printed: unindented lines with `::`.
fn collected_tests(output: &str) -> Vec<String> {
    let mut tests = Vec::new();
    for line in output.lines() {
        let line = line.trim_end();
        if line == line.trim_start() && line.contains("::") {
            tests.push(line.to_owned());
        }
    }
    tests
}

/// The result of a check when a valid line showed a test, or another line was unreadable.
fn check_result(ran: bool, unreadable: bool) -> CheckResult {
    if ran {
        CheckResult::Ran
    } else if unreadable {
        CheckResult::Unreadable
    } else {
        CheckResult::NoTest
    }
}

/// Reads pytest's `passed` count. A summary token `passed` after a number above 0 shows that a
/// test ran. A `passed` token without a number before it makes the output unreadable, unless
/// another line shows that a test ran. A quiet progress line of pytest shows a passed test
/// when the summary holds no count.
fn pytest_passed(output: &str) -> CheckResult {
    match pytest_words(output, &["passed"]) {
        CheckResult::NoTest if quiet_passed(output) => CheckResult::Ran,
        result => result,
    }
}

/// Reads pytest summary tokens of `output` as `words` counts. A token after a number above 0
/// shows that a test ran. A token without a number before it makes the output unreadable,
/// unless another token shows a count.
fn pytest_words(output: &str, words: &[&str]) -> CheckResult {
    let mut ran = false;
    let mut unreadable = false;
    for line in output.lines() {
        let tokens: Vec<&str> = line.split_whitespace().collect();
        for (index, token) in tokens.iter().enumerate() {
            if !words.contains(&token.trim_end_matches(',')) {
                continue;
            }
            match index
                .checked_sub(1)
                .and_then(|before| tokens[before].parse::<usize>().ok())
            {
                Some(count) if count > 0 => ran = true,
                Some(_) => {}
                None => unreadable = true,
            }
        }
    }
    check_result(ran, unreadable)
}

/// True when pytest's quiet progress output shows a passed test. A verbosity below -1 prints
/// no summary with a `passed` count. It prints one progress mark for each test, `.` for a
/// passed test, and the percent at the end of the line, for example `..  [100%]`.
fn quiet_passed(output: &str) -> bool {
    output.lines().any(|line| {
        let Some((marks, percent)) = line.rsplit_once('[') else {
            return false;
        };
        let Some(count) = percent.trim_end().strip_suffix("%]") else {
            return false;
        };
        let marks = marks.trim();
        count.trim().parse::<u32>().is_ok()
            && marks.contains('.')
            && marks
                .chars()
                .all(|c| matches!(c, '.' | 's' | 'F' | 'E' | 'x' | 'X'))
    })
}

/// Reads unittest's `Ran N tests` line. A valid line with N above 0 shows that a test ran. A
/// line that starts with `Ran ` but does not hold a number and a test word makes the output
/// unreadable, unless another line shows that a test ran.
fn unittest_ran(output: &str) -> CheckResult {
    let mut ran = false;
    let mut unreadable = false;
    for line in output.lines() {
        let Some(rest) = line.trim().strip_prefix("Ran ") else {
            continue;
        };
        let mut parts = rest.split_whitespace();
        let count = parts.next().and_then(|word| word.parse::<usize>().ok());
        let word = parts.next();
        match (count, word) {
            (Some(number), Some("tests" | "test")) => {
                if number > 0 {
                    ran = true;
                }
            }
            _ => unreadable = true,
        }
    }
    check_result(ran, unreadable)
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
        if !safe_test_name(stem) {
            return Some("the test name is not made of ASCII letters, digits, _ and -".to_owned());
        }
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
        matching_files(cwd, |path| {
            path.file_name() == Some(OsStr::new(&wanted)) && is_package_test(root, path, package)
        })
    }

    /// The folder to search next: a directory that the search enters.
    pub(super) fn dir_to_visit(path: &Path) -> Option<PathBuf> {
        let name = path.file_name()?.to_str()?;
        if skipped_dir(name) || virtual_env(path) {
            return None;
        }
        Some(path.to_path_buf())
    }

    /// True for a folder that holds a Python virtual environment or a conda environment.
    fn virtual_env(path: &Path) -> bool {
        path.join("pyvenv.cfg").is_file() || path.join("conda-meta/history").is_file()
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
    pub(super) fn env_name(word: &str) -> Option<&str> {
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

/// The Python rules of MU-47.
mod python {
    use super::*;

    /// The Python test runners that MU-47 knows.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Runner {
        Pytest,
        Unittest,
    }

    /// The files that can set a pytest or coverage threshold.
    const CONFIGS: [&str; 8] = [
        "pytest.ini",
        ".pytest.ini",
        "pytest.toml",
        ".pytest.toml",
        "pyproject.toml",
        "setup.cfg",
        "tox.ini",
        ".coveragerc",
    ];

    /// Whether a unittest command holds `discover` directly after `unittest`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Discover {
        Pytest,
        Unittest { present: bool },
    }

    /// A parsed Python test command and its runner.
    struct Parsed {
        runner: Runner,
        words: Vec<String>,
        /// The index in `words` of the first flag word after the runner.
        flags: usize,
        /// The `discover` state of the command.
        discover: Discover,
    }

    impl Parsed {
        fn check(&self) -> TestCheck {
            match self.runner {
                Runner::Pytest => TestCheck::Pytest,
                Runner::Unittest => TestCheck::Unittest,
            }
        }
    }

    /// The two test file names that can match a Python source stem.
    struct TestNames {
        test: String,
        other: String,
    }

    fn test_names(stem: &str) -> TestNames {
        TestNames {
            test: format!("test_{stem}.py"),
            other: format!("{stem}_test.py"),
        }
    }

    pub(super) fn narrow(root: &Path, cwd: &Path, source: &Path, command: &Command) -> Narrowed {
        let root = absolute(root);
        let cwd = absolute(cwd);
        let source = absolute(source);
        match guess_for(&root, &cwd, &source, command) {
            Ok(Some(guess)) => Narrowed::Guess(guess),
            Ok(None) => Narrowed::NoMatch,
            Err(reason) => Narrowed::Refused(reason),
        }
    }

    fn guess_for(
        root: &Path,
        cwd: &Path,
        source: &Path,
        command: &Command,
    ) -> Result<Option<Guess>, String> {
        let Some(stem) = source.file_stem().and_then(OsStr::to_str) else {
            return Ok(None);
        };
        let names = test_names(stem);
        let all = find_matching_tests(cwd, &names);
        if all.is_empty() {
            return Ok(None);
        }
        let parsed = parse_command(command)?;
        let Some(test) = pick_test(all, parsed.runner, &names.test)? else {
            return Ok(None);
        };
        let test_path = relative_test_path(&test, cwd)?;
        let argument = test_argument(parsed.runner, test_path, &names.test)?;
        if parsed.runner == Runner::Pytest && coverage_threshold(root, cwd) {
            return Err("the pytest configuration sets a coverage threshold".to_owned());
        }
        Ok(Some(Guess {
            command: guessed_command(command, &parsed, &argument),
            check: parsed.check(),
            test_path: PathBuf::from(test_path),
        }))
    }

    /// The one matching test of the runner, none, or the reason that more than one exists.
    fn pick_test(
        all: Vec<PathBuf>,
        runner: Runner,
        test_name: &str,
    ) -> Result<Option<PathBuf>, String> {
        let found: Vec<PathBuf> = match runner {
            Runner::Pytest => all,
            Runner::Unittest => all
                .into_iter()
                .filter(|path| path.file_name() == Some(OsStr::new(test_name)))
                .collect(),
        };
        match found.len() {
            0 => Ok(None),
            1 => Ok(found.into_iter().next()),
            count => Err(format!("{count} matching test files")),
        }
    }

    fn relative_test_path<'a>(test: &'a Path, cwd: &Path) -> Result<&'a str, String> {
        test.strip_prefix(cwd)
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(|| "the matching test path cannot be used".to_owned())
    }

    fn test_argument(runner: Runner, test_path: &str, test_name: &str) -> Result<String, String> {
        let argument = match runner {
            Runner::Pytest => test_path.to_owned(),
            Runner::Unittest => test_name.to_owned(),
        };
        if safe_argument(&argument) {
            Ok(argument)
        } else {
            Err("the matching test name is not safe in a command".to_owned())
        }
    }

    /// The files below `cwd` that match the pytest or unittest test name of the source file.
    fn find_matching_tests(cwd: &Path, names: &TestNames) -> Vec<PathBuf> {
        matching_files(cwd, |path| {
            let name = path.file_name().unwrap_or_default();
            name == OsStr::new(&names.test) || name == OsStr::new(&names.other)
        })
    }

    /// True when `argument` is a plain relative path or test name that a shell keeps as one word,
    /// and does not start like a flag.
    fn safe_argument(argument: &str) -> bool {
        !argument.starts_with('-')
            && argument.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b'/')
            })
    }

    /// Parses the command words and flags against the Python table of MU-47.
    fn parse_command(command: &Command) -> Result<Parsed, String> {
        let words = command_words(command)?;
        let env = words
            .iter()
            .take_while(|word| rust::env_name(word).is_some())
            .count();
        let (runner, after) = runner_at(&words[env..])?;
        let flags = env + after;
        let discover = parse_flags(runner, &words[flags..])?;
        Ok(Parsed {
            runner,
            words,
            flags,
            discover,
        })
    }

    fn command_words(command: &Command) -> Result<Vec<String>, String> {
        match command {
            Command::Shell(text) => {
                rust::shell_problem(text)?;
                Ok(text.split_whitespace().map(str::to_owned).collect())
            }
            Command::Argv(parts) => Ok(parts.clone()),
        }
    }

    /// The runner at `rest[0]` and the index of its first flag word.
    fn runner_at(rest: &[String]) -> Result<(Runner, usize), String> {
        match rest.first().map(String::as_str) {
            Some("pytest") => return Ok((Runner::Pytest, 1)),
            Some(word) if is_python(word) => {}
            _ => return Err("the test command is not pytest or unittest".to_owned()),
        }
        if rest.get(1).map(String::as_str) != Some("-m") {
            return Err("the test command is not pytest or unittest".to_owned());
        }
        match rest.get(2).map(String::as_str) {
            Some("pytest") => Ok((Runner::Pytest, 3)),
            Some("unittest") => Ok((Runner::Unittest, 3)),
            _ => Err("the test command is not pytest or unittest".to_owned()),
        }
    }

    /// True for a Python interpreter word: `python`, `python3`, `python3.12` or a path to one.
    fn is_python(word: &str) -> bool {
        let name = word.rsplit('/').next().unwrap_or(word);
        let Some(rest) = name.strip_prefix("python") else {
            return false;
        };
        rest.is_empty()
            || (rest.starts_with(|c: char| c.is_ascii_digit())
                && rest.chars().all(|c| c.is_ascii_digit() || c == '.'))
    }

    /// The flags of a runner; unittest returns whether it holds `discover`.
    fn parse_flags(runner: Runner, flags: &[String]) -> Result<Discover, String> {
        match runner {
            Runner::Pytest => {
                for word in flags {
                    pytest_flag(word)?;
                }
                Ok(Discover::Pytest)
            }
            Runner::Unittest => unittest_flags(flags).map(|present| Discover::Unittest { present }),
        }
    }

    fn pytest_flag(word: &str) -> Result<(), String> {
        if word == "-q" || word == "-x" {
            return Ok(());
        }
        flag_tail(word)
    }

    /// Applies the flag rules that pytest and unittest share, after the runner's own flags.
    fn flag_tail(word: &str) -> Result<(), String> {
        if word == "--" {
            return Err("`--` is not allowed".to_owned());
        }
        if word.starts_with('-') {
            return Err(format!("the flag {word} is not allowed"));
        }
        Err(format!("the test filter {word} is not allowed"))
    }

    fn unittest_flags(flags: &[String]) -> Result<bool, String> {
        let mut discover = false;
        for (index, word) in flags.iter().enumerate() {
            if word == "discover" {
                if index != 0 {
                    return Err("discover is not directly after unittest".to_owned());
                }
                discover = true;
            } else {
                unittest_flag(word)?;
            }
        }
        Ok(discover)
    }

    fn unittest_flag(word: &str) -> Result<(), String> {
        if word == "-q" {
            return Ok(());
        }
        if pattern_filter(word) {
            return Err("the command has -p or -k".to_owned());
        }
        flag_tail(word)
    }

    /// True for the unittest `-p` pattern or `-k` filter options.
    fn pattern_filter(word: &str) -> bool {
        word.starts_with("-p") || word.starts_with("-k")
    }

    /// The full command with the narrowing arguments of the runner.
    fn guessed_command(command: &Command, parsed: &Parsed, argument: &str) -> Command {
        let mut words = parsed.words.clone();
        match parsed.discover {
            Discover::Pytest => words.extend(["-x".to_owned(), argument.to_owned()]),
            Discover::Unittest { present } => {
                if !present {
                    words.insert(parsed.flags, "discover".to_owned());
                }
                words.extend(["-p".to_owned(), argument.to_owned()]);
            }
        }
        match command {
            Command::Shell(_) => Command::Shell(words.join(" ")),
            Command::Argv(_) => Command::Argv(words),
        }
    }

    /// True when a pytest or coverage config at `cwd` up to `root` sets a coverage threshold.
    fn coverage_threshold(root: &Path, cwd: &Path) -> bool {
        cwd.ancestors()
            .take_while(|dir| dir.starts_with(root))
            .any(dir_sets_threshold)
    }

    fn dir_sets_threshold(dir: &Path) -> bool {
        CONFIGS
            .iter()
            .any(|name| config_sets_threshold(&dir.join(name)))
    }

    fn config_sets_threshold(path: &Path) -> bool {
        fs::read_to_string(path).is_ok_and(|text| text.lines().any(line_sets_threshold))
    }

    fn line_sets_threshold(line: &str) -> bool {
        let code = line.trim();
        if code.starts_with('#') || code.starts_with(';') {
            return false;
        }
        let lower = code.to_ascii_lowercase();
        lower.contains("fail_under") || lower.contains("cov-fail-under")
    }
}

/// The TypeScript and JavaScript rules of MU-47.
mod typescript {
    use super::*;
    use serde_json::Value;

    /// The script extensions that a matching test of Vitest or Jest can have.
    const EXTENSIONS: [&str; 8] = ["ts", "tsx", "mts", "cts", "js", "jsx", "mjs", "cjs"];

    /// The extensions that the default patterns of `node --test` find.
    const NODE_EXTENSIONS: [&str; 3] = ["js", "mjs", "cjs"];

    /// The plain threshold keys of Vitest before version 1.
    const THRESHOLD_KEYS: [&str; 4] = ["lines", "functions", "branches", "statements"];

    /// The number of nested variable objects that a threshold check follows.
    const SCOPE_DEPTH: u8 = 2;

    /// The runner configuration files that can set a coverage threshold.
    const CONFIGS: [&str; 20] = [
        "vitest.config.ts",
        "vitest.config.mts",
        "vitest.config.cts",
        "vitest.config.js",
        "vitest.config.mjs",
        "vitest.config.cjs",
        "vite.config.ts",
        "vite.config.mts",
        "vite.config.cts",
        "vite.config.js",
        "vite.config.mjs",
        "vite.config.cjs",
        "jest.config.js",
        "jest.config.ts",
        "jest.config.mjs",
        "jest.config.cjs",
        "jest.config.mts",
        "jest.config.cts",
        "jest.config.json",
        "package.json",
    ];

    /// The test runner that `npm test` uses.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Runner {
        Vitest,
        Jest,
        Node,
    }

    pub(super) fn narrow(root: &Path, cwd: &Path, source: &Path, command: &Command) -> Narrowed {
        guess_for(&absolute(root), &absolute(cwd), &absolute(source), command)
            .map_or_else(Narrowed::Refused, |found| {
                found.map_or(Narrowed::NoMatch, Narrowed::Guess)
            })
    }

    fn guess_for(
        root: &Path,
        cwd: &Path,
        source: &Path,
        command: &Command,
    ) -> Result<Option<Guess>, String> {
        let Some(stem) = source.file_stem().and_then(OsStr::to_str) else {
            return Ok(None);
        };
        let all = find_matching_tests(cwd, source, stem);
        if all.is_empty() {
            return Ok(None);
        }
        let words = parse_command(command)?;
        let runner = runner_of(&package_script(cwd)?)?;
        let test = pick_test(all, runner, stem)?;
        if threshold_in_ancestors(root, cwd, &CONFIGS) {
            return Err("the configuration sets a coverage threshold".to_owned());
        }
        let relative = test
            .strip_prefix(cwd)
            .ok()
            .and_then(Path::to_str)
            .ok_or_else(|| "the matching test path cannot be used".to_owned())?;
        let argument = test_argument(runner, relative)?;
        Ok(Some(Guess {
            command: guessed_command(command, words, &argument),
            check: TestCheck::Summary,
            test_path: PathBuf::from(relative),
        }))
    }

    /// The matching test files of the source stem beside the source or in a `__tests__` folder.
    fn find_matching_tests(cwd: &Path, source: &Path, stem: &str) -> Vec<PathBuf> {
        matching_files(cwd, |path| {
            is_matching_name(path, stem) && in_test_place(source, path)
        })
    }

    /// The file name of `path` as text, if it has one.
    fn file_name(path: &Path) -> Option<&str> {
        path.file_name().and_then(OsStr::to_str)
    }

    /// True for `<stem>.test.<ext>` or `<stem>.spec.<ext>` with a script extension.
    fn is_matching_name(path: &Path, stem: &str) -> bool {
        file_name(path)
            .and_then(|name| name.strip_prefix(stem))
            .and_then(|rest| rest.strip_prefix('.'))
            .and_then(|rest| rest.split_once('.'))
            .is_some_and(|(kind, ext)| {
                (kind == "test" || kind == "spec") && EXTENSIONS.contains(&ext)
            })
    }

    /// True when the test is beside the source or below a folder named `__tests__`.
    fn in_test_place(source: &Path, test: &Path) -> bool {
        test.parent() == source.parent()
            || test
                .ancestors()
                .any(|dir| dir.file_name() == Some(OsStr::new("__tests__")))
    }

    /// True for the `foo.test.js`, `foo.test.mjs` or `foo.test.cjs` name of `node --test`.
    fn node_name(path: &Path, stem: &str) -> bool {
        file_name(path)
            .and_then(|name| name.strip_prefix(stem))
            .and_then(|rest| rest.strip_prefix(".test."))
            .is_some_and(|ext| NODE_EXTENSIONS.contains(&ext))
    }

    /// The one matching test, or the reason that no runner runs it or more than one exists.
    fn pick_test(all: Vec<PathBuf>, runner: Runner, stem: &str) -> Result<PathBuf, String> {
        let found: Vec<PathBuf> = match runner {
            Runner::Node => all
                .into_iter()
                .filter(|path| node_name(path, stem))
                .collect(),
            _ => all,
        };
        match found.as_slice() {
            [one] => Ok(one.clone()),
            [] => Err("node --test does not run the matching test".to_owned()),
            many => Err(format!("{} matching test files", many.len())),
        }
    }

    /// Parses the full command: optional `NAME=value` words and `npm test`.
    fn parse_command(command: &Command) -> Result<Vec<String>, String> {
        let words = match command {
            Command::Argv(parts) => parts.clone(),
            Command::Shell(text) => {
                rust::shell_problem(text)?;
                text.split_ascii_whitespace().map(str::to_owned).collect()
            }
        };
        let env = words
            .iter()
            .take_while(|word| rust::env_name(word).is_some())
            .count();
        let rest = &words[env..];
        if rest.first().map(String::as_str) != Some("npm")
            || rest.get(1).map(String::as_str) != Some("test")
        {
            return Err("the test command is not npm test".to_owned());
        }
        match rest.get(2) {
            None => Ok(words),
            Some(extra) => Err(extra_problem(extra)),
        }
    }

    fn extra_problem(word: &str) -> String {
        if word == "--" {
            "`--` is not allowed".to_owned()
        } else if word.starts_with('-') {
            format!("the flag {word} is not allowed")
        } else {
            format!("the test filter {word} is not allowed")
        }
    }

    /// The `test` script of the `package.json` in the folder of the test command.
    fn package_script(cwd: &Path) -> Result<String, String> {
        let text = fs::read_to_string(cwd.join("package.json"))
            .map_err(|_| "the folder of the test command has no package.json".to_owned())?;
        let value: Value =
            serde_json::from_str(&text).map_err(|_| "package.json is not valid JSON".to_owned())?;
        value
            .get("scripts")
            .and_then(|scripts| scripts.get("test"))
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "package.json has no test script".to_owned())
    }

    fn runner_of(script: &str) -> Result<Runner, String> {
        match script {
            "vitest run" | "vitest --run" => Ok(Runner::Vitest),
            "jest" => Ok(Runner::Jest),
            "node --test" => Ok(Runner::Node),
            _ => Err(
                "the test script is not vitest run, vitest --run, jest or node --test".to_owned(),
            ),
        }
    }

    /// The path argument for the guessed command, regex-escaped for Jest.
    fn test_argument(runner: Runner, relative: &str) -> Result<String, String> {
        if !safe_path(relative) {
            return Err("the matching test path is not safe in a command".to_owned());
        }
        Ok(match runner {
            Runner::Jest => regex_escaped(relative),
            _ => relative.to_owned(),
        })
    }

    /// True for a relative path of graphic ASCII that a shell word can hold.
    fn safe_path(path: &str) -> bool {
        !path.starts_with('-')
            && path
                .bytes()
                .all(|byte| byte.is_ascii_graphic() && byte != b'\'' && byte != b'\\')
    }

    fn regex_escaped(path: &str) -> String {
        let mut escaped = String::with_capacity(path.len());
        for character in path.chars() {
            if "\\.^$*+?()[]{}|".contains(character) {
                escaped.push('\\');
            }
            escaped.push(character);
        }
        escaped
    }

    /// The full command with `-- <argument>` at its end.
    fn guessed_command(command: &Command, mut words: Vec<String>, argument: &str) -> Command {
        match command {
            Command::Argv(_) => {
                words.extend(["--".to_owned(), argument.to_owned()]);
                Command::Argv(words)
            }
            Command::Shell(_) => {
                words.push("--".to_owned());
                words.push(shell_argument(argument));
                Command::Shell(words.join(" "))
            }
        }
    }

    /// The argument as one shell word.
    fn shell_argument(argument: &str) -> String {
        if argument.chars().all(is_unquoted) {
            argument.to_owned()
        } else {
            format!("'{argument}'")
        }
    }

    fn is_unquoted(character: char) -> bool {
        character.is_ascii_alphanumeric() || "_@%+=:,./-".contains(character)
    }

    /// True when a runner config at `cwd` up to `root` sets a coverage threshold.
    fn threshold_in_ancestors(root: &Path, cwd: &Path, names: &[&str]) -> bool {
        let mut current = Some(cwd);
        while let Some(dir) = current.take() {
            if !dir.starts_with(root) {
                break;
            }
            if names.iter().any(|name| mentions_threshold(&dir.join(name))) {
                return true;
            }
            current = dir.parent();
        }
        false
    }

    fn mentions_threshold(path: &Path) -> bool {
        let Ok(text) = fs::read_to_string(path) else {
            return false;
        };
        let package = path.file_name() == Some(OsStr::new("package.json"));
        let code = strip_comments(&text);
        if code.contains("coverageThreshold") || hundred_form(&code) {
            return true;
        }
        if package {
            return false;
        }
        code.contains("thresholds")
            || coverage_section_threshold(&code)
            || assigned_threshold(&code)
    }

    /// True for the `100` threshold shortcut forms of Jest and Vitest.
    fn hundred_form(code: &str) -> bool {
        code.contains("100:") || code.contains("\"100\"") || code.contains("'100'")
    }

    fn is_quote(character: char) -> bool {
        matches!(character, '"' | '\'' | '`')
    }

    #[derive(Clone, Copy)]
    enum Scan {
        Code,
        Line,
        Block { star: bool },
        String { quote: char, escape: bool },
    }

    /// Removes line, block and leading-star comments and keeps strings and newlines.
    fn strip_comments(text: &str) -> String {
        let mut chars = text.chars().peekable();
        let mut out = String::with_capacity(text.len());
        let mut state = Scan::Code;
        let mut line_start = true;
        let mut last = '\0';
        while let Some(c) = chars.next() {
            state = scan_step(&mut chars, c, state, &mut out, &mut line_start, &mut last);
        }
        out
    }

    fn scan_step(
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
        c: char,
        state: Scan,
        out: &mut String,
        line_start: &mut bool,
        last: &mut char,
    ) -> Scan {
        match state {
            Scan::Code => scan_code(chars, c, out, line_start, last),
            Scan::Line => scan_line(c, out, line_start, last),
            Scan::Block { star } => scan_block(c, star),
            Scan::String { quote, escape } => scan_string(c, quote, escape, out),
        }
    }

    fn scan_code(
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
        c: char,
        out: &mut String,
        line_start: &mut bool,
        last: &mut char,
    ) -> Scan {
        if c == '/' {
            return scan_slash(chars, out, line_start, last);
        }
        if *line_start && (c == '#' || c == '*') {
            return Scan::Line;
        }
        if is_quote(c) {
            out.push(c);
            *line_start = false;
            *last = c;
            return Scan::String {
                quote: c,
                escape: false,
            };
        }
        out.push(c);
        *line_start = c == '\n' || (*line_start && c.is_whitespace());
        if c == '\n' || !c.is_whitespace() {
            *last = c;
        }
        Scan::Code
    }

    fn scan_slash(
        chars: &mut std::iter::Peekable<std::str::Chars<'_>>,
        out: &mut String,
        line_start: &mut bool,
        last: &mut char,
    ) -> Scan {
        let next = chars.peek().copied();
        match next {
            Some('/') => {
                chars.next();
                Scan::Line
            }
            Some('*') => {
                chars.next();
                out.push(' ');
                Scan::Block { star: false }
            }
            Some(_) if regex_start(*last) => {
                skip_regex(chars, out);
                *line_start = false;
                *last = ')';
                Scan::Code
            }
            _ => {
                out.push('/');
                *line_start = false;
                *last = '/';
                Scan::Code
            }
        }
    }

    /// True when a slash after `last` starts a regular expression, not a division.
    fn regex_start(last: char) -> bool {
        matches!(
            last,
            '\0' | '\n'
                | '('
                | '['
                | '{'
                | ','
                | ';'
                | ':'
                | '='
                | '!'
                | '&'
                | '|'
                | '?'
                | '+'
                | '-'
                | '*'
                | '%'
                | '^'
                | '~'
                | '<'
                | '>'
        )
    }

    /// Drops the rest of a regular expression literal after its opening slash.
    fn skip_regex(chars: &mut std::iter::Peekable<std::str::Chars<'_>>, out: &mut String) {
        let mut class = false;
        let mut escape = false;
        for c in chars.by_ref() {
            if escape {
                escape = false;
                continue;
            }
            if c == '\\' {
                escape = true;
                continue;
            }
            if c == '[' {
                class = true;
                continue;
            }
            if c == ']' {
                class = false;
                continue;
            }
            if c == '/' && !class {
                break;
            }
            if c == '\n' {
                break;
            }
        }
        out.push(' ');
    }

    fn scan_line(c: char, out: &mut String, line_start: &mut bool, last: &mut char) -> Scan {
        if c == '\n' {
            out.push('\n');
            *line_start = true;
            *last = '\n';
            Scan::Code
        } else {
            Scan::Line
        }
    }

    fn scan_block(c: char, star: bool) -> Scan {
        if star && c == '/' {
            Scan::Code
        } else {
            Scan::Block { star: c == '*' }
        }
    }

    fn scan_string(c: char, quote: char, escape: bool, out: &mut String) -> Scan {
        out.push(c);
        if escape {
            return Scan::String {
                quote,
                escape: false,
            };
        }
        if c == '\\' {
            return Scan::String {
                quote,
                escape: true,
            };
        }
        if c == quote {
            return Scan::Code;
        }
        Scan::String {
            quote,
            escape: false,
        }
    }

    fn skip_string(chars: &[char], start: usize) -> usize {
        let quote = chars[start];
        let mut i = start + 1;
        while i < chars.len() {
            if chars[i] == '\\' {
                i += 2;
                continue;
            }
            if chars[i] == quote {
                return i + 1;
            }
            i += 1;
        }
        chars.len()
    }

    fn is_ident_start(character: char) -> bool {
        character.is_ascii_alphabetic() || matches!(character, '_' | '$')
    }

    fn is_ident_char(character: char) -> bool {
        character.is_ascii_alphanumeric() || matches!(character, '_' | '$')
    }

    fn ident_end(chars: &[char], mut i: usize) -> usize {
        while chars.get(i).is_some_and(|c| is_ident_char(*c)) {
            i += 1;
        }
        i
    }

    fn skip_space(chars: &[char], mut i: usize) -> usize {
        while chars.get(i).is_some_and(|c| c.is_whitespace()) {
            i += 1;
        }
        i
    }

    fn trim_slice(mut slice: &[char]) -> &[char] {
        while slice.first().is_some_and(|c| c.is_whitespace()) {
            slice = &slice[1..];
        }
        while slice.last().is_some_and(|c| c.is_whitespace()) {
            slice = &slice[..slice.len() - 1];
        }
        slice
    }

    /// True when the comment-free text holds a `coverage` object whose section sets a threshold.
    fn coverage_section_threshold(code: &str) -> bool {
        let chars: Vec<char> = code.chars().collect();
        let mut i = 0;
        while let Some((threshold, next)) = coverage_step(&chars, i, SCOPE_DEPTH) {
            if threshold {
                return true;
            }
            i = next;
        }
        false
    }

    /// Checks the token at `i`: a coverage object gives its result, another token is skipped.
    fn coverage_step(chars: &[char], i: usize, depth: u8) -> Option<(bool, usize)> {
        let c = *chars.get(i)?;
        if is_quote(c) {
            if let Some(found) = coverage_object_at(chars, i, depth) {
                return Some(found);
            }
            return Some((false, skip_string(chars, i)));
        }
        if is_ident_start(c) || c == '[' {
            if let Some(found) = coverage_object_at(chars, i, depth) {
                return Some(found);
            }
            let next = if c == '[' { i + 1 } else { ident_end(chars, i) };
            return Some((false, next));
        }
        Some((false, i + 1))
    }

    fn coverage_object_at(chars: &[char], i: usize, depth: u8) -> Option<(bool, usize)> {
        let end = coverage_key_end(chars, i)?;
        let next = skip_space(chars, end);
        if !matches!(chars.get(next), Some(':') | Some('=')) {
            return None;
        }
        if chars.get(next) == Some(&'=') && matches!(chars.get(next + 1), Some('=') | Some('>')) {
            return None;
        }
        Some(coverage_value(chars, next, depth))
    }

    /// The index after a `coverage` key at `i`, plain, quoted or in square brackets.
    fn coverage_key_end(chars: &[char], i: usize) -> Option<usize> {
        let c = *chars.get(i)?;
        if c == '[' {
            let (key, after) = bracket_key(&chars[i..])?;
            return (key == "coverage").then_some(chars.len() - after.len());
        }
        if is_quote(c) {
            let end = skip_string(chars, i);
            let inside: String = chars.get(i + 1..end - 1)?.iter().collect();
            return (inside == "coverage").then_some(end);
        }
        let end = ident_end(chars, i);
        let word: String = chars[i..end].iter().collect();
        (word == "coverage").then_some(end)
    }

    /// The threshold result of a `coverage` value and the index after that value.
    fn coverage_value(chars: &[char], start: usize, depth: u8) -> (bool, usize) {
        let end = value_slice_end(chars, start);
        (value_has_threshold(chars, start, end, depth), end)
    }

    /// The end of the value expression that starts at `start`.
    fn value_slice_end(chars: &[char], start: usize) -> usize {
        let mut i = start;
        let mut level = 0i32;
        while i < chars.len() {
            match chars[i] {
                '"' | '\'' | '`' => {
                    i = skip_string(chars, i);
                    continue;
                }
                '{' | '(' | '[' => level += 1,
                '}' | ')' | ']' => {
                    if level == 0 {
                        break;
                    }
                    level -= 1;
                }
                ',' | ';' if level == 0 => break,
                _ => {}
            }
            i += 1;
        }
        i
    }

    /// True when an object literal or referenced object in the value expression sets a threshold.
    fn value_has_threshold(chars: &[char], start: usize, end: usize, depth: u8) -> bool {
        let mut i = start;
        while i < end {
            match chars[i] {
                '"' | '\'' | '`' => {
                    i = skip_string(chars, i);
                    continue;
                }
                '{' => {
                    if let Some(close) = matching_brace(chars, i) {
                        if body_has_threshold(chars, i + 1, close, depth) {
                            return true;
                        }
                        i = close;
                    }
                }
                c if is_ident_start(c) => {
                    let name_end = ident_end(chars, i);
                    let name: String = chars[i..name_end].iter().collect();
                    if let Some((open, close)) = object_for_name(chars, &name) {
                        if body_has_threshold(chars, open + 1, close, depth) {
                            return true;
                        }
                    }
                    i = name_end;
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        false
    }

    fn matching_brace(chars: &[char], open: usize) -> Option<usize> {
        let mut depth = 0i32;
        let mut i = open;
        while i < chars.len() {
            match chars[i] {
                '"' | '\'' | '`' => {
                    i = skip_string(chars, i);
                    continue;
                }
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
            i += 1;
        }
        None
    }

    /// True when a top-level property of the coverage body sets a threshold.
    fn body_has_threshold(chars: &[char], start: usize, end: usize, depth: u8) -> bool {
        if depth == 0 {
            return false;
        }
        let mut seg_start = start;
        let mut level = 0i32;
        let mut i = start;
        while i < end {
            match chars[i] {
                '"' | '\'' | '`' => {
                    i = skip_string(chars, i);
                    continue;
                }
                '{' | '[' | '(' => level += 1,
                '}' | ']' | ')' => level -= 1,
                ',' if level == 0 => {
                    if segment_has_threshold(chars, seg_start, i, depth) {
                        return true;
                    }
                    seg_start = i + 1;
                }
                _ => {}
            }
            i += 1;
        }
        segment_has_threshold(chars, seg_start, i, depth)
    }

    fn segment_has_threshold(chars: &[char], start: usize, end: usize, depth: u8) -> bool {
        let segment = trim_slice(&chars[start..end]);
        if segment.is_empty() {
            return false;
        }
        if let Some(rest) = segment.strip_prefix(&['.', '.', '.'][..]) {
            return spread_threshold(chars, rest, depth);
        }
        let Some((key, rest)) = property_key(segment) else {
            return false;
        };
        if !THRESHOLD_KEYS.contains(&key.as_str()) {
            return false;
        }
        let rest = trim_slice(rest);
        if rest.is_empty() {
            return true;
        }
        if rest.first() != Some(&':') {
            return false;
        }
        !non_threshold_value(trim_slice(&rest[1..]))
    }

    /// True when a spread of a named object brings in a threshold property.
    fn spread_threshold(chars: &[char], rest: &[char], depth: u8) -> bool {
        let name: String = trim_slice(rest).iter().collect();
        object_for_name(chars, &name).is_some_and(|(open, close)| {
            body_has_threshold(chars, open + 1, close, depth.saturating_sub(1))
        })
    }

    /// The object initializer of a `const`, `let` or `var` declaration of `name`.
    fn object_for_name(chars: &[char], name: &str) -> Option<(usize, usize)> {
        let mut i = 0;
        while i < chars.len() {
            if is_quote(chars[i]) {
                i = skip_string(chars, i);
                continue;
            }
            if !is_ident_start(chars[i]) {
                i += 1;
                continue;
            }
            let end = ident_end(chars, i);
            let word: String = chars[i..end].iter().collect();
            i = end;
            if !matches!(word.as_str(), "const" | "let" | "var") {
                continue;
            }
            if let Some(found) = named_object(chars, end, name) {
                return Some(found);
            }
        }
        None
    }

    /// The object initializer of the declared name behind a `const`, `let` or `var` keyword.
    fn named_object(chars: &[char], start: usize, name: &str) -> Option<(usize, usize)> {
        let name_start = skip_space(chars, start);
        if !chars.get(name_start).is_some_and(|c| is_ident_start(*c)) {
            return None;
        }
        let name_end = ident_end(chars, name_start);
        let declared: String = chars[name_start..name_end].iter().collect();
        if declared != name {
            return None;
        }
        let open = declared_object_open(chars, name_end)?;
        matching_brace(chars, open).map(|close| (open, close))
    }

    /// The opening brace of a declared object, after an optional type annotation.
    fn declared_object_open(chars: &[char], after_name: usize) -> Option<usize> {
        let mut i = skip_space(chars, after_name);
        if chars.get(i) == Some(&':') {
            while let Some(&c) = chars.get(i) {
                if c == '=' {
                    break;
                }
                if c == ';' {
                    return None;
                }
                i += 1;
            }
        }
        if chars.get(i) != Some(&'=') {
            return None;
        }
        let open = skip_space(chars, i + 1);
        (chars.get(open) == Some(&'{')).then_some(open)
    }

    /// The property key at the start of a segment and the text after it.
    fn property_key(segment: &[char]) -> Option<(String, &[char])> {
        let first = *segment.first()?;
        if first == '[' {
            return bracket_key(segment);
        }
        if is_quote(first) {
            let end = skip_string(segment, 0);
            let key: String = segment[1..end - 1].iter().collect();
            return Some((key, &segment[end..]));
        }
        if !is_ident_start(first) {
            return None;
        }
        let end = segment
            .iter()
            .take_while(|character| is_ident_char(**character))
            .count();
        let key: String = segment[..end].iter().collect();
        Some((key, &segment[end..]))
    }

    /// A bracketed property key such as `['lines']`, `["lines"]` or `[lines]`.
    fn bracket_key(segment: &[char]) -> Option<(String, &[char])> {
        let close = segment.iter().position(|c| *c == ']')?;
        let inner = trim_slice(&segment[1..close]);
        let text: String = inner.iter().collect();
        let key = text.trim_matches(&['"', '\''][..]).to_owned();
        Some((key, &segment[close + 1..]))
    }

    /// True for a literal that does not set a numeric threshold.
    fn non_threshold_value(value: &[char]) -> bool {
        let first = value.first().copied().unwrap_or('\0');
        if is_quote(first) {
            return true;
        }
        let end = ident_end(value, 0);
        let word: String = value[..end].iter().collect();
        matches!(word.as_str(), "true" | "false" | "undefined" | "null")
    }

    /// True when an assignment to a property path through `coverage` sets a threshold.
    fn assigned_threshold(code: &str) -> bool {
        let chars: Vec<char> = code.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if is_quote(chars[i]) {
                i = skip_string(&chars, i);
                continue;
            }
            if !is_ident_start(chars[i]) {
                i += 1;
                continue;
            }
            let (segments, end) = property_chain(&chars, i);
            if path_assigns(&chars, &segments, end) {
                return true;
            }
            i = end;
        }
        false
    }

    /// The dotted and bracketed property path that starts at the identifier `start`.
    fn property_chain(chars: &[char], start: usize) -> (Vec<String>, usize) {
        let end = ident_end(chars, start);
        let mut segments = vec![chars[start..end].iter().collect::<String>()];
        let mut i = end;
        loop {
            match chars.get(i) {
                Some('!') => i += 1,
                Some('?') if chars.get(i + 1) == Some(&'.') => i += 1,
                Some('.') => {
                    let name_end = ident_end(chars, i + 1);
                    segments.push(chars[i + 1..name_end].iter().collect());
                    i = name_end;
                }
                Some('[') => {
                    let Some((key, after)) = bracket_key(&chars[i..]) else {
                        break;
                    };
                    segments.push(key);
                    i = chars.len() - after.len();
                }
                _ => break,
            }
        }
        (segments, i)
    }

    fn path_assigns(chars: &[char], segments: &[String], end: usize) -> bool {
        let last = segments[segments.len() - 1].as_str();
        if !segments.iter().any(|segment| segment == "coverage") {
            return false;
        }
        if !THRESHOLD_KEYS.contains(&last) {
            return false;
        }
        let equals = skip_space(chars, end);
        if chars.get(equals) != Some(&'=') {
            return false;
        }
        if matches!(chars.get(equals + 1), Some('=') | Some('>')) {
            return false;
        }
        let value = skip_space(chars, equals + 1);
        !non_threshold_value(&chars[value..])
    }
}

/// Reads the test count from the summary line of Vitest, Jest or `node --test`.
fn summary_tests(output: &str) -> CheckResult {
    let mut ran = false;
    let mut unreadable = false;
    for line in output.lines() {
        match count_line(line) {
            Some(Ok(count)) if count > 0 => ran = true,
            Some(Ok(_)) => {}
            Some(Err(())) => unreadable = true,
            None => {}
        }
    }
    check_result(ran, unreadable)
}

fn count_line(line: &str) -> Option<Result<usize, ()>> {
    let plain = strip_color(line);
    let line = plain.trim();
    if let Some(rest) = line.strip_prefix("Tests:") {
        return Some(jest_total(rest));
    }
    if let Some(rest) = line.strip_prefix("Tests ") {
        return Some(vitest_total(rest));
    }
    node_rest(line).map(node_total)
}

/// Removes the ANSI color sequences from a line of runner output.
fn strip_color(line: &str) -> String {
    let mut plain = String::with_capacity(line.len());
    let mut escape = false;
    for character in line.chars() {
        if escape {
            escape = !character.is_ascii_alphabetic();
        } else if character == '\u{1b}' {
            escape = true;
        } else {
            plain.push(character);
        }
    }
    plain
}

fn node_rest(line: &str) -> Option<&str> {
    let rest = line
        .strip_prefix("ℹ ")
        .or_else(|| line.strip_prefix("# "))?;
    rest.strip_prefix("tests ")
}

fn jest_total(rest: &str) -> Result<usize, ()> {
    let tokens: Vec<&str> = rest.split_whitespace().collect();
    let index = tokens
        .iter()
        .position(|token| *token == "total")
        .ok_or(())?;
    let word = index
        .checked_sub(1)
        .and_then(|before| tokens.get(before))
        .ok_or(())?;
    word.parse::<usize>().map_err(|_| ())
}

fn vitest_total(rest: &str) -> Result<usize, ()> {
    if rest.contains("no tests") {
        return Ok(0);
    }
    let last = rest.split_whitespace().last().ok_or(())?;
    last.strip_prefix('(')
        .and_then(|value| value.strip_suffix(')'))
        .ok_or(())?
        .parse::<usize>()
        .map_err(|_| ())
}

fn node_total(rest: &str) -> Result<usize, ()> {
    let word = rest.split_whitespace().next().ok_or(())?;
    word.parse::<usize>().map_err(|_| ())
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
                let result = narrow(root.path(), root.path(), &source, Language::Rust, &command);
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

    struct PySample {
        root: tempfile::TempDir,
        source: PathBuf,
    }

    fn py_sample() -> PySample {
        let root = tempdir().expect("tempdir");
        write(
            root.path(),
            "pkg/foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        write(root.path(), "pkg/test_foo.py", "import unittest\n");
        let source = root.path().join("pkg/foo.py");
        PySample { root, source }
    }

    fn py_narrow(sample: &PySample, command: &Command) -> Narrowed {
        narrow(
            sample.root.path(),
            sample.root.path(),
            &sample.source,
            Language::Python,
            command,
        )
    }

    fn py_guess(sample: &PySample, command: &Command) -> Guess {
        match py_narrow(sample, command) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        }
    }

    fn py_refused(sample: &PySample, command: &Command) -> String {
        match py_narrow(sample, command) {
            Narrowed::Refused(reason) => reason,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    fn py_fixture(relative: &str) -> PySample {
        let root = tempdir().expect("tempdir");
        write(
            root.path(),
            "pkg/foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        write(root.path(), relative, "def test_lt():\n    pass\n");
        let source = root.path().join("pkg/foo.py");
        PySample { root, source }
    }

    // R69, R70, R71, R72: a pytest command finds test_foo.py or foo_test.py, keeps the
    // interpreter, and the guess adds `-x <path>`.
    #[test]
    fn mu_47_python_pytest_command() {
        let sample = py_sample();
        let found = py_guess(&sample, &argv(&["pytest"]));
        assert_eq!(found.command, argv(&["pytest", "-x", "pkg/test_foo.py"]));
        assert_eq!(found.check, TestCheck::Pytest);
        assert_eq!(found.test_path, PathBuf::from("pkg/test_foo.py"));
        let found = py_guess(&sample, &argv(&["python3", "-m", "pytest"]));
        assert_eq!(
            found.command,
            argv(&["python3", "-m", "pytest", "-x", "pkg/test_foo.py"])
        );
        let found = py_guess(
            &sample,
            &argv(&["/venv/bin/python3.12", "-m", "pytest", "-q", "-x"]),
        );
        assert_eq!(
            found.command,
            argv(&[
                "/venv/bin/python3.12",
                "-m",
                "pytest",
                "-q",
                "-x",
                "-x",
                "pkg/test_foo.py"
            ])
        );
        let command = Command::Shell("PYTHONPATH=x python3 -m pytest -q".to_owned());
        let found = py_guess(&sample, &command);
        assert_eq!(
            found.command,
            Command::Shell("PYTHONPATH=x python3 -m pytest -q -x pkg/test_foo.py".to_owned())
        );
        let other = py_fixture("pkg/foo_test.py");
        let found = py_guess(&other, &argv(&["pytest"]));
        assert_eq!(found.command, argv(&["pytest", "-x", "pkg/foo_test.py"]));
        assert_eq!(found.test_path, PathBuf::from("pkg/foo_test.py"));
    }

    // R70, R71, R72, R74: a unittest command finds test_foo.py only, puts `discover` directly
    // after `unittest`, and adds `-p test_foo.py`.
    #[test]
    fn mu_47_python_unittest_command() {
        let sample = py_sample();
        let found = py_guess(&sample, &argv(&["python3", "-m", "unittest"]));
        assert_eq!(
            found.command,
            argv(&["python3", "-m", "unittest", "discover", "-p", "test_foo.py"])
        );
        assert_eq!(found.check, TestCheck::Unittest);
        assert_eq!(found.test_path, PathBuf::from("pkg/test_foo.py"));
        let found = py_guess(&sample, &argv(&["python3", "-m", "unittest", "-q"]));
        assert_eq!(
            found.command,
            argv(&[
                "python3",
                "-m",
                "unittest",
                "discover",
                "-q",
                "-p",
                "test_foo.py"
            ])
        );
        let found = py_guess(
            &sample,
            &argv(&["python3", "-m", "unittest", "discover", "-q"]),
        );
        assert_eq!(
            found.command,
            argv(&[
                "python3",
                "-m",
                "unittest",
                "discover",
                "-q",
                "-p",
                "test_foo.py"
            ])
        );
        let found = py_guess(
            &sample,
            &Command::Shell("python3 -m unittest -q".to_owned()),
        );
        assert_eq!(
            found.command,
            Command::Shell("python3 -m unittest discover -q -p test_foo.py".to_owned())
        );
        for command in [
            argv(&["python3", "-m", "unittest", "-q", "discover"]),
            argv(&["python3", "-m", "unittest", "discover", "discover"]),
            argv(&["python3", "-m", "unittest", "discover", "-q", "discover"]),
        ] {
            assert_eq!(
                py_refused(&sample, &command),
                "discover is not directly after unittest"
            );
        }
        let other = py_fixture("pkg/foo_test.py");
        assert_eq!(
            py_narrow(&other, &argv(&["python3", "-m", "unittest"])),
            Narrowed::NoMatch
        );
        let both = py_fixture("pkg/foo_test.py");
        write(both.root.path(), "pkg/test_foo.py", "import unittest\n");
        let found = py_guess(&both, &argv(&["python3", "-m", "unittest"]));
        assert_eq!(found.test_path, PathBuf::from("pkg/test_foo.py"));
        write(both.root.path(), "other/test_foo.py", "import unittest\n");
        assert_eq!(
            py_refused(&both, &argv(&["python3", "-m", "unittest"])),
            "2 matching test files"
        );
    }

    // R75: the collection check appends `--collect-only --verbosity=-1` to both commands, and
    // drops the guess when a guessed test is not in the full list.
    #[test]
    fn mu_47_python_collection_check() {
        assert_eq!(
            collect_command(&argv(&["pytest", "-x", "pkg/test_foo.py"])),
            argv(&[
                "pytest",
                "-x",
                "pkg/test_foo.py",
                "--collect-only",
                "--verbosity=-1"
            ])
        );
        assert_eq!(
            collect_command(&Command::Shell("python3 -m pytest -q".to_owned())),
            Command::Shell("python3 -m pytest -q --collect-only --verbosity=-1".to_owned())
        );
        let full = "tests/test_other.py::test_other\npkg/test_foo.py::Foo::test_lt\n  indented::line\n\n2 tests collected in 0.01s\n";
        let some = "pkg/test_foo.py::Foo::test_lt\n\n1 test collected in 0.00s\n";
        assert_eq!(collection_problem(full, some), None);
        let extra = "pkg/test_foo.py::Foo::test_lt\npkg/test_foo.py::test_b\n";
        assert_eq!(
            collection_problem(full, extra),
            Some("the guessed command collects a test that the full command leaves out".to_owned())
        );
        let none = "3 tests collected in 0.00s\n  indented::line\n";
        assert_eq!(
            collection_problem(full, none),
            Some("the collection check collected no tests".to_owned())
        );
        assert_eq!(
            collection_problem("", some),
            Some("the guessed command collects a test that the full command leaves out".to_owned())
        );
        assert_eq!(
            collection_problem(
                "pkg/test_foo.py::test_lt\r\n",
                "pkg/test_foo.py::test_lt\r\n"
            ),
            None
        );
    }

    // R73: a pytest or coverage configuration that sets a coverage threshold refuses a guess.
    #[test]
    fn mu_47_python_coverage_threshold() {
        for (path, text) in [
            ("pytest.ini", "[pytest]\naddopts = --cov-fail-under=80\n"),
            (".pytest.ini", "[pytest]\naddopts = --cov-fail-under=80\n"),
            (
                "pytest.toml",
                "[pytest]\naddopts = \"--cov-fail-under=80\"\n",
            ),
            (
                ".pytest.toml",
                "[pytest]\naddopts = \"--cov-fail-under=80\"\n",
            ),
            (
                "pyproject.toml",
                "[tool.coverage.report]\nfail_under = 90\n",
            ),
            ("setup.cfg", "[coverage:report]\nfail_under = 90\n"),
            ("tox.ini", "[pytest]\naddopts = --cov-fail-under=80\n"),
            (".coveragerc", "[report]\nFAIL_UNDER = 80\n"),
        ] {
            let sample = py_sample();
            write(sample.root.path(), path, text);
            assert!(
                py_refused(&sample, &argv(&["pytest"])).contains("coverage threshold"),
                "{path}"
            );
        }
        for (path, text) in [
            ("pytest.ini", "[pytest]\n# fail_under = 80\n"),
            ("pytest.ini", "[pytest]\n# --cov-fail-under=80\n"),
            ("setup.cfg", "[coverage:report]\n; fail_under = 80\n"),
            ("pytest.ini", "[pytest]\naddopts = -q\n"),
        ] {
            let sample = py_sample();
            write(sample.root.path(), path, text);
            assert!(
                matches!(py_narrow(&sample, &argv(&["pytest"])), Narrowed::Guess(_)),
                "{path}: {text}"
            );
        }
        let sample = py_sample();
        write(
            sample.root.path(),
            "pytest.ini",
            "[pytest]\naddopts = --cov-fail-under=80\n",
        );
        let sub = sample.root.path().join("pkg");
        let result = narrow(
            sample.root.path(),
            &sub,
            &sample.source,
            Language::Python,
            &argv(&["pytest"]),
        );
        assert!(matches!(result, Narrowed::Refused(_)), "{result:?}");
        let found = py_guess(&sample, &argv(&["python3", "-m", "unittest"]));
        assert_eq!(
            found.command,
            argv(&["python3", "-m", "unittest", "discover", "-p", "test_foo.py"])
        );
        let outer = tempdir().expect("tempdir");
        fs::create_dir_all(outer.path().join("root")).expect("mkdir");
        write(
            outer.path(),
            "pkg/foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        write(outer.path(), "pkg/test_foo.py", "import unittest\n");
        write(
            outer.path(),
            "pytest.ini",
            "[pytest]\naddopts = --cov-fail-under=80\n",
        );
        let source = outer.path().join("pkg/foo.py");
        let found = narrow(
            &outer.path().join("root"),
            outer.path(),
            &source,
            Language::Python,
            &argv(&["pytest"]),
        );
        assert!(matches!(found, Narrowed::Guess(_)), "{found:?}");
    }

    // R73: a unittest command with `-p` or `-k` gives no guess.
    #[test]
    fn mu_47_python_unittest_filter_or_pattern() {
        let sample = py_sample();
        for command in [
            argv(&["python3", "-m", "unittest", "-p", "test_foo.py"]),
            argv(&["python3", "-m", "unittest", "-k", "foo"]),
            argv(&["python3", "-m", "unittest", "discover", "-p", "test_foo.py"]),
            argv(&["python3", "-m", "unittest", "-pfoo"]),
            argv(&["python3", "-m", "unittest", "-kfoo"]),
            Command::Shell("python3 -m unittest -p test_foo.py".to_owned()),
        ] {
            assert_eq!(
                py_refused(&sample, &command),
                "the command has -p or -k",
                "{command:?}"
            );
        }
        assert_eq!(
            py_refused(&sample, &argv(&["python3", "-m", "unittest", "--"])),
            "`--` is not allowed"
        );
        assert_eq!(
            py_refused(&sample, &argv(&["python3", "-m", "unittest", "foo"])),
            "the test filter foo is not allowed"
        );
        assert_eq!(
            py_refused(&sample, &argv(&["python3", "-m", "unittest", "-v"])),
            "the flag -v is not allowed"
        );
    }

    // R72: a refused command form, an unknown runner, or a test filter gives no guess.
    #[test]
    fn mu_47_python_refused_form() {
        let sample = py_sample();
        for text in [
            "pytest && true",
            "pytest | cat",
            "pytest > out",
            "pytest -q 'x'",
            "Pytest \"x\"",
            "pytest -- foo",
            "pytest --bogus",
            "pytest -v",
            "pytest tests/test_foo.py",
            "pytest -k foo",
            "sh check.sh",
            "FOO=1 sh check.sh",
            "python3 -m other",
            "python3 -m",
            "python3 -m pytest -k foo",
            "pythonfoo -m pytest",
            "python3 foo",
        ] {
            let command = Command::Shell(text.to_owned());
            assert!(
                matches!(py_narrow(&sample, &command), Narrowed::Refused(_)),
                "{text}: {:?}",
                py_narrow(&sample, &command)
            );
        }
        assert_eq!(
            py_refused(&sample, &Command::Shell("sh check.sh".to_owned())),
            "the test command is not pytest or unittest"
        );
        assert_eq!(
            py_refused(&sample, &argv(&["cargo", "test"])),
            "the test command is not pytest or unittest"
        );
        assert_eq!(
            py_refused(&sample, &argv(&["python", "-m"])),
            "the test command is not pytest or unittest"
        );
        assert_eq!(
            py_refused(&sample, &argv(&["python3", "-m", "pytest", "--"])),
            "`--` is not allowed"
        );
        assert_eq!(
            py_refused(&sample, &argv(&["pytest", "--collect-only"])),
            "the flag --collect-only is not allowed"
        );
        assert_eq!(
            py_refused(&sample, &argv(&["pytest", "tests/test_foo.py"])),
            "the test filter tests/test_foo.py is not allowed"
        );
        assert_eq!(
            py_refused(&sample, &Command::Shell("pytest 'x'".to_owned())),
            "a quote is not allowed"
        );
        let root = tempdir().expect("tempdir");
        write(
            root.path(),
            "pkg/foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        let source = root.path().join("pkg/foo.py");
        assert_eq!(
            narrow(
                root.path(),
                root.path(),
                &source,
                Language::Python,
                &argv(&["pytest"])
            ),
            Narrowed::NoMatch
        );
    }

    // R69, R72: every Python interpreter form keeps its word, and another runner word refuses.
    #[test]
    fn mu_47_python_interpreters() {
        let sample = py_sample();
        for word in [
            "python",
            "python3",
            "python3.12",
            "python3.12.1",
            "/abs/.venv/bin/python",
        ] {
            let found = py_guess(&sample, &argv(&[word, "-m", "pytest"]));
            assert_eq!(
                found.command,
                argv(&[word, "-m", "pytest", "-x", "pkg/test_foo.py"])
            );
        }
        for word in [
            "pythonfoo",
            "python.",
            "python-3",
            "pypy3",
            "/bin/",
            "notpython",
        ] {
            let command = argv(&[word, "-m", "pytest"]);
            assert_eq!(
                py_refused(&sample, &command),
                "the test command is not pytest or unittest",
                "{word}"
            );
        }
    }

    // R71: a match in a subfolder is relative to the command folder, and skipped folders,
    // links, and unsafe paths give no guess or refuse it.
    #[test]
    fn mu_47_python_subfolder() {
        let root = tempdir().expect("tempdir");
        write(
            root.path(),
            "pkg/sub/foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        write(
            root.path(),
            "pkg/sub/test_foo.py",
            "def test_lt():\n    pass\n",
        );
        let source = root.path().join("pkg/sub/foo.py");
        let found = match narrow(
            root.path(),
            root.path(),
            &source,
            Language::Python,
            &argv(&["pytest"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("{other:?}"),
        };
        assert_eq!(found.test_path, PathBuf::from("pkg/sub/test_foo.py"));
        assert_eq!(
            found.command,
            argv(&["pytest", "-x", "pkg/sub/test_foo.py"])
        );
        let cwd = root.path().join("pkg/sub");
        let found = match narrow(
            root.path(),
            &cwd,
            &source,
            Language::Python,
            &argv(&["pytest"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("{other:?}"),
        };
        assert_eq!(found.test_path, PathBuf::from("test_foo.py"));
        assert_eq!(found.command, argv(&["pytest", "-x", "test_foo.py"]));
        for folder in [
            ".hidden",
            "venv",
            "env",
            "node_modules",
            "target",
            "dist",
            "build",
            "out",
            "coverage",
        ] {
            let sample = tempdir().expect("tempdir");
            write(
                sample.path(),
                "pkg/foo.py",
                "def lt(a, b):\n    return a < b\n",
            );
            write(
                sample.path(),
                &format!("{folder}/test_foo.py"),
                "def test_lt():\n    pass\n",
            );
            let source = sample.path().join("pkg/foo.py");
            assert_eq!(
                narrow(
                    sample.path(),
                    sample.path(),
                    &source,
                    Language::Python,
                    &argv(&["pytest"])
                ),
                Narrowed::NoMatch,
                "{folder}"
            );
        }
        for (folder, marker) in [
            ("py3.12-venv", "pyvenv.cfg"),
            ("conda-env", "conda-meta/history"),
        ] {
            let sample = tempdir().expect("tempdir");
            write(
                sample.path(),
                "pkg/foo.py",
                "def lt(a, b):\n    return a < b\n",
            );
            write(sample.path(), &format!("{folder}/{marker}"), "");
            write(
                sample.path(),
                &format!("{folder}/test_foo.py"),
                "def test_lt():\n    pass\n",
            );
            let source = sample.path().join("pkg/foo.py");
            assert_eq!(
                narrow(
                    sample.path(),
                    sample.path(),
                    &source,
                    Language::Python,
                    &argv(&["pytest"])
                ),
                Narrowed::NoMatch,
                "{folder}"
            );
        }
        let linked = tempdir().expect("tempdir");
        write(
            linked.path(),
            "pkg/foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        write(linked.path(), "real.py", "def test_lt():\n    pass\n");
        std::os::unix::fs::symlink(
            linked.path().join("real.py"),
            linked.path().join("test_foo.py"),
        )
        .expect("link");
        let source = linked.path().join("pkg/foo.py");
        assert_eq!(
            narrow(
                linked.path(),
                linked.path(),
                &source,
                Language::Python,
                &argv(&["pytest"])
            ),
            Narrowed::NoMatch
        );
        let outside = tempdir().expect("tempdir");
        write(outside.path(), "test_foo.py", "def test_lt():\n    pass\n");
        let linked_dir = tempdir().expect("tempdir");
        write(
            linked_dir.path(),
            "pkg/foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        std::os::unix::fs::symlink(outside.path(), linked_dir.path().join("linked"))
            .expect("link dir");
        let source = linked_dir.path().join("pkg/foo.py");
        assert_eq!(
            narrow(
                linked_dir.path(),
                linked_dir.path(),
                &source,
                Language::Python,
                &argv(&["pytest"])
            ),
            Narrowed::NoMatch
        );
        let unsafe_root = tempdir().expect("tempdir");
        write(
            unsafe_root.path(),
            "pkg/my dir/foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        write(
            unsafe_root.path(),
            "pkg/my dir/test_foo.py",
            "def test_lt():\n    pass\n",
        );
        let source = unsafe_root.path().join("pkg/my dir/foo.py");
        assert_eq!(
            match narrow(
                unsafe_root.path(),
                unsafe_root.path(),
                &source,
                Language::Python,
                &argv(&["pytest"])
            ) {
                Narrowed::Refused(reason) => reason,
                other => panic!("{other:?}"),
            },
            "the matching test name is not safe in a command"
        );
        let flag_root = tempdir().expect("tempdir");
        write(
            flag_root.path(),
            "-foo.py",
            "def lt(a, b):\n    return a < b\n",
        );
        write(
            flag_root.path(),
            "-foo_test.py",
            "def test_lt():\n    pass\n",
        );
        let source = flag_root.path().join("-foo.py");
        assert!(matches!(
            narrow(
                flag_root.path(),
                flag_root.path(),
                &source,
                Language::Python,
                &argv(&["pytest"])
            ),
            Narrowed::Refused(_)
        ));
    }

    // R76, R77: the pytest and unittest output checks accept a count above 0, refuse a zero
    // count or a missing result, and mark an unreadable line unless a valid line wins.
    #[test]
    fn mu_47_python_check_output() {
        for (text, wanted) in [
            ("1 passed in 0.01s\n", CheckResult::Ran),
            ("2 passed, 1 warning in 0.02s\n", CheckResult::Ran),
            ("1 failed, 2 passed in 0.03s\n", CheckResult::Ran),
            ("0 passed in 0.00s\n", CheckResult::NoTest),
            ("no tests ran in 0.01s\n", CheckResult::NoTest),
            ("nothing here\n", CheckResult::NoTest),
            ("tests passed in 0.01s\n", CheckResult::Unreadable),
            ("many passed in 0.01s\n", CheckResult::Unreadable),
            (
                "many passed in 0.01s\n2 passed in 0.02s\n",
                CheckResult::Ran,
            ),
            (".   [100%]\n", CheckResult::Ran),
            ("..  [ 50%]\n", CheckResult::Ran),
            ("s.  [100%]\n", CheckResult::Ran),
            ("s   [100%]\n", CheckResult::NoTest),
            ("a.  [100%]\n", CheckResult::NoTest),
            ("..  [x%]\n", CheckResult::NoTest),
            ("..  [100%\n", CheckResult::NoTest),
        ] {
            assert_eq!(check_output(TestCheck::Pytest, text), wanted, "{text:?}");
        }
        for (text, wanted) in [
            ("Ran 1 test in 0.000s\n\nOK\n", CheckResult::Ran),
            ("Ran 2 tests in 0.001s\n", CheckResult::Ran),
            ("Ran 0 tests in 0.000s\n", CheckResult::NoTest),
            ("Running 2 tests\n", CheckResult::NoTest),
            ("nothing\n", CheckResult::NoTest),
            ("Ran many tests\n", CheckResult::Unreadable),
            ("Ran 2 specs\n", CheckResult::Unreadable),
            ("Ran 2\n", CheckResult::Unreadable),
            ("Ran tests\n", CheckResult::Unreadable),
            ("Ran many tests\nRan 1 test\n", CheckResult::Ran),
        ] {
            assert_eq!(check_output(TestCheck::Unittest, text), wanted, "{text:?}");
        }
    }

    struct TsSample {
        root: tempfile::TempDir,
        source: PathBuf,
    }

    fn ts_project(package_json: &str, source_rel: &str, tests: &[&str]) -> TsSample {
        let root = tempdir().expect("tempdir");
        write(root.path(), "package.json", package_json);
        write(root.path(), source_rel, "export const source = 1;\n");
        for test in tests {
            write(root.path(), test, "export {};\n");
        }
        let source = root.path().join(source_rel);
        TsSample { root, source }
    }

    fn ts_fixture(script: &str, source_rel: &str, tests: &[&str]) -> TsSample {
        ts_project(
            &format!("{{\"scripts\":{{\"test\":\"{script}\"}}}}"),
            source_rel,
            tests,
        )
    }

    fn ts_narrow(sample: &TsSample, command: &Command) -> Narrowed {
        narrow(
            sample.root.path(),
            sample.root.path(),
            &sample.source,
            Language::TypeScript,
            command,
        )
    }

    fn ts_guess(sample: &TsSample, command: &Command) -> Guess {
        match ts_narrow(sample, command) {
            Narrowed::Guess(guess) => guess,
            other => panic!("expected a guess, got {other:?}"),
        }
    }

    fn ts_refused(sample: &TsSample, command: &Command) -> String {
        match ts_narrow(sample, command) {
            Narrowed::Refused(reason) => reason,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    // R78, R79: both Vitest scripts find foo.test.* or foo.spec.* beside the source or in
    // __tests__, keep the environment words, and guess `npm test -- <path>`.
    #[test]
    fn mu_47_typescript_vitest_command() {
        for script in ["vitest run", "vitest --run"] {
            let sample = ts_fixture(script, "pkg/foo.ts", &["pkg/foo.test.ts"]);
            let found = ts_guess(&sample, &argv(&["npm", "test"]));
            assert_eq!(
                found.command,
                argv(&["npm", "test", "--", "pkg/foo.test.ts"])
            );
            assert_eq!(found.check, TestCheck::Summary);
            assert_eq!(found.test_path, PathBuf::from("pkg/foo.test.ts"));
            let found = ts_guess(&sample, &Command::Shell("DEV=1 npm test".to_owned()));
            assert_eq!(
                found.command,
                Command::Shell("DEV=1 npm test -- pkg/foo.test.ts".to_owned())
            );
        }
        let spec = ts_fixture("vitest run", "src/foo.ts", &["src/foo.spec.ts"]);
        let found = ts_guess(&spec, &argv(&["npm", "test"]));
        assert_eq!(
            found.command,
            argv(&["npm", "test", "--", "src/foo.spec.ts"])
        );
        let nested = ts_fixture("vitest run", "src/bar.ts", &["src/__tests__/bar.test.ts"]);
        let found = ts_guess(&nested, &argv(&["npm", "test"]));
        assert_eq!(
            found.command,
            argv(&["npm", "test", "--", "src/__tests__/bar.test.ts"])
        );
        assert_eq!(found.test_path, PathBuf::from("src/__tests__/bar.test.ts"));
    }

    // R78, R80: Jest guesses `npm test -- <path>` with each regex character of the path
    // escaped, and shell words protect the escapes.
    #[test]
    fn mu_47_typescript_jest_command() {
        let sample = ts_fixture("jest", "pkg/foo.js", &["pkg/foo.test.js"]);
        let found = ts_guess(&sample, &argv(&["npm", "test"]));
        assert_eq!(
            found.command,
            argv(&["npm", "test", "--", "pkg/foo\\.test\\.js"])
        );
        assert_eq!(found.check, TestCheck::Summary);
        assert_eq!(found.test_path, PathBuf::from("pkg/foo.test.js"));
        let found = ts_guess(&sample, &Command::Shell("npm test".to_owned()));
        assert_eq!(
            found.command,
            Command::Shell("npm test -- 'pkg/foo\\.test\\.js'".to_owned())
        );
        let special = ts_fixture("jest", "pkg/a+b[c].js", &["pkg/a+b[c].test.js"]);
        let found = ts_guess(&special, &argv(&["npm", "test"]));
        assert_eq!(
            found.command,
            argv(&["npm", "test", "--", "pkg/a\\+b\\[c\\]\\.test\\.js"])
        );
        let found = ts_guess(&special, &Command::Shell("npm test".to_owned()));
        assert_eq!(
            found.command,
            Command::Shell("npm test -- 'pkg/a\\+b\\[c\\]\\.test\\.js'".to_owned())
        );
    }

    // R78, R81: `node --test` finds foo.test.js, foo.test.mjs and foo.test.cjs only.
    #[test]
    fn mu_47_typescript_node_command() {
        for ext in ["js", "mjs", "cjs"] {
            let test = format!("pkg/foo.test.{ext}");
            let sample = ts_fixture("node --test", "pkg/foo.js", &[&test]);
            let found = ts_guess(&sample, &argv(&["npm", "test"]));
            assert_eq!(found.command, argv(&["npm", "test", "--", &test]));
            assert_eq!(found.check, TestCheck::Summary);
            assert_eq!(found.test_path, PathBuf::from(&test));
        }
        let sample = ts_fixture("node --test", "pkg/foo.js", &["pkg/foo.test.js"]);
        let found = ts_guess(
            &sample,
            &Command::Shell("NODE_ENV=test npm test".to_owned()),
        );
        assert_eq!(
            found.command,
            Command::Shell("NODE_ENV=test npm test -- pkg/foo.test.js".to_owned())
        );
    }

    // R78: a script that is not exactly one of the four accepted strings makes no guess, and
    // a missing or broken package.json gives its own reason.
    #[test]
    fn mu_47_typescript_another_script() {
        for script in [
            "mocha",
            "vitest",
            "vitest run --coverage",
            "jest --watch",
            "node --test pkg/foo.test.ts",
            "echo hi",
        ] {
            let sample = ts_fixture(script, "pkg/foo.ts", &["pkg/foo.test.ts"]);
            assert_eq!(
                ts_refused(&sample, &argv(&["npm", "test"])),
                "the test script is not vitest run, vitest --run, jest or node --test",
                "{script}"
            );
        }
        for package in ["{\"scripts\":{}}", "{}", "{\"scripts\":{\"test\":1}}"] {
            let sample = ts_project(package, "pkg/foo.ts", &["pkg/foo.test.ts"]);
            assert_eq!(
                ts_refused(&sample, &argv(&["npm", "test"])),
                "package.json has no test script",
                "{package}"
            );
        }
        let broken = ts_project("not json", "pkg/foo.ts", &["pkg/foo.test.ts"]);
        assert_eq!(
            ts_refused(&broken, &argv(&["npm", "test"])),
            "package.json is not valid JSON"
        );
        let root = tempdir().expect("tempdir");
        write(root.path(), "pkg/foo.ts", "export const source = 1;\n");
        write(root.path(), "pkg/foo.test.ts", "export {};\n");
        let source = root.path().join("pkg/foo.ts");
        assert_eq!(
            narrow(
                root.path(),
                root.path(),
                &source,
                Language::TypeScript,
                &argv(&["npm", "test"])
            ),
            Narrowed::Refused("the folder of the test command has no package.json".to_owned())
        );
    }

    // R82: a coverage threshold in a runner config or package.json refuses a guess, and a
    // config without a threshold, also above the project root, keeps it.
    #[test]
    fn mu_47_typescript_coverage_threshold() {
        for (path, text) in [
            (
                "vitest.config.ts",
                "export default { test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vite.config.js",
                "export default { test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "jest.config.js",
                "module.exports = { coverageThreshold: { global: { lines: 80 } } };\n",
            ),
            (
                "jest.config.json",
                "{\"coverageThreshold\":{\"global\":{\"lines\":80}}}\n",
            ),
            (
                "vite.config.mts",
                "export default { test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vite.config.cts",
                "export default { test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vite.config.mjs",
                "export default { test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vite.config.cjs",
                "module.exports = { test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "jest.config.mts",
                "export default { coverageThreshold: { global: { lines: 80 } } };\n",
            ),
            (
                "jest.config.cts",
                "module.exports = { coverageThreshold: { global: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { enabled: true, lines: 80 } } };\n",
            ),
            (
                "vitest.config.js",
                "export default { test: { coverage: { enabled: true, functions: 70 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { branches: 60, statements: 50 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { 100: true } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { \"lines\": 80 } } };\n",
            ),
            ("vitest.config.ts", "config.test.coverage.lines = 80;\n"),
            ("vitest.config.js", "config.test.coverage.functions = 70;\n"),
            ("vitest.config.ts", "config.test.coverage.branches = 60;\n"),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { enabled: true, lines: Number(process.env.MIN) } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { functions: loadFunctions() } } };\n",
            ),
            (
                "vitest.config.ts",
                "const lines = 80;\nexport default { test: { coverage: { enabled: true, lines } } };\n",
            ),
            (
                "vitest.config.ts",
                "const lines = 80;\nexport default { test: { coverage: { lines, enabled: true } } };\n",
            ),
            (
                "vitest.config.ts",
                "config.test.coverage.statements = 50;\n",
            ),
            (
                "vitest.config.ts",
                "const minimum = 80;\nexport default { test: { coverage: { enabled: true, lines: minimum } } };\n",
            ),
            (
                "vitest.config.ts",
                "const lines = 80;\nexport default {\n  test: {\n    coverage: {\n      enabled: true,\n      lines,\n    },\n  },\n};\n",
            ),
            (
                "vitest.config.ts",
                "import { lines } from './limits';\nexport default { test: { coverage: { enabled: true, lines } } };\n",
            ),
            (
                "vitest.config.ts",
                "const { lines } = limits;\nexport default { test: { coverage: { enabled: true, lines } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { ['lines']: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { [\"functions\"]: 70 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { \"coverage\": { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { [lines]: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { lines: } } };\n",
            ),
            ("vitest.config.ts", "coverage: { lines: 80 }\n"),
            ("vitest.config.ts", "coverage.lines = 80;\n"),
            (
                "vitest.config.ts",
                "export default {test:{coverage:{lines:80}}};\n",
            ),
            (
                "vitest.config.ts",
                "export default {test:{coverage:{\"a}b\": true, lines: 80}}};\n",
            ),
            (
                "vitest.config.ts",
                "/* note */\nexport default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "// note\nexport default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const ratio = 1 / 2;\nexport default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { provider: \"v8x\", lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { nested: { x: 1 }, lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const x = 1; # coverage: { lines: 80 }\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { provider: \"http://x\", lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export const name = \"x\" # coverage: { lines: 80 }\n",
            ),
            (
                "vitest.config.ts",
                "const ratio = 1 / # coverage: { lines: 80 }\n",
            ),
            ("vitest.config.ts", "config.test.coverage['lines'] = 80;\n"),
            (
                "vitest.config.ts",
                "config.test.coverage[\"lines\"] = 80;\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { thresholds: { perFile: true } } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { \"100\": true } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { '100': true } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: process.env.CI ? { enabled: true, lines: 80 } : {} } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: makeCoverage({ lines: 80 }) } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: [{ lines: 80 }] } };\n",
            ),
            (
                "vitest.config.ts",
                "const coverage: CoverageOptions = { enabled: true, lines: 80 };\nexport default { test: { coverage } };\n",
            ),
            (
                "vitest.config.ts",
                "const coverageOptions: CoverageOptions = { enabled: true, lines: 80 };\nexport default { test: { coverage: coverageOptions } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: process.env.CI ? { enabled: true } : { lines: 80 } } };\n",
            ),
            ("vitest.config.ts", "/re/ # coverage: { lines: 80 }\n"),
            (
                "vitest.config.ts",
                "const r = /\\//*2; export default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const re = /[//*]/; export default { test: { coverage: { lines: 80 } } };\n",
            ),
            ("vitest.config.ts", "config.test!.coverage!.lines = 80;\n"),
            ("vitest.config.ts", "config.test?.coverage?.lines = 80;\n"),
            (
                "vitest.config.ts",
                "const base = (process.env.BASE ?? '').replace(/\\/*$/, '');\nexport default { base, test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { resolve: { alias: [{ find: /^@\\//, replacement: '/src/' }] }, test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vitest.config.ts",
                "plugins: [{ name: \"q\", transform: (code) => code.replace(/'/g, \"\") }],\ninclude: ['**/*.test.ts'],\ncoverage: { thresholds: { lines: 80 } },\n",
            ),
            (
                "vitest.config.ts",
                "const re = /[/*]/;\nexport default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const re = /[a]/; export default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const re = /abc\nexport default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const ratio = 1 / 2; export default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const a = /one/;\nconst b = [/two/, /three/];\nconst f = () => /four/;\nconst g = a ? /five/ : /six/;\nconst h = !/seven/.test(a);\nexport default { test: { coverage: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const label = \"x\";\nconst coverageOptions = { enabled: true, lines: 80 };\nexport default { test: { coverage: coverageOptions } };\n",
            ),
            (
                "vitest.config.ts",
                "let coverageOptions = { enabled: true, lines: 80 };\nexport default { test: { coverage: coverageOptions } };\n",
            ),
            (
                "vitest.config.ts",
                "var coverageOptions = { enabled: true, lines: 80 };\nexport default { test: { coverage: coverageOptions } };\n",
            ),
            (
                "vitest.config.ts",
                "config.test['coverage'] = { enabled: true, lines: 80 };\n",
            ),
            (
                "vitest.config.ts",
                "config.test['coverage']['lines'] = 80;\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { ['coverage']: { enabled: true, lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "const { lines } = limits;\nconst limits = { lines: 80 };\nexport default { test: { coverage: { ...limits } } };\n",
            ),
            (
                "vitest.config.ts",
                "const limits = { lines: 80 };\nexport default { test: { coverage: { enabled: true, ...limits } } };\n",
            ),
            (
                "vitest.config.ts",
                "const coverageOptions = { enabled: true, lines: 80 };\nexport default { test: { 'coverage': coverageOptions } };\n",
            ),
        ] {
            let sample = ts_fixture("vitest run", "pkg/foo.ts", &["pkg/foo.test.ts"]);
            write(sample.root.path(), path, text);
            assert_eq!(
                ts_refused(&sample, &argv(&["npm", "test"])),
                "the configuration sets a coverage threshold",
                "{path}"
            );
        }
        let sample = ts_fixture("node --test", "pkg/foo.js", &["pkg/foo.test.js"]);
        write(
            sample.root.path(),
            "package.json",
            "{\"scripts\":{\"test\":\"node --test\"},\"coverageThreshold\":{\"global\":{\"lines\":80}}}\n",
        );
        assert_eq!(
            ts_refused(&sample, &argv(&["npm", "test"])),
            "the configuration sets a coverage threshold"
        );
        for package in [
            "{\"scripts\":{\"test\":\"vitest run\"},\"dependencies\":{\"firebase-functions\":\"4.9.0\"}}",
            "{\"scripts\":{\"test\":\"vitest run\"},\"dependencies\":{\"@types/lines\":\"1.2.3\"}}",
            "{\"scripts\":{\"test\":\"vitest run\"},\"dependencies\":{\"my-functions\":\"4.9.0\",\"my_branches\":\"4.9.0\",\"a/b.statements\":\"4.9.0\"}}",
            "{\"scripts\":{\"test\":\"vitest run\"},\"dependencies\":{\"functions\":\"4.9.0\",\"lines\":\"4.9.0\",\"branches\":\"4.9.0\",\"statements\":\"4.9.0\"}}",
        ] {
            let sample = ts_project(package, "pkg/foo.ts", &["pkg/foo.test.ts"]);
            assert!(
                matches!(
                    ts_narrow(&sample, &argv(&["npm", "test"])),
                    Narrowed::Guess(_)
                ),
                "{package}"
            );
        }
        for text in [
            "export default { test: {} };\n",
            "export default { test: { coverage: { enabled: true, provider: \"v8\" } } };\n",
            "export default { test: { coverage: { exclude: [\"**/lines.js\"] } } };\n",
            "export default { test: { coverage: { files: [\"lines\"] } } };\n",
            "const covered = config.test.coverage.lines;\n",
            "config.test.coverage.lines = \"80\";\n",
            "someconst lines = 80;\n",
            "const lines = 80;\n// coverage: { enabled: true, lines }\nexport default { test: {} };\n",
            "const lines = 80;\n/* export default { test: { coverage: { lines } } }; */\nexport default { test: {} };\n",
            "/*\ncoverage: { lines: 80 }\n",
            "/*\nexport default { test: { coverage: { lines: 80 } } };\n*/\nexport default { test: {} };\n",
            "export default { test: { coverage: { watermarks: { lines: [80, 90] } } } };\n",
            "export default { test: { coverage: { nested: { x: 1, lines: 80 } } } };\n",
            "// thresholds",
            "const x = 1;\n * thresholds\n",
            "export default { test: {} };\n/* a/ thresholds */\n",
            "export default { test: {} };\n/* a * thresholds */\n",
            "export default { test: { coverage: { reporter: 'a, lines: 80' } } };\n",
            "export default { test: { coverage: { provider: \"v8x\" } } }; // thresholds\n",
            "export default { test: { coverage: { provider: \"\" } } }; // thresholds\n",
            "export default { test: { coverage: { exclude: ['it\\'s'] } } }; // thresholds\n",
            "export default { test: {} };\n/*/ thresholds */\n",
            "// comment\n * thresholds\n",
            "$coverage.test.lines = 80;\n",
            "export default { test: { coverage: { enabled: true, } } };\n",
            "export default { test: { coverage: { ...base } } };\n",
            "export default { test: { coverage: { lines() { return 1; } } } };\n",
            "export default { test: { coverage: { provider: \"unclosed } } };\n",
            "export default { test: { coverage: { exclude: ['it\\'s'] } } };\n",
            "export default { test: { coverage: { lines: 80\n",
            "export default { test: { coverage: { [lines: 80 } } };\n",
            "config.test.coverage[lines = 80;\n",
            "config.test.coverage.lines == 80;\n",
            "config.test.coverage.lines => 80;\n",
            "config.test.coverage. = 80;\n",
            "const functions = loadFunctions();\n",
            "const lines = other;\n",
            "let branches = other;\n",
            "var statements = other;\n",
            "const functions = 80;\n",
            "const lines = 80;\nconst options = { lines };\n",
            "const lines = 80;\nexport default { test: { coverage: { enabled: true } } };\n",
            "const lines = 80;\nexport default { test: { coverage: { enabled: true, value: lines } } };\n",
            "export default { test: { coverage: { functions: false, lines: true, statements: undefined, branches: null } } };\n",
            "export default { test: { coverage: { maxLines: 80 } } };\n",
            "export default { test: { coverage: { \"my-functions\": 80 } } };\n",
            "export default { test: { coverage: { lines: \"80\" } } };\n",
            "export default { test: { coverage: { functions: '70' } } };\n",
            "// thresholds: { lines: 80 }\n/* coverageThreshold */\n * thresholds\nexport default {};\n",
            "# thresholds\n",
            "export default { test: { coverage } };\n",
            "export default { test: { coverage: enabled } };\n",
            "export default { test: { coverage: \"enabled\" } };\n",
            "export default { test: { ['enabled']: true } };\n",
            "export default { test: { coverage: process.env.CI ? { enabled: true } : {} } };\n",
            "const coverage: CoverageOptions = { enabled: true, lines: false };\nexport default { test: { coverage } };\n",
            "const coverage: CoverageOptions;\nexport default { test: { coverage } };\n",
            "const coverageOptions: CoverageOptions;\nexport default { test: { coverage: coverageOptions } };\n",
            "export default { test: { coverage: { enabled: true } } };\nexport const other = { lines: 80 };\n",
            "export default { test: { coverage: enabled, other: { lines: 80 } } };\n",
            "const coverage;\nexport default { test: { coverage } };\n",
            "const coverage = 1;\nexport default { test: { coverage } };\n",
            "const coverageOptions = { enabled: true };\nexport default { test: { coverage: coverageOptions } };\n",
            "const limits = { enabled: true };\nexport default { test: { coverage: { enabled: true, ...limits } } };\n",
            "const limits = { lines: false };\nexport default { test: { coverage: { ...limits } } };\n",
            "const limits = { ...limits };\nexport default { test: { coverage: { ...limits } } };\n",
            "config.test['coverage']['lines'] = \"80\";\n",
            "config.test!.coverage!.lines = \"80\";\n",
            "const same = coverage == { lines: 80 };\nexport default { test: {} };\n",
            "const f = coverage => { lines: 80 };\nexport default { test: {} };\n",
            "const x = config.test.coverage.lines?1:2;\nexport default { test: {} };\n",
            "plugins: [{ name: \"q\", transform: (code) => code.replace(/'/g, \"\") }],\ninclude: ['**/*.test.ts'],\nexport default { test: {} };\n",
        ] {
            let sample = ts_fixture("vitest run", "pkg/foo.ts", &["pkg/foo.test.ts"]);
            write(sample.root.path(), "vitest.config.ts", text);
            assert!(
                matches!(
                    ts_narrow(&sample, &argv(&["npm", "test"])),
                    Narrowed::Guess(_)
                ),
                "{text}"
            );
        }
        let outer = tempdir().expect("tempdir");
        write(
            outer.path(),
            "vitest.config.ts",
            "export default { test: { coverage: { thresholds: { lines: 80 } } } };\n",
        );
        let root = outer.path().join("root");
        write(
            &root,
            "package.json",
            "{\"scripts\":{\"test\":\"vitest run\"}}",
        );
        write(&root, "pkg/foo.ts", "export const source = 1;\n");
        write(&root, "pkg/foo.test.ts", "export {};\n");
        let source = root.join("pkg/foo.ts");
        let found = narrow(
            &root,
            &root,
            &source,
            Language::TypeScript,
            &argv(&["npm", "test"]),
        );
        assert!(matches!(found, Narrowed::Guess(_)), "{found:?}");
    }

    // R81: a `.spec.` name, or a TypeScript extension, gives no guess with `node --test`,
    // and a `.test.js` beside it still gives one.
    #[test]
    fn mu_47_typescript_node_spec_name() {
        for (source, test) in [
            ("pkg/foo.ts", "pkg/foo.spec.ts"),
            ("pkg/foo.ts", "pkg/foo.test.ts"),
            ("pkg/foo.js", "pkg/foo.spec.js"),
        ] {
            let sample = ts_fixture("node --test", source, &[test]);
            assert_eq!(
                ts_refused(&sample, &argv(&["npm", "test"])),
                "node --test does not run the matching test",
                "{test}"
            );
        }
        let sample = ts_fixture(
            "node --test",
            "pkg/foo.js",
            &["pkg/foo.spec.js", "pkg/foo.test.js"],
        );
        let found = ts_guess(&sample, &argv(&["npm", "test"]));
        assert_eq!(
            found.command,
            argv(&["npm", "test", "--", "pkg/foo.test.js"])
        );
    }

    // R78: refused command forms, extra words, two matching files, unsafe paths and no
    // matching file all give no guess; NAME=value words stay.
    #[test]
    fn mu_47_typescript_refused_form() {
        let sample = ts_fixture("vitest run", "pkg/foo.ts", &["pkg/foo.test.ts"]);
        for text in [
            "npm test && true",
            "npm test | cat",
            "npm test > out",
            "npm test 'x'",
            "npm test \"x\"",
        ] {
            let reason = ts_refused(&sample, &Command::Shell(text.to_owned()));
            assert!(
                reason == "a quote is not allowed" || reason == "a shell operator is not allowed",
                "{text}: {reason}"
            );
        }
        for command in [
            argv(&["yarn", "test"]),
            argv(&["npm", "run", "test"]),
            argv(&["npm"]),
            argv(&[]),
            argv(&["cargo", "test"]),
            Command::Shell("pnpm test".to_owned()),
        ] {
            assert_eq!(
                ts_refused(&sample, &command),
                "the test command is not npm test",
                "{command:?}"
            );
        }
        for (extra, reason) in [
            ("--", "`--` is not allowed"),
            ("-w", "the flag -w is not allowed"),
            (
                "pkg/foo.test.ts",
                "the test filter pkg/foo.test.ts is not allowed",
            ),
        ] {
            let command = argv(&["npm", "test", extra]);
            assert_eq!(ts_refused(&sample, &command), reason, "{extra}");
        }
        assert_eq!(
            ts_refused(
                &sample,
                &Command::Shell("npm test pkg/foo.test.ts".to_owned())
            ),
            "the test filter pkg/foo.test.ts is not allowed"
        );
        let found = ts_guess(&sample, &argv(&["NODE_ENV=test", "npm", "test"]));
        assert_eq!(
            found.command,
            argv(&["NODE_ENV=test", "npm", "test", "--", "pkg/foo.test.ts"])
        );
        let ignored = ts_fixture(
            "vitest run",
            "pkg/foo.ts",
            &[
                "pkg/foo.test.ts",
                "pkg/foo.testing.ts",
                "pkg/bar.test.ts",
                "pkg/foo.test",
                "pkg/foo.spec.json",
            ],
        );
        let found = ts_guess(&ignored, &argv(&["npm", "test"]));
        assert_eq!(
            found.command,
            argv(&["npm", "test", "--", "pkg/foo.test.ts"])
        );
        let empty = ts_fixture("vitest run", "pkg/foo.ts", &[]);
        assert_eq!(
            ts_narrow(&empty, &argv(&["npm", "test"])),
            Narrowed::NoMatch
        );
        let many = ts_fixture(
            "vitest run",
            "pkg/foo.ts",
            &["pkg/foo.test.ts", "pkg/foo.spec.ts"],
        );
        assert_eq!(
            ts_refused(&many, &argv(&["npm", "test"])),
            "2 matching test files"
        );
        for (source, test) in [
            ("pkg/my dir/foo.ts", "pkg/my dir/foo.test.ts"),
            ("-foo.ts", "-foo.test.ts"),
            ("pkg/a'b.ts", "pkg/a'b.test.ts"),
            ("pkg/a\\b.ts", "pkg/a\\b.test.ts"),
        ] {
            let sample = ts_fixture("vitest run", source, &[test]);
            assert_eq!(
                ts_refused(&sample, &argv(&["npm", "test"])),
                "the matching test path is not safe in a command",
                "{test}"
            );
        }
        let parens = ts_fixture("vitest run", "pkg/a(b).ts", &["pkg/a(b).test.ts"]);
        let found = ts_guess(&parens, &Command::Shell("npm test".to_owned()));
        assert_eq!(
            found.command,
            Command::Shell("npm test -- 'pkg/a(b).test.ts'".to_owned())
        );
    }

    // R79: a test in a subfolder is relative to the command folder, skipped folders and a
    // `tests` folder that is not `__tests__` give no guess.
    #[test]
    fn mu_47_typescript_subfolder() {
        let sample = ts_fixture("vitest run", "pkg/sub/foo.ts", &["pkg/sub/foo.test.ts"]);
        let found = ts_guess(&sample, &argv(&["npm", "test"]));
        assert_eq!(
            found.command,
            argv(&["npm", "test", "--", "pkg/sub/foo.test.ts"])
        );
        assert_eq!(found.test_path, PathBuf::from("pkg/sub/foo.test.ts"));
        let root = tempdir().expect("tempdir");
        write(
            root.path(),
            "pkg/sub/package.json",
            "{\"scripts\":{\"test\":\"vitest run\"}}",
        );
        write(root.path(), "pkg/sub/foo.ts", "export const source = 1;\n");
        write(root.path(), "pkg/sub/foo.test.ts", "export {};\n");
        let cwd = root.path().join("pkg/sub");
        let source = cwd.join("foo.ts");
        let found = match narrow(
            root.path(),
            &cwd,
            &source,
            Language::TypeScript,
            &argv(&["npm", "test"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("{other:?}"),
        };
        assert_eq!(found.command, argv(&["npm", "test", "--", "foo.test.ts"]));
        assert_eq!(found.test_path, PathBuf::from("foo.test.ts"));
        for folder in [
            ".hidden",
            "node_modules",
            "venv",
            "env",
            "target",
            "dist",
            "build",
            "out",
            "coverage",
            "tests",
        ] {
            let sample = ts_fixture(
                "vitest run",
                "pkg/foo.ts",
                &[&format!("{folder}/foo.test.ts")],
            );
            assert_eq!(
                ts_narrow(&sample, &argv(&["npm", "test"])),
                Narrowed::NoMatch,
                "{folder}"
            );
        }
    }

    // R83: the Vitest, Jest and node --test summaries show a test count above 0, and an
    // unreadable summary fails unless another line shows a test.
    #[test]
    fn mu_47_typescript_check_output() {
        for (text, wanted) in [
            ("      Tests  2 passed (2)\n", CheckResult::Ran),
            (" Tests  1 passed (1)\n", CheckResult::Ran),
            (" Tests  1 failed | 1 passed (2)\n", CheckResult::Ran),
            (" Tests  no tests\n", CheckResult::NoTest),
            (" Tests  2 passed\n", CheckResult::Unreadable),
            (" Tests  x (many)\n", CheckResult::Unreadable),
            ("Tests:       2 passed, 2 total\n", CheckResult::Ran),
            ("Tests:       1 passed, 1 total\n", CheckResult::Ran),
            ("Tests:       0 total\n", CheckResult::NoTest),
            (
                "Tests:       1 failed, 1 passed, 2 total\n",
                CheckResult::Ran,
            ),
            ("Tests:       0 passed, 0 total\n", CheckResult::NoTest),
            ("Tests:       2 passed\n", CheckResult::Unreadable),
            (
                "Tests:       many passed, many total\n",
                CheckResult::Unreadable,
            ),
            ("Tests:       total\n", CheckResult::Unreadable),
            ("ℹ tests 2\n", CheckResult::Ran),
            ("ℹ tests 1\n", CheckResult::Ran),
            ("# tests 2\n", CheckResult::Ran),
            ("ℹ tests 0\n", CheckResult::NoTest),
            ("ℹ tests many\n", CheckResult::Unreadable),
            ("ℹ pass 2\n", CheckResult::NoTest),
            ("nothing\n", CheckResult::NoTest),
            (
                "Tests: 2 passed, 2 total\nTests: many total\n",
                CheckResult::Ran,
            ),
            ("Tests: 0 total\nℹ tests 2\n", CheckResult::Ran),
            (
                "\u{1b}[2m Tests  \u{1b}[22m\u{1b}[32m2 passed\u{1b}[39m \u{1b}[90m(2)\u{1b}[39m\n",
                CheckResult::Ran,
            ),
            (
                "\u{1b}[2mTests:       \u{1b}[22m2 passed, 2 total\n",
                CheckResult::Ran,
            ),
            (
                "\u{1b}[2m Tests  \u{1b}[90mno tests\u{1b}[39m\n",
                CheckResult::NoTest,
            ),
            ("\u{1b}[32mℹ tests 2\u{1b}[39m\n", CheckResult::Ran),
            (
                "Tests: 0 total\nTests: many total\n",
                CheckResult::Unreadable,
            ),
        ] {
            assert_eq!(check_output(TestCheck::Summary, text), wanted, "{text:?}");
        }
        assert_eq!(super::node_total(""), Err(()));
        assert_eq!(super::vitest_total(""), Err(()));
        assert_eq!(super::jest_total(""), Err(()));
    }
}
