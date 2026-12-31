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
#[repr(usize)]
pub enum TestCheck {
    /// Cargo: a `running N tests` line with N above 0.
    RunningTests,
    /// pytest: a `passed` count above 0.
    Pytest,
    /// unittest: a `Ran N tests` line with N above 0.
    Unittest,
    /// Vitest, Jest or `node --test`: the test count of the summary is above 0.
    Summary,
    /// Go: the package line has no `[no tests to run]`.
    Go,
    /// Maven: a Surefire report of the matching class has a test case that was not skipped.
    Maven,
    /// dotnet: the summary has a total above 0.
    Dotnet,
    /// Speclj: an `N examples` line with N above 0.
    Speclj,
    /// Cognitect: a `Ran N tests` line with N above 0.
    Cognitect,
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

/// The Surefire report of the matching Java test class (MU-47).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Surefire {
    /// The fully qualified class name of the matching test.
    pub class: String,
    /// The report folder, relative to the folder of the test command.
    pub reports: PathBuf,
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
    /// The Surefire report of the matching Java test class.
    pub surefire: Option<Surefire>,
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
        Language::Go => golang::narrow(root, cwd, source, command),
        Language::Java => java::narrow(root, cwd, source, command),
        Language::CSharp => csharp::narrow(root, cwd, source, command),
        Language::Clojure => clojure::narrow(root, cwd, source, command),
        Language::Blood => Narrowed::NoMatch,
    }
}

/// Maps the result of a language guess to the public narrowed result.
fn narrowed_result(result: Result<Option<Guess>, String>) -> Narrowed {
    match result {
        Ok(Some(guess)) => Narrowed::Guess(guess),
        Ok(None) => Narrowed::NoMatch,
        Err(reason) => Narrowed::Refused(reason),
    }
}

/// The words of a command, after the shell checks of a shell string.
fn command_words(command: &Command) -> Result<Vec<String>, String> {
    match command {
        Command::Shell(text) => {
            rust::shell_problem(text)?;
            Ok(text.split_whitespace().map(str::to_owned).collect())
        }
        Command::Argv(parts) => Ok(parts.clone()),
    }
}

/// The number of `NAME=value` words before the runner of a command.
fn leading_env(words: &[String]) -> usize {
    words
        .iter()
        .take_while(|word| rust::env_name(word).is_some())
        .count()
}

/// The check function of each `TestCheck`, in discriminant order.
const CHECKS: [fn(&str) -> CheckResult; 9] = [
    running_tests,
    pytest_passed,
    unittest_ran,
    summary_tests,
    go_ran,
    maven_none,
    dotnet_ran,
    speclj_ran,
    unittest_ran,
];

/// A Maven guess reads its proof from Surefire reports, so its output check has no test.
fn maven_none(_output: &str) -> CheckResult {
    CheckResult::NoTest
}

/// Reads Speclj's `N examples` count, without ANSI color sequences.
fn speclj_ran(output: &str) -> CheckResult {
    pytest_words(&strip_color(output), &["examples"])
}

/// Reads the output of a checked guessed run.
pub fn check_output(check: TestCheck, output: &str) -> CheckResult {
    CHECKS[check as usize](output)
}

/// Reads Go's package result lines. A package line without a `[no tests to run]` or
/// `[no test files]` marker shows that a test ran.
fn go_ran(output: &str) -> CheckResult {
    for line in output.lines() {
        let Some(rest) = package_rest(line) else {
            continue;
        };
        if !rest.contains("[no tests to run]") && !rest.contains("[no test files]") {
            return CheckResult::Ran;
        }
    }
    CheckResult::NoTest
}

/// The text after the `ok`, `FAIL` or `?` token of a Go package result line.
fn package_rest(line: &str) -> Option<&str> {
    let (token, rest) = line.split_once(char::is_whitespace)?;
    matches!(token, "ok" | "FAIL" | "?").then(|| rest.trim_start())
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
    matching_files_with(cwd, |path| rust::dir_to_visit(path).is_some(), accept)
}

/// Files below `cwd` that `accept` takes, in sorted order. The walk enters a folder only when
/// `enter` says so, and never follows links.
fn matching_files_with(
    cwd: &Path,
    enter: impl Fn(&Path) -> bool,
    accept: impl Fn(&Path) -> bool,
) -> Vec<PathBuf> {
    matching_files_inner(cwd, enter, accept, false)
}

fn matching_files_inner(
    cwd: &Path,
    enter: impl Fn(&Path) -> bool,
    accept: impl Fn(&Path) -> bool,
    file_links: bool,
) -> Vec<PathBuf> {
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
                if enter(&path) {
                    pending.push(path);
                }
            } else if (kind.is_file() || (file_links && path.is_file())) && accept(&path) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The first `Some` that `check` gives for a folder from `cwd` up to `root`.
fn ancestor_find<T>(root: &Path, cwd: &Path, check: impl FnMut(&Path) -> Option<T>) -> Option<T> {
    cwd.ancestors()
        .take_while(|dir| dir.starts_with(root))
        .find_map(check)
}

/// True when `check` holds for a folder from `cwd` up to `root`.
fn ancestor_has(root: &Path, cwd: &Path, mut check: impl FnMut(&Path) -> bool) -> bool {
    ancestor_find(root, cwd, |dir| check(dir).then_some(())).is_some()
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
            surefire: None,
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
    pub(super) fn safe_test_name(name: &str) -> bool {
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
    pub(super) fn virtual_env(path: &Path) -> bool {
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
            surefire: None,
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
    pub(super) fn safe_argument(argument: &str) -> bool {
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
        ancestor_has(root, cwd, dir_sets_threshold)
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

    /// The runner configuration files that can set a coverage threshold.
    const RUNNER_CONFIGS: [&str; 19] = [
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
        if let Some(reason) = coverage_refusal(root, cwd) {
            return Err(reason.to_owned());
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
            surefire: None,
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

    pub(super) fn extra_problem(word: &str) -> String {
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

    /// The refusal when a runner config or `package.json` at `cwd` up to `root` mentions coverage.
    fn coverage_refusal(root: &Path, cwd: &Path) -> Option<&'static str> {
        ancestor_find(root, cwd, dir_coverage_refusal)
    }

    fn dir_coverage_refusal(dir: &Path) -> Option<&'static str> {
        if RUNNER_CONFIGS
            .iter()
            .any(|name| runner_config_mentions_coverage(&dir.join(name)))
        {
            return Some("a runner configuration mentions coverage");
        }
        package_mentions_threshold(&dir.join("package.json"))
            .then_some("the configuration sets a coverage threshold")
    }

    fn runner_config_mentions_coverage(path: &Path) -> bool {
        fs::read(path).is_ok_and(|bytes| {
            bytes
                .windows("coverage".len())
                .any(|window| window.eq_ignore_ascii_case(b"coverage"))
        })
    }

    fn package_mentions_threshold(path: &Path) -> bool {
        fs::read(path).is_ok_and(|bytes| {
            bytes
                .windows("coverageThreshold".len())
                .any(|window| window == b"coverageThreshold".as_slice())
        })
    }
}

/// The Go rules of MU-47.
mod golang {
    use super::*;

    /// A parsed Go test command.
    struct Parsed {
        words: Vec<String>,
        target: Option<usize>,
        count_one: bool,
    }

    pub(super) fn narrow(root: &Path, cwd: &Path, source: &Path, command: &Command) -> Narrowed {
        let root = absolute(root);
        narrowed_result(guess_for(&root, &absolute(cwd), &absolute(source), command))
    }

    fn guess_for(
        root: &Path,
        cwd: &Path,
        source: &Path,
        command: &Command,
    ) -> Result<Option<Guess>, String> {
        let Some(test) = matching_test(source, cwd) else {
            return Ok(None);
        };
        let names = test_names(&fs::read_to_string(&test).unwrap_or_default());
        if names.is_empty() {
            return Err("the test file has no top level Test function".to_owned());
        }
        if !names.iter().all(|name| rust::safe_test_name(name)) {
            return Err("the test name is not safe in a command".to_owned());
        }
        let source_dir = source.parent().unwrap_or(cwd);
        let parsed = parse_command(command, root, cwd, source_dir)?;
        let pattern = format!("^({})$", names.join("|"));
        Ok(Some(Guess {
            command: guessed_command(command, parsed, &pattern),
            check: TestCheck::Go,
            test_path: test.strip_prefix(cwd).unwrap_or(&test).to_path_buf(),
            surefire: None,
        }))
    }

    /// The matching `<stem>_test.go` file in the folder of `source`, below `cwd`.
    fn matching_test(source: &Path, cwd: &Path) -> Option<PathBuf> {
        let parent = source.parent()?;
        parent.strip_prefix(cwd).ok()?;
        let stem = source.file_stem().and_then(OsStr::to_str)?;
        let test = parent.join(format!("{stem}_test.go"));
        let meta = fs::symlink_metadata(&test).ok()?;
        meta.file_type().is_file().then_some(test)
    }

    /// The names of the top-level Go test functions of a test file, in file order.
    fn test_names(text: &str) -> Vec<String> {
        let mut names = Vec::new();
        for (start, _) in text.match_indices("func ") {
            if start > 0 && text.as_bytes()[start - 1] != b'\n' {
                continue;
            }
            if let Some(name) = test_name(&text[start + 5..]) {
                names.push(name.to_owned());
            }
        }
        names
    }

    /// The test name of the function text after `func `, when its signature holds one
    /// `*testing.T` parameter.
    fn test_name(rest: &str) -> Option<&str> {
        let (name, after) = rest.split_once('(')?;
        let name = name.trim();
        if !is_test_name(name) {
            return None;
        }
        let params = after.split_once(')')?.0;
        is_testing_t(params).then_some(name)
    }

    fn is_test_name(name: &str) -> bool {
        let Some(first) = name
            .strip_prefix("Test")
            .and_then(|rest| rest.chars().next())
        else {
            return false;
        };
        name != "TestMain" && !first.is_lowercase()
    }

    fn is_testing_t(params: &str) -> bool {
        let words: Vec<&str> = params
            .trim()
            .trim_end_matches(',')
            .split_whitespace()
            .collect();
        matches!(words.as_slice(), ["*testing.T"] | [_, "*testing.T"])
    }

    /// Parses the `go test` command and its flags and target against the Go table of MU-47.
    fn parse_command(
        command: &Command,
        root: &Path,
        cwd: &Path,
        source_dir: &Path,
    ) -> Result<Parsed, String> {
        let words = command_words(command)?;
        let env = words
            .iter()
            .take_while(|word| rust::env_name(word).is_some())
            .count();
        let rest = &words[env..];
        if rest.first().map(String::as_str) != Some("go")
            || rest.get(1).map(String::as_str) != Some("test")
        {
            return Err("the test command is not go test".to_owned());
        }
        if let Some(reason) = goflags_refusal(&words[..env]) {
            return Err(reason);
        }
        let mut parsed = Parsed {
            words,
            target: None,
            count_one: false,
        };
        parse_flags(&mut parsed, env + 2)?;
        check_target(&mut parsed, root, cwd, source_dir)?;
        Ok(parsed)
    }

    /// The value of an environment name in the command's leading assignments, over the process.
    pub(super) fn env_value(env: &[String], name: &str) -> Option<String> {
        let from_words = env.iter().rev().find_map(|word| {
            let (key, value) = word.split_once('=')?;
            (key == name).then(|| value.to_owned())
        });
        from_words.or_else(|| std::env::var(name).ok())
    }

    /// Why GOFLAGS refuses a guess, from the command environment or the Go environment file.
    fn goflags_refusal(env: &[String]) -> Option<String> {
        if let Some(value) = env_value(env, "GOFLAGS").filter(|value| !value.is_empty()) {
            return goflags_refusal_reason(&value);
        }
        let paths = goenv_files(env);
        if paths.iter().any(|path| !path.is_absolute()) {
            return Some("the Go environment file path is not absolute".to_owned());
        }
        paths.iter().find_map(|path| goenv_refusal(path))
    }

    fn goenv_refusal(path: &Path) -> Option<String> {
        let text = fs::read_to_string(path).ok()?;
        for line in text.lines() {
            let Some(value) = line.strip_prefix("GOFLAGS=") else {
                continue;
            };
            let value = value.trim_end_matches('\r');
            if !value.is_empty() {
                if let Some(reason) = goflags_refusal_reason(value) {
                    return Some(reason);
                }
            }
        }
        None
    }

    /// The Go environment files of the user. Paths that Go reads on another system are
    /// checked too, so a file there makes no guess.
    pub(super) fn goenv_files(env: &[String]) -> Vec<PathBuf> {
        match env_value(env, "GOENV") {
            Some(value) if value == "off" => Vec::new(),
            Some(value) if !value.is_empty() => vec![PathBuf::from(value)],
            _ => {
                let mut paths = Vec::new();
                if let Some(home) = env_value(env, "HOME").filter(|value| !value.is_empty()) {
                    paths.push(
                        PathBuf::from(&home)
                            .join("Library")
                            .join("Application Support")
                            .join("go")
                            .join("env"),
                    );
                    paths.push(PathBuf::from(home).join(".config").join("go").join("env"));
                }
                if let Some(config) =
                    env_value(env, "XDG_CONFIG_HOME").filter(|value| !value.is_empty())
                {
                    paths.push(PathBuf::from(config).join("go").join("env"));
                }
                paths
            }
        }
    }

    /// Why a GOFLAGS value refuses a guess. Quoted flags and flags that select or stop tests
    /// are refused. Plain build flags are allowed.
    pub(super) fn goflags_refusal_reason(value: &str) -> Option<String> {
        if value.contains(['\'', '"', '\\']) {
            return Some("GOFLAGS has a quoted form that cannot be checked".to_owned());
        }
        value.split_whitespace().find_map(goflag_refusal)
    }

    /// Why one word of GOFLAGS refuses a guess.
    fn goflag_refusal(word: &str) -> Option<String> {
        let Some(name) = goflag_name(word).filter(|name| !name.is_empty()) else {
            return Some(format!("the GOFLAGS word {word} is not a flag"));
        };
        match name {
            "run" | "skip" => Some("GOFLAGS has -run or -skip".to_owned()),
            "short" | "list" | "bench" | "fuzz" | "shuffle" | "args" | "c" | "n" => {
                Some(format!("GOFLAGS has the flag {word}, which is not allowed"))
            }
            "count" => goflag_value_refusal(word, positive_count),
            "tags" => {
                goflag_value_refusal(word, |value| !value.is_empty() && !value.starts_with('-'))
            }
            _ => None,
        }
    }

    fn goflag_value_refusal(word: &str, allowed: fn(&str) -> bool) -> Option<String> {
        if word
            .split_once('=')
            .is_some_and(|(_, value)| allowed(value))
        {
            return None;
        }
        Some(format!("GOFLAGS has the flag {word}, which is not allowed"))
    }

    fn goflag_name(word: &str) -> Option<&str> {
        let flag = word.strip_prefix('-')?;
        let flag = flag.strip_prefix('-').unwrap_or(flag);
        let flag = flag.strip_prefix("test.").unwrap_or(flag);
        Some(flag.split_once('=').map_or(flag, |(name, _)| name))
    }

    fn parse_flags(parsed: &mut Parsed, start: usize) -> Result<(), String> {
        let mut index = start;
        while index < parsed.words.len() {
            let word = parsed.words[index].clone();
            index = parse_word(parsed, &word, index)?;
        }
        Ok(())
    }

    fn parse_word(parsed: &mut Parsed, word: &str, index: usize) -> Result<usize, String> {
        if word == "--" {
            return Err("`--` is not allowed".to_owned());
        }
        if let Some(rest) = word.strip_prefix("-count") {
            return count_word(parsed, rest, word, index);
        }
        if let Some(rest) = word.strip_prefix("-tags") {
            return tags_word(parsed, rest, word, index);
        }
        if word == "-race" || word == "-failfast" {
            return Ok(index + 1);
        }
        if is_run_or_skip(word) {
            return Err("the command has -run or -skip".to_owned());
        }
        if word.starts_with('-') {
            return Err(format!("the flag {word} is not allowed"));
        }
        target_word(parsed, word, index)
    }

    fn count_word(
        parsed: &mut Parsed,
        rest: &str,
        word: &str,
        index: usize,
    ) -> Result<usize, String> {
        if let Some(value) = rest.strip_prefix('=') {
            count_value(parsed, value)?;
            return Ok(index + 1);
        }
        if rest.is_empty() {
            let value = next_value(&parsed.words, index, word)?;
            count_value(parsed, &value)?;
            return Ok(index + 2);
        }
        Err(format!("the flag {word} is not allowed"))
    }

    fn tags_word(parsed: &Parsed, rest: &str, word: &str, index: usize) -> Result<usize, String> {
        if let Some(value) = rest.strip_prefix('=') {
            tags_value(value)?;
            return Ok(index + 1);
        }
        if rest.is_empty() {
            let value = next_value(&parsed.words, index, word)?;
            tags_value(&value)?;
            return Ok(index + 2);
        }
        Err(format!("the flag {word} is not allowed"))
    }

    fn count_value(parsed: &mut Parsed, value: &str) -> Result<(), String> {
        if !positive_count(value) {
            return Err("`-count` must be a number above 0".to_owned());
        }
        parsed.count_one = value == "1";
        Ok(())
    }

    fn positive_count(value: &str) -> bool {
        !value.is_empty()
            && value.bytes().all(|byte| byte.is_ascii_digit())
            && value.bytes().any(|byte| byte != b'0')
    }

    fn tags_value(value: &str) -> Result<(), String> {
        if value.is_empty() || value.starts_with('-') {
            return Err("-tags needs a value".to_owned());
        }
        Ok(())
    }

    fn next_value(words: &[String], index: usize, flag: &str) -> Result<String, String> {
        words
            .get(index + 1)
            .filter(|value| !value.starts_with('-'))
            .cloned()
            .ok_or_else(|| format!("{flag} needs a value"))
    }

    fn is_run_or_skip(word: &str) -> bool {
        matches!(word, "-run" | "-skip") || word.starts_with("-run=") || word.starts_with("-skip=")
    }

    fn target_word(parsed: &mut Parsed, word: &str, index: usize) -> Result<usize, String> {
        if parsed.target.is_some() {
            return Err(format!("the test filter {word} is not allowed"));
        }
        parsed.target = Some(index);
        Ok(index + 1)
    }

    /// Checks the target of the full command against the package of the source file.
    fn check_target(
        parsed: &mut Parsed,
        root: &Path,
        cwd: &Path,
        source_dir: &Path,
    ) -> Result<(), String> {
        let Some(index) = parsed.target else {
            return check_same_package(cwd, source_dir);
        };
        let target = parsed.words[index].clone();
        if target == "./..." {
            return check_glob_target(parsed, index, root, cwd, source_dir);
        }
        check_package_target(cwd, source_dir, &target)
    }

    fn check_same_package(cwd: &Path, source_dir: &Path) -> Result<(), String> {
        if cwd == source_dir {
            Ok(())
        } else {
            Err("the package of the file is not in the folder of the command".to_owned())
        }
    }

    fn check_package_target(cwd: &Path, source_dir: &Path, target: &str) -> Result<(), String> {
        if target == "." {
            return check_same_package(cwd, source_dir);
        }
        let Some(rest) = target.strip_prefix("./") else {
            return Err(format!("the test filter {target} is not allowed"));
        };
        if rest
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        {
            return Err(format!("the test target {target} is not allowed"));
        }
        if absolute(&cwd.join(rest)) == source_dir {
            Ok(())
        } else {
            Err("the command targets another package".to_owned())
        }
    }

    fn check_glob_target(
        parsed: &mut Parsed,
        index: usize,
        root: &Path,
        cwd: &Path,
        source_dir: &Path,
    ) -> Result<(), String> {
        let Some(module) = module_dir(root, source_dir) else {
            return Err("the module of the file is not in the folder of the command".to_owned());
        };
        if module != cwd {
            return Err("the module of the file is not in the folder of the command".to_owned());
        }
        let relative = source_dir.strip_prefix(cwd).unwrap_or(Path::new(""));
        if left_out_by_glob(relative) {
            return Err("a folder of the package is left out by ./...".to_owned());
        }
        if go_mod_has_ignore(&module)? {
            return Err("the module file has an ignore directive".to_owned());
        }
        if !relative.to_str().is_some_and(python::safe_argument) {
            return Err("the package path is not safe in a command".to_owned());
        }
        parsed.words[index] = package_arg(relative);
        Ok(())
    }

    fn module_dir(root: &Path, source_dir: &Path) -> Option<PathBuf> {
        source_dir
            .ancestors()
            .take_while(|dir| dir.starts_with(root))
            .find(|dir| dir.join("go.mod").is_file())
            .map(Path::to_path_buf)
    }

    fn left_out_by_glob(relative: &Path) -> bool {
        relative.components().any(|part| {
            let name = part.as_os_str().to_string_lossy();
            name.starts_with('_') || name.starts_with('.') || name == "testdata" || name == "vendor"
        })
    }

    fn go_mod_has_ignore(module: &Path) -> Result<bool, String> {
        let text = fs::read_to_string(module.join("go.mod"))
            .map_err(|_| "the module file cannot be read".to_owned())?;
        Ok(go_mod_text_has_ignore(&text))
    }

    pub(super) fn go_mod_text_has_ignore(text: &str) -> bool {
        let mut depth = 0i32;
        for line in text.lines() {
            let line = line.split("//").next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if depth == 0
                && (line == "ignore"
                    || line.starts_with("ignore ")
                    || line.starts_with("ignore\t")
                    || line.starts_with("ignore("))
            {
                return true;
            }
            depth += line.matches('(').count() as i32;
            depth -= line.matches(')').count() as i32;
        }
        false
    }

    fn package_arg(relative: &Path) -> String {
        if relative.as_os_str().is_empty() {
            ".".to_owned()
        } else {
            format!("./{}", relative.display())
        }
    }

    /// The full command with `-run '<pattern>'` and with `-count=1` when it has no `-count=1`.
    fn guessed_command(command: &Command, parsed: Parsed, pattern: &str) -> Command {
        let run_arg = if matches!(command, Command::Shell(_)) {
            format!("'{pattern}'")
        } else {
            pattern.to_owned()
        };
        let mut args = vec!["-run".to_owned(), run_arg];
        if !parsed.count_one {
            args.push("-count=1".to_owned());
        }
        let mut words = parsed.words;
        words.extend(args);
        match command {
            Command::Shell(_) => Command::Shell(words.join(" ")),
            Command::Argv(_) => Command::Argv(words),
        }
    }
}

/// The Java rules of MU-47.
mod java {
    use super::*;

    /// The Maven flags that a full command may hold besides the `test` goal.
    const FLAGS: [&str; 3] = ["-q", "-o", "-B"];

    /// The matching test file and its Surefire report details.
    struct Match {
        test: PathBuf,
        details: Details,
    }

    /// The Surefire report details of the matching test.
    struct Details {
        class_path: String,
        class_name: String,
        reports: PathBuf,
        package: PathBuf,
        file: String,
    }

    pub(super) fn narrow(root: &Path, cwd: &Path, source: &Path, command: &Command) -> Narrowed {
        match guess_for(&absolute(root), &absolute(cwd), &absolute(source), command) {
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
        let Some(found) = find_test(source, cwd) else {
            return Ok(None);
        };
        if let Some(reason) = other_module(
            cwd,
            &found.test,
            &found.details.package,
            &found.details.file,
        ) {
            return Err(reason);
        }
        let words = parse_command(command)?;
        if let Some(reason) = environment_refusal(root, cwd, &words) {
            return Err(reason);
        }
        if !python::safe_argument(&found.details.class_path) {
            return Err("the test class path is not safe in a command".to_owned());
        }
        Ok(Some(Guess {
            command: guessed_command(command, &found.details.class_path),
            check: TestCheck::Maven,
            test_path: found
                .test
                .strip_prefix(cwd)
                .unwrap_or(&found.test)
                .to_path_buf(),
            surefire: Some(Surefire {
                class: found.details.class_name,
                reports: found.details.reports,
            }),
        }))
    }

    /// The matching `FooTest.java` file below `src/test/java` of the source's module.
    fn find_test(source: &Path, cwd: &Path) -> Option<Match> {
        let relative = source.strip_prefix(cwd).ok()?;
        let (module, package, file) = split_at_marker(relative, &["src", "main", "java"])?;
        let stem = file.strip_suffix(".java")?;
        let test = cwd
            .join(&module)
            .join("src/test/java")
            .join(&package)
            .join(format!("{stem}Test.java"));
        if !fs::symlink_metadata(&test).ok()?.file_type().is_file() {
            return None;
        }
        Some(Match {
            details: test_details(&test, cwd)?,
            test,
        })
    }

    /// The report details of a matching test file below `src/test/java`.
    fn test_details(test: &Path, cwd: &Path) -> Option<Details> {
        let relative = test.strip_prefix(cwd).ok()?;
        let (module, package, file) = split_at_marker(relative, &["src", "test", "java"])?;
        let name = file.strip_suffix(".java")?;
        let folder = package.to_str()?;
        let (class_path, class_name) = class_names(folder, name);
        Some(Details {
            class_path,
            class_name,
            reports: module.join("target/surefire-reports"),
            package,
            file: file.to_owned(),
        })
    }

    /// The `-Dtest` class path and the fully qualified class name.
    fn class_names(folder: &str, name: &str) -> (String, String) {
        if folder.is_empty() {
            return (name.to_owned(), name.to_owned());
        }
        (
            format!("{folder}/{name}"),
            format!("{}.{}", folder.replace('/', "."), name),
        )
    }

    /// The module prefix, package folder and file name after a marker of a relative path.
    fn split_at_marker(relative: &Path, marker: &[&str]) -> Option<(PathBuf, PathBuf, String)> {
        let parts: Vec<&OsStr> = relative
            .components()
            .map(|part| match part {
                Component::Normal(name) => Some(name),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let last = parts.len().checked_sub(marker.len())?;
        let start = (0..=last).find(|&index| {
            parts[index..index + marker.len()]
                .iter()
                .zip(marker)
                .all(|(part, wanted)| part.to_str() == Some(*wanted))
        })?;
        let module: PathBuf = parts[..start].iter().collect();
        let rest = &parts[start + marker.len()..];
        let (file, package_parts) = rest.split_last()?;
        let package: PathBuf = package_parts.iter().collect();
        Some((module, package, file.to_str()?.to_owned()))
    }

    /// Why another test class below `cwd` matches the `-Dtest` path. Surefire puts `**/` in
    /// front of the class path, so a class whose package path ends in the package of the
    /// matching test also runs, and for the default package every class with that name runs.
    fn other_module(cwd: &Path, test: &Path, package: &Path, file: &str) -> Option<String> {
        let others = matching_files_with(cwd, java_enter_dir, |path| {
            let relative = path.strip_prefix(cwd).unwrap_or(path);
            java_test_matches(relative, package, file)
        });
        others.iter().any(|path| path != test).then(|| {
            "another module below the command folder holds a test class with the same package and name"
                .to_owned()
        })
    }

    /// True when the search enters a folder below the command folder. A folder named like
    /// build output can be a Maven module or part of a Java package, so it is entered.
    fn java_enter_dir(path: &Path) -> bool {
        path.file_name().is_some_and(|name| {
            let name = name.as_encoded_bytes();
            !name.starts_with(b".") && name != b"node_modules" && !rust::virtual_env(path)
        })
    }

    /// True for a relative `<prefix>/src/test/java/<folder>/<file>` file whose folder ends in
    /// `package`.
    fn java_test_matches(relative: &Path, package: &Path, file: &str) -> bool {
        let Some((_, folder, name)) = split_at_marker(relative, &["src", "test", "java"]) else {
            return false;
        };
        name == file && (package.as_os_str().is_empty() || folder.ends_with(package))
    }

    /// Parses the `mvn test` command against the Java table of MU-47.
    fn parse_command(command: &Command) -> Result<Vec<String>, String> {
        let words = command_words(command)?;
        let rest = &words[leading_env(&words)..];
        if rest.first().map(String::as_str) != Some("mvn") {
            return Err("the test command is not mvn test".to_owned());
        }
        let mut goal = false;
        for word in &rest[1..] {
            parse_word(word, &mut goal)?;
        }
        if !goal {
            return Err("the test command is not mvn test".to_owned());
        }
        Ok(words)
    }

    /// Parses one word of the `mvn test` command.
    fn parse_word(word: &str, goal: &mut bool) -> Result<(), String> {
        if word == "test" {
            if *goal {
                return Err("the command has more than one test goal".to_owned());
            }
            *goal = true;
            return Ok(());
        }
        if FLAGS.contains(&word) {
            return Ok(());
        }
        if let Some(value) = word.strip_prefix("-DexcludeTags=") {
            return if value.is_empty() {
                Err("-DexcludeTags needs a value".to_owned())
            } else {
                Ok(())
            };
        }
        if dtest_word(word) {
            return Err("the command has -Dtest".to_owned());
        }
        Err(format!("the flag {word} is not allowed"))
    }

    fn dtest_word(word: &str) -> bool {
        word == "-Dtest" || word.starts_with("-Dtest=")
    }

    /// Why `MAVEN_ARGS`, `MAVEN_OPTS` or `.mvn/maven.config` refuses a guess.
    fn environment_refusal(root: &Path, cwd: &Path, words: &[String]) -> Option<String> {
        let env = leading_env(words);
        for (name, reason) in [
            ("MAVEN_ARGS", "MAVEN_ARGS has -Dtest"),
            ("MAVEN_OPTS", "MAVEN_OPTS has -Dtest"),
        ] {
            if golang::env_value(&words[..env], name).is_some_and(|value| has_dtest(&value)) {
                return Some(reason.to_owned());
            }
        }
        config_refusal(root, cwd)
    }

    fn has_dtest(value: &str) -> bool {
        value.split_whitespace().any(dtest_word)
    }

    /// Why a `.mvn/maven.config` at or above `cwd` refuses a guess.
    fn config_refusal(root: &Path, cwd: &Path) -> Option<String> {
        ancestor_find(root, cwd, |dir| {
            let path = dir.join(".mvn").join("maven.config");
            let bytes = fs::read(path).ok()?;
            bytes
                .windows(b"-Dtest".len())
                .any(|window| window == b"-Dtest")
                .then(|| ".mvn/maven.config has -Dtest".to_owned())
        })
    }

    /// The full command with `-Dtest` and `-Dsurefire.failIfNoSpecifiedTests=false` at its end.
    fn guessed_command(command: &Command, class_path: &str) -> Command {
        let args = [
            format!("-Dtest={class_path}"),
            "-Dsurefire.failIfNoSpecifiedTests=false".to_owned(),
        ];
        match command {
            Command::Shell(text) => Command::Shell(format!("{} {}", text.trim(), args.join(" "))),
            Command::Argv(parts) => {
                let mut guessed = parts.clone();
                guessed.extend(args);
                Command::Argv(guessed)
            }
        }
    }
}

/// The Clojure rules of MU-47.
mod clojure {
    use super::*;
    use crate::edn;

    /// The two Clojure test runners that MU-47 knows.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Runner {
        Speclj,
        Cognitect,
    }

    /// A parsed Clojure test command and its runner.
    struct Parsed {
        runner: Runner,
        words: Vec<String>,
    }

    /// The matching test files of a source file: Speclj first, Cognitect second.
    type Found = (Option<PathBuf>, Option<PathBuf>);

    pub(super) fn narrow(root: &Path, cwd: &Path, source: &Path, command: &Command) -> Narrowed {
        let _ = root;
        narrowed_result(guess_for(&absolute(cwd), &absolute(source), command))
    }

    fn guess_for(cwd: &Path, source: &Path, command: &Command) -> Result<Option<Guess>, String> {
        let Some((found, directories, stem)) = candidate(cwd, source) else {
            return Ok(None);
        };
        let parsed = parse_command(command)?;
        let Some(test) = pick_test(found, parsed.runner) else {
            return Ok(None);
        };
        guess(cwd, &directories, &stem, &test, parsed, command).map(Some)
    }

    /// The matching test files and the namespace parts of the source.
    fn candidate(cwd: &Path, source: &Path) -> Option<(Found, Vec<String>, String)> {
        let relative = source.strip_prefix(cwd).ok()?;
        let (directories, stem) = source_parts(relative)?;
        let found = find_tests(cwd, &directories, &stem);
        (found.0.is_some() || found.1.is_some()).then_some((found, directories, stem))
    }

    /// Builds the guess after the command and the matching test are known.
    fn guess(
        cwd: &Path,
        directories: &[String],
        stem: &str,
        test: &Path,
        parsed: Parsed,
        command: &Command,
    ) -> Result<Guess, String> {
        check_alias(cwd, parsed.runner)?;
        if matches!(parsed.runner, Runner::Speclj) {
            spec_focus_problem(cwd)?;
        }
        let test_path = relative_test_path(test, cwd)?;
        let argument = match parsed.runner {
            Runner::Speclj => test_path.clone(),
            Runner::Cognitect => namespace_name(directories, stem),
        };
        if !python::safe_argument(&argument) {
            return Err("the matching test is not safe in a command".to_owned());
        }
        let runner = parsed.runner;
        Ok(Guess {
            command: guessed_command(command, parsed, &argument),
            check: match runner {
                Runner::Speclj => TestCheck::Speclj,
                Runner::Cognitect => TestCheck::Cognitect,
            },
            test_path: PathBuf::from(test_path),
            surefire: None,
        })
    }

    /// The namespace folders and the stem of a source path below the command folder. A `src`
    /// folder marks the start of the namespace folders; without it, the folders of the source
    /// file are the namespace folders.
    fn source_parts(relative: &Path) -> Option<(Vec<String>, String)> {
        let parts: Vec<&OsStr> = relative
            .components()
            .map(|part| match part {
                Component::Normal(name) => Some(name),
                _ => None,
            })
            .collect::<Option<_>>()?;
        let (file, parents) = parts.split_last()?;
        let file = file.to_str()?;
        let stem = file.rsplit_once('.')?.0.to_owned();
        let names: Vec<String> = parents
            .iter()
            .map(|part| part.to_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        match names.iter().rposition(|name| name == "src") {
            Some(index) => Some((names[index + 1..].to_vec(), stem)),
            None => Some((names, stem)),
        }
    }

    /// The matching Speclj and Cognitect test files of a source file, below the `spec` and
    /// `test` folders of the command folder.
    fn find_tests(cwd: &Path, directories: &[String], stem: &str) -> Found {
        let folder = |root: &str, suffix: &str| {
            let mut path = cwd.join(root);
            path.extend(directories);
            path.push(format!("{stem}{suffix}.clj"));
            regular_file(&path)
        };
        (folder("spec", "_spec"), folder("test", "_test"))
    }

    /// Why a spec file below the command folder refuses a Speclj guess: a focus marker makes the
    /// full run skip the matching spec when another spec file holds one.
    fn spec_focus_problem(cwd: &Path) -> Result<(), String> {
        let spec = cwd.join("spec");
        for path in spec_files(&spec) {
            let text = fs::read_to_string(&path)
                .map_err(|_| "a spec file below spec/ cannot be read".to_owned())?;
            if FOCUS.is_match(&text) {
                return Err("a spec file below spec/ holds a focus marker".to_owned());
            }
        }
        Ok(())
    }

    /// The `.clj` and `.cljc` files below `spec`, in sorted order. Links are followed, as fresh
    /// reads its spec folders with `file-seq`, and a folder that a link leads back to is read
    /// once.
    fn spec_files(spec: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut pending = vec![spec.to_path_buf()];
        while let Some(current) = pending.pop() {
            let key = current.canonicalize().unwrap_or_else(|_| current.clone());
            if !seen.insert(key) {
                continue;
            }
            let Ok(entries) = fs::read_dir(&current) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    pending.push(path);
                } else if path.is_file()
                    && matches!(
                        path.extension().and_then(OsStr::to_str),
                        Some("clj" | "cljc")
                    )
                {
                    found.push(path);
                }
            }
        }
        found.sort();
        found
    }

    static FOCUS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\b(?:focus-it|focus-describe|focus-context)\b")
            .expect("focus marker pattern")
    });

    /// The path when it is a plain file and not a link.
    fn regular_file(path: &Path) -> Option<PathBuf> {
        fs::symlink_metadata(path)
            .ok()
            .filter(|meta| meta.file_type().is_file())
            .map(|_| path.to_path_buf())
    }

    fn pick_test(found: Found, runner: Runner) -> Option<PathBuf> {
        match runner {
            Runner::Speclj => found.0,
            Runner::Cognitect => found.1,
        }
    }

    /// The matching test path relative to the command folder.
    fn relative_test_path(test: &Path, cwd: &Path) -> Result<String, String> {
        let path = test
            .strip_prefix(cwd)
            .map_err(|_| "the matching test is not below the command folder".to_owned())?;
        path.to_str()
            .map(str::to_owned)
            .ok_or_else(|| "the matching test path cannot be used".to_owned())
    }

    /// The namespace of the Cognitect test file: the namespace folders and the stem with dashes,
    /// followed by `-test`.
    fn namespace_name(directories: &[String], stem: &str) -> String {
        let mut parts: Vec<String> = directories.iter().cloned().collect();
        parts.push(format!("{stem}-test"));
        parts.join(".").replace('_', "-")
    }

    fn parse_command(command: &Command) -> Result<Parsed, String> {
        let words = command_words(command)?;
        let rest = &words[leading_env(&words)..];
        let runner = runner_of(rest)?;
        parse_flags(runner, rest.get(2..).unwrap_or(&[]))?;
        Ok(Parsed { runner, words })
    }

    /// The runner of a Clojure command whose first words are `clj -M:spec` or `clj -M:test`.
    fn runner_of(rest: &[String]) -> Result<Runner, String> {
        if rest.first().map(String::as_str) != Some("clj") {
            return Err(command_refusal());
        }
        match rest.get(1).map(String::as_str) {
            Some("-M:spec") => Ok(Runner::Speclj),
            Some("-M:test") => Ok(Runner::Cognitect),
            _ => Err(command_refusal()),
        }
    }

    fn command_refusal() -> String {
        "the test command is not clj -M:spec or clj -M:test".to_owned()
    }

    fn parse_flags(runner: Runner, flags: &[String]) -> Result<(), String> {
        match runner {
            Runner::Speclj => speclj_flags(flags),
            Runner::Cognitect => match flags.first() {
                Some(word) => Err(typescript::extra_problem(word)),
                None => Ok(()),
            },
        }
    }

    /// Speclj allows the tag filter of the default command.
    fn speclj_flags(flags: &[String]) -> Result<(), String> {
        let mut index = 0;
        while index < flags.len() {
            index = speclj_flag(flags, index)?;
        }
        Ok(())
    }

    fn speclj_flag(flags: &[String], index: usize) -> Result<usize, String> {
        let word = &flags[index];
        if word == "--tag" {
            return match flags.get(index + 1).map(String::as_str) {
                Some("~no-mutate") => Ok(index + 2),
                _ => Err("--tag must be followed by ~no-mutate".to_owned()),
            };
        }
        Err(typescript::extra_problem(word))
    }

    /// Why the `:main-opts` of the runner alias in `deps.edn` refuses a guess.
    fn check_alias(cwd: &Path, runner: Runner) -> Result<(), String> {
        let text = fs::read_to_string(cwd.join("deps.edn"))
            .map_err(|_| "the deps.edn file cannot be read".to_owned())?;
        let document =
            edn::parse(&text).map_err(|_| "the deps.edn file cannot be read".to_owned())?;
        let alias = match runner {
            Runner::Speclj => "spec",
            Runner::Cognitect => "test",
        };
        let words = document
            .get("aliases")
            .and_then(|aliases| aliases.get(alias))
            .and_then(|entry| entry.get("main-opts"))
            .and_then(|value| value.as_vec())
            .and_then(|items| {
                items
                    .iter()
                    .map(edn::Value::as_str)
                    .collect::<Option<Vec<_>>>()
            });
        let allowed = match (runner, words.as_deref()) {
            (Runner::Speclj, Some(words)) => speclj_main_opts(words),
            (Runner::Cognitect, Some(words)) => words == ["-m", "cognitect.test-runner"],
            _ => false,
        };
        if allowed {
            Ok(())
        } else {
            Err(alias_refusal(runner))
        }
    }

    fn speclj_main_opts(words: &[&str]) -> bool {
        if words.get(..2) != Some(&["-m", "speclj.main"][..]) {
            return false;
        }
        words[2..].iter().all(|word| matches!(*word, "-c" | "-C"))
    }

    fn alias_refusal(runner: Runner) -> String {
        match runner {
            Runner::Speclj => "the :spec alias :main-opts is not -m speclj.main".to_owned(),
            Runner::Cognitect => {
                "the :test alias :main-opts is not -m cognitect.test-runner".to_owned()
            }
        }
    }

    /// The full command with the narrowing arguments of the runner at its end.
    fn guessed_command(command: &Command, parsed: Parsed, argument: &str) -> Command {
        let mut words = parsed.words;
        match parsed.runner {
            Runner::Speclj => words.push(argument.to_owned()),
            Runner::Cognitect => words.extend(["-n".to_owned(), argument.to_owned()]),
        }
        if matches!(command, Command::Shell(_)) {
            Command::Shell(words.join(" "))
        } else {
            Command::Argv(words)
        }
    }
}

/// The C# rules of MU-47.
mod csharp {
    use super::*;
    use regex::Regex;
    use std::collections::HashSet;
    use std::sync::LazyLock;

    /// The suffixes of the matching test file name.
    const SUFFIXES: [&str; 2] = ["Test", "Tests"];
    /// The flags of a `dotnet test` command besides the runner and the solution path.
    const FLAGS: [&str; 3] = [
        "--no-restore",
        "-p:TreatWarningsAsErrors=false",
        "-p:WarningsAsErrors=",
    ];
    /// The MSBuild properties that set a test filter or run settings.
    const FILTER_PROPERTIES: [&str; 3] = [
        "VSTestTestCaseFilter",
        "RunSettingsFilePath",
        "RunSettingsFile",
    ];
    /// The folders that the build output, the package tools and the test runner write, and
    /// that the `.runsettings` and matching test walks do not enter.
    const SKIP_DIRS: [&str; 4] = ["bin", "obj", "node_modules", "TestResults"];
    /// The output folders that the build leaves out directly in a project folder.
    const OUTPUT_DIRS: [&str; 2] = ["bin", "obj"];
    /// The `<Compile ...>` elements of a project file or shared build file.
    static COMPILE_TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)<compile\b(?P<attributes>(?:[^>"']|"[^"]*"|'[^']*')*)>"#)
            .expect("compile tag regex")
    });
    /// The `<Import ...>` elements of a project file or shared build file.
    static IMPORT_TAG: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)<import\b(?P<attributes>(?:[^>"']|"[^"]*"|'[^']*')*)>"#)
            .expect("import tag regex")
    });
    /// The attributes of an MSBuild element.
    static TAG_ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?i)([a-z_][a-z0-9_.-]*)\s*=\s*(?:"([^"]*)"|'([^']*)')"#)
            .expect("tag attribute regex")
    });

    /// A parsed `dotnet test` command.
    struct Parsed {
        words: Vec<String>,
        env: usize,
    }

    /// A top level class declaration in one source file.
    struct Decl {
        project: usize,
        file: PathBuf,
        namespace: String,
        class: String,
        has_base: bool,
        explicit: bool,
    }

    pub(super) fn narrow(_root: &Path, cwd: &Path, source: &Path, command: &Command) -> Narrowed {
        narrowed_result(guess(&absolute(cwd), &absolute(source), command))
    }

    fn guess(cwd: &Path, source: &Path, command: &Command) -> Result<Option<Guess>, String> {
        let Some(stem) = source.file_stem().and_then(OsStr::to_str) else {
            return Ok(None);
        };
        let requested = command_words(command)
            .ok()
            .and_then(|words| solution_arg(&words));
        let Some(solution) = solution_file(cwd, requested.as_deref()) else {
            return Ok(None);
        };
        let projects = solution_projects(&solution);
        let flags: Vec<bool> = projects
            .iter()
            .map(|project| crate::cover_run::is_test_project(project))
            .collect();
        let test_projects = test_projects(&projects, &flags);
        let candidates = candidate_tests(&test_projects, &test_names(stem));
        let Some((test_file, project_index)) = choose_test(candidates)? else {
            return Ok(None);
        };
        let parsed = parse_command(command)?;
        let wanted = test_file
            .file_stem()
            .and_then(OsStr::to_str)
            .unwrap_or_default();
        let (decls, build_files) = solution_declarations(&projects, wanted)?;
        let (namespace, class) = test_namespace(&decls, &test_file, wanted)?;
        check_declaration_names(&decls)?;
        check_class(&decls, &flags, project_index, &namespace, &class, wanted)?;
        check_files(&solution, &test_projects, &build_files)?;
        Ok(Some(build_guess(
            command, &parsed, cwd, &test_file, &namespace, wanted,
        )))
    }

    fn test_projects(projects: &[PathBuf], flags: &[bool]) -> Vec<(usize, PathBuf)> {
        projects
            .iter()
            .enumerate()
            .filter(|(index, _)| flags[*index])
            .map(|(index, project)| (index, project.clone()))
            .collect()
    }

    fn test_names(stem: &str) -> Vec<String> {
        SUFFIXES
            .iter()
            .map(|suffix| format!("{stem}{suffix}.cs"))
            .collect()
    }

    fn candidate_tests(
        test_projects: &[(usize, PathBuf)],
        names: &[String],
    ) -> Vec<(PathBuf, usize)> {
        let folders: Vec<PathBuf> = test_projects
            .iter()
            .map(|(_, project)| parent_dir(project).to_path_buf())
            .collect();
        let mut tests = Vec::new();
        for (position, (index, project)) in test_projects.iter().enumerate() {
            for path in matching_test_files(project, names) {
                if owns_file(&folders, position, &path) {
                    tests.push((path, *index));
                }
            }
        }
        tests
    }

    /// True when project folder `index` is the deepest project folder that holds `file`.
    fn owns_file(folders: &[PathBuf], index: usize, file: &Path) -> bool {
        let own = &folders[index];
        !folders.iter().enumerate().any(|(other, folder)| {
            other != index && folder != own && folder.starts_with(own) && file.starts_with(folder)
        })
    }

    fn choose_test(mut tests: Vec<(PathBuf, usize)>) -> Result<Option<(PathBuf, usize)>, String> {
        match tests.len() {
            0 => Ok(None),
            1 => Ok(Some(tests.remove(0))),
            count => Err(format!("{count} matching test files")),
        }
    }

    fn test_namespace(
        decls: &[Decl],
        test_file: &Path,
        wanted: &str,
    ) -> Result<(String, String), String> {
        let own: Vec<&Decl> = decls
            .iter()
            .filter(|decl| decl.file == test_file && decl.class.eq_ignore_ascii_case(wanted))
            .collect();
        if own.is_empty() {
            return Err(format!("the matching test file declares no class {wanted}"));
        }
        let namespace = class_namespace(&own)?;
        if !is_namespace_name(&namespace) {
            return Err(
                "the test class namespace is not a dotted name of identifier characters".to_owned(),
            );
        }
        Ok((namespace, own[0].class.clone()))
    }

    /// Refuses a guess when any declaration that the search returned has a namespace that is
    /// not a dotted name of identifier characters, or a class name that is not made of
    /// identifier characters.
    fn check_declaration_names(decls: &[Decl]) -> Result<(), String> {
        if decls
            .iter()
            .any(|decl| !decl.namespace.is_empty() && !is_namespace_name(&decl.namespace))
        {
            return Err(
                "a class declaration in the solution has a namespace that is not a dotted name of identifier characters"
                    .to_owned(),
            );
        }
        if decls
            .iter()
            .any(|decl| !decl.class.chars().all(is_word_char))
        {
            return Err(
                "a class declaration in the solution has a name that is not made of identifier characters"
                    .to_owned(),
            );
        }
        Ok(())
    }

    fn check_class(
        decls: &[Decl],
        flags: &[bool],
        project_index: usize,
        namespace: &str,
        class: &str,
        wanted: &str,
    ) -> Result<(), String> {
        let parts: Vec<&Decl> = decls
            .iter()
            .filter(|decl| {
                decl.project == project_index && decl.namespace == namespace && decl.class == class
            })
            .collect();
        check_parts(&parts)?;
        check_other_project(decls, flags, project_index, namespace, class)?;
        check_longer_name(decls, project_index, namespace, class, wanted)
    }

    fn check_parts(parts: &[&Decl]) -> Result<(), String> {
        if parts.iter().any(|decl| decl.has_base) {
            return Err("the test class has a base class or interface".to_owned());
        }
        if parts.iter().any(|decl| decl.explicit) {
            return Err("a file that declares the test class holds Explicit".to_owned());
        }
        Ok(())
    }

    fn check_other_project(
        decls: &[Decl],
        flags: &[bool],
        project_index: usize,
        namespace: &str,
        class: &str,
    ) -> Result<(), String> {
        let other = decls.iter().any(|decl| {
            decl.project != project_index
                && flags[decl.project]
                && decl.namespace == namespace
                && decl.class == class
        });
        if other {
            return Err(
                "another test project of the solution holds the same namespace and class name"
                    .to_owned(),
            );
        }
        Ok(())
    }

    fn check_longer_name(
        decls: &[Decl],
        project_index: usize,
        namespace: &str,
        class: &str,
        wanted: &str,
    ) -> Result<(), String> {
        let suffix = format!("{namespace}.{wanted}").to_lowercase();
        let target = |decl: &Decl| {
            decl.project == project_index && decl.namespace == namespace && decl.class == class
        };
        let other = decls.iter().any(|decl| {
            !target(decl)
                && full_name(&decl.namespace, &decl.class)
                    .to_lowercase()
                    .ends_with(&suffix)
        });
        if other {
            return Err(format!(
                "another class in the solution has a full name that ends in {namespace}.{wanted}"
            ));
        }
        let dotted = format!("{suffix}.");
        let namespace_other = decls.iter().any(|decl| {
            if target(decl) {
                return false;
            }
            let namespace = decl.namespace.to_lowercase();
            namespace.ends_with(&suffix) || namespace.contains(&dotted)
        });
        if namespace_other {
            return Err(format!(
                "another namespace in the solution ends in {namespace}.{wanted} or holds it before a dot"
            ));
        }
        Ok(())
    }

    fn check_files(
        solution: &Path,
        test_projects: &[(usize, PathBuf)],
        build_files: &[PathBuf],
    ) -> Result<(), String> {
        if has_runsettings(solution, test_projects) {
            return Err("the project has a .runsettings file".to_owned());
        }
        if has_filter_property(build_files) {
            return Err("a project file sets a test filter or run settings property".to_owned());
        }
        Ok(())
    }

    fn build_guess(
        command: &Command,
        parsed: &Parsed,
        cwd: &Path,
        test_file: &Path,
        namespace: &str,
        wanted: &str,
    ) -> Guess {
        let filter = format!("FullyQualifiedName~{namespace}.{wanted}.");
        Guess {
            command: guessed_command(command, parsed, &filter),
            check: TestCheck::Dotnet,
            test_path: test_file
                .strip_prefix(cwd)
                .unwrap_or(test_file)
                .to_path_buf(),
            surefire: None,
        }
    }

    /// The parent folder of a path, or the empty path for a name without one.
    fn parent_dir(path: &Path) -> &Path {
        path.parent().unwrap_or(Path::new(""))
    }

    /// True for a word that names a solution file.
    fn is_solution_word(word: &str) -> bool {
        crate::cover_run::is_solution(Path::new(word))
    }

    /// The solution path word of a command, after its runner words.
    fn solution_arg(words: &[String]) -> Option<String> {
        let env = leading_env(words);
        words
            .iter()
            .skip(env + 2)
            .find(|word| is_solution_word(word))
            .cloned()
    }

    /// The solution of a command: its path argument, else the one solution in `cwd`.
    fn solution_file(cwd: &Path, requested: Option<&str>) -> Option<PathBuf> {
        if let Some(relative) = requested {
            let path = cwd.join(relative);
            return path.is_file().then_some(path);
        }
        let mut found = solutions_in(cwd);
        (found.len() == 1).then(|| found.remove(0))
    }

    /// The `.sln` and `.slnx` files directly in `folder`.
    fn solutions_in(folder: &Path) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(folder) else {
            return Vec::new();
        };
        let mut found: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && crate::cover_run::is_solution(path))
            .collect();
        found.sort();
        found
    }

    /// The projects of a `.sln` or `.slnx` solution file, in sorted order.
    fn solution_projects(solution: &Path) -> Vec<PathBuf> {
        let Ok(text) = fs::read_to_string(solution) else {
            return Vec::new();
        };
        let folder = parent_dir(solution);
        let relative = if solution.extension() == Some(OsStr::new("slnx")) {
            slnx_projects(&text)
        } else {
            sln_projects(&text)
        };
        let mut projects: Vec<PathBuf> =
            relative.into_iter().map(|path| folder.join(path)).collect();
        projects.sort();
        projects.dedup();
        projects
    }

    /// The project paths of a `.slnx` solution file.
    fn slnx_projects(text: &str) -> Vec<String> {
        let mut paths = Vec::new();
        let mut rest = text;
        while let Some((_, after)) = rest.split_once("Path=\"") {
            let Some((path, tail)) = after.split_once('"') else {
                break;
            };
            if path.to_ascii_lowercase().ends_with(".csproj") {
                paths.push(path.replace('\\', "/"));
            }
            rest = tail;
        }
        paths
    }

    /// The project paths of a `.sln` solution file.
    fn sln_projects(text: &str) -> Vec<String> {
        text.lines()
            .filter(|line| line.trim_start().starts_with("Project("))
            .filter_map(sln_project_path)
            .collect()
    }

    /// The `.csproj` path of one `.sln` `Project` line.
    fn sln_project_path(line: &str) -> Option<String> {
        let path = line.split('"').nth(5)?;
        path.to_ascii_lowercase()
            .ends_with(".csproj")
            .then(|| path.replace('\\', "/"))
    }

    /// True when the matching test and `.runsettings` walks enter a folder below the solution
    /// or a project.
    fn walk_enter_dir(path: &Path) -> bool {
        path.file_name().is_some_and(|name| {
            let name = name.as_encoded_bytes();
            !name.starts_with(b".")
                && !SKIP_DIRS.iter().any(|dir| name == dir.as_bytes())
                && !rust::virtual_env(path)
        })
    }

    /// True when the build enters a folder below `project`: hidden folders are left out, and
    /// only the direct `bin` and `obj` folders of the project are not compiled.
    fn compiled_enter_dir(project: &Path, path: &Path) -> bool {
        path.file_name().is_some_and(|name| {
            let name = name.as_encoded_bytes();
            !name.starts_with(b".")
                && !(parent_dir(path) == project
                    && OUTPUT_DIRS.iter().any(|dir| name == dir.as_bytes()))
        })
    }

    /// The `.cs` files below a project folder that the build compiles, in sorted order. It
    /// returns a source file that is a link and does not follow a link to a folder.
    fn source_files(project: &Path) -> Vec<PathBuf> {
        let folder = parent_dir(project);
        let is_source = |path: &Path| path.extension().and_then(OsStr::to_str) == Some("cs");
        matching_files_inner(folder, |p| compiled_enter_dir(folder, p), is_source, true)
    }

    /// The matching test files below a test project folder.
    fn matching_test_files(project: &Path, names: &[String]) -> Vec<PathBuf> {
        let folder = parent_dir(project);
        matching_files_with(folder, walk_enter_dir, |path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| names.iter().any(|wanted| wanted == name))
        })
    }

    /// The `.cs` files that a project compiles: the files below its folder and the files that
    /// its `Compile Include` items and its shared build files add, in sorted order, with the
    /// build files that the search reads. It fails when a pattern or an import cannot be
    /// resolved.
    fn project_source_files(project: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
        let mut files = source_files(project);
        let (included, build_files) = compile_includes(project)?;
        files.extend(included);
        files.sort();
        files.dedup();
        Ok((files, build_files))
    }

    /// The existing `.cs` files that the `Compile Include` items of a project and its shared
    /// build files add, with every build file that the search reads.
    fn compile_includes(project: &Path) -> Result<(Vec<PathBuf>, Vec<PathBuf>), String> {
        let folder = parent_dir(project);
        let build_files = project_build_files(project);
        let mut visited = HashSet::new();
        let mut read_build_files = Vec::new();
        let mut files = Vec::new();
        for file in &build_files {
            collect_build_includes(
                file,
                folder,
                &build_files,
                &mut visited,
                &mut read_build_files,
                &mut files,
            )?;
        }
        files.retain(|path| path.extension().and_then(OsStr::to_str) == Some("cs"));
        files.sort();
        files.dedup();
        Ok((files, read_build_files))
    }

    /// The project file and the `Directory.Build.props` and `Directory.Build.targets` files
    /// above it, in evaluation order.
    fn project_build_files(project: &Path) -> Vec<PathBuf> {
        let folder = parent_dir(project);
        let ancestors = || folder.ancestors();
        let shared = |name: &str| {
            let mut paths: Vec<PathBuf> = ancestors()
                .map(|dir| dir.join(name))
                .filter(|path| path.is_file())
                .collect();
            paths.reverse();
            paths
        };
        let mut files = shared("Directory.Build.props");
        files.push(project.to_path_buf());
        files.extend(shared("Directory.Build.targets"));
        files
    }

    /// The `.cs` files that the `Compile Include` items of one build file add, and those of
    /// every file that it imports.
    fn collect_build_includes(
        file: &Path,
        folder: &Path,
        build_files: &[PathBuf],
        visited: &mut HashSet<PathBuf>,
        read_build_files: &mut Vec<PathBuf>,
        files: &mut Vec<PathBuf>,
    ) -> Result<(), String> {
        let key = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
        if !visited.insert(key) {
            return Ok(());
        }
        read_build_files.push(file.to_path_buf());
        let Ok(bytes) = fs::read(file) else {
            return Ok(());
        };
        let text = decoded_text(&bytes);
        for tag in COMPILE_TAG.captures_iter(&text) {
            let tag = tag.name("attributes").map_or("", |name| name.as_str());
            for pattern in compile_patterns(tag) {
                if unresolved_pattern(&pattern) {
                    return Err(
                        "a project file has a Compile Include value that cannot be resolved"
                            .to_owned(),
                    );
                }
                files.extend(expand_pattern(folder, &pattern));
            }
        }
        let holder_read = build_files.iter().any(|path| path == file);
        for import in import_paths(&text) {
            if unresolved_pattern(&import) {
                if shared_build_import(&import, holder_read) {
                    continue;
                }
                return Err("a project file has an Import value that cannot be resolved".to_owned());
            }
            for path in expand_pattern(&parent_dir(file), &import) {
                collect_build_includes(
                    &path,
                    folder,
                    build_files,
                    visited,
                    read_build_files,
                    files,
                )?;
            }
        }
        Ok(())
    }

    /// The `Project` values of the `Import` elements of one build file, split on semicolons.
    fn import_paths(text: &str) -> Vec<String> {
        let mut paths = Vec::new();
        for tag in IMPORT_TAG.captures_iter(text) {
            let tag = tag.name("attributes").map_or("", |name| name.as_str());
            paths.extend(attribute_patterns(tag, "project"));
        }
        paths
    }

    /// True for the documented `GetPathOfFileAbove` import of `Directory.Build.props` or
    /// `Directory.Build.targets`, which `project_build_files` already reads. The project file
    /// or a shared build file above the project must hold the import. The value must be exactly
    /// the call, look up a shared build file name, and start in the holder folder or above it.
    fn shared_build_import(pattern: &str, holder_read: bool) -> bool {
        holder_read && lookup_arguments(pattern).is_some_and(lookup_import_ok)
    }

    /// The arguments of a value that is exactly a `GetPathOfFileAbove` call, or `None`.
    fn lookup_arguments(pattern: &str) -> Option<&str> {
        pattern
            .trim()
            .strip_prefix("$([MSBuild]::GetPathOfFileAbove(")?
            .strip_suffix("))")
    }

    /// True for a shared build file name and a start folder that is the holder folder or above.
    fn lookup_import_ok(arguments: &str) -> bool {
        let Some((file, start)) = arguments.split_once(',') else {
            return false;
        };
        quoted_value(file).is_some_and(is_shared_build_name)
            && quoted_value(start).is_some_and(is_shared_build_start)
    }

    /// The value of a quoted argument with no text around it.
    fn quoted_value(text: &str) -> Option<&str> {
        let text = text.trim();
        let quote = text.chars().next().filter(|c| *c == '\'' || *c == '"')?;
        let rest = &text[quote.len_utf8()..];
        let end = rest.find(quote)?;
        rest[end + quote.len_utf8()..]
            .trim()
            .is_empty()
            .then_some(&rest[..end])
    }

    /// True when `name` is `Directory.Build.props` or `Directory.Build.targets`.
    fn is_shared_build_name(name: &str) -> bool {
        name == "Directory.Build.props" || name == "Directory.Build.targets"
    }

    /// True for `$(MSBuildThisFileDirectory)` with zero or more parent folders after it.
    fn is_shared_build_start(value: &str) -> bool {
        let Some(rest) = value.strip_prefix("$(MSBuildThisFileDirectory)") else {
            return false;
        };
        rest.split(['/', '\\'])
            .filter(|part| !part.is_empty())
            .all(|part| part == "..")
    }

    /// True for an MSBuild value that holds a property or item reference, or a `?` wildcard,
    /// that this search cannot resolve.
    fn unresolved_pattern(pattern: &str) -> bool {
        pattern.contains("$(") || pattern.contains("@(") || pattern.contains('?')
    }

    /// The `Include` patterns of one MSBuild element, split on semicolons.
    fn compile_patterns(tag: &str) -> Vec<String> {
        attribute_patterns(tag, "include")
    }

    /// The values of one attribute of an MSBuild element, split on semicolons.
    fn attribute_patterns(tag: &str, attribute: &str) -> Vec<String> {
        let mut patterns = Vec::new();
        for capture in TAG_ATTRIBUTE.captures_iter(tag) {
            if !capture[1].eq_ignore_ascii_case(attribute) {
                continue;
            }
            let value = capture
                .get(2)
                .or_else(|| capture.get(3))
                .map_or("", |value| value.as_str());
            patterns.extend(value.split(';').map(str::trim).map(str::to_owned));
        }
        patterns
    }

    /// The files that one `Compile Include` or `Import` pattern names, relative to `folder`.
    fn expand_pattern(folder: &Path, pattern: &str) -> Vec<PathBuf> {
        let joined = folder.join(pattern.replace('\\', "/"));
        let path = normalized_path(&joined);
        if !has_wildcard(&path) {
            return path.is_file().then_some(path).into_iter().collect();
        }
        glob_files(&path)
    }

    /// The path with `.` parts dropped and `..` parts applied.
    fn normalized_path(path: &Path) -> PathBuf {
        let mut out = PathBuf::new();
        for component in path.components() {
            match component {
                Component::CurDir => {}
                Component::ParentDir => {
                    out.pop();
                }
                other => out.push(other.as_os_str()),
            }
        }
        out
    }

    /// True when a part of the path holds a `*` wildcard.
    fn has_wildcard(path: &Path) -> bool {
        path.components()
            .any(|part| part.as_os_str().to_string_lossy().contains('*'))
    }

    /// The files that a normalized wildcard path names, in sorted order.
    fn glob_files(path: &Path) -> Vec<PathBuf> {
        let parts: Vec<String> = path
            .components()
            .map(|part| part.as_os_str().to_string_lossy().into_owned())
            .collect();
        let Some(split) = parts.iter().position(|part| part.contains('*')) else {
            return Vec::new();
        };
        let mut base = PathBuf::new();
        for part in &parts[..split] {
            base.push(part);
        }
        let pattern: Vec<&str> = parts[split..].iter().map(String::as_str).collect();
        let mut found = Vec::new();
        collect_glob(&base, &pattern, &mut found);
        found.sort();
        found
    }

    /// Collects the files below `dir` that match `pattern`, one part per path segment.
    /// It does not follow folder links, so a link cycle cannot repeat the search.
    fn collect_glob(dir: &Path, pattern: &[&str], found: &mut Vec<PathBuf>) {
        let Some((first, rest)) = pattern.split_first() else {
            if dir.is_file() {
                found.push(dir.to_path_buf());
            }
            return;
        };
        if *first == "**" {
            collect_recursive(dir, pattern, rest, found);
        } else if first.contains('*') {
            collect_matching_segment(dir, first, rest, found);
        } else {
            collect_glob(&dir.join(first), rest, found);
        }
    }

    /// Collects the files for a `**` pattern part: every file below `dir` when no part
    /// follows, else the rest of the pattern in `dir` and in every folder below it.
    fn collect_recursive(dir: &Path, pattern: &[&str], rest: &[&str], found: &mut Vec<PathBuf>) {
        if rest.is_empty() {
            collect_files(dir, found);
            return;
        }
        collect_glob(dir, rest, found);
        for child in subdirectories(dir) {
            collect_glob(&child, pattern, found);
        }
    }

    /// Collects the files for a pattern part with `*` wildcards, then the rest of the pattern.
    fn collect_matching_segment(dir: &Path, first: &str, rest: &[&str], found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if !segment_matches(first, &name.to_string_lossy()) {
                continue;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if rest.is_empty() {
                if path.is_file() {
                    found.push(path);
                }
            } else if kind.is_dir() {
                collect_glob(&path, rest, found);
            }
        }
    }

    /// The files below `dir`, including those in its subfolders. It returns a file that is a
    /// link, and it does not follow a link to a folder.
    fn collect_files(dir: &Path, found: &mut Vec<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                collect_files(&path, found);
            } else if path.is_file() {
                found.push(path);
            }
        }
    }

    /// The folders directly in `dir`, without following links.
    fn subdirectories(dir: &Path) -> Vec<PathBuf> {
        let Ok(entries) = fs::read_dir(dir) else {
            return Vec::new();
        };
        entries
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .collect()
    }

    /// True when `name` matches one path segment with `*` wildcards.
    fn segment_matches(pattern: &str, name: &str) -> bool {
        let mut parts = pattern.split('*');
        let first = parts.next().unwrap_or("");
        let Some(rest) = name.strip_prefix(first) else {
            return false;
        };
        let mut remaining: Vec<&str> = parts.collect();
        let last = remaining.pop().unwrap_or("");
        let Some(mut middle) = rest.strip_suffix(last) else {
            return false;
        };
        for part in remaining {
            let Some(index) = middle.find(part) else {
                return false;
            };
            middle = &middle[index + part.len()..];
        }
        true
    }

    /// The top level class declarations in every project of the solution, from each file that
    /// holds the word `wanted`, and every build file that the search read.
    fn solution_declarations(
        projects: &[PathBuf],
        wanted: &str,
    ) -> Result<(Vec<Decl>, Vec<PathBuf>), String> {
        let folders: Vec<PathBuf> = projects
            .iter()
            .map(|project| parent_dir(project).to_path_buf())
            .collect();
        let mut found = Vec::new();
        let mut build_files = Vec::new();
        for (index, project) in projects.iter().enumerate() {
            let (files, read_build_files) = project_source_files(project)?;
            build_files.extend(read_build_files);
            for file in files {
                if owns_file(&folders, index, &file) {
                    found.extend(class_declarations(index, &file, wanted));
                }
            }
        }
        Ok((found, build_files))
    }

    /// The declarations of the classes in one file, when the file holds the word `wanted`.
    fn class_declarations(project: usize, file: &Path, wanted: &str) -> Vec<Decl> {
        let Ok(bytes) = fs::read(file) else {
            return Vec::new();
        };
        let text = decoded_text(&bytes);
        if !text.to_lowercase().contains(&wanted.to_lowercase())
            && !text.contains("\\u")
            && !text.contains("\\U")
        {
            return Vec::new();
        }
        let Some(tree) = crate::ts::parse(&text, "csharp") else {
            return Vec::new();
        };
        let data = text.as_bytes();
        let explicit = holds_explicit_marker(&text);
        crate::ts::descendants(tree.root_node())
            .into_iter()
            .filter(|node| is_type_declaration(*node) && !in_type(*node))
            .filter_map(|node| declaration(project, file, data, node, explicit))
            .collect()
    }

    /// Decodes the text of a C# source or build file. A UTF-16 byte order mark selects UTF-16.
    fn decoded_text(bytes: &[u8]) -> String {
        if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
            return utf16_text(rest, false);
        }
        if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
            return utf16_text(rest, true);
        }
        String::from_utf8_lossy(bytes).into_owned()
    }

    fn utf16_text(bytes: &[u8], big_endian: bool) -> String {
        let units: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|pair| {
                if big_endian {
                    u16::from_be_bytes([pair[0], pair[1]])
                } else {
                    u16::from_le_bytes([pair[0], pair[1]])
                }
            })
            .collect();
        String::from_utf16_lossy(&units)
    }

    /// True when a declaration is a class or a record, which is a class in C#.
    fn is_type_declaration(node: tree_sitter::Node<'_>) -> bool {
        matches!(node.kind(), "class_declaration" | "record_declaration")
    }

    /// True when a class or record declaration is nested in another class or record.
    fn in_type(node: tree_sitter::Node<'_>) -> bool {
        std::iter::successors(node.parent(), |parent| parent.parent()).any(is_type_declaration)
    }

    /// The declaration that a class node holds.
    fn declaration(
        project: usize,
        file: &Path,
        data: &[u8],
        node: tree_sitter::Node<'_>,
        explicit: bool,
    ) -> Option<Decl> {
        let name = crate::ts::node_text(data, node.child_by_field_name("name")?);
        Some(Decl {
            project,
            file: file.to_path_buf(),
            namespace: namespace_of(data, node),
            class: name.to_owned(),
            has_base: crate::ts::child_of_type(node, &["base_list"]).is_some(),
            explicit,
        })
    }

    /// The namespace of a class declaration, or the empty string for the global namespace.
    fn namespace_of(data: &[u8], node: tree_sitter::Node<'_>) -> String {
        let mut parts = Vec::new();
        let mut current = node.parent();
        let mut root = node;
        while let Some(parent) = current {
            if parent.kind() == "namespace_declaration" {
                let name = parent
                    .child_by_field_name("name")
                    .map_or("", |node| crate::ts::node_text(data, node));
                parts.push(name.to_owned());
            }
            root = parent;
            current = parent.parent();
        }
        if parts.is_empty() {
            if let Some(name) = file_scoped_namespace(data, root) {
                parts.push(name);
            }
        }
        parts.reverse();
        parts.join(".")
    }

    /// The name of the file-scoped namespace of a compilation unit, if it has one.
    fn file_scoped_namespace(data: &[u8], root: tree_sitter::Node<'_>) -> Option<String> {
        (0..root.child_count())
            .filter_map(|index| root.child(index))
            .find(|child| child.kind() == "file_scoped_namespace_declaration")
            .and_then(|decl| decl.child_by_field_name("name"))
            .map(|name| crate::ts::node_text(data, name).to_owned())
    }

    /// The one namespace of the class declarations in the matching test file.
    fn class_namespace(decls: &[&Decl]) -> Result<String, String> {
        let mut namespaces: Vec<&str> = decls.iter().map(|decl| decl.namespace.as_str()).collect();
        namespaces.sort_unstable();
        namespaces.dedup();
        match namespaces.as_slice() {
            [""] => Err("the test class has no namespace".to_owned()),
            [only] => Ok((*only).to_owned()),
            _ => Err(
                "the matching test file declares the class in more than one namespace".to_owned(),
            ),
        }
    }

    /// True when `name` is one or more identifier words separated by dots.
    fn is_namespace_name(name: &str) -> bool {
        name.split('.')
            .all(|part| !part.is_empty() && part.chars().all(is_word_char))
    }

    /// The full name of a class in a namespace.
    fn full_name(namespace: &str, class: &str) -> String {
        if namespace.is_empty() {
            class.to_owned()
        } else {
            format!("{namespace}.{class}")
        }
    }

    /// True when a file below the solution or a test project has the `.runsettings` suffix.
    fn has_runsettings(solution: &Path, projects: &[(usize, PathBuf)]) -> bool {
        has_runsettings_below(parent_dir(solution))
            || projects
                .iter()
                .any(|(_, project)| has_runsettings_below(parent_dir(project)))
    }

    fn has_runsettings_below(folder: &Path) -> bool {
        !matching_files_with(folder, walk_enter_dir, |path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.ends_with(".runsettings"))
        })
        .is_empty()
    }

    /// True when a project file, shared build file or imported build file sets a test filter
    /// or run settings property.
    fn has_filter_property(build_files: &[PathBuf]) -> bool {
        build_files
            .iter()
            .any(|path| file_has_filter_property(path))
    }

    fn file_has_filter_property(path: &Path) -> bool {
        let Ok(bytes) = fs::read(path) else {
            return false;
        };
        let text = decoded_text(&bytes).to_ascii_lowercase();
        FILTER_PROPERTIES
            .iter()
            .any(|name| text.contains(&name.to_ascii_lowercase()))
    }

    /// True when `name` is one of the filter or run settings properties, ignoring letter case.
    fn is_filter_property_name(name: &str) -> bool {
        FILTER_PROPERTIES
            .iter()
            .any(|property| property.eq_ignore_ascii_case(name))
    }

    /// True when `text` holds `Explicit` or its long form `ExplicitAttribute`, also when
    /// Unicode escapes in the name spell it.
    fn holds_explicit_marker(text: &str) -> bool {
        if holds_explicit_words(text) {
            return true;
        }
        if !text.contains('\\') {
            return false;
        }
        holds_explicit_words(&decode_unicode_escapes(text))
    }

    /// True when `text` holds `Explicit` or `ExplicitAttribute` as a word.
    fn holds_explicit_words(text: &str) -> bool {
        holds_word(text, "Explicit") || holds_word(text, "ExplicitAttribute")
    }

    /// Decodes the C# `\uXXXX` and `\UXXXXXXXX` escapes in `text`. An escape that is not valid
    /// stays in the text.
    fn decode_unicode_escapes(text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(index) = rest.find('\\') {
            out.push_str(&rest[..index]);
            let tail = &rest[index..];
            match unicode_escape(tail) {
                Some((character, length)) => {
                    out.push(character);
                    rest = &tail[length..];
                }
                None => {
                    out.push('\\');
                    rest = &tail[1..];
                }
            }
        }
        out.push_str(rest);
        out
    }

    /// The character and byte length of the C# Unicode escape at the start of `text`.
    fn unicode_escape(text: &str) -> Option<(char, usize)> {
        let bytes = text.as_bytes();
        let width = match bytes.get(1)? {
            b'u' => 4,
            b'U' => 8,
            _ => return None,
        };
        let digits = bytes.get(2..2 + width)?;
        let value = digits.iter().try_fold(0u32, |value, digit| {
            (*digit as char)
                .to_digit(16)
                .map(|digit| value * 16 + digit)
        })?;
        Some((char::from_u32(value)?, 2 + width))
    }

    /// True when `text` holds `word` between characters that are not part of a word.
    fn holds_word(text: &str, word: &str) -> bool {
        text.split(|character: char| !is_word_char(character))
            .any(|token| token == word)
    }

    fn is_word_char(character: char) -> bool {
        character.is_alphanumeric() || character == '_'
    }

    /// Parses a `dotnet test` command against the C# table of MU-47.
    fn parse_command(command: &Command) -> Result<Parsed, String> {
        let words = command_words(command)?;
        let env = leading_env(&words);
        let command_sets = words[..env]
            .iter()
            .any(|word| rust::env_name(word).is_some_and(is_filter_property_name));
        if command_sets || process_sets_filter_property() {
            return Err("the environment sets a test filter or run settings property".to_owned());
        }
        let rest = &words[env..];
        if !is_dotnet_test(rest) {
            return Err("the test command is not dotnet test".to_owned());
        }
        let mut args = rest[2..].iter();
        let mut solution: Option<String> = None;
        while let Some(word) = args.next() {
            parse_arg(word, &mut args, &mut solution)?;
        }
        Ok(Parsed { words, env })
    }

    /// True when the process environment of the tool sets a filter or run settings property.
    fn process_sets_filter_property() -> bool {
        std::env::vars_os().any(|(name, _)| name.to_str().is_some_and(is_filter_property_name))
    }

    fn is_dotnet_test(rest: &[String]) -> bool {
        rest.first().map(String::as_str) == Some("dotnet")
            && rest.get(1).map(String::as_str) == Some("test")
    }

    fn parse_arg<'a>(
        word: &str,
        args: &mut std::slice::Iter<'a, String>,
        solution: &mut Option<String>,
    ) -> Result<(), String> {
        if word == "-c" {
            return check_c_value(args.next());
        }
        if is_filter_word(word) {
            return Err("the command has --filter or --settings".to_owned());
        }
        if is_solution_word(word) {
            return set_solution(word, solution);
        }
        if FLAGS.contains(&word) {
            return Ok(());
        }
        Err(unknown_word(word))
    }

    fn check_c_value(value: Option<&String>) -> Result<(), String> {
        match value {
            Some(text) if !text.starts_with('-') => Ok(()),
            _ => Err("-c needs a value".to_owned()),
        }
    }

    fn is_filter_word(word: &str) -> bool {
        matches!(word, "--filter" | "--settings")
            || word.starts_with("--filter=")
            || word.starts_with("--settings=")
    }

    fn set_solution(word: &str, solution: &mut Option<String>) -> Result<(), String> {
        if solution.replace(word.to_owned()).is_some() {
            return Err("the command has more than one solution path".to_owned());
        }
        Ok(())
    }

    fn unknown_word(word: &str) -> String {
        if word.starts_with('-') {
            format!("the flag {word} is not allowed")
        } else {
            format!("the argument {word} is not allowed")
        }
    }

    /// The full command with the dotnet language and the class filter at its end.
    fn guessed_command(command: &Command, parsed: &Parsed, filter: &str) -> Command {
        let mut out: Vec<String> = parsed.words[..parsed.env]
            .iter()
            .filter(|word| rust::env_name(word) != Some("DOTNET_CLI_UI_LANGUAGE"))
            .cloned()
            .collect();
        out.push("DOTNET_CLI_UI_LANGUAGE=en".to_owned());
        out.extend(parsed.words[parsed.env..].iter().cloned());
        out.push("--filter".to_owned());
        out.push(filter.to_owned());
        match command {
            Command::Shell(_) => Command::Shell(out.join(" ")),
            Command::Argv(_) => {
                let mut argv = vec!["env".to_owned()];
                argv.extend(out);
                Command::Argv(argv)
            }
        }
    }
}

/// Reads the summary total of a `dotnet test` run.
fn dotnet_ran(output: &str) -> CheckResult {
    let mut ran = false;
    let mut unreadable = false;
    for line in output.lines() {
        let Some(rest) = summary_rest(line) else {
            continue;
        };
        let Some(index) = rest.find("Total:") else {
            continue;
        };
        let word = rest[index + 6..]
            .trim_start()
            .split(|character: char| !character.is_ascii_digit())
            .next()
            .unwrap_or("");
        match word.parse::<usize>() {
            Ok(count) if count > 0 => ran = true,
            Ok(_) => {}
            Err(_) => unreadable = true,
        }
    }
    check_result(ran, unreadable)
}

/// The text after the `Passed!` or `Failed!` word of a summary line.
fn summary_rest(line: &str) -> Option<&str> {
    let line = line.trim();
    line.strip_prefix("Passed!")
        .or_else(|| line.strip_prefix("Failed!"))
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
mod mu_47_shared_tests {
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

    // MU-48: Blood has no matching-test guess, even with a matching test file.
    #[test]
    fn mu_48_blood_has_no_matching_test_guess() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "package.blood", "");
        write(root.path(), "src/foo.blood", "fn foo() {}\n");
        write(root.path(), "src/foo_tests.blood", "test \"t\" {}\n");
        let source = root.path().join("src/foo.blood");
        assert_eq!(
            narrow(
                root.path(),
                root.path(),
                &source,
                Language::Blood,
                &argv(&["blood", "test"]),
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

    // R82: a runner config whose raw text mentions `coverage` in any letter case refuses
    // a guess, whatever the form, and package.json refuses only for the exact
    // `coverageThreshold` key. A config without `coverage`, a sibling config, a config
    // above the project root and a threshold only in an imported file keep the guess.
    #[test]
    fn mu_47_typescript_coverage_threshold() {
        for name in [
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
        ] {
            let sample = ts_fixture("vitest run", "pkg/foo.ts", &["pkg/foo.test.ts"]);
            write(
                sample.root.path(),
                name,
                "export default { test: { coverage: { lines: 80 } } };\n",
            );
            assert_eq!(
                ts_refused(&sample, &argv(&["npm", "test"])),
                "a runner configuration mentions coverage",
                "{name}"
            );
        }
        for (path, text) in [
            (
                "vitest.config.ts",
                "export default { test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vitest.config.ts",
                "module.exports = { coverageThreshold: { global: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { enabled: true, lines: 80 } } };\n",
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
            ("vitest.config.ts", "config.test.coverage.lines = 80;\n"),
            ("vitest.config.ts", "config.test.coverage['lines'] = 80;\n"),
            (
                "vitest.config.ts",
                "export default { test: { coverage: { 100: true } } };\n",
            ),
            // F45: regular expressions before the threshold in the same file.
            (
                "vitest.config.ts",
                "export default { plugins: [{ name: 'q', resolveId(id) { return /\\/*$/.test(id) ? id : null; } }], test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { resolve: { alias: [{ find: /^@\\//, replacement: '/src/' }] }, test: { coverage: { thresholds: { lines: 80 } } } };\n",
            ),
            (
                "vitest.config.ts",
                "plugins: [{ name: \"q\", transform: (code) => code.replace(/'/g, \"\") }],\ninclude: ['**/*.test.ts'],\ncoverage: { thresholds: { lines: 80 } },\n",
            ),
            // F47: a `coverage` variable without a semicolon before the real section.
            (
                "vitest.config.ts",
                "const coverage = process.env.CI === 'true'\nexport default defineConfig({ test: { coverage: { enabled: coverage, lines: 80 } } })\n",
            ),
            // F48: a conditional, a call and a spread through a second object.
            (
                "vitest.config.ts",
                "export default { test: { coverage: { enabled: true, ...(process.env.CI ? { lines: 80 } : {}) } } };\n",
            ),
            (
                "vitest.config.ts",
                "const coverageOptions = process.env.CI ? { enabled: true, lines: 80 } : {};\nexport default { test: { coverage: coverageOptions } };\n",
            ),
            (
                "vitest.config.ts",
                "const coverageOptions = makeCoverage({ lines: 80 });\nexport default { test: { coverage: coverageOptions } };\n",
            ),
            (
                "vitest.config.ts",
                "const base = { lines: 80 };\nconst limits = { ...base };\nexport default { test: { coverage: { ...limits } } };\n",
            ),
            // F49: a typed declaration, a generic type and a multi-variable declaration.
            (
                "vitest.config.ts",
                "const coverageOptions: { enabled: boolean; lines: number } = { enabled: true, lines: 80 };\nexport default { test: { coverage: coverageOptions } };\n",
            ),
            (
                "vitest.config.ts",
                "const coverage: Record<string, unknown> = { enabled: true, lines: 80 };\nexport default { test: { coverage } };\n",
            ),
            (
                "vitest.config.ts",
                "const minimum = 80, limits = { lines: 80 };\nexport default { test: { coverage: { enabled: true, ...limits } } };\n",
            ),
            // Rule 2: a word, a case variant, a comment, a string, an import or a path.
            (
                "vitest.config.ts",
                "export default { test: { collectCoverage: true } };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { COVERAGE: false } };\n",
            ),
            (
                "vitest.config.ts",
                "// coverage\nexport default { test: {} };\n",
            ),
            (
                "vitest.config.ts",
                "/* coverage */\nexport default { test: {} };\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: {} }; // coverage\n",
            ),
            (
                "vitest.config.ts",
                "export default { test: { provider: \"coverage\" } };\n",
            ),
            (
                "vitest.config.ts",
                "import './coverage-setup';\nexport default { test: {} };\n",
            ),
            (
                "vitest.config.ts",
                "export default { resolve: { alias: { '@': './coverage' } } };\n",
            ),
            // Rule 4: a runner config that mentions coverage without a threshold refuses.
            (
                "vitest.config.ts",
                "export default { test: { coverage: { enabled: true, provider: \"v8\" } } };\n",
            ),
        ] {
            let sample = ts_fixture("vitest run", "pkg/foo.ts", &["pkg/foo.test.ts"]);
            write(sample.root.path(), path, text);
            assert_eq!(
                ts_refused(&sample, &argv(&["npm", "test"])),
                "a runner configuration mentions coverage",
                "{path}: {text}"
            );
        }
        let sample = ts_fixture("node --test", "pkg/foo.js", &["pkg/foo.test.js"]);
        write(
            sample.root.path(),
            "vite.config.mjs",
            "export default { test: { coverage: { enabled: true } } };\n",
        );
        assert_eq!(
            ts_refused(&sample, &argv(&["npm", "test"])),
            "a runner configuration mentions coverage"
        );
        // Rule 3: package.json refuses for the exact `coverageThreshold` key only.
        let sample = ts_project(
            "{\"scripts\":{\"test\":\"node --test\"},\"coverageThreshold\":{\"global\":{\"lines\":80}}}\n",
            "pkg/foo.js",
            &["pkg/foo.test.js"],
        );
        assert_eq!(
            ts_refused(&sample, &argv(&["npm", "test"])),
            "the configuration sets a coverage threshold"
        );
        // F54: configuration text that is not valid UTF-8 still counts.
        let sample = ts_fixture("vitest run", "pkg/foo.ts", &["pkg/foo.test.ts"]);
        fs::write(
            sample.root.path().join("vitest.config.ts"),
            b"// caf\xe9\nexport default { test: { coverage: { lines: 80 } } };\n",
        )
        .expect("write");
        assert_eq!(
            ts_refused(&sample, &argv(&["npm", "test"])),
            "a runner configuration mentions coverage"
        );
        for package in [
            "{\"scripts\":{\"test\":\"vitest run\"},\"dependencies\":{\"@vitest/coverage-v8\":\"1.0.0\"}}",
            "{\"scripts\":{\"test\":\"vitest run\"},\"coverage\":true,\"collectCoverage\":true}",
            "{\"scripts\":{\"test\":\"vitest run\"},\"coveragethreshold\":{\"global\":{\"lines\":80}}}",
            "{\"scripts\":{\"test\":\"vitest run\"},\"CoverageThreshold\":{\"global\":{\"lines\":80}}}",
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
        // No config, a config without `coverage`, a sibling config, a config above the
        // project root and a threshold only in an imported file all keep the guess.
        for (path, text) in [
            ("vitest.config.ts", "export default { test: {} };\n"),
            (
                "vitest.config.ts",
                "export default { test: { thresholds: { lines: 80 } } };\n",
            ),
            (
                "vitest.config.ts",
                "import limits from './limits';\nexport default { test: limits };\n",
            ),
            (
                "limits.ts",
                "export default { coverageThreshold: { global: { lines: 80 } } };\n",
            ),
            (
                "other.config.ts",
                "export default { coverageThreshold: { global: { lines: 80 } } };\n",
            ),
        ] {
            let sample = ts_fixture("vitest run", "pkg/foo.ts", &["pkg/foo.test.ts"]);
            write(sample.root.path(), path, text);
            assert!(
                matches!(
                    ts_narrow(&sample, &argv(&["npm", "test"])),
                    Narrowed::Guess(_)
                ),
                "{path}: {text}"
            );
        }
        let sibling = ts_fixture("vitest run", "pkg/foo.ts", &["pkg/foo.test.ts"]);
        write(
            sibling.root.path(),
            "other/vitest.config.ts",
            "export default { test: { coverage: {} } };\n",
        );
        assert!(
            matches!(
                ts_narrow(&sibling, &argv(&["npm", "test"])),
                Narrowed::Guess(_)
            ),
            "a sibling config must not refuse"
        );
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
        let above = tempdir().expect("tempdir");
        let root = above.path().join("root");
        write(
            &root,
            "vitest.config.ts",
            "export default { test: { coverage: {} } };\n",
        );
        write(
            &root,
            "package.json",
            "{\"scripts\":{\"test\":\"vitest run\"}}",
        );
        write(&root, "pkg/foo.ts", "export const source = 1;\n");
        write(&root, "pkg/foo.test.ts", "export {};\n");
        let cwd = root.join("pkg");
        write(
            &cwd,
            "package.json",
            "{\"scripts\":{\"test\":\"vitest run\"}}",
        );
        let source = cwd.join("foo.ts");
        assert_eq!(
            narrow(
                &root,
                &cwd,
                &source,
                Language::TypeScript,
                &argv(&["npm", "test"])
            ),
            Narrowed::Refused("a runner configuration mentions coverage".to_owned())
        );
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

    const GO_TEST_TWO: &str = "package pkg\n\nimport \"testing\"\n\nfunc TestA(t *testing.T) {}\n\nfunc TestB(t *testing.T) {}\n";
    const GO_TEST_ONE: &str = "package pkg\n\nimport \"testing\"\n\nfunc TestLt(t *testing.T) {}\n";
    const GO_SOURCE: &str = "package pkg\n\nfunc Lt(a, b int) bool {\n\treturn a < b\n}\n";

    fn go_sample(test_text: &str) -> (tempfile::TempDir, PathBuf) {
        let root = tempdir().expect("tempdir");
        let source = root.path().join("pkg/foo.go");
        fs::create_dir_all(source.parent().expect("parent")).expect("mkdir");
        fs::write(
            root.path().join("go.mod"),
            "module example.com/demo\n\ngo 1.21\n",
        )
        .expect("write");
        fs::write(&source, GO_SOURCE).expect("write");
        fs::write(root.path().join("pkg/foo_test.go"), test_text).expect("write");
        (root, source)
    }

    fn go_narrow_at(root: &Path, cwd: &Path, source: &Path, command: &Command) -> Narrowed {
        narrow(root, cwd, source, Language::Go, command)
    }

    // R84, R85, R86: foo_test.go in the folder of foo.go is the matching test, and the default
    // command gets -run for each top level Test function and keeps -count=1 once.
    #[test]
    fn mu_47_go_guessed_command() {
        let (root, source) = go_sample(GO_TEST_TWO);
        let command = argv(&["go", "test", "-count=1", "./pkg"]);
        let found = match go_narrow_at(root.path(), root.path(), &source, &command) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&["go", "test", "-count=1", "./pkg", "-run", "^(TestA|TestB)$"])
        );
        assert_eq!(found.check, TestCheck::Go);
        assert_eq!(found.test_path, PathBuf::from("pkg/foo_test.go"));
        write(root.path(), "pkg/other_test.go", GO_TEST_TWO);
        let command = Command::Shell("go test -count=1 ./pkg".to_owned());
        let found = match go_narrow_at(root.path(), root.path(), &source, &command) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            Command::Shell("go test -count=1 ./pkg -run '^(TestA|TestB)$'".to_owned())
        );
        let flat = tempdir().expect("tempdir");
        fs::write(flat.path().join("go.mod"), "module example.com/demo\n").expect("write");
        fs::write(flat.path().join("foo.go"), GO_SOURCE).expect("write");
        fs::write(flat.path().join("foo_test.go"), GO_TEST_ONE).expect("write");
        let flat_source = flat.path().join("foo.go");
        for (command, wanted) in [
            (
                argv(&["go", "test", "-count=1", "."]),
                argv(&["go", "test", "-count=1", ".", "-run", "^(TestLt)$"]),
            ),
            (
                argv(&["go", "test", "-count=1"]),
                argv(&["go", "test", "-count=1", "-run", "^(TestLt)$"]),
            ),
        ] {
            let found = match go_narrow_at(flat.path(), flat.path(), &flat_source, &command) {
                Narrowed::Guess(found) => found,
                other => panic!("{command:?}: expected a guess, got {other:?}"),
            };
            assert_eq!(found.command, wanted, "{command:?}");
            assert_eq!(found.test_path, PathBuf::from("foo_test.go"));
        }
    }

    // R85, R86: a ./... target becomes the package of the file, keeps the allowed flags, and
    // adds -count=1 when the full command has no -count=1.
    #[test]
    fn mu_47_go_glob_target() {
        let (root, source) = go_sample(GO_TEST_TWO);
        for (text, wanted) in [
            (
                "go test ./...",
                "go test ./pkg -run '^(TestA|TestB)$' -count=1",
            ),
            (
                "go test -race -failfast -tags integration -count 2 ./...",
                "go test -race -failfast -tags integration -count 2 ./pkg -run '^(TestA|TestB)$' -count=1",
            ),
            (
                "go test -tags=integration -count=1 ./...",
                "go test -tags=integration -count=1 ./pkg -run '^(TestA|TestB)$'",
            ),
        ] {
            let command = Command::Shell(text.to_owned());
            let found = match go_narrow_at(root.path(), root.path(), &source, &command) {
                Narrowed::Guess(found) => found,
                other => panic!("{text}: expected a guess, got {other:?}"),
            };
            assert_eq!(found.command, Command::Shell(wanted.to_owned()), "{text}");
        }
        let (root, source) = go_sample(GO_TEST_ONE);
        fs::rename(
            source.parent().expect("parent").join("foo_test.go"),
            root.path().join("foo_test.go"),
        )
        .expect("move test to root");
        fs::rename(&source, root.path().join("foo.go")).expect("move source to root");
        let source = root.path().join("foo.go");
        let found = match go_narrow_at(
            root.path(),
            root.path(),
            &source,
            &argv(&["go", "test", "-count=1", "./..."]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&["go", "test", "-count=1", ".", "-run", "^(TestLt)$"])
        );
        assert_eq!(found.test_path, PathBuf::from("foo_test.go"));
    }

    // R87: a file without a top level TestX(t *testing.T) function gives no guess. TestMain,
    // suite methods, lowercase names, wrong parameters, comments and indentation do not count,
    // while an unnamed *testing.T parameter and a multiline parameter list count.
    #[test]
    fn mu_47_go_no_test_function() {
        let (root, source) = go_sample(GO_TEST_ONE);
        for text in [
            "package pkg\n\nimport \"testing\"\n\nfunc TestMain(m *testing.M) {}\n",
            "package pkg\n\nimport \"testing\"\n\nfunc TestMain(t *testing.T) {}\n",
            "package pkg\n\nimport \"testing\"\n\ntype suite struct{}\n\nfunc (s *suite) TestLt(t *testing.T) {}\n",
            "package pkg\n\nimport \"testing\"\n\nfunc Testlt(t *testing.T) {}\n",
            "package pkg\n\nimport \"testing\"\n\nfunc Test(t *testing.T) {}\n",
            "package pkg\n\nimport \"testing\"\n\nfunc TestLt(t *testing.T, x int) {}\n",
            "package pkg\n\nimport \"testing\"\n\nfunc TestLt(m *testing.M) {}\n",
            "package pkg\n\nimport \"testing\"\n\n// func TestLt(t *testing.T) {}\n",
            "package pkg\n\nimport \"testing\"\n\n\tfunc TestLt(t *testing.T) {}\n",
            "xfunc TestLt(t *testing.T) {}\n",
        ] {
            fs::write(root.path().join("pkg/foo_test.go"), text).expect("write");
            let result = go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &argv(&["go", "test", "-count=1", "./pkg"]),
            );
            assert_eq!(
                result,
                Narrowed::Refused("the test file has no top level Test function".to_owned()),
                "{text:?}"
            );
        }
        for text in [
            "package pkg\n\nimport \"testing\"\n\nfunc TestLt(*testing.T) {}\n",
            "package pkg\n\nimport \"testing\"\n\nfunc TestLt(\n\tt *testing.T,\n) {}\n",
            "func TestLt(t *testing.T) {}",
        ] {
            fs::write(root.path().join("pkg/foo_test.go"), text).expect("write");
            let found = match go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &argv(&["go", "test", "-count=1", "./pkg"]),
            ) {
                Narrowed::Guess(found) => found,
                other => panic!("{text:?}: expected a guess, got {other:?}"),
            };
            assert_eq!(
                found.command,
                argv(&["go", "test", "-count=1", "./pkg", "-run", "^(TestLt)$"])
            );
        }
    }

    // R87: -run or -skip in the command refuses a guess.
    #[test]
    fn mu_47_go_run_or_skip() {
        let (root, source) = go_sample(GO_TEST_ONE);
        for command in [
            argv(&["go", "test", "-run", "TestLt", "./pkg"]),
            argv(&["go", "test", "-run=TestLt", "./pkg"]),
            argv(&["go", "test", "-skip", "TestLt", "./pkg"]),
            argv(&["go", "test", "./pkg", "-skip=TestLt"]),
            Command::Shell("go test -run=TestLt ./pkg".to_owned()),
            Command::Shell("go test -skip TestLt ./pkg".to_owned()),
        ] {
            let result = go_narrow_at(root.path(), root.path(), &source, &command);
            assert_eq!(
                result,
                Narrowed::Refused("the command has -run or -skip".to_owned()),
                "{command:?}"
            );
        }
        for command in [
            argv(&["go", "test", "--run", "TestLt", "./pkg"]),
            argv(&["go", "test", "--run=TestLt", "./pkg"]),
            argv(&["go", "test", "-test.run=TestLt", "./pkg"]),
            argv(&["go", "test", "-test.skip", "TestLt", "./pkg"]),
            argv(&["go", "test", "--skip=TestLt", "./pkg"]),
        ] {
            let result = go_narrow_at(root.path(), root.path(), &source, &command);
            assert!(
                matches!(result, Narrowed::Refused(_)),
                "{command:?}: {result:?}"
            );
        }
    }

    // R87: GOFLAGS with -run or -skip refuses a guess, and other environment values stay.
    #[test]
    fn mu_47_go_goflags() {
        let (root, source) = go_sample(GO_TEST_ONE);
        for command in [
            argv(&["GOFLAGS=-run=TestLt", "go", "test", "./pkg"]),
            argv(&["GOFLAGS=-skip TestLt", "go", "test", "./pkg"]),
            argv(&["GOFLAGS=-run TestLt", "go", "test", "./pkg"]),
            argv(&["GOFLAGS=-skip=TestLt", "go", "test", "./pkg"]),
            Command::Shell("GOFLAGS=-run=TestLt go test ./pkg".to_owned()),
        ] {
            let result = go_narrow_at(root.path(), root.path(), &source, &command);
            assert_eq!(
                result,
                Narrowed::Refused("GOFLAGS has -run or -skip".to_owned()),
                "{command:?}"
            );
        }
        for value in [
            "--run=TestLt",
            "--skip=TestLt",
            "-test.run=TestLt",
            "-test.skip=TestLt",
        ] {
            let command = Command::Argv(vec![
                format!("GOFLAGS={value}"),
                "go".to_owned(),
                "test".to_owned(),
                "./pkg".to_owned(),
            ]);
            assert_eq!(
                go_narrow_at(root.path(), root.path(), &source, &command),
                Narrowed::Refused("GOFLAGS has -run or -skip".to_owned()),
                "{value:?}"
            );
        }
        for value in ["'-run=TestLt'", "\"-run=TestLt\"", "-count=0", "-short"] {
            let command = Command::Argv(vec![
                format!("GOFLAGS={value}"),
                "go".to_owned(),
                "test".to_owned(),
                "./pkg".to_owned(),
            ]);
            let result = go_narrow_at(root.path(), root.path(), &source, &command);
            assert!(
                matches!(result, Narrowed::Refused(_)),
                "{value:?}: {result:?}"
            );
        }
        let config = tempdir().expect("tempdir");
        let goenv = config.path().join("env");
        let command_for = |env_path: &Path| {
            Command::Argv(vec![
                format!("GOENV={}", env_path.display()),
                "go".to_owned(),
                "test".to_owned(),
                "./pkg".to_owned(),
            ])
        };
        fs::write(&goenv, "GOFLAGS=-run=TestLt\n").expect("write");
        let command = command_for(&goenv);
        assert_eq!(
            go_narrow_at(root.path(), root.path(), &source, &command),
            Narrowed::Refused("GOFLAGS has -run or -skip".to_owned())
        );
        fs::write(&goenv, "GOFLAGS='-run=TestLt'\n").expect("write");
        let result = go_narrow_at(root.path(), root.path(), &source, &command_for(&goenv));
        assert!(matches!(result, Narrowed::Refused(_)), "{result:?}");
        fs::write(&goenv, "GOFLAGS=-race\n").expect("write");
        let command = command_for(&goenv);
        let found = match go_narrow_at(root.path(), root.path(), &source, &command) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        let Command::Argv(mut wanted) = command.clone() else {
            unreachable!()
        };
        wanted.extend([
            "-run".to_owned(),
            "^(TestLt)$".to_owned(),
            "-count=1".to_owned(),
        ]);
        assert_eq!(found.command, Command::Argv(wanted));
        let found = match go_narrow_at(
            root.path(),
            root.path(),
            &source,
            &argv(&["GOFLAGS=-race", "go", "test", "./pkg"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&[
                "GOFLAGS=-race",
                "go",
                "test",
                "./pkg",
                "-run",
                "^(TestLt)$",
                "-count=1"
            ])
        );
        for value in [
            "-mod=mod",
            "-mod=vendor",
            "-trimpath",
            "-buildvcs=false",
            "-v",
        ] {
            let flag = format!("GOFLAGS={value}");
            let command = argv(&[flag.as_str(), "go", "test", "./pkg"]);
            let found = match go_narrow_at(root.path(), root.path(), &source, &command) {
                Narrowed::Guess(found) => found,
                other => panic!("{value:?}: expected a guess, got {other:?}"),
            };
            assert_eq!(
                found.command,
                argv(&[
                    flag.as_str(),
                    "go",
                    "test",
                    "./pkg",
                    "-run",
                    "^(TestLt)$",
                    "-count=1"
                ]),
                "{value:?}"
            );
        }
        let found = match go_narrow_at(
            root.path(),
            root.path(),
            &source,
            &argv(&["OTHER=-run=x", "go", "test", "./pkg"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&[
                "OTHER=-run=x",
                "go",
                "test",
                "./pkg",
                "-run",
                "^(TestLt)$",
                "-count=1"
            ])
        );
        for (value, refused) in [
            ("", false),
            ("-race", false),
            ("-failfast", false),
            ("-tags=integration", false),
            ("-tags=", true),
            ("-tags=-x", true),
            ("-tags", true),
            ("-count=2", false),
            ("-count=0", true),
            ("-count", true),
            ("-count=-1", true),
            ("-count=x", true),
            ("-mod=mod", false),
            ("-mod=vendor", false),
            ("-trimpath", false),
            ("-buildvcs=false", false),
            ("-v", false),
            ("-json", false),
            ("-tags integration", true),
            ("integration", true),
            ("-", true),
            ("--", true),
            ("-mod='mod'", true),
            ("-run", true),
            ("-run=TestLt", true),
            ("--run=TestLt", true),
            ("-test.run=TestLt", true),
            ("'-run=TestLt'", true),
            ("-skip", true),
            ("-skip=TestLt", true),
            ("--skip=TestLt", true),
            ("-test.skip=TestLt", true),
            ("-short", true),
            ("-list=.", true),
            ("-test.list=TestLt", true),
            ("-bench=.", true),
            ("-fuzz=FuzzX", true),
            ("-shuffle=on", true),
            ("-args", true),
            ("-c", true),
            ("-n", true),
        ] {
            assert_eq!(
                golang::goflags_refusal_reason(value).is_some(),
                refused,
                "{value:?}"
            );
        }
        let env_words = |words: &[&str]| -> Vec<String> {
            words.iter().map(|word| (*word).to_owned()).collect()
        };
        assert!(golang::goenv_files(&env_words(&["GOENV=off"])).is_empty());
        assert_eq!(
            golang::goenv_files(&env_words(&["GOENV=/tmp/x"])),
            vec![PathBuf::from("/tmp/x")]
        );
        assert!(
            golang::goenv_files(&env_words(&["GOENV=", "HOME=", "XDG_CONFIG_HOME="])).is_empty()
        );
        let home_paths =
            golang::goenv_files(&env_words(&["GOENV=", "HOME=/home/x", "XDG_CONFIG_HOME="]));
        assert!(
            home_paths.contains(&PathBuf::from("/home/x/Library/Application Support/go/env")),
            "{home_paths:?}"
        );
        assert!(
            home_paths.contains(&PathBuf::from("/home/x/.config/go/env")),
            "{home_paths:?}"
        );
        assert_eq!(
            golang::goenv_files(&env_words(&["GOENV=", "HOME=", "XDG_CONFIG_HOME=/cfg"])),
            vec![PathBuf::from("/cfg/go/env")]
        );
        let home = tempdir().expect("tempdir");
        let home_word = format!("HOME={}", home.path().display());
        let default_command = |extra: &[&str]| {
            let mut words = vec![home_word.clone()];
            words.extend(extra.iter().map(|word| (*word).to_owned()));
            words.extend(["go".to_owned(), "test".to_owned(), "./pkg".to_owned()]);
            Command::Argv(words)
        };
        let mac_env = home.path().join("Library/Application Support/go/env");
        fs::create_dir_all(mac_env.parent().expect("parent")).expect("mkdir");
        fs::write(&mac_env, "GOPROXY=off\nGOFLAGS=-run=TestLt\n").expect("write");
        assert_eq!(
            go_narrow_at(root.path(), root.path(), &source, &default_command(&[])),
            Narrowed::Refused("GOFLAGS has -run or -skip".to_owned())
        );
        fs::remove_file(&mac_env).expect("remove");
        let config_env = home.path().join(".config/go/env");
        fs::create_dir_all(config_env.parent().expect("parent")).expect("mkdir");
        fs::write(&config_env, "GOFLAGS=-run=TestLt\n").expect("write");
        assert_eq!(
            go_narrow_at(root.path(), root.path(), &source, &default_command(&[])),
            Narrowed::Refused("GOFLAGS has -run or -skip".to_owned())
        );
        fs::write(&config_env, "GOFLAGS=\n").expect("write");
        assert!(matches!(
            go_narrow_at(root.path(), root.path(), &source, &default_command(&[])),
            Narrowed::Guess(_)
        ));
        fs::write(&config_env, "GOFLAGS=-run=TestLt\n").expect("write");
        assert!(matches!(
            go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &default_command(&["GOENV=off"])
            ),
            Narrowed::Guess(_)
        ));
        assert_eq!(
            go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &default_command(&["GOENV="])
            ),
            Narrowed::Refused("GOFLAGS has -run or -skip".to_owned())
        );
        for value in ["pkg/env", "~/goenv", "./env", "../goenv"] {
            let command = Command::Argv(vec![
                format!("GOENV={value}"),
                "go".to_owned(),
                "test".to_owned(),
                "./pkg".to_owned(),
            ]);
            assert_eq!(
                go_narrow_at(root.path(), root.path(), &source, &command),
                Narrowed::Refused("the Go environment file path is not absolute".to_owned()),
                "{value:?}"
            );
        }
        let shell_tilde = Command::Shell("GOENV=~/goenv go test ./pkg".to_owned());
        assert_eq!(
            go_narrow_at(root.path(), root.path(), &source, &shell_tilde),
            Narrowed::Refused("the Go environment file path is not absolute".to_owned())
        );
        for env_words in [
            vec!["GOENV=", "HOME=~/home"],
            vec!["GOENV=", "HOME=home"],
            vec!["GOENV=", "HOME=", "XDG_CONFIG_HOME=~/cfg"],
            vec!["GOENV=", "HOME=/home/x", "XDG_CONFIG_HOME=relcfg"],
        ] {
            let mut words: Vec<String> = env_words.iter().map(|word| (*word).to_owned()).collect();
            words.extend(["go".to_owned(), "test".to_owned(), "./pkg".to_owned()]);
            let command = Command::Argv(words);
            assert_eq!(
                go_narrow_at(root.path(), root.path(), &source, &command),
                Narrowed::Refused("the Go environment file path is not absolute".to_owned()),
                "{env_words:?}"
            );
        }
        let xdg = tempdir().expect("tempdir");
        let xdg_env = xdg.path().join("go/env");
        fs::create_dir_all(xdg_env.parent().expect("parent")).expect("mkdir");
        fs::write(&xdg_env, "GOFLAGS=-run=TestLt\n").expect("write");
        let command = Command::Argv(vec![
            format!("HOME={}", xdg.path().join("empty").display()),
            format!("XDG_CONFIG_HOME={}", xdg.path().display()),
            "go".to_owned(),
            "test".to_owned(),
            "./pkg".to_owned(),
        ]);
        assert_eq!(
            go_narrow_at(root.path(), root.path(), &source, &command),
            Narrowed::Refused("GOFLAGS has -run or -skip".to_owned())
        );
    }

    // R87: a ./... target whose package has a folder that starts with _ or . gives no guess,
    // while a direct package target and a normal folder keep the guess.
    #[test]
    fn mu_47_go_underscore_folder() {
        let root = tempdir().expect("tempdir");
        fs::write(root.path().join("go.mod"), "module example.com/demo\n").expect("write");
        for folder in ["_hidden", ".hidden", "testdata", "vendor", "normal"] {
            let folder_path = root.path().join("pkg").join(folder);
            fs::create_dir_all(&folder_path).expect("mkdir");
            fs::write(folder_path.join("foo.go"), GO_SOURCE).expect("write");
            fs::write(folder_path.join("foo_test.go"), GO_TEST_ONE).expect("write");
        }
        for folder in ["_hidden", ".hidden", "testdata", "vendor"] {
            let file = root.path().join("pkg").join(folder).join("foo.go");
            assert_eq!(
                go_narrow_at(root.path(), root.path(), &file, &command_glob()),
                Narrowed::Refused("a folder of the package is left out by ./...".to_owned()),
                "{folder:?}"
            );
            let target = format!("./pkg/{folder}");
            let direct = go_narrow_at(
                root.path(),
                root.path(),
                &file,
                &argv(&["go", "test", "-count=1", target.as_str()]),
            );
            assert!(
                matches!(direct, Narrowed::Guess(_)),
                "{folder:?}: {direct:?}"
            );
        }
        let normal = root.path().join("pkg/normal/foo.go");
        let found = match go_narrow_at(root.path(), root.path(), &normal, &command_glob()) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            Command::Shell("go test ./pkg/normal -run '^(TestLt)$' -count=1".to_owned())
        );
        for (text, wanted) in [
            ("module example.com/demo\n", false),
            ("module example.com/demo\n\nignore ./pkg/secret\n", true),
            ("module example.com/demo\n\nignore\t./pkg\n", true),
            ("module example.com/demo\n\nignore(\"./pkg\")\n", true),
            ("module example.com/demo\n\nignore\n", true),
            (
                "module example.com/demo\n\nrequire (\n\tignore v1.0.0\n)\n",
                false,
            ),
            ("module example.com/demo\n\n// ignore ./pkg\n", false),
            (
                "module example.com/demo\n\nignore ./pkg\nrequire (\n\tignore v1.0.0\n)\n",
                true,
            ),
            (
                "module example.com/demo\n\nrequire (\n\tignore v1.0.0\n)\n\nignore ./pkg\n",
                true,
            ),
        ] {
            assert_eq!(golang::go_mod_text_has_ignore(text), wanted, "{text:?}");
        }
        let bad = tempdir().expect("tempdir");
        fs::write(bad.path().join("go.mod"), [0xffu8]).expect("write");
        let bad_folder = bad.path().join("pkg");
        fs::create_dir_all(&bad_folder).expect("mkdir");
        fs::write(bad_folder.join("foo.go"), GO_SOURCE).expect("write");
        fs::write(bad_folder.join("foo_test.go"), GO_TEST_ONE).expect("write");
        assert_eq!(
            go_narrow_at(
                bad.path(),
                bad.path(),
                &bad_folder.join("foo.go"),
                &command_glob()
            ),
            Narrowed::Refused("the module file cannot be read".to_owned())
        );
        let ignored = tempdir().expect("tempdir");
        fs::write(
            ignored.path().join("go.mod"),
            "module example.com/demo\n\ngo 1.21\n\nignore ./pkg/secret\n",
        )
        .expect("write");
        for folder in ["secret", "normal"] {
            let folder_path = ignored.path().join("pkg").join(folder);
            fs::create_dir_all(&folder_path).expect("mkdir");
            fs::write(folder_path.join("foo.go"), GO_SOURCE).expect("write");
            fs::write(folder_path.join("foo_test.go"), GO_TEST_ONE).expect("write");
            let file = folder_path.join("foo.go");
            assert_eq!(
                go_narrow_at(ignored.path(), ignored.path(), &file, &command_glob()),
                Narrowed::Refused("the module file has an ignore directive".to_owned()),
                "{folder:?}"
            );
            let target = format!("./pkg/{folder}");
            let direct = go_narrow_at(
                ignored.path(),
                ignored.path(),
                &file,
                &argv(&["go", "test", "-count=1", target.as_str()]),
            );
            assert!(
                matches!(direct, Narrowed::Guess(_)),
                "{folder:?}: {direct:?}"
            );
        }
    }

    fn command_glob() -> Command {
        Command::Shell("go test ./...".to_owned())
    }

    // R86: refused command forms make no guess, and every allowed flag is accepted.
    #[test]
    fn mu_47_go_refused_form() {
        let (root, source) = go_sample(GO_TEST_ONE);
        for command in [
            argv(&["cargo", "test"]),
            argv(&["go"]),
            argv(&["go", "testx"]),
            argv(&["go", "run", "./pkg"]),
            argv(&["go", "test", "--"]),
            argv(&["go", "test", "-v"]),
            argv(&["go", "test", "-race=true"]),
            argv(&["go", "test", "--race"]),
            argv(&["go", "test", "-cover"]),
            argv(&["go", "test", "-count", "./pkg"]),
            argv(&["go", "test", "-count=", "./pkg"]),
            argv(&["go", "test", "-count", "x", "./pkg"]),
            argv(&["go", "test", "-count", "-1", "./pkg"]),
            argv(&["go", "test", "-count=0", "./pkg"]),
            argv(&["go", "test", "-count", "0", "./pkg"]),
            argv(&["go", "test", "-count=00", "./pkg"]),
            argv(&["go", "test", "-countx"]),
            argv(&["go", "test", "-tags", "./pkg"]),
            argv(&["go", "test", "-tags=", "./pkg"]),
            argv(&["go", "test", "-tags", "-x", "./pkg"]),
            argv(&["go", "test", "-tagsx=foo"]),
            argv(&["go", "test", "./other"]),
            argv(&["go", "test", "pkg"]),
            argv(&["go", "test", "./pkg/../pkg"]),
            argv(&["go", "test", "./"]),
            argv(&["go", "test", "."]),
            argv(&["go", "test", "./pkg", "./pkg"]),
        ] {
            let result = go_narrow_at(root.path(), root.path(), &source, &command);
            assert!(
                matches!(result, Narrowed::Refused(_)),
                "{command:?}: {result:?}"
            );
        }
        for name in ["TestLt'q", "TestLt;id", "TestLt x"] {
            let text =
                format!("package pkg\n\nimport \"testing\"\n\nfunc {name}(t *testing.T) {{}}\n");
            fs::write(root.path().join("pkg/foo_test.go"), text).expect("write");
            let result = go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &argv(&["go", "test", "-count=1", "./pkg"]),
            );
            assert_eq!(
                result,
                Narrowed::Refused("the test name is not safe in a command".to_owned()),
                "{name:?}"
            );
        }
        fs::write(root.path().join("pkg/foo_test.go"), GO_TEST_ONE).expect("write");
        for folder in ["a;id", "a b"] {
            let unsafe_root = tempdir().expect("tempdir");
            fs::write(
                unsafe_root.path().join("go.mod"),
                "module example.com/demo\n",
            )
            .expect("write");
            let folder_path = unsafe_root.path().join("pkg").join(folder);
            fs::create_dir_all(&folder_path).expect("mkdir");
            fs::write(folder_path.join("foo.go"), GO_SOURCE).expect("write");
            fs::write(folder_path.join("foo_test.go"), GO_TEST_ONE).expect("write");
            let file = folder_path.join("foo.go");
            assert_eq!(
                go_narrow_at(
                    unsafe_root.path(),
                    unsafe_root.path(),
                    &file,
                    &command_glob()
                ),
                Narrowed::Refused("the package path is not safe in a command".to_owned()),
                "{folder:?}"
            );
        }
        let root_project = tempdir().expect("tempdir");
        fs::write(
            root_project.path().join("go.mod"),
            "module example.com/demo\n",
        )
        .expect("write");
        fs::write(root_project.path().join("foo.go"), GO_SOURCE).expect("write");
        fs::write(root_project.path().join("foo_test.go"), GO_TEST_ONE).expect("write");
        let root_source = root_project.path().join("foo.go");
        assert_eq!(
            go_narrow_at(
                root_project.path(),
                root_project.path(),
                &root_source,
                &argv(&["go", "test", "./"])
            ),
            Narrowed::Refused("the test target ./ is not allowed".to_owned())
        );
        for text in [
            "go test && true",
            "go test | cat",
            "go test 'x'",
            "go test \"x\"",
        ] {
            let command = Command::Shell(text.to_owned());
            let result = go_narrow_at(root.path(), root.path(), &source, &command);
            assert!(matches!(result, Narrowed::Refused(_)), "{text}: {result:?}");
        }
        let multiple = argv(&[
            "go",
            "test",
            "-count=2",
            "-race",
            "-failfast",
            "-tags",
            "integration",
            "./pkg",
        ]);
        let found = match go_narrow_at(root.path(), root.path(), &source, &multiple) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&[
                "go",
                "test",
                "-count=2",
                "-race",
                "-failfast",
                "-tags",
                "integration",
                "./pkg",
                "-run",
                "^(TestLt)$",
                "-count=1"
            ])
        );
        let found = match go_narrow_at(
            root.path(),
            root.path(),
            &source,
            &argv(&["go", "test", "-race", "./pkg"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&[
                "go",
                "test",
                "-race",
                "./pkg",
                "-run",
                "^(TestLt)$",
                "-count=1"
            ])
        );
    }

    // R87, R88: the output check accepts a package line without [no tests to run], and reads
    // [no tests to run], [no test files] and other output as no test.
    #[test]
    fn mu_47_go_check_output() {
        for (text, wanted) in [
            ("ok  \texample.com/demo/pkg\t0.002s\n", CheckResult::Ran),
            ("ok\texample.com/demo/pkg\t0.002s\n", CheckResult::Ran),
            ("FAIL\texample.com/demo/pkg\t0.01s\n", CheckResult::Ran),
            (
                "ok  \texample.com/demo/pkg\t0.166s [no tests to run]\n",
                CheckResult::NoTest,
            ),
            (
                "?   \texample.com/demo/pkg\t[no test files]\n",
                CheckResult::NoTest,
            ),
            (
                "ok  \texample.com/demo/pkg\t0.166s [no tests to run]\nok  \texample.com/demo/other\t0.01s\n",
                CheckResult::Ran,
            ),
            (
                "?   \texample.com/demo/empty\t[no test files]\nok  \texample.com/demo/pkg\t0.01s\n",
                CheckResult::Ran,
            ),
            (
                "=== RUN   TestLt\n--- PASS: TestLt (0.00s)\nPASS\n",
                CheckResult::NoTest,
            ),
            ("okay thing\n", CheckResult::NoTest),
            ("nothing here\n", CheckResult::NoTest),
            ("", CheckResult::NoTest),
        ] {
            assert_eq!(check_output(TestCheck::Go, text), wanted, "{text:?}");
        }
    }

    // R84: no matching test, a symlinked test, a directory named like the test, a test in
    // another folder, a source outside the command folder and a missing module make no guess.
    #[test]
    fn mu_47_go_no_match_and_module_checks() {
        let (root, source) = go_sample(GO_TEST_ONE);
        fs::remove_file(root.path().join("pkg/foo_test.go")).expect("remove test");
        assert_eq!(
            go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &argv(&["go", "test", "-count=1", "./pkg"])
            ),
            Narrowed::NoMatch
        );
        write(root.path(), "foo_test.go", GO_TEST_ONE);
        assert_eq!(
            go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &argv(&["go", "test", "-count=1", "./pkg"])
            ),
            Narrowed::NoMatch
        );
        fs::create_dir_all(root.path().join("pkg/foo_test.go")).expect("mkdir");
        assert_eq!(
            go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &argv(&["go", "test", "-count=1", "./pkg"])
            ),
            Narrowed::NoMatch
        );
        fs::remove_dir(root.path().join("pkg/foo_test.go")).expect("rmdir");
        write(root.path(), "real_test.go", GO_TEST_ONE);
        std::os::unix::fs::symlink(
            root.path().join("real_test.go"),
            root.path().join("pkg/foo_test.go"),
        )
        .expect("link");
        assert_eq!(
            go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &argv(&["go", "test", "-count=1", "./pkg"])
            ),
            Narrowed::NoMatch
        );
        fs::remove_file(root.path().join("pkg/foo_test.go")).expect("remove link");
        write(root.path(), "pkg/foo_test.go", GO_TEST_ONE);
        assert_eq!(
            go_narrow_at(
                root.path(),
                root.path(),
                &source,
                &argv(&["go", "test", "-count=1"])
            ),
            Narrowed::Refused(
                "the package of the file is not in the folder of the command".to_owned()
            )
        );
        let cwd = root.path().join("pkg");
        assert_eq!(
            go_narrow_at(root.path(), &cwd, &source, &command_glob()),
            Narrowed::Refused(
                "the module of the file is not in the folder of the command".to_owned()
            )
        );
        fs::remove_file(root.path().join("go.mod")).expect("remove go.mod");
        assert_eq!(
            go_narrow_at(root.path(), root.path(), &source, &command_glob()),
            Narrowed::Refused(
                "the module of the file is not in the folder of the command".to_owned()
            )
        );
        let outside = tempdir().expect("tempdir");
        assert_eq!(
            go_narrow_at(
                outside.path(),
                outside.path(),
                &source,
                &argv(&["go", "test", "-count=1", "./pkg"])
            ),
            Narrowed::NoMatch
        );
    }

    const SPEC_DEPS: &str =
        "{:aliases {:spec {:extra-deps {speclj/speclj {}} :main-opts [\"-m\" \"speclj.main\"]}}}";
    const TEST_DEPS: &str = "{:aliases {:test {:extra-deps {io.github.cognitect-labs/test-runner {}} :main-opts [\"-m\" \"cognitect.test-runner\"]}}}";
    const CLJ_SOURCE: &str = "(ns a.foo)\n(defn lt [a b] (< a b))\n";

    struct CljSample {
        root: tempfile::TempDir,
        source: PathBuf,
    }

    fn clj_sample(deps: &str) -> CljSample {
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", deps);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
        write(root.path(), "test/a/foo_test.clj", "(ns a.foo-test)\n");
        let source = root.path().join("src/a/foo.clj");
        CljSample { root, source }
    }

    fn clj_narrow(sample: &CljSample, command: &Command) -> Narrowed {
        narrow(
            sample.root.path(),
            sample.root.path(),
            &sample.source,
            Language::Clojure,
            command,
        )
    }

    // R102, R103, R104: clj -M:spec finds foo_spec.clj below spec/ in the namespace path, and
    // the guess adds the path and keeps the allowed words, the environment and the tag filter.
    #[test]
    fn mu_47_clojure_speclj_command() {
        let sample = clj_sample(SPEC_DEPS);
        let full = argv(&["clj", "-M:spec", "--tag", "~no-mutate"]);
        let found = match clj_narrow(&sample, &full) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&[
                "clj",
                "-M:spec",
                "--tag",
                "~no-mutate",
                "spec/a/foo_spec.clj"
            ])
        );
        assert_eq!(found.check, TestCheck::Speclj);
        assert_eq!(found.test_path, PathBuf::from("spec/a/foo_spec.clj"));
        assert_eq!(found.surefire, None);
        let bare = argv(&["clj", "-M:spec"]);
        let found = match clj_narrow(&sample, &bare) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&["clj", "-M:spec", "spec/a/foo_spec.clj"])
        );
        let shell = Command::Shell("FOO=1 clj -M:spec --tag ~no-mutate".to_owned());
        let found = match clj_narrow(&sample, &shell) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            Command::Shell("FOO=1 clj -M:spec --tag ~no-mutate spec/a/foo_spec.clj".to_owned())
        );
        for deps in [
            "{:aliases {:spec {:main-opts [\"-m\" \"speclj.main\" \"-c\"]}}}",
            "{:aliases {:spec {:main-opts [\"-m\" \"speclj.main\" \"-C\"]}}}",
            "{:aliases {:spec {:main-opts [\"-m\" \"speclj.main\" \"-c\" \"-C\"]}}}",
        ] {
            let sample = clj_sample(deps);
            assert!(
                matches!(clj_narrow(&sample, &bare), Narrowed::Guess(_)),
                "{deps}"
            );
        }
    }

    // R102, R103, R104: clj -M:test finds foo_test.clj below test/ and adds the namespace.
    #[test]
    fn mu_47_clojure_cognitect_command() {
        let sample = clj_sample(TEST_DEPS);
        let full = argv(&["clj", "-M:test"]);
        let found = match clj_narrow(&sample, &full) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(found.command, argv(&["clj", "-M:test", "-n", "a.foo-test"]));
        assert_eq!(found.check, TestCheck::Cognitect);
        assert_eq!(found.test_path, PathBuf::from("test/a/foo_test.clj"));
        let shell = Command::Shell("BAR=2 clj -M:test".to_owned());
        let found = match clj_narrow(&sample, &shell) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            Command::Shell("BAR=2 clj -M:test -n a.foo-test".to_owned())
        );
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", TEST_DEPS);
        write(root.path(), "src/my_app/my_file.clj", CLJ_SOURCE);
        write(
            root.path(),
            "test/my_app/my_file_test.clj",
            "(ns my-app.my-file-test)\n",
        );
        let source = root.path().join("src/my_app/my_file.clj");
        let sample = CljSample { root, source };
        let found = match clj_narrow(&sample, &full) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&["clj", "-M:test", "-n", "my-app.my-file-test"])
        );
    }

    // R102: bb test and bb spec run a project task, so they make no guess.
    #[test]
    fn mu_47_clojure_bb_task_no_guess() {
        let sample = clj_sample(TEST_DEPS);
        for command in [
            argv(&["bb", "test"]),
            argv(&["bb", "spec", "--tag", "~no-mutate"]),
            Command::Shell("bb test".to_owned()),
        ] {
            assert_eq!(
                clj_narrow(&sample, &command),
                Narrowed::Refused("the test command is not clj -M:spec or clj -M:test".to_owned()),
                "{command:?}"
            );
        }
        let root = tempdir().expect("tempdir");
        write(root.path(), "bb.edn", "{:tasks {test {}}}");
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
        let source = root.path().join("src/a/foo.clj");
        let sample = CljSample { root, source };
        assert!(matches!(
            clj_narrow(&sample, &argv(&["bb", "spec"])),
            Narrowed::Refused(_)
        ));
    }

    // R105: another :main-opts value of the alias, a missing deps.edn, or a missing alias makes
    // no guess for either runner.
    #[test]
    fn mu_47_clojure_other_main_opts_no_guess() {
        for (deps, runner, reason) in [
            (
                "{:aliases {:spec {:main-opts [\"-m\" \"other.main\"]}}}",
                "spec",
                "the :spec alias :main-opts is not -m speclj.main",
            ),
            (
                "{:aliases {:spec {:main-opts [\"-m\" \"speclj.main\" \"--tag\" \"x\"]}}}",
                "spec",
                "the :spec alias :main-opts is not -m speclj.main",
            ),
            (
                "{:aliases {:spec {}}}",
                "spec",
                "the :spec alias :main-opts is not -m speclj.main",
            ),
            (
                "{:aliases {:test {:main-opts [\"-m\" \"other.runner\"]}}}",
                "test",
                "the :test alias :main-opts is not -m cognitect.test-runner",
            ),
            (
                "{:aliases {:test {:main-opts [\"-m\" \"cognitect.test-runner\" \"-n\" \"a\"]}}}",
                "test",
                "the :test alias :main-opts is not -m cognitect.test-runner",
            ),
            (
                "{:aliases {:other {}}}",
                "test",
                "the :test alias :main-opts is not -m cognitect.test-runner",
            ),
        ] {
            let sample = clj_sample(deps);
            let command = match runner {
                "spec" => argv(&["clj", "-M:spec"]),
                _ => argv(&["clj", "-M:test"]),
            };
            assert_eq!(
                clj_narrow(&sample, &command),
                Narrowed::Refused(reason.to_owned()),
                "{deps}"
            );
        }
        let sample = clj_sample(SPEC_DEPS);
        fs::remove_file(sample.root.path().join("deps.edn")).expect("remove deps.edn");
        assert_eq!(
            clj_narrow(&sample, &argv(&["clj", "-M:spec"])),
            Narrowed::Refused("the deps.edn file cannot be read".to_owned())
        );
        fs::write(sample.root.path().join("deps.edn"), "{:aliases :broken").expect("write");
        assert_eq!(
            clj_narrow(&sample, &argv(&["clj", "-M:spec"])),
            Narrowed::Refused("the deps.edn file cannot be read".to_owned())
        );
        let broken = clj_sample("{:aliases {:test {:main-opts [\"-m\" :keyword.runner]}}}");
        assert_eq!(
            clj_narrow(&broken, &argv(&["clj", "-M:test"])),
            Narrowed::Refused(
                "the :test alias :main-opts is not -m cognitect.test-runner".to_owned()
            )
        );
    }

    // R102: refused command forms, flags, filters, safe names and missing tests make no guess.
    #[test]
    fn mu_47_clojure_refused_form() {
        let sample = clj_sample(SPEC_DEPS);
        for command in [
            argv(&["clj"]),
            argv(&["clj", "-M:other"]),
            argv(&["clj", "-A:spec"]),
            argv(&["clojure", "-M:spec"]),
            argv(&["clj", "-M:spec", "--"]),
            argv(&["clj", "-M:spec", "-v"]),
            argv(&["clj", "-M:spec", "-c"]),
            argv(&["clj", "-M:spec", "-C"]),
            argv(&["clj", "-M:spec", "--tag=~no-mutate"]),
            argv(&["clj", "-M:spec", "-f", "documentation"]),
            argv(&["clj", "-M:spec", "--tag"]),
            argv(&["clj", "-M:spec", "--tag", "slow"]),
            argv(&["clj", "-M:spec", "spec/a/other_spec.clj"]),
            argv(&[
                "clj",
                "-M:spec",
                "spec/a/foo_spec.clj",
                "--tag",
                "~no-mutate",
            ]),
            Command::Shell("clj -M:spec && true".to_owned()),
            Command::Shell("clj -M:test | cat".to_owned()),
            Command::Shell("clj -M:spec 'x'".to_owned()),
            Command::Shell("clj -M:spec \"x\"".to_owned()),
        ] {
            let result = clj_narrow(&sample, &command);
            assert!(
                matches!(result, Narrowed::Refused(_)),
                "{command:?}: {result:?}"
            );
        }
        assert_eq!(
            clj_narrow(&sample, &argv(&["clj", "-M:spec", "--"])),
            Narrowed::Refused("`--` is not allowed".to_owned())
        );
        assert_eq!(
            clj_narrow(&sample, &argv(&["clj", "-M:spec", "-v"])),
            Narrowed::Refused("the flag -v is not allowed".to_owned())
        );
        assert_eq!(
            clj_narrow(&sample, &argv(&["clj", "-M:spec", "extra"])),
            Narrowed::Refused("the test filter extra is not allowed".to_owned())
        );
        let test_sample = clj_sample(TEST_DEPS);
        for command in [
            argv(&["clj", "-M:test", "-n", "a.foo-test"]),
            argv(&["clj", "-M:test", "-r", ".*"]),
            argv(&["clj", "-M:test", "extra"]),
            argv(&["clj", "-M:test", "--"]),
        ] {
            let result = clj_narrow(&test_sample, &command);
            assert!(
                matches!(result, Narrowed::Refused(_)),
                "{command:?}: {result:?}"
            );
        }
        for (relative, source) in [
            ("src/a;id/foo.clj", "src/a;id/foo.clj"),
            ("src/a b/foo.clj", "src/a b/foo.clj"),
        ] {
            let root = tempdir().expect("tempdir");
            write(root.path(), "deps.edn", SPEC_DEPS);
            write(root.path(), relative, CLJ_SOURCE);
            let spec = relative
                .replace("src/", "spec/")
                .replace(".clj", "_spec.clj");
            write(root.path(), &spec, "(ns a.foo-spec)\n");
            let source = root.path().join(source);
            let sample = CljSample { root, source };
            assert_eq!(
                clj_narrow(&sample, &argv(&["clj", "-M:spec"])),
                Narrowed::Refused("the matching test is not safe in a command".to_owned()),
                "{relative}"
            );
        }
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "src/a/foo2.clj", CLJ_SOURCE);
        let source = root.path().join("src/a/foo.clj");
        let empty = CljSample { root, source };
        assert_eq!(
            clj_narrow(&empty, &argv(&["clj", "-M:spec"])),
            Narrowed::NoMatch
        );
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "real_spec.clj", "(ns a.foo-spec)\n");
        fs::create_dir_all(root.path().join("spec/a")).expect("mkdir");
        std::os::unix::fs::symlink(
            root.path().join("real_spec.clj"),
            root.path().join("spec/a/foo_spec.clj"),
        )
        .expect("link");
        let source = root.path().join("src/a/foo.clj");
        let linked = CljSample { root, source };
        assert_eq!(
            clj_narrow(&linked, &argv(&["clj", "-M:spec"])),
            Narrowed::NoMatch
        );
        for marker in ["focus-it", "focus-describe", "focus-context"] {
            let root = tempdir().expect("tempdir");
            write(root.path(), "deps.edn", SPEC_DEPS);
            write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
            write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
            write(
                root.path(),
                "spec/a/other_spec.clj",
                &format!("(ns a.other-spec)\n({marker} \"focused\")\n"),
            );
            let source = root.path().join("src/a/foo.clj");
            let sample = CljSample { root, source };
            assert_eq!(
                clj_narrow(&sample, &argv(&["clj", "-M:spec"])),
                Narrowed::Refused("a spec file below spec/ holds a focus marker".to_owned()),
                "{marker}"
            );
        }
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
        write(
            root.path(),
            "spec/a/other_spec.cljc",
            "(ns a.other-spec)\n(focus-it \"focused\")\n",
        );
        let source = root.path().join("src/a/foo.clj");
        let sample = CljSample { root, source };
        assert_eq!(
            clj_narrow(&sample, &argv(&["clj", "-M:spec"])),
            Narrowed::Refused("a spec file below spec/ holds a focus marker".to_owned()),
            "cljc"
        );
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
        write(
            root.path(),
            "real_spec.clj",
            "(ns a.other-spec)\n(focus-it \"focused\")\n",
        );
        std::os::unix::fs::symlink(
            root.path().join("real_spec.clj"),
            root.path().join("spec/a/other_spec.clj"),
        )
        .expect("link");
        let source = root.path().join("src/a/foo.clj");
        let sample = CljSample { root, source };
        assert_eq!(
            clj_narrow(&sample, &argv(&["clj", "-M:spec"])),
            Narrowed::Refused("a spec file below spec/ holds a focus marker".to_owned()),
            "linked spec file"
        );
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
        write(
            root.path(),
            "linked/a/other_spec.clj",
            "(ns a.other-spec)\n(focus-it \"focused\")\n",
        );
        std::os::unix::fs::symlink(root.path().join("linked"), root.path().join("spec/linked"))
            .expect("link");
        let source = root.path().join("src/a/foo.clj");
        let sample = CljSample { root, source };
        assert_eq!(
            clj_narrow(&sample, &argv(&["clj", "-M:spec"])),
            Narrowed::Refused("a spec file below spec/ holds a focus marker".to_owned()),
            "linked spec folder"
        );
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
        write(
            root.path(),
            "spec/a/notes.txt",
            "(focus-it \"not a Clojure file\")\n",
        );
        let source = root.path().join("src/a/foo.clj");
        let sample = CljSample { root, source };
        let result = clj_narrow(&sample, &argv(&["clj", "-M:spec"]));
        assert!(
            matches!(result, Narrowed::Guess(_)),
            "non-Clojure spec file: {result:?}"
        );
    }

    // R103: the matching test is only below `spec/` or `test/` of the command folder, and the
    // command path is relative to that folder; a test in a module subfolder and a source
    // outside the command folder give no match. The output check knows both runners.
    #[test]
    fn mu_47_clojure_subfolder() {
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        let source = "module/src/a/foo.clj";
        write(root.path(), source, CLJ_SOURCE);
        write(
            root.path(),
            "module/spec/a/foo_spec.clj",
            "(ns a.foo-spec)\n",
        );
        let source = root.path().join(source);
        assert_eq!(
            narrow(
                root.path(),
                root.path(),
                &source,
                Language::Clojure,
                &argv(&["clj", "-M:spec"])
            ),
            Narrowed::NoMatch
        );
        write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
        let found = match narrow(
            root.path(),
            root.path(),
            &source,
            Language::Clojure,
            &argv(&["clj", "-M:spec"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&["clj", "-M:spec", "spec/a/foo_spec.clj"])
        );
        assert_eq!(found.test_path, PathBuf::from("spec/a/foo_spec.clj"));
        let module = root.path().join("module");
        write(&module, "deps.edn", SPEC_DEPS);
        let found = match narrow(
            root.path(),
            &module,
            &source,
            Language::Clojure,
            &argv(&["clj", "-M:spec"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&["clj", "-M:spec", "spec/a/foo_spec.clj"])
        );
        assert_eq!(found.test_path, PathBuf::from("spec/a/foo_spec.clj"));
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
        let source = root.path().join("src/a/foo.clj");
        let outside = tempdir().expect("tempdir");
        assert_eq!(
            narrow(
                outside.path(),
                outside.path(),
                &source,
                Language::Clojure,
                &argv(&["clj", "-M:spec"])
            ),
            Narrowed::NoMatch
        );
        let weird = tempdir().expect("tempdir");
        write(weird.path(), "deps.edn", SPEC_DEPS);
        write(weird.path(), "app/foo.clj", CLJ_SOURCE);
        write(weird.path(), "spec/app/foo_spec.clj", "(ns app.foo-spec)\n");
        let source = weird.path().join("app/foo.clj");
        let found = match narrow(
            weird.path(),
            weird.path(),
            &source,
            Language::Clojure,
            &argv(&["clj", "-M:spec"]),
        ) {
            Narrowed::Guess(found) => found,
            other => panic!("expected a guess, got {other:?}"),
        };
        assert_eq!(
            found.command,
            argv(&["clj", "-M:spec", "spec/app/foo_spec.clj"])
        );
        for (check, text, wanted) in [
            (
                TestCheck::RunningTests,
                "running 1 test\n",
                CheckResult::Ran,
            ),
            (TestCheck::Pytest, "1 passed\n", CheckResult::Ran),
            (TestCheck::Unittest, "Ran 1 test\n", CheckResult::Ran),
            (
                TestCheck::Summary,
                "Tests: 1 passed, 1 total\n",
                CheckResult::Ran,
            ),
            (TestCheck::Go, "ok pkg 0.1s\n", CheckResult::Ran),
            (TestCheck::Maven, "ignored\n", CheckResult::NoTest),
            (
                TestCheck::Dotnet,
                "Passed!  - Failed: 0, Passed: 1, Skipped: 0, Total: 1, Duration: 1 ms\n",
                CheckResult::Ran,
            ),
            (
                TestCheck::Speclj,
                "2 examples, 0 failures\n",
                CheckResult::Ran,
            ),
            (
                TestCheck::Speclj,
                "\u{1b}[32m2 examples, 0 failures\u{1b}[0m\n",
                CheckResult::Ran,
            ),
            (
                TestCheck::Cognitect,
                "Ran 1 tests containing 1 assertions.\n",
                CheckResult::Ran,
            ),
        ] {
            assert_eq!(check_output(check, text), wanted, "{check:?}: {text:?}");
        }
        for (text, wanted) in [
            ("2 examples, 0 failures\n", CheckResult::Ran),
            (
                "Filtering tags.\n\n1 examples, 0 failures\n",
                CheckResult::Ran,
            ),
            ("0 examples, 0 failures\n", CheckResult::NoTest),
            ("nothing here\n", CheckResult::NoTest),
            ("examples without number\n", CheckResult::Unreadable),
        ] {
            assert_eq!(check_output(TestCheck::Speclj, text), wanted, "{text:?}");
        }
        for (text, wanted) in [
            ("Ran 3 tests containing 3 assertions.\n", CheckResult::Ran),
            (
                "Ran 0 tests containing 0 assertions.\n",
                CheckResult::NoTest,
            ),
            ("Ran 1 test in 0.1 seconds\n", CheckResult::Ran),
            ("Ran one tests\n", CheckResult::Unreadable),
            ("Ran\n", CheckResult::NoTest),
        ] {
            assert_eq!(check_output(TestCheck::Cognitect, text), wanted, "{text:?}");
        }
        for relative in ["src/a/foo", "src/a/../foo.clj"] {
            let root = tempdir().expect("tempdir");
            write(root.path(), "deps.edn", SPEC_DEPS);
            write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
            write(root.path(), "spec/a/foo_spec.clj", "(ns a.foo-spec)\n");
            let base = root.path().canonicalize().expect("canonical");
            let source = base.join(relative);
            assert_eq!(
                narrow(
                    &base,
                    &base,
                    &source,
                    Language::Clojure,
                    &argv(&["clj", "-M:spec"])
                ),
                Narrowed::NoMatch,
                "{relative}"
            );
        }
        let root = tempdir().expect("tempdir");
        write(root.path(), "deps.edn", SPEC_DEPS);
        write(root.path(), "src/a/foo.clj", CLJ_SOURCE);
        write(root.path(), "test/a/foo_test.clj", "(ns a.foo-test)\n");
        let source = root.path().join("src/a/foo.clj");
        assert_eq!(
            narrow(
                root.path(),
                root.path(),
                &source,
                Language::Clojure,
                &argv(&["clj", "-M:spec"])
            ),
            Narrowed::NoMatch
        );
    }
}
