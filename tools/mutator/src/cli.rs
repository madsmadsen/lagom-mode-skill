// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of src/mutator/cli.py.

use std::collections::{BTreeSet, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use crate::bind::splitlines;
use crate::cover_run;
use crate::coverage::{ReportType, covered_lines, covered_lines_named, report_paths};
use crate::discover::{
    SKIP_DIRS, TEST_DIRS, below_obj, is_blood_output_path, is_test_file, iter_source_files,
    language_of, skipped_directory_text,
};
use crate::engine::{Baselines, MutateOptions, mutate_file, restore_backups, scan_file};
use crate::fs_util::resolve;
use crate::memory::{self, MemoryBudget, MemoryPool, MemoryReader};
use crate::model::{FormResult, Language, LineSet, RunResult};
use crate::report::{format_results, format_site_log};
use crate::runner::{Command as RunCommand, CommandResult, CommandRunner, SessionRun, run_session};

const COVERAGE_COMMAND_FAILED_CODE: i32 = 4;
/// The exit code when the memory of a test group cannot be read (MU-46 rule 15).
const UNREADABLE_CODE: i32 = 2;

const HELP_TEMPLATE: &str = r#"Usage: mutator [options] [path-or-filter ...]

Discover mutation sites in Clojure, Java, Go, TypeScript, JavaScript, Rust,
Python, C#, and Blood, run the project's tests against each one, and write
`.metrics/mutate` for uml-viewer. Namespaces and function names are the ones
crapper writes into `.metrics/crap.edn`.

A form id is `defn/<name>` or, for a private operation, `defn-/<name>`.
uml-viewer joins that name to the operation and joins `:namespace` to the
class.

Options:
  -h, --help                    Print this help and exit.
  --version                     Print the version and exit.
  --root <path>                 Project root. Metrics are written here.
                                Default: the current directory.
  -s, --source-root <path>      Walk this tree instead of the project root.
                                May be repeated.
  --changed                     Mutate added and modified source files from
                                git status.
  --scan                        List mutation sites. Do not run tests or
                                write metrics.
  --mutate-all                  Run every covered site, including ones the
                                last snapshot already killed.
  --since-last-run              Run survivors and sites in new or rewritten
                                functions. This is the default when a snapshot
                                exists.
  --lines <n,n,...>             Run only mutations on these source lines.
  --no-coverage                 Treat every site as covered.
  --use-existing-coverage       Read coverage already on disk. Same as
                                --reuse-coverage.
  --reuse-coverage              Read coverage already on disk.
  --coverage-command <cmd>      Run this command instead of the per-language
                                coverage tools, then read the reports it wrote.
  --coverage-only               Run --coverage-command, print the paths of the
                                reports it wrote, one per line, and stop.
  --coverage-report <path>      Read this coverage report instead of running
                                coverage. May be repeated. The file name sets
                                the type: lcov.info, coverage.out, jacoco.xml.
  --test-command <cmd>          Run this command for the baseline and every
                                mutant. The working directory is the project
                                root.
  --fast-test-command <cmd>     Run this command before the full test command
                                for each mutant, and as a second baseline.
                                An exit code that is not 0 kills the mutant.
                                The mutant timeout comes from the full baseline.
                                When omitted, mutator looks for the test file
                                that matches each source file and runs it
                                first after proving it on the unchanged code.
                                The value true turns the guess off.
  --timeout-factor <number>     Mutant timeout, as a multiple of the baseline
                                duration. Default: 10. The timeout is at least
                                2 seconds.
  --mutation-warning <number>   Warn when a file selects more covered sites
                                than this. Default: 50.
  --max-workers <number>        Run at most this many mutants of one file at
                                once.
                                Default: 3, at most half the cores, at least one.
                                The run uses the smaller of this limit, half
                                the cores, and the number of selected sites.
  --max-memory-mb <number>      The memory of all test commands together, in
                                MiB. Each worker reads the memory of its test
                                run often. When the sum is over the budget,
                                the smallest run is killed and runs again
                                after another run ends. A run that is over the
                                budget by itself is killed for good: a mutant
                                counts as survived and a baseline fails.
                                The value 0 and the default give 50 percent
                                of the host memory. The cap is 80 percent of
                                the host memory, and a larger value is
                                lowered to the cap.
                                The baseline run in the project root and the
                                explicit coverage command have the budget as
                                their limit. A worker baseline shares it.
  --verbose                     Print each test command and each mutant.

Arguments:
  path              File or directory to mutate. Test paths are skipped.
  filter            When the argument is not a path, only source files whose
                    path contains this text are mutated.

With no paths, source files under the project root are mutated. Directories
named {skipped} are skipped.
Blood (.blood) files run `blood test` in the nearest folder with
`package.blood`. A `.blood` file is a test file when its name is `tests.blood`,
or ends in `_tests.blood` or `_spec.blood`. A `.blood` file below a folder
named `.blood` or `.blood-cov` is skipped.

The default, once a snapshot exists, reruns survivors and sites in functions
whose text changed. Killed mutants in unchanged functions are kept.

Selected mutants of one file run at the same time, at most one worker per two
cores, even when --max-workers asks for more. A worker is a symlink overlay
under target/mutation-workers with its own copy of the mutated file.
A C# run uses target/.csharp/mutation-workers.
The project tree is left unchanged. A run with one worker runs its baseline in
that worker and not in the project root. A copy left under
target/mutator-backup/ by an interrupted older run is restored before a
non-scan run.

Exit codes:
  0  every executed mutant was killed, or there was nothing to run
  1  usage error
  2  baseline tests failed
  3  at least one mutant survived
  4  coverage command failed

Coverage, when it is produced, uses the same commands as crapper:
  Clojure      clj -M:cov --lcov
  Java         Maven JaCoCo
  Go           go test ./... -coverprofile=...
  TypeScript   npm run coverage, Vitest, or c8
  Rust         cargo llvm-cov or cargo tarpaulin
  Python       coverage.py LCOV
  C#           dotnet test with the coverlet collector
  Blood        blood-cov --lcov <report> test, per package.blood

A site on a line the report does not mark as hit is uncovered and is not run.
"#;

/// Whether the command asks for help or runs the mutation tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Help,
    Mutate,
}

/// Parsed command line. `message` and `exit_code` are used when `action` is `Help`.
#[derive(Clone, Debug, PartialEq)]
pub struct Options {
    pub action: Action,
    pub message: String,
    pub exit_code: i32,
    pub project_root: PathBuf,
    pub source_roots: Vec<String>,
    pub positionals: Vec<String>,
    pub scan: bool,
    pub mutate_all: bool,
    pub since_last_run: bool,
    pub lines: Option<LineSet>,
    pub no_coverage: bool,
    pub use_existing_coverage: bool,
    pub coverage_command: Option<String>,
    pub coverage_only: bool,
    pub coverage_reports: Vec<String>,
    pub test_command: Option<String>,
    pub fast_test_command: Option<String>,
    pub timeout_factor: f64,
    pub mutation_warning: usize,
    pub max_workers: Option<usize>,
    pub max_memory_mb: u64,
    pub changed: bool,
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            action: Action::Mutate,
            message: String::new(),
            exit_code: 0,
            project_root: PathBuf::from("."),
            source_roots: Vec::new(),
            positionals: Vec::new(),
            scan: false,
            mutate_all: false,
            since_last_run: false,
            lines: None,
            no_coverage: false,
            use_existing_coverage: false,
            coverage_command: None,
            coverage_only: false,
            coverage_reports: Vec::new(),
            test_command: None,
            fast_test_command: None,
            timeout_factor: 10.0,
            mutation_warning: 50,
            max_workers: None,
            max_memory_mb: 0,
            changed: false,
            verbose: false,
        }
    }
}

type ValueSetter = fn(&mut Options, &str) -> Result<(), String>;
type FlagSetter = fn(&mut Options);
type Predicate = fn(&Options) -> bool;
type Conflict = (Predicate, &'static str);

const VALUE_OPTIONS: &[(&[&str], ValueSetter)] = &[
    (&["-s", "--source-root"], |options, value| {
        push_value(options, value, |o| &mut o.source_roots)
    }),
    (&["--root"], set_root),
    (&["--coverage-command"], |options, value| {
        set_text(options, value, |o| &mut o.coverage_command)
    }),
    (&["--coverage-report"], |options, value| {
        push_value(options, value, |o| &mut o.coverage_reports)
    }),
    (&["--test-command"], |options, value| {
        set_text(options, value, |o| &mut o.test_command)
    }),
    (&["--fast-test-command"], |options, value| {
        set_text(options, value, |o| &mut o.fast_test_command)
    }),
    (&["--timeout-factor"], set_timeout_factor),
    (&["--mutation-warning"], set_mutation_warning),
    (&["--max-workers"], set_max_workers),
    (&["--max-memory-mb"], set_max_memory_mb),
    (&["--lines"], set_lines),
];

const FLAG_OPTIONS: &[(&[&str], FlagSetter)] = &[
    (&["--no-coverage"], |options| options.no_coverage = true),
    (
        &["--use-existing-coverage", "--reuse-coverage"],
        |options| options.use_existing_coverage = true,
    ),
    (&["--changed"], |options| options.changed = true),
    (&["--coverage-only"], |options| options.coverage_only = true),
    (&["--scan"], |options| options.scan = true),
    (&["--mutate-all"], |options| options.mutate_all = true),
    (&["--since-last-run"], |options| {
        options.since_last_run = true
    }),
    (&["--verbose"], |options| options.verbose = true),
];

/// Appends `value` to the repeated-value list that `field` selects.
fn push_value(
    options: &mut Options,
    value: &str,
    field: fn(&mut Options) -> &mut Vec<String>,
) -> Result<(), String> {
    field(options).push(value.to_string());
    Ok(())
}

fn set_root(options: &mut Options, value: &str) -> Result<(), String> {
    options.project_root = PathBuf::from(value);
    Ok(())
}

fn set_text(
    options: &mut Options,
    value: &str,
    field: fn(&mut Options) -> &mut Option<String>,
) -> Result<(), String> {
    *field(options) = Some(value.to_string());
    Ok(())
}

fn set_timeout_factor(options: &mut Options, value: &str) -> Result<(), String> {
    let factor = py_number::<f64>(value, float_error)?;
    if factor <= 0.0 {
        return Err("--timeout-factor requires a positive number".to_string());
    }
    options.timeout_factor = factor;
    Ok(())
}

fn set_mutation_warning(options: &mut Options, value: &str) -> Result<(), String> {
    options.mutation_warning = usize::try_from(py_number::<i64>(value, int_error)?)
        .map_err(|_| "--mutation-warning requires a non-negative integer".to_string())?;
    Ok(())
}

fn set_max_memory_mb(options: &mut Options, value: &str) -> Result<(), String> {
    options.max_memory_mb = u64::try_from(py_number::<i64>(value, int_error)?)
        .map_err(|_| "--max-memory-mb requires a non-negative integer".to_string())?;
    Ok(())
}

fn set_max_workers(options: &mut Options, value: &str) -> Result<(), String> {
    options.max_workers = Some(workers(value)?);
    Ok(())
}

fn set_lines(options: &mut Options, value: &str) -> Result<(), String> {
    options.lines = Some(parse_lines(value)?);
    Ok(())
}

/// Drops the underscores that Python allows between two digits. Python rejects an
/// underscore at the start, at the end, and next to another underscore, so those keep
/// the parse failing with the wording of Python.
fn python_number_text(value: &str) -> Option<String> {
    if !value.contains('_') {
        return Some(value.to_string());
    }
    let bytes = value.as_bytes();
    let mut text = String::with_capacity(value.len());
    for (index, ch) in value.char_indices() {
        if ch == '_' {
            let before = index
                .checked_sub(1)
                .and_then(|before| bytes.get(before))
                .is_some_and(u8::is_ascii_digit);
            if !before || !bytes.get(index + 1).is_some_and(u8::is_ascii_digit) {
                return None;
            }
        } else {
            text.push(ch);
        }
    }
    Some(text)
}

fn py_number<T: FromStr>(value: &str, message: fn(&str) -> String) -> Result<T, String> {
    python_number_text(value.trim())
        .and_then(|text| text.parse::<T>().ok())
        .ok_or_else(|| message(value))
}

fn int_error(value: &str) -> String {
    format!("invalid literal for int() with base 10: '{value}'")
}

fn float_error(value: &str) -> String {
    format!("could not convert string to float: '{value}'")
}

fn workers(value: &str) -> Result<usize, String> {
    match py_number::<i64>(value, int_error)
        .ok()
        .and_then(|count| usize::try_from(count).ok())
    {
        Some(count) if count >= 1 => Ok(count),
        _ => Err("--max-workers requires a positive integer".to_string()),
    }
}

fn parse_lines(value: &str) -> Result<LineSet, String> {
    let mut found = LineSet::new();
    for piece in value
        .split(',')
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
    {
        let number = py_number::<i64>(piece, int_error)?;
        if number < 1 {
            return Err("--lines requires positive line numbers".to_string());
        }
        let line = usize::try_from(number)
            .map_err(|_| "--lines requires positive line numbers".to_string())?;
        found.insert(line);
    }
    if found.is_empty() {
        return Err("--lines requires a line number".to_string());
    }
    Ok(found)
}

fn take<'a>(option: &str, next: Option<&'a String>) -> Result<&'a str, String> {
    match next {
        Some(value) if !value.is_empty() && !value.starts_with('-') => Ok(value.as_str()),
        _ => Err(format!("{option} requires a value")),
    }
}

/// Applies one argument; returns how many argv slots it used.
fn apply_arg(options: &mut Options, arg: &str, next: Option<&String>) -> Result<usize, String> {
    if let Some((_, set)) = VALUE_OPTIONS.iter().find(|(names, _)| names.contains(&arg)) {
        set(options, take(arg, next)?)?;
        return Ok(2);
    }
    if let Some((_, set)) = FLAG_OPTIONS.iter().find(|(names, _)| names.contains(&arg)) {
        set(options);
        return Ok(1);
    }
    if arg.starts_with('-') {
        return Err(format!("Unknown option: {arg}"));
    }
    options.positionals.push(arg.to_string());
    Ok(1)
}

/// The flags that a named report cannot be combined with. `--coverage-only` comes first,
/// because it requires `--coverage-command`: the message of the mode wins over the message of
/// the command that the mode needs.
const COVERAGE_REPORT_CONFLICTS: &[(&str, Predicate)] = &[
    ("--coverage-only", |options| options.coverage_only),
    ("--coverage-command", |options| {
        options.coverage_command.is_some()
    }),
    ("--use-existing-coverage", |options| {
        options.use_existing_coverage
    }),
    ("--no-coverage", |options| options.no_coverage),
    ("--scan", |options| options.scan),
];

/// MU-37: a named report conflicts with each coverage flag and with `--scan`, and the exact
/// file name of each path must name a report type. These messages come before every other
/// combination message.
fn check_coverage_reports(options: &Options) -> Result<(), String> {
    if options.coverage_reports.is_empty() {
        return Ok(());
    }
    if let Some((flag, _)) = COVERAGE_REPORT_CONFLICTS
        .iter()
        .find(|(_, hit)| hit(options))
    {
        return Err(format!("--coverage-report cannot be combined with {flag}"));
    }
    for path in &options.coverage_reports {
        if ReportType::of(Path::new(path)).is_none() {
            return Err(format!("Report type is not supported: {path}"));
        }
    }
    Ok(())
}

const CONFLICTS: &[Conflict] = &[
    (
        |options| options.coverage_only && options.coverage_command.is_none(),
        "--coverage-only requires --coverage-command",
    ),
    (
        |options| options.coverage_only && options.no_coverage,
        "--coverage-only cannot be combined with --no-coverage",
    ),
    (
        |options| options.coverage_only && options.use_existing_coverage,
        "--coverage-only cannot be combined with --use-existing-coverage",
    ),
    (
        |options| options.coverage_only && options.scan,
        "--coverage-only cannot be combined with --scan",
    ),
    (
        |options| options.mutate_all && options.since_last_run,
        "--mutate-all cannot be combined with --since-last-run",
    ),
    (
        |options| options.no_coverage && options.coverage_command.is_some(),
        "--no-coverage cannot be combined with --coverage-command",
    ),
    (
        |options| options.scan && options.mutate_all,
        "--scan cannot be combined with --mutate-all",
    ),
    (
        |options| options.scan && options.max_workers.is_some(),
        "--scan cannot be combined with --max-workers",
    ),
];

fn check_conflicts(options: &Options) -> Result<(), String> {
    match CONFLICTS.iter().find(|(hit, _)| hit(options)) {
        Some((_, reason)) => Err(reason.to_string()),
        None => Ok(()),
    }
}

fn parse_all(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0;
    while let Some(arg) = args.get(index) {
        index += apply_arg(&mut options, arg, args.get(index + 1))?;
    }
    check_coverage_reports(&options)?;
    check_conflicts(&options)?;
    Ok(options)
}

fn help_text() -> String {
    HELP_TEMPLATE.replace("{skipped}", &skipped_directory_text())
}

fn usage_error(message: &str) -> Options {
    Options {
        action: Action::Help,
        message: format!("{message}\n\n{}", help_text()),
        exit_code: 1,
        ..Options::default()
    }
}

/// Parses the arguments the way the original does. Help wins over every other error.
pub fn parse_args(args: &[String]) -> Options {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Options {
            action: Action::Help,
            message: help_text(),
            exit_code: 0,
            ..Options::default()
        };
    }
    parse_all(args).unwrap_or_else(|message| usage_error(&message))
}

/// git status failure: git's own exit code and its message.
#[derive(Debug)]
struct GitStatusError {
    code: i32,
    message: String,
}

fn git(root: &Path, git_args: &[&str]) -> Result<Vec<u8>, GitStatusError> {
    git_program("git", root, git_args)
}

fn git_program(program: &str, root: &Path, git_args: &[&str]) -> Result<Vec<u8>, GitStatusError> {
    let output = Command::new(program)
        .arg("-C")
        .arg(root)
        .args(git_args)
        .output()
        .map_err(|err| GitStatusError {
            code: 1,
            message: err.to_string(),
        })?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let message = if stderr.is_empty() {
        "git status failed".to_string()
    } else {
        stderr
    };
    Err(GitStatusError {
        code: output.status.code().unwrap_or(1),
        message,
    })
}

fn toplevel_of(root: &Path) -> Result<PathBuf, GitStatusError> {
    let output = git(root, &["rev-parse", "--show-toplevel"])?;
    Ok(PathBuf::from(String::from_utf8_lossy(&output).trim()))
}

/// Added and modified files under `root`. A deletion is left out; a rename is the new file only.
fn changed_files(root: &Path) -> Result<Vec<PathBuf>, GitStatusError> {
    let toplevel = toplevel_of(root)?;
    let status = git(
        root,
        &[
            "status",
            "--porcelain",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--",
            ".",
        ],
    )?;
    let root_resolved = resolve(root);
    Ok(status
        .split(|byte| *byte == 0)
        .filter_map(|entry| entry.get(3..))
        .map(|path| resolve(&toplevel.join(&*String::from_utf8_lossy(path))))
        .filter(|path| path.is_file() && path.starts_with(&root_resolved))
        .collect())
}

fn in_skipped_dir(path: &Path, root: &Path, skip: &HashSet<&str>) -> bool {
    path.strip_prefix(root).is_ok_and(|relative| {
        relative.components().any(|part| {
            part.as_os_str()
                .to_str()
                .is_some_and(|name| skip.contains(name))
        })
    })
}

fn is_source(path: &Path) -> bool {
    language_of(path).is_some() && !is_test_file(path) && !is_blood_output_path(path)
}

/// A changed C# file below a folder named `obj` is left out, as the walk leaves it out (D14).
fn below_obj_csharp(path: &Path, root: &Path) -> bool {
    language_of(path) == Some(Language::CSharp) && below_obj(path, root)
}

fn changed_sources(root: &Path) -> Result<Vec<PathBuf>, GitStatusError> {
    let skip: HashSet<&str> = SKIP_DIRS.iter().chain(TEST_DIRS.iter()).copied().collect();
    let root_resolved = resolve(root);
    Ok(changed_files(root)?
        .into_iter()
        .filter(|path| !in_skipped_dir(path, &root_resolved, &skip) && is_source(path))
        .filter(|path| !below_obj_csharp(path, &root_resolved))
        .collect())
}

/// Splits positional arguments into existing paths and text filters.
fn positionals<'a>(root: &Path, args: &'a [String]) -> (Vec<PathBuf>, Vec<&'a str>) {
    let mut existing = Vec::new();
    let mut filters = Vec::new();
    for arg in args {
        let candidate = root.join(arg);
        if candidate.exists() {
            existing.push(resolve(&candidate));
        } else {
            filters.push(arg.as_str());
        }
    }
    (existing, filters)
}

fn explicit_sources(existing: &[PathBuf]) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for path in existing {
        if path.is_dir() {
            files.extend(iter_source_files(std::slice::from_ref(path)));
        } else if is_source(path) {
            files.push(path.clone());
        } else if is_test_file(path) {
            eprintln!("Skipping test file {}", path.display());
        } else if is_blood_output_path(path) {
            eprintln!("Skipping generated Blood file {}", path.display());
        }
    }
    files
}

fn choose_files(
    options: &Options,
    root: &Path,
    existing: &[PathBuf],
) -> Result<Vec<PathBuf>, GitStatusError> {
    if options.changed {
        return changed_sources(root);
    }
    if !options.source_roots.is_empty() {
        let roots: Vec<PathBuf> = options
            .source_roots
            .iter()
            .map(|path| resolve(&root.join(path)))
            .collect();
        return Ok(iter_source_files(&roots));
    }
    if !existing.is_empty() {
        return Ok(explicit_sources(existing));
    }
    Ok(iter_source_files(&[root.to_path_buf()]))
}

fn matching(files: Vec<PathBuf>, filters: &[&str]) -> Vec<PathBuf> {
    if filters.is_empty() {
        return files;
    }
    files
        .into_iter()
        .filter(|path| {
            let text = path.to_string_lossy();
            filters.iter().any(|item| text.contains(*item))
        })
        .collect()
}

fn inside_root(files: Vec<PathBuf>, root: &Path) -> Vec<PathBuf> {
    files
        .into_iter()
        .filter_map(|path| {
            let resolved = resolve(&path);
            if resolved.starts_with(root) {
                Some(resolved)
            } else {
                eprintln!(
                    "Skipping {}; it is outside {}",
                    path.display(),
                    root.display()
                );
                None
            }
        })
        .collect()
}

fn select_files(options: &Options, root: &Path) -> Result<Vec<PathBuf>, GitStatusError> {
    let (existing, filters) = positionals(root, &options.positionals);
    let files = choose_files(options, root, &existing)?;
    let mut selected = inside_root(matching(files, &filters), root);
    selected.sort_by_key(|path| path.to_string_lossy().into_owned());
    selected.dedup();
    Ok(selected)
}

/// Runs the explicit coverage command with the budget as its limit (MU-46 rule 6).
fn run_coverage_command(
    options: &Options,
    root: &Path,
    command: &str,
    memory: MemoryBudget,
    read_memory: MemoryReader,
) -> i32 {
    let runner = CommandRunner {
        verbose: options.verbose,
    };
    let pool = MemoryPool::new(memory.budget, 1, read_memory);
    let result = runner.run_limited(
        &RunCommand::Shell(command.to_string()),
        root,
        None,
        pool.share(0),
    );
    if let Some(error) = &result.unreadable {
        return unreadable_exit(error);
    }
    match coverage_failure_report(&result, memory) {
        Some(report) => {
            eprint!("{report}");
            COVERAGE_COMMAND_FAILED_CODE
        }
        None => 0,
    }
}

/// Why a coverage command failed, from its exit code, signal, or spawn error.
fn coverage_failure_reason(code: i32, signal: Option<i32>, start_error: Option<&str>) -> String {
    match (start_error, signal) {
        (Some(error), _) => format!("could not start: {error}"),
        (None, Some(signal)) => format!("killed by signal {signal}"),
        (None, None) => format!("exited with code {code}"),
    }
}

/// Runs `--coverage-only`: the command once in the project root, with its stdout on stderr,
/// then the paths of the reports it wrote.
fn coverage_only(options: &Options, root: &Path, files: &[PathBuf], read_host: HostReader) -> i32 {
    if files.is_empty() {
        eprintln!("No source files. The coverage command did not run.");
        return 0;
    }
    let budget = match read_budget(options, read_host) {
        Ok(budget) => budget,
        Err(code) => return code,
    };
    let command = options.coverage_command.as_deref().unwrap_or_default();
    let code = run_coverage_only_command(root, command, memory::MemoryLimit::system(budget));
    if code != 0 {
        return code;
    }
    let languages: BTreeSet<Language> = files.iter().filter_map(|path| language_of(path)).collect();
    for path in report_paths(root, &languages) {
        println!("{}", path.display());
    }
    0
}

/// What a failed `--coverage-only` command prints (MU-36 rule 3, MU-46 rule 8): the reason and no
/// tail of output, and for a memory kill the message of rule 13. None when the command exited 0.
fn coverage_only_report(
    outcome: &std::io::Result<SessionRun>,
    memory: MemoryBudget,
) -> Option<String> {
    let reason = match outcome {
        // The exit code is unused when a start error is given.
        Err(error) => coverage_failure_reason(i32::default(), None, Some(&error.to_string())),
        Ok(run) if run.memory_killed => return Some(memory_stop_report(memory)),
        Ok(run) if run.code != 0 => coverage_failure_reason(run.code, run.signal, None),
        Ok(_) => return None,
    };
    Some(format!("Coverage command failed: {reason}\n"))
}

/// The text of a coverage command that the memory limit killed and that prints no tail: the
/// reason of MU-35 and the message of MU-46 rule 13.
fn memory_stop_report(memory: MemoryBudget) -> String {
    format!(
        "Coverage command failed: {}\n{}\n",
        memory::limit_reason(memory.budget),
        memory.coverage_message()
    )
}

/// Runs the coverage command in its own session with no standard input, the budget as its limit,
/// inherited stderr and stdout sent to the tool's stderr (MU-46 rule 8).
fn run_coverage_only_command(root: &Path, command: &str, limit: memory::MemoryLimit) -> i32 {
    use std::os::fd::AsFd;
    let pool = limit.pool();
    let outcome = std::io::stderr()
        .as_fd()
        .try_clone_to_owned()
        .map(std::fs::File::from)
        .and_then(|stderr| {
            run_session(
                Command::new("sh")
                    .arg("-c")
                    .arg(command)
                    .current_dir(root)
                    .stdout(std::process::Stdio::from(stderr))
                    .stderr(std::process::Stdio::inherit()),
                pool.share(0),
            )
        });
    if let Some(error) = outcome
        .as_ref()
        .ok()
        .and_then(|run| run.unreadable.as_deref())
    {
        return unreadable_exit(error);
    }
    match coverage_only_report(&outcome, limit.budget) {
        Some(report) => {
            eprint!("{report}");
            COVERAGE_COMMAND_FAILED_CODE
        }
        None => 0,
    }
}

/// The exit code of a language coverage run that stopped, after its message: 4 for a command over
/// the budget (MU-46 rule 8), and 2 for a group that cannot be read (MU-46 rule 15).
fn coverage_stop_exit(stop: cover_run::CoverageStop, memory: MemoryBudget) -> i32 {
    match stop {
        cover_run::CoverageStop::OverMemory => {
            eprint!("{}", memory_stop_report(memory));
            COVERAGE_COMMAND_FAILED_CODE
        }
        cover_run::CoverageStop::Unreadable(error) => unreadable_exit(&error),
    }
}

/// The exit code when the memory of a group cannot be read (MU-46 rule 15), after the message.
/// It is 2, and not the 4 of a failed coverage command.
fn unreadable_exit(error: &str) -> i32 {
    eprintln!("{}", memory::unreadable_message(error));
    UNREADABLE_CODE
}

/// Why a coverage command that the pool ran failed. The budget kill comes first (MU-46 rule 6).
fn coverage_reason(result: &CommandResult, memory: MemoryBudget) -> String {
    if result.memory_killed {
        memory::limit_reason(memory.budget)
    } else {
        coverage_failure_reason(result.code, result.signal, result.start_error.as_deref())
    }
}

/// What a failed coverage command prints: why it failed, the last 20 lines of its output, and for
/// a memory kill the message of MU-46 rule 13. The output is left out when the command could not
/// start, because it repeats the error text.
fn coverage_failure_report(result: &CommandResult, memory: MemoryBudget) -> Option<String> {
    if result.code == 0 {
        return None;
    }
    let mut report = format!(
        "Coverage command failed: {}\n",
        coverage_reason(result, memory)
    );
    if result.start_error.is_none() {
        let lines = splitlines(&result.output);
        let tail = lines[lines.len().saturating_sub(20)..].join("\n");
        if !tail.is_empty() {
            report.push_str(&tail);
            report.push('\n');
        }
    }
    if result.memory_killed {
        report.push_str(&memory.coverage_message());
        report.push('\n');
    }
    Some(report)
}

fn prepare_coverage(
    options: &Options,
    root: &Path,
    files: &[PathBuf],
    memory: Option<MemoryBudget>,
) -> i32 {
    let Some(memory) = memory else {
        return 0;
    };
    if options.no_coverage || options.use_existing_coverage || !options.coverage_reports.is_empty()
    {
        return 0;
    }
    match &options.coverage_command {
        Some(command) => {
            run_coverage_command(options, root, command, memory, memory::group_memory_bytes)
        }
        None => match cover_run::run_coverage(root, files, memory::MemoryLimit::system(memory)) {
            Ok(()) => 0,
            Err(stop) => coverage_stop_exit(stop, memory),
        },
    }
}

/// The resolved paths of the reports that `--coverage-report` names, in the given order. A
/// relative path is relative to the project root, as a path argument is.
fn named_reports(options: &Options, root: &Path) -> Vec<PathBuf> {
    options
        .coverage_reports
        .iter()
        .map(|path| resolve(&root.join(path)))
        .collect()
}

fn coverage_for(
    options: &Options,
    root: &Path,
    reports: &[PathBuf],
    path: &Path,
) -> Option<LineSet> {
    if options.no_coverage {
        return None;
    }
    let language = language_of(path)?;
    if options.coverage_reports.is_empty() {
        covered_lines(root, path, language)
    } else {
        covered_lines_named(reports, path, language)
    }
}

fn print_help(options: &Options) -> i32 {
    let ending = if options.message.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    if options.exit_code == 0 {
        print!("{}{ending}", options.message);
    } else {
        eprint!("{}{ending}", options.message);
    }
    options.exit_code
}

fn restore(root: &Path) {
    for path in restore_backups(root) {
        eprintln!("Restored {} from an interrupted mutation.", path.display());
    }
}

fn scan(options: &Options, root: &Path, reports: &[PathBuf], files: &[PathBuf]) -> i32 {
    for path in files {
        let covered = coverage_for(options, root, reports, path);
        print!(
            "{}",
            scan_file(
                path,
                root,
                covered.as_ref(),
                options.no_coverage,
                options.lines.as_ref(),
            )
        );
    }
    0
}

/// Results gathered across all files of one run.
#[derive(Default)]
struct Tally {
    forms: Vec<FormResult>,
    written: Vec<String>,
    baseline_failed: bool,
    survived: bool,
    /// The memory of a group could not be read (MU-46 rule 15).
    unreadable: bool,
    /// A matching test was guessed for a file (MU-47).
    guess_selected: bool,
    /// The mutants that a matching-test guess killed (MU-47).
    guess_killed: usize,
}

impl Tally {
    fn record(&mut self, result: RunResult) {
        self.guess_selected |= result.guess_selected;
        self.guess_killed += result.guess_killed;
        if !result.skipped.is_empty() {
            eprintln!("Skipping {}: {}", result.path, result.skipped);
            return;
        }
        if let Some(error) = &result.unreadable {
            eprintln!("{}", memory::unreadable_message(error));
            self.unreadable = true;
            return;
        }
        if result.baseline_failed {
            eprintln!("{}", result.baseline_message);
            self.baseline_failed = true;
            return;
        }
        print!("{}", format_site_log(&result.sites, &result.statuses));
        self.survived |= result.forms.iter().any(|form| form.survived > 0);
        self.forms.extend(result.forms);
        self.written.extend(result.written);
    }

    fn report(&self) {
        if !self.forms.is_empty() {
            print!("{}", format_results(&self.forms));
        }
        for path in &self.written {
            eprintln!("Wrote {path}");
        }
        if self.guess_selected {
            eprintln!("Matching test killed {} mutants.", self.guess_killed);
        }
    }
}

fn finish(baseline_failed: bool, survived: bool, unreadable: bool) -> i32 {
    if unreadable || baseline_failed {
        2
    } else if survived {
        3
    } else {
        0
    }
}

fn mutate_files(
    options: &Options,
    root: &Path,
    reports: &[PathBuf],
    files: &[PathBuf],
    memory: MemoryBudget,
    read_memory: MemoryReader,
) -> i32 {
    let runner = CommandRunner {
        verbose: options.verbose,
    };
    let mut baselines = Baselines::default();
    let mut tally = Tally::default();
    for path in files {
        let covered = coverage_for(options, root, reports, path);
        let mutate_options = MutateOptions {
            covered_lines: covered.as_ref(),
            ignore_coverage: options.no_coverage,
            mutate_all: options.mutate_all,
            lines: options.lines.as_ref(),
            test_command: options.test_command.as_deref(),
            fast_test_command: options.fast_test_command.as_deref(),
            timeout_factor: options.timeout_factor,
            mutation_warning: options.mutation_warning,
            max_workers: options.max_workers,
            memory,
            read_memory,
        };
        tally.record(mutate_file(
            path,
            root,
            &runner,
            &mutate_options,
            &mut baselines,
        ));
        if tally.unreadable {
            break;
        }
    }
    tally.report();
    finish(tally.baseline_failed, tally.survived, tally.unreadable)
}

type HostReader = fn() -> std::io::Result<u64>;

/// The memory budget of MU-46, or the exit code after the message when the host is unreadable.
fn read_budget(options: &Options, read_host: HostReader) -> Result<MemoryBudget, i32> {
    MemoryBudget::from_host(read_host(), options.max_memory_mb).map_err(|message| {
        eprintln!("{message}");
        1
    })
}

fn execute(options: &Options, root: &Path, files: &[PathBuf]) -> i32 {
    execute_with(options, root, files, memory::host_memory_bytes)
}

/// True when `--coverage-report` is given and a selected file is Clojure, which it does not support.
fn clojure_report_conflict(options: &Options, files: &[PathBuf]) -> bool {
    !options.coverage_reports.is_empty()
        && files
            .iter()
            .any(|path| language_of(path) == Some(Language::Clojure))
}

/// The budget of a run that runs test commands, `None` for a `--scan` run, which runs none.
/// An unreadable host is the exit code.
fn budget_for_run(options: &Options, read_host: HostReader) -> Result<Option<MemoryBudget>, i32> {
    if options.scan {
        return Ok(None);
    }
    read_budget(options, read_host).map(Some)
}

fn execute_with(options: &Options, root: &Path, files: &[PathBuf], read_host: HostReader) -> i32 {
    if options.coverage_only {
        return coverage_only(options, root, files, read_host);
    }
    if clojure_report_conflict(options, files) {
        eprintln!("--coverage-report is not supported for Clojure files");
        return 1;
    }
    if files.is_empty() {
        println!("No source files to mutate.");
        return 0;
    }
    let reports = named_reports(options, root);
    let budget = match budget_for_run(options, read_host) {
        Ok(budget) => budget,
        Err(code) => return code,
    };
    if budget.is_some() {
        restore(root);
    }
    let coverage = prepare_coverage(options, root, files, budget);
    if coverage != 0 {
        return coverage;
    }
    match budget {
        None => scan(options, root, &reports, files),
        Some(budget) => mutate_files(
            options,
            root,
            &reports,
            files,
            budget,
            memory::group_memory_bytes,
        ),
    }
}

/// Runs the command line and returns the process exit code.
pub fn run(args: &[String]) -> i32 {
    if args.len() == 1 && args[0] == "--version" {
        let _ = writeln!(
            std::io::stdout(),
            "mutator {} (rust)",
            env!("CARGO_PKG_VERSION")
        );
        return 0;
    }
    let options = parse_args(args);
    if options.action == Action::Help {
        return print_help(&options);
    }
    let root = resolve(&options.project_root);
    cover_run::recover_csharp(&root);
    match select_files(&options, &root) {
        Ok(files) => execute(&options, &root, &files),
        Err(err) => {
            eprintln!("{}", err.message);
            err.code
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::Path;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().expect("parent dir")).expect("create dir");
        fs::write(path, text).expect("write file");
    }

    fn run_git(root: &Path, git_args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(root)
            .args(git_args)
            .status()
            .expect("git runs");
        assert!(status.success(), "git {git_args:?} failed");
    }

    fn roomy() -> MemoryBudget {
        MemoryBudget::fixed(u64::MAX, 4 << 30)
    }

    fn command_result(code: i32, output: &str) -> CommandResult {
        CommandResult {
            code,
            timed_out: false,
            memory_killed: false,
            gave_way: None,
            unreadable: None,
            seconds: 0.0,
            output: output.to_string(),
            signal: None,
            start_error: None,
        }
    }

    /// MU-2: no arguments give the defaults of the original.
    #[test]
    fn mu_2_defaults_match_the_original() {
        let options = parse_args(&[]);
        assert_eq!(options, Options::default());
        assert_eq!(options.action, Action::Mutate);
        assert_eq!(options.project_root, PathBuf::from("."));
        assert_eq!(options.timeout_factor, 10.0);
        assert_eq!(options.mutation_warning, 50);
        assert!(options.lines.is_none());
        assert!(options.max_workers.is_none());
    }

    /// MU-25, MU-46: the flag takes a whole number. The default 0 gives the default budget.
    #[test]
    fn mu_25_max_memory_mb_defaults_to_zero_and_takes_a_whole_number() {
        assert_eq!(parse_args(&[]).max_memory_mb, 0);
        for (value, expected) in [("256", 256), ("0", 0), (" 7 ", 7)] {
            let options = parse_args(&args(&["--max-memory-mb", value]));
            assert_eq!(options.exit_code, 0, "{value:?}");
            assert_eq!(options.max_memory_mb, expected, "{value:?}");
        }
    }

    /// MU-46: a host that cannot be read exits 1 before any test command starts.
    #[test]
    fn mu_46_an_unreadable_host_exits_one_and_starts_no_command() {
        let dir = tempfile::tempdir().expect("tempdir");
        let marker = dir.path().join("ran");
        fs::create_dir_all(dir.path().join("src")).expect("mkdir");
        let source = dir.path().join("src/m.py");
        fs::write(&source, "def f(a):\n    return a < 1\n").expect("write");
        let command = format!("touch {}", marker.display());
        let mut options = parse_args(&args(&["--no-coverage", "--test-command", &command]));
        options.project_root = dir.path().to_path_buf();
        let files = [source];
        let code = execute_with(&options, dir.path(), &files, || {
            Err(std::io::Error::other("no sysconf"))
        });
        assert_eq!(code, 1);
        assert!(!marker.exists(), "a test command ran");
        let code = execute_with(&options, dir.path(), &files, || Ok(1));
        assert_eq!(code, 1, "a host under 2 bytes has no budget");
        assert!(!marker.exists(), "a test command ran");
    }

    /// MU-46: a scan run reads no host memory, and a mutate run does.
    #[test]
    fn mu_46_only_a_run_with_test_commands_reads_the_host() {
        let unreadable: HostReader = || Err(std::io::Error::other("no"));
        let scan = parse_args(&args(&["--scan"]));
        assert_eq!(budget_for_run(&scan, unreadable), Ok(None));
        let mutate = parse_args(&[]);
        assert_eq!(budget_for_run(&mutate, unreadable).err(), Some(1));
        let budget = budget_for_run(&mutate, || Ok(1 << 30)).expect("budget");
        assert_eq!(budget.map(|b| b.budget), Some(1 << 29));
    }

    /// MU-46: `--coverage-report` with a Clojure file is a conflict.
    #[test]
    fn mu_46_clojure_report_conflict_needs_a_report_and_a_clojure_file() {
        let with = parse_args(&args(&["--coverage-report", "lcov.info"]));
        let without = parse_args(&[]);
        let clj = [PathBuf::from("a.clj")];
        let py = [PathBuf::from("a.py")];
        assert!(clojure_report_conflict(&with, &clj));
        assert!(!clojure_report_conflict(&with, &py));
        assert!(!clojure_report_conflict(&without, &clj));
    }

    /// MU-25: a value that is not a whole number of 0 or more exits 1.
    #[test]
    fn mu_25_max_memory_mb_rejects_bad_values() {
        let cases = [
            ("abc", "invalid literal for int() with base 10: 'abc'"),
            ("1.5", "invalid literal for int() with base 10: '1.5'"),
            ("", "--max-memory-mb requires a value"),
            ("-1", "--max-memory-mb requires a value"),
            (" -1", "--max-memory-mb requires a non-negative integer"),
        ];
        for (value, reason) in cases {
            let options = parse_args(&args(&["--max-memory-mb", value]));
            assert_eq!(options.exit_code, 1, "{value:?}");
            assert!(options.message.starts_with(reason), "{value:?}");
        }
        assert_eq!(parse_args(&args(&["--max-memory-mb"])).exit_code, 1);
    }

    /// MU-2: each value that Python `int()` accepts is accepted, so `1_0`, `+5`, and ` 7 ` work.
    #[test]
    fn mu_2_number_values_accept_python_int_forms() {
        let forms = [("1_0", 10), ("+5", 5), (" 7 ", 7), ("1_000", 1000)];
        for (value, want) in forms {
            let lines = parse_args(&args(&["--lines", value]));
            assert_eq!(lines.exit_code, 0, "{value:?}: {}", lines.message);
            assert_eq!(lines.lines, Some(LineSet::from([want])), "{value:?}");
            let workers = parse_args(&args(&["--max-workers", value]));
            assert_eq!(workers.max_workers, Some(want), "{value:?}");
            let warning = parse_args(&args(&["--mutation-warning", value]));
            assert_eq!(warning.mutation_warning, want, "{value:?}");
            let memory = parse_args(&args(&["--max-memory-mb", value]));
            assert_eq!(
                memory.max_memory_mb,
                u64::try_from(want).unwrap(),
                "{value:?}"
            );
        }
        let factors = [("1_0.5", 10.5), ("+5", 5.0), (" 7 ", 7.0)];
        for (value, want) in factors {
            let options = parse_args(&args(&["--timeout-factor", value]));
            assert_eq!(options.timeout_factor, want, "{value:?}");
        }
        // A form that Python rejects is still rejected, with the wording of Python.
        for value in ["1__0", "_1", "1_", "0x1f"] {
            let options = parse_args(&args(&["--lines", value]));
            assert_eq!(options.exit_code, 1, "{value:?}");
            let expected = format!("invalid literal for int() with base 10: '{value}'");
            assert!(options.message.starts_with(&expected), "{value:?}");
        }
    }

    /// MU-2: the lines option parses positive numbers and drops duplicates.
    #[test]
    fn mu_2_lines_option_parses_positive_numbers() {
        let spaced = parse_args(&args(&["--lines", "2, 4", "src/demo.py"]));
        assert_eq!(spaced.lines, Some(LineSet::from([2, 4])));
        let duplicated = parse_args(&args(&["--lines", "3,5,3"]));
        assert_eq!(duplicated.lines, Some(LineSet::from([3, 5])));
    }

    /// MU-2: each option that takes a value stores that value.
    #[test]
    fn mu_2_value_options_store_their_values() {
        let options = parse_args(&args(&[
            "-s",
            "src",
            "--source-root",
            "lib",
            "--root",
            "/work",
            "--coverage-command",
            "make cov",
            "--test-command",
            "make test",
            "--timeout-factor",
            "2.5",
            "--mutation-warning",
            "7",
            "--max-workers",
            "3",
        ]));
        assert_eq!(options.exit_code, 0);
        assert_eq!(options.source_roots, vec!["src", "lib"]);
        assert_eq!(options.project_root, PathBuf::from("/work"));
        assert_eq!(options.coverage_command.as_deref(), Some("make cov"));
        assert_eq!(options.test_command.as_deref(), Some("make test"));
        assert_eq!(options.timeout_factor, 2.5);
        assert_eq!(options.mutation_warning, 7);
        assert_eq!(options.max_workers, Some(3));
    }

    /// MU-2: each switch sets its own field, and `--reuse-coverage` is an alias.
    #[test]
    fn mu_2_switches_set_their_fields() {
        let cases: &[(&str, Predicate)] = &[
            ("--changed", |o| o.changed),
            ("--scan", |o| o.scan),
            ("--mutate-all", |o| o.mutate_all),
            ("--since-last-run", |o| o.since_last_run),
            ("--no-coverage", |o| o.no_coverage),
            ("--use-existing-coverage", |o| o.use_existing_coverage),
            ("--reuse-coverage", |o| o.use_existing_coverage),
            ("--verbose", |o| o.verbose),
        ];
        for (flag, field) in cases {
            let options = parse_args(&args(&[*flag, "src/demo.py"]));
            assert!(field(&options), "{flag} should set its field");
            assert_eq!(options.exit_code, 0, "{flag}");
        }
    }

    /// MU-2: each flag pair the original rejects exits 1 with the reason and the help text.
    #[test]
    fn mu_2_rejected_combinations_exit_one_with_help() {
        let cases: Vec<(Vec<&str>, &str)> = vec![
            (
                vec!["--mutate-all", "--since-last-run"],
                "--mutate-all cannot be combined with --since-last-run",
            ),
            (
                vec!["--no-coverage", "--coverage-command", "make cov"],
                "--no-coverage cannot be combined with --coverage-command",
            ),
            (
                vec!["--scan", "--mutate-all"],
                "--scan cannot be combined with --mutate-all",
            ),
            (
                vec!["--scan", "--max-workers", "2"],
                "--scan cannot be combined with --max-workers",
            ),
        ];
        let help = help_text();
        for (items, reason) in cases {
            let options = parse_args(&args(&items));
            assert_eq!(options.action, Action::Help, "{items:?}");
            assert_eq!(options.exit_code, 1, "{items:?}");
            assert!(options.message.starts_with(reason), "{items:?}");
            assert!(options.message.ends_with(help.as_str()), "{items:?}");
        }
    }

    /// MU-36: `--coverage-only` needs a command and rejects `--no-coverage`,
    /// `--use-existing-coverage`, and `--scan`, each with the reason and the help text.
    #[test]
    fn mu_36_coverage_only_rejections_exit_one_with_help() {
        let cases: Vec<(Vec<&str>, &str)> = vec![
            (
                vec!["--coverage-only"],
                "--coverage-only requires --coverage-command",
            ),
            (
                vec![
                    "--coverage-only",
                    "--coverage-command",
                    "make cov",
                    "--no-coverage",
                ],
                "--coverage-only cannot be combined with --no-coverage",
            ),
            (
                vec![
                    "--coverage-only",
                    "--coverage-command",
                    "make cov",
                    "--use-existing-coverage",
                ],
                "--coverage-only cannot be combined with --use-existing-coverage",
            ),
            (
                vec![
                    "--coverage-only",
                    "--coverage-command",
                    "make cov",
                    "--scan",
                ],
                "--coverage-only cannot be combined with --scan",
            ),
        ];
        let help = help_text();
        for (items, reason) in cases {
            let options = parse_args(&args(&items));
            assert_eq!(options.action, Action::Help, "{items:?}");
            assert_eq!(options.exit_code, 1, "{items:?}");
            assert!(options.message.starts_with(reason), "{items:?}");
            assert!(options.message.ends_with(help.as_str()), "{items:?}");
        }
        let options = parse_args(&args(&[
            "--coverage-only",
            "--coverage-command",
            "make cov",
        ]));
        assert!(options.coverage_only, "the flag sets its field");
        assert_eq!(options.exit_code, 0);
    }

    /// MU-2: a value option without a usable value exits 1 and names the option.
    #[test]
    fn mu_2_missing_values_are_rejected() {
        let cases: Vec<Vec<&str>> = vec![
            vec!["--root"],
            vec!["--root", "--scan"],
            vec!["--root", ""],
            vec!["-s"],
            vec!["--coverage-command"],
            vec!["--test-command", "--verbose"],
            vec!["--lines"],
            vec!["--timeout-factor", "-1"],
            vec!["--max-workers", "-1"],
            vec!["--mutation-warning", "-3"],
        ];
        for items in cases {
            let options = parse_args(&args(&items));
            assert_eq!(options.exit_code, 1, "{items:?}");
            let expected = format!("{} requires a value", items[0]);
            assert!(options.message.starts_with(expected.as_str()), "{items:?}");
        }
    }

    /// MU-2: bad numbers, zero, and negative values are rejected with the wording of Python.
    #[test]
    fn mu_2_bad_numbers_are_rejected_with_python_wording() {
        let cases: Vec<(Vec<&str>, &str)> = vec![
            (
                vec!["--timeout-factor", "abc"],
                "could not convert string to float: 'abc'",
            ),
            (
                vec!["--timeout-factor", "0"],
                "--timeout-factor requires a positive number",
            ),
            (
                vec!["--mutation-warning", "abc"],
                "invalid literal for int() with base 10: 'abc'",
            ),
            (
                vec!["--mutation-warning", " -3"],
                "--mutation-warning requires a non-negative integer",
            ),
            (
                vec!["--max-workers", "0"],
                "--max-workers requires a positive integer",
            ),
            (
                vec!["--max-workers", "abc"],
                "--max-workers requires a positive integer",
            ),
            (
                vec!["--lines", "0"],
                "--lines requires positive line numbers",
            ),
            (
                vec!["--lines", "3,-1"],
                "--lines requires positive line numbers",
            ),
            (vec!["--lines", ",,"], "--lines requires a line number"),
            (
                vec!["--lines", "x"],
                "invalid literal for int() with base 10: 'x'",
            ),
            (vec!["-x"], "Unknown option: -x"),
        ];
        for (items, reason) in cases {
            let options = parse_args(&args(&items));
            assert_eq!(options.exit_code, 1, "{items:?}");
            assert!(options.message.starts_with(reason), "{items:?}");
        }
    }

    /// MU-2: `-h` or `--help` anywhere wins over every other error.
    #[test]
    fn mu_2_help_flag_wins_over_other_errors() {
        for items in [
            vec!["--root", "--help"],
            vec!["--mutate-all", "--since-last-run", "-h"],
        ] {
            let options = parse_args(&args(&items));
            assert_eq!(options.action, Action::Help, "{items:?}");
            assert_eq!(options.exit_code, 0, "{items:?}");
        }
    }

    /// MU-1: the usage line names the tool `mutator`, and the skipped directory list is filled in.
    #[test]
    fn mu_1_help_names_the_tool_and_lists_skipped_directories() {
        let options = parse_args(&args(&["--help"]));
        assert_eq!(options.action, Action::Help);
        assert_eq!(options.exit_code, 0);
        assert!(options.message.starts_with("Usage: mutator "));
        assert!(options.message.contains("uml-viewer"));
        assert!(options.message.contains("__pycache__"));
        assert!(options.message.contains("testdata"));
        assert!(!options.message.contains("{skipped}"));
    }

    // MU-48: the help text names Blood, `.blood`, the test-file rule, the default test
    // command, and the Blood coverage command.
    #[test]
    fn mu_48_blood_help_names_the_language_rules_and_commands() {
        let message = parse_args(&args(&["--help"])).message;
        for wanted in [
            "Blood (.blood)",
            ".blood-cov",
            "tests.blood",
            "_tests.blood",
            "_spec.blood",
            "blood test",
            "package.blood",
            "blood-cov --lcov <report> test",
        ] {
            assert!(
                message.contains(wanted),
                "missing {wanted:?} in:\n{message}"
            );
        }
    }

    // MU-48: Blood test files and Blood files below `.blood` or `.blood-cov` are never selected,
    // by a walk, by an explicit path, or by `--changed`.
    #[test]
    fn mu_48_blood_test_files_and_output_dirs_are_never_selected() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = resolve(dir.path());
        for name in [
            "src/app.blood",
            "tests.blood",
            "src/a_tests.blood",
            "src/a_spec.blood",
            ".blood/hidden.blood",
            ".blood-cov/work/copy.blood",
            ".blood-cov/work/helper.py",
        ] {
            write(&root.join(name), "content\n");
        }
        let root_text = root.to_str().expect("utf-8 path");
        let select = |items: &[&str]| {
            let mut all = vec!["--root", root_text];
            all.extend_from_slice(items);
            select_files(&parse_args(&args(&all)), &root).expect("selects")
        };
        assert_eq!(
            select(&[]),
            vec![
                root.join(".blood-cov/work/helper.py"),
                root.join("src/app.blood"),
            ]
        );
        assert_eq!(
            select(&[
                "src/app.blood",
                "tests.blood",
                ".blood/hidden.blood",
                ".blood-cov/work/copy.blood",
            ]),
            vec![root.join("src/app.blood")]
        );
        run_git(&root, &["init", "-q"]);
        let mut changed = changed_sources(&root).expect("git status reads");
        changed.sort();
        assert_eq!(
            changed,
            vec![
                root.join(".blood-cov/work/helper.py"),
                root.join("src/app.blood"),
            ]
        );
    }

    /// MU-3: the help text carries the exit-code table, and `--help` returns 0.
    #[test]
    fn mu_3_help_lists_the_exit_codes() {
        let message = parse_args(&args(&["--help"])).message;
        let lines = [
            "  0  every executed mutant was killed, or there was nothing to run",
            "  1  usage error",
            "  2  baseline tests failed",
            "  3  at least one mutant survived",
            "  4  coverage command failed",
        ];
        for line in lines {
            assert!(message.contains(line), "{line}");
        }
        assert_eq!(run(&args(&["--help"])), 0);
    }

    /// MU-20: a failed baseline exits 2, a survivor exits 3, a clean run exits 0, and the baseline wins.
    #[test]
    fn mu_20_finish_maps_baseline_and_survivors_to_exit_codes() {
        assert_eq!(finish(false, false, false), 0);
        assert_eq!(finish(false, true, false), 3);
        assert_eq!(finish(true, false, false), 2);
        assert_eq!(finish(true, true, false), 2);
        assert_eq!(finish(false, false, true), 2, "MU-46 rule 15");
        assert_eq!(
            finish(false, true, true),
            2,
            "an unreadable read wins over a survivor"
        );
        assert_eq!(finish(true, true, true), 2);
    }

    /// MU-7: `--changed` selects the modified, staged, and untracked source files in path order,
    /// and leaves out the deleted one.
    #[test]
    fn mu_7_changed_selects_modified_staged_and_untracked_files() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = resolve(dir.path());
        for name in ["a.py", "b.py", "c.py", "d.py"] {
            write(&root.join(name), "def f():\n    return 1\n");
        }
        run_git(&root, &["init", "-q"]);
        run_git(&root, &["add", "a.py", "d.py"]);
        run_git(
            &root,
            &[
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "-m",
                "init",
            ],
        );
        write(&root.join("a.py"), "def f():\n    return 2\n");
        run_git(&root, &["add", "b.py"]);
        fs::remove_file(root.join("d.py")).expect("remove tracked file");
        let root_text = root.to_str().expect("utf-8 path");
        let options = parse_args(&args(&["--changed", "--root", root_text]));
        let selected = select_files(&options, &root).expect("git status reads");
        assert_eq!(
            selected,
            vec![root.join("a.py"), root.join("b.py"), root.join("c.py")]
        );
    }

    /// MU-45 (MU-41, MU-7, D14): `--changed` picks the C# sources that the C# coverage run
    /// mutates, so the C# file below `obj`, the C# test file, and the file that is not source stay
    /// out. The C# coverage command runs only the tests whose names hold `mu_45_csharp`.
    #[test]
    fn mu_45_csharp_changed_sources_keep_the_csharp_sources_of_the_coverage_run() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = resolve(dir.path());
        for name in [
            "src/Board.cs",
            "src/obj/Gen.cs",
            "src/BoardTests.cs",
            "src/obj/helper.py",
            "src/notes.txt",
        ] {
            write(&root.join(name), "content\n");
        }
        run_git(&root, &["init", "-q"]);
        let mut selected = changed_sources(&root).expect("git status reads");
        selected.sort();
        assert_eq!(
            selected,
            vec![root.join("src/Board.cs"), root.join("src/obj/helper.py")]
        );
    }

    /// MU-7: a directory, a named file, a filter, and `-s` pick the files they should; a test file
    /// named on the command line is skipped; a path outside the root is dropped.
    #[test]
    fn mu_7_select_files_takes_dirs_files_filters_and_source_roots() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = resolve(dir.path());
        write(
            &root.join("pkg/app.py"),
            "def place(x):\n    return x > 0\n",
        );
        write(
            &root.join("pkg/test_app.py"),
            "def test_place():\n    assert True\n",
        );
        write(&root.join("other/util.py"), "def util():\n    return 1\n");
        let outside = tempfile::tempdir().expect("temp dir");
        let outside_file = outside.path().join("outside.py");
        write(&outside_file, "def out():\n    return 1\n");
        let root_text = root.to_str().expect("utf-8 path");
        let outside_text = outside_file.to_str().expect("utf-8 path");
        let select = |rest: &[&str]| {
            let mut items = vec!["--root", root_text];
            items.extend_from_slice(rest);
            select_files(&parse_args(&args(&items)), &root).expect("selects")
        };
        assert_eq!(
            select(&["pkg/app.py", "pkg/test_app.py"]),
            vec![root.join("pkg/app.py")]
        );
        assert_eq!(select(&["other"]), vec![root.join("other/util.py")]);
        assert_eq!(select(&["util"]), vec![root.join("other/util.py")]);
        assert_eq!(select(&["pkg/app"]), vec![root.join("pkg/app.py")]);
        assert_eq!(select(&["-s", "other"]), vec![root.join("other/util.py")]);
        assert!(select(&[outside_text]).is_empty());
    }

    /// MU-3: a run with no source files prints the message and returns 0.
    #[test]
    fn mu_3_run_without_sources_returns_zero() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root_text = dir.path().to_str().expect("utf-8 path");
        assert_eq!(run(&args(&["--root", root_text])), 0);
    }

    /// MU-3: `--scan` returns 0 and writes no metrics.
    #[test]
    fn mu_3_scan_returns_zero_and_writes_no_metrics() {
        let dir = tempfile::tempdir().expect("temp dir");
        write(
            &dir.path().join("src/demo.py"),
            "def place(x):\n    return x > 0\n",
        );
        let root_text = dir.path().to_str().expect("utf-8 path");
        let code = run(&args(&[
            "--scan",
            "--no-coverage",
            "--root",
            root_text,
            "src/demo.py",
        ]));
        assert_eq!(code, 0);
        assert!(!dir.path().join(".metrics").exists());
    }

    /// MU-3: a failed coverage command returns 4, and the source is left unchanged.
    #[test]
    fn mu_3_failed_coverage_command_returns_four() {
        let dir = tempfile::tempdir().expect("temp dir");
        let app = dir.path().join("src/app.py");
        write(&app, "def place(x):\n    return x > 0\n");
        let root_text = dir.path().to_str().expect("utf-8 path");
        let code = run(&args(&[
            "--root",
            root_text,
            "--coverage-command",
            "exit 3",
            "--test-command",
            "false",
            "src/app.py",
        ]));
        assert_eq!(code, 4);
        let text = fs::read_to_string(&app).expect("read source");
        assert!(text.starts_with("def place"));
    }

    /// MU-3: a surviving mutant returns 3 and writes the snapshot under `.metrics/mutate`.
    #[test]
    fn mu_3_surviving_mutant_returns_three_and_writes_snapshot() {
        let dir = tempfile::tempdir().expect("temp dir");
        write(
            &dir.path().join("src/demo.py"),
            "def add(a, b):\n    if a > 0:\n        return a + b\n    return 0\n",
        );
        let command = "grep -q 'return a + b' src/demo.py";
        let root_text = dir.path().to_str().expect("utf-8 path");
        let code = run(&args(&[
            "--no-coverage",
            "--mutate-all",
            "--root",
            root_text,
            "--test-command",
            command,
            "src/demo.py",
        ]));
        assert_eq!(code, 3);
        let snapshot = dir.path().join(".metrics/mutate/demo.edn");
        let text = fs::read_to_string(snapshot).expect("snapshot written");
        assert!(text.contains(":id \"defn/add\""));
    }

    /// MU-2: the smallest accepted values are 1 for `--max-workers` and `--lines`.
    #[test]
    fn mu_2_one_is_the_smallest_accepted_worker_and_line() {
        assert_eq!(
            parse_args(&args(&["--max-workers", "1"])).max_workers,
            Some(1)
        );
        let lines = parse_args(&args(&["--lines", "1"]));
        assert_eq!(lines.exit_code, 0);
        assert_eq!(lines.lines, Some(LineSet::from([1])));
    }

    /// MU-2: verbose is off by default, both in `Options::default` and in a bare parse.
    #[test]
    fn mu_2_verbose_is_off_by_default() {
        assert!(!Options::default().verbose);
        assert!(!parse_args(&[]).verbose);
    }

    /// MU-7: a git that cannot start makes `--changed` fail with exit code 1.
    #[test]
    fn mu_7_git_that_cannot_start_exits_one() {
        let dir = tempfile::tempdir().expect("temp dir");
        let err = git_program("/nonexistent/mutator-git", dir.path(), &["status"])
            .expect_err("spawn fails");
        assert_eq!(err.code, 1);
        assert!(!err.message.is_empty());
    }

    /// MU-7: a git killed by a signal has no exit code, so the status is 1 with the default message.
    #[test]
    fn mu_7_git_killed_by_signal_exits_one() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("temp dir");
        let script = dir.path().join("fake-git");
        write(&script, "#!/bin/sh\nkill -9 $$\n");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("chmod");
        let err = git_program(
            script.to_str().expect("utf-8 path"),
            dir.path(),
            &["status"],
        )
        .expect_err("git is killed");
        assert_eq!(err.code, 1);
        assert_eq!(err.message, "git status failed");
    }

    /// MU-3: a coverage command that exits 0 gives 0 and reports nothing.
    #[test]
    fn mu_3_successful_coverage_command_returns_zero() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(
            run_coverage_command(
                &Options::default(),
                dir.path(),
                "true",
                roomy(),
                memory::group_memory_bytes
            ),
            0
        );
        assert_eq!(
            coverage_failure_report(&command_result(0, "noise"), roomy()),
            None
        );
    }

    /// MU-3: a coverage command that fails makes the run return 4.
    #[test]
    fn mu_3_run_coverage_command_returns_4_when_it_fails() {
        let dir = tempfile::tempdir().expect("temp dir");
        assert_eq!(
            run_coverage_command(
                &Options::default(),
                dir.path(),
                "exit 2",
                roomy(),
                memory::group_memory_bytes
            ),
            COVERAGE_COMMAND_FAILED_CODE
        );
    }

    /// MU-3: a failed coverage report names the exit code and keeps only the last 20 lines.
    #[test]
    fn mu_3_coverage_failure_report_names_code_and_tail() {
        let output: String = (0..25).map(|n| format!("l{n}\n")).collect();
        let report = coverage_failure_report(&command_result(3, &output), roomy())
            .expect("failure reported");
        assert!(report.starts_with("Coverage command failed: exited with code 3\n"));
        assert!(report.contains("l5\n"));
        assert!(!report.contains("l4\n"));
        assert!(report.ends_with("l24\n"));
    }

    /// MU-3: a failed coverage command with no output reports only its exit code.
    #[test]
    fn mu_3_coverage_failure_without_output_has_no_tail() {
        assert_eq!(
            coverage_failure_report(&command_result(2, ""), roomy()),
            Some("Coverage command failed: exited with code 2\n".to_string())
        );
    }

    /// MU-3: a coverage command that a signal killed is reported by its signal number.
    #[test]
    fn mu_3_coverage_failure_report_names_the_signal() {
        let mut result = command_result(137, "noise\n");
        result.signal = Some(9);
        assert_eq!(
            coverage_failure_report(&result, roomy()),
            Some("Coverage command failed: killed by signal 9\nnoise\n".to_string())
        );
    }

    /// MU-3: a coverage command that could not start is reported by its spawn error, without the
    /// repeated error text as output.
    #[test]
    fn mu_3_coverage_failure_report_names_the_start_error_without_a_tail() {
        let mut result = command_result(127, "No such file or directory (os error 2)\n");
        result.start_error = Some("No such file or directory (os error 2)".to_string());
        assert_eq!(
            coverage_failure_report(&result, roomy()),
            Some(
                "Coverage command failed: could not start: No such file or directory (os error 2)\n"
                    .to_string()
            )
        );
    }

    /// MU-3: `--no-coverage`, `--use-existing-coverage`, and `--scan` each skip the coverage command on their own.
    #[test]
    fn mu_3_prepare_coverage_skips_when_any_skip_flag_is_set() {
        let dir = tempfile::tempdir().expect("temp dir");
        let flags: [fn(&mut Options); 3] = [
            |o| o.no_coverage = true,
            |o| o.use_existing_coverage = true,
            |o| o.scan = true,
        ];
        for set in flags {
            let mut options = Options {
                coverage_command: Some("exit 3".to_string()),
                ..Options::default()
            };
            set(&mut options);
            let memory = (!options.scan).then(roomy);
            assert_eq!(prepare_coverage(&options, dir.path(), &[], memory), 0);
        }
    }

    /// MU-37: `--coverage-report` repeats and keeps the order the caller gave.
    #[test]
    fn mu_37_coverage_report_repeats_in_order() {
        let options = parse_args(&args(&[
            "--coverage-report",
            "a/lcov.info",
            "--coverage-report",
            "b/coverage.out",
            "src/demo.py",
        ]));
        assert_eq!(options.exit_code, 0, "{}", options.message);
        assert_eq!(
            options.coverage_reports,
            vec!["a/lcov.info", "b/coverage.out"]
        );
    }

    /// MU-37: a missing value, an empty value, and a value that starts with `-` are rejected.
    #[test]
    fn mu_37_coverage_report_requires_a_value() {
        for items in [
            vec!["--coverage-report"],
            vec!["--coverage-report", ""],
            vec!["--coverage-report", "-x"],
        ] {
            let options = parse_args(&args(&items));
            assert_eq!(options.exit_code, 1, "{items:?}");
            assert!(
                options
                    .message
                    .starts_with("--coverage-report requires a value"),
                "{items:?}: {}",
                options.message
            );
        }
    }

    /// MU-37: the file name sets the type; any other name is a usage error that names the path
    /// as the caller gave it, with the help text.
    #[test]
    fn mu_37_unsupported_report_names_exit_one_with_help() {
        let help = help_text();
        for name in ["report.txt", "lcov.out", "coverage.xml", "index.html"] {
            let options = parse_args(&args(&["--coverage-report", name]));
            assert_eq!(options.action, Action::Help, "{name}");
            assert_eq!(options.exit_code, 1, "{name}");
            let reason = format!("Report type is not supported: {name}");
            assert!(
                options.message.starts_with(&reason),
                "{name}: {}",
                options.message
            );
            assert!(options.message.ends_with(help.as_str()), "{name}");
        }
        for name in ["lcov.info", "coverage.out", "jacoco.xml"] {
            let options = parse_args(&args(&["--coverage-report", name]));
            assert_eq!(options.exit_code, 0, "{name}: {}", options.message);
        }
    }

    /// MU-37: a named report cannot be combined with any coverage flag or with `--scan`, and
    /// that message wins over every other combination message.
    #[test]
    fn mu_37_coverage_report_conflicts_name_the_other_flag() {
        let cases: &[(&[&str], &str)] = &[
            (&["--coverage-command", "make cov"], "--coverage-command"),
            (&["--use-existing-coverage"], "--use-existing-coverage"),
            (&["--no-coverage"], "--no-coverage"),
            (&["--coverage-only"], "--coverage-only"),
            (
                &["--coverage-only", "--coverage-command", "make cov"],
                "--coverage-only",
            ),
            (&["--scan"], "--scan"),
        ];
        for (extra, flag) in cases {
            let mut items = vec!["--coverage-report", "lcov.info"];
            items.extend(extra.iter().copied());
            let options = parse_args(&args(&items));
            assert_eq!(options.exit_code, 1, "{flag}");
            let reason = format!("--coverage-report cannot be combined with {flag}");
            assert!(
                options.message.starts_with(&reason),
                "{flag}: {}",
                options.message
            );
            assert!(options.message.ends_with(help_text().as_str()), "{flag}");
        }
    }

    /// MU-37: a run with named reports runs no coverage command and no coverage tool.
    #[test]
    fn mu_37_prepare_coverage_skips_for_named_reports() {
        let dir = tempfile::tempdir().expect("temp dir");
        let options = Options {
            coverage_command: Some("exit 3".to_string()),
            coverage_reports: vec!["lcov.info".to_string()],
            ..Options::default()
        };
        assert_eq!(
            prepare_coverage(&options, dir.path(), &[], Some(roomy())),
            0
        );
    }

    const MIB: u64 = 1024 * 1024;

    /// A coverage command that holds `megabytes` of touched memory for a while.
    fn holding_command(megabytes: u64) -> String {
        format!(
            "python3 -c \"import time; print('held', flush=True); b = bytearray({megabytes} * 1024 * 1024); b[::4096] = b'x' * len(b[::4096]); time.sleep(30)\""
        )
    }

    /// MU-46 rule 6: an explicit coverage command over the budget gives the reason, the tail, the
    /// message of rule 13 and the exit code 4.
    #[test]
    fn mu_46_explicit_coverage_command_over_the_budget_reports_memory_and_exit_4() {
        let dir = tempfile::tempdir().expect("temp dir");
        let budget = MemoryBudget::fixed(u64::MAX, 32 * MIB);
        let command = RunCommand::Shell(holding_command(200));
        let pool = MemoryPool::new(budget.budget, 1, memory::group_memory_bytes);
        let result =
            CommandRunner::default().run_limited(&command, dir.path(), None, pool.share(0));
        let report = coverage_failure_report(&result, budget).expect("a failure");
        assert!(
            report.starts_with("Coverage command failed: memory limit of 32 MiB\n"),
            "{report}"
        );
        assert!(report.contains("held\n"), "{report}");
        assert!(
            report.ends_with(&format!("{}\n", budget.coverage_message())),
            "{report}"
        );
        let code = run_coverage_command(
            &Options::default(),
            dir.path(),
            &holding_command(200),
            budget,
            memory::group_memory_bytes,
        );
        assert_eq!(code, COVERAGE_COMMAND_FAILED_CODE);
    }

    /// MU-46 rule 6: a coverage command under the limit keeps its status and gets no extra text.
    #[test]
    fn mu_46_explicit_coverage_command_under_the_budget_keeps_its_status() {
        let dir = tempfile::tempdir().expect("temp dir");
        let budget = MemoryBudget::fixed(u64::MAX, 4096 * MIB);
        let run = |command: &str| {
            run_coverage_command(
                &Options::default(),
                dir.path(),
                command,
                budget,
                memory::group_memory_bytes,
            )
        };
        assert_eq!(run("exit 0"), 0);
        assert_eq!(run("exit 3"), COVERAGE_COMMAND_FAILED_CODE);
        let failed = command_result(3, "noise\n");
        let report = coverage_failure_report(&failed, budget).expect("a failure");
        assert_eq!(
            report,
            "Coverage command failed: exited with code 3\nnoise\n"
        );
    }

    fn refusing(_pgid: i32) -> std::io::Result<u64> {
        Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
    }

    /// MU-46 rule 15: a coverage command whose memory cannot be read ends the run with exit 2, and
    /// not with the 4 of a failed coverage command. The explicit command, the `--coverage-only`
    /// command and the stop of a language command all say so. A command over the budget keeps 4.
    #[test]
    fn mu_46_a_coverage_command_that_cannot_be_read_exits_2_not_4() {
        let dir = tempfile::tempdir().expect("temp dir");
        let budget = MemoryBudget::fixed(u64::MAX, 4096 * MIB);
        let explicit = run_coverage_command(
            &Options::default(),
            dir.path(),
            "sleep 30",
            budget,
            refusing,
        );
        assert_eq!(explicit, 2);
        let limit = memory::MemoryLimit {
            budget,
            read: refusing,
        };
        assert_eq!(run_coverage_only_command(dir.path(), "sleep 30", limit), 2);
        let unreadable = cover_run::CoverageStop::Unreadable("denied".to_owned());
        assert_eq!(coverage_stop_exit(unreadable, budget), 2);
        let over = cover_run::CoverageStop::OverMemory;
        assert_eq!(
            coverage_stop_exit(over, budget),
            COVERAGE_COMMAND_FAILED_CODE
        );
    }

    /// MU-46 rule 15: an unreadable result sets the flag, keeps the earlier results, and wins over
    /// a survivor.
    #[test]
    fn mu_46_an_unreadable_result_ends_the_tally_with_exit_2() {
        let mut tally = Tally::default();
        tally.record(RunResult {
            path: "a.py".to_owned(),
            unreadable: Some("denied".to_owned()),
            ..RunResult::default()
        });
        assert!(tally.unreadable && !tally.baseline_failed && !tally.survived);
        assert_eq!(finish(false, true, tally.unreadable), 2);
        assert!(!Tally::default().unreadable);
    }

    /// MU-46 rule 15: the run stops at the first file whose group cannot be read. The second file
    /// runs no command, and the exit code is 2.
    #[test]
    fn mu_46_a_baseline_that_cannot_be_read_stops_the_run_with_exit_2() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path();
        let (first, second) = (root.join("src/a.py"), root.join("src/b.py"));
        write(&first, "def f(a):\n    return a > 1\n");
        write(&second, "def g(a):\n    return a > 1\n");
        let log = root.join("runs.log");
        let options = Options {
            test_command: Some(format!("echo run >> '{}'; sleep 30", log.display())),
            max_workers: Some(1),
            no_coverage: true,
            ..Options::default()
        };
        let budget = MemoryBudget::fixed(u64::MAX, 4096 * MIB);
        let files = [first, second];
        let code = mutate_files(&options, root, &[], &files, budget, refusing);
        assert_eq!(code, 2);
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 1);
    }

    /// A fake `python` in `root/.venv/bin` that runs `body`, so the Python coverage plan runs it
    /// for each of its commands. A file `m.py` makes Python a language of the run.
    fn fake_python(root: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let bin = root.join(".venv/bin");
        std::fs::create_dir_all(&bin).expect("create bin");
        let python = bin.join("python");
        std::fs::write(&python, format!("#!/bin/sh\n{body}\n")).expect("write python");
        std::fs::set_permissions(&python, std::fs::Permissions::from_mode(0o755))
            .expect("make python executable");
        let source = root.join("m.py");
        std::fs::write(&source, "def f(a, b):\n    return a < b\n").expect("write m.py");
        source
    }

    /// AC-44 case 9 (MU-46 rule 8): the line of a `--coverage-only` command over the budget has the
    /// reason of MU-35, no tail, and then the message of rule 13. The exit code is 4.
    #[test]
    fn mu_46_coverage_only_over_the_budget_reports_the_line_without_a_tail() {
        let budget = MemoryBudget::fixed(u64::MAX, 32 * MIB);
        let killed = Ok(SessionRun {
            code: 137,
            signal: None,
            memory_killed: true,
            unreadable: None,
        });
        assert_eq!(
            coverage_only_report(&killed, budget),
            Some(format!(
                "Coverage command failed: memory limit of 32 MiB\n{}\n",
                budget.coverage_message()
            ))
        );
        let at_cap = MemoryBudget::fixed(32 * MIB, 32 * MIB);
        assert_eq!(
            coverage_only_report(&killed, at_cap),
            Some(format!(
                "Coverage command failed: memory limit of 32 MiB\n{}\n",
                at_cap.coverage_message()
            ))
        );
        let dir = tempfile::tempdir().expect("temp dir");
        let limit = memory::MemoryLimit::system(budget);
        assert_eq!(
            run_coverage_only_command(dir.path(), &holding_command(200), limit),
            COVERAGE_COMMAND_FAILED_CODE
        );
    }

    /// MU-36 rule 3 and MU-46 rule 8: a `--coverage-only` command that stays under the limit, or
    /// that fails for another reason, keeps its reason and exit code and gets no memory text.
    #[test]
    fn mu_46_coverage_only_report_keeps_the_other_reasons() {
        let budget = MemoryBudget::fixed(u64::MAX, 32 * MIB);
        let run = |code, signal| {
            Ok(SessionRun {
                code,
                signal,
                memory_killed: false,
                unreadable: None,
            })
        };
        assert_eq!(coverage_only_report(&run(0, None), budget), None);
        assert_eq!(
            coverage_only_report(&run(3, None), budget).as_deref(),
            Some("Coverage command failed: exited with code 3\n")
        );
        assert_eq!(
            coverage_only_report(&run(137, Some(9)), budget).as_deref(),
            Some("Coverage command failed: killed by signal 9\n")
        );
        let refused = Err(std::io::Error::other("no such shell"));
        assert_eq!(
            coverage_only_report(&refused, budget).as_deref(),
            Some("Coverage command failed: could not start: no such shell\n")
        );
        assert_eq!(
            coverage_only_report(&run(1, None), budget).as_deref(),
            Some("Coverage command failed: exited with code 1\n")
        );
        let dir = tempfile::tempdir().expect("temp dir");
        let limit = memory::MemoryLimit::system(MemoryBudget::fixed(u64::MAX, 4096 * MIB));
        assert_eq!(run_coverage_only_command(dir.path(), "exit 0", limit), 0);
        assert_eq!(
            run_coverage_only_command(dir.path(), "exit 3", limit),
            COVERAGE_COMMAND_FAILED_CODE
        );
    }

    /// AC-44 case 10 (MU-46 rule 8): a language coverage command that goes over the budget fails
    /// the run with the text of rule 13 and the exit code 4, and no mutant runs.
    #[test]
    fn mu_46_language_coverage_command_over_the_budget_fails_the_run_with_exit_4() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().canonicalize().expect("canonical root");
        let source = fake_python(&root, &holding_command(200));
        let budget = MemoryBudget::fixed(u64::MAX, 32 * MIB);
        assert_eq!(
            memory_stop_report(budget),
            format!(
                "Coverage command failed: memory limit of 32 MiB\n{}\n",
                budget.coverage_message()
            )
        );
        assert_eq!(
            prepare_coverage(
                &Options::default(),
                &root,
                std::slice::from_ref(&source),
                Some(budget)
            ),
            COVERAGE_COMMAND_FAILED_CODE
        );
        let options = Options {
            max_memory_mb: 32,
            ..Options::default()
        };
        let host = || Ok(4096 * MIB);
        assert_eq!(
            execute_with(&options, &root, &[source], host),
            COVERAGE_COMMAND_FAILED_CODE
        );
        assert!(!root.join("target").exists(), "no mutant ran");
    }

    /// MU-16 and MU-46 rule 8: a language coverage command that fails for another reason only
    /// warns, and the run goes on.
    #[test]
    fn mu_46_another_failed_coverage_command_keeps_the_behavior_of_mu_16() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path().canonicalize().expect("canonical root");
        let source = fake_python(&root, "exit 3");
        let budget = MemoryBudget::fixed(u64::MAX, 4096 * MIB);
        assert_eq!(
            prepare_coverage(&Options::default(), &root, &[source], Some(budget)),
            0
        );
    }
}
