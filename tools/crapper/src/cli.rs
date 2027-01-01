// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/cli.py

//! Command line for the multi-language CRAP tool.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output};
use std::time::SystemTime;

use crate::analyze::{analyze_files, Analysis, AnalyzeError, FoundFunction, LineNote, RowFacts};
use crate::coverage_report::{
    incomplete_lcov_reports, load_bundle, load_named_bundle, report_paths, CoverageBundle,
};
use crate::discover::{
    is_blood_output_path, is_test_file, iter_source_files, language_of, CLOJURE_TEST_SUFFIXES,
    GO_TEST_SUFFIX, JS_TEST_SUFFIXES, SKIP_DIRS, TEST_DIRS,
};
use crate::metrics::write_metrics;
use crate::model::{CoverageBasis, Entry};
use crate::pynum::{python_float, python_int};
use crate::report::format_report;
use crate::runners::{
    recover_csharp, run_coverage, run_coverage_only_command, CoverageError, COMMAND_FAILED_CODE,
    REPORT_FAILED_CODE,
};

/// Full `--help` text. Its skipped-directory and test-pattern lists come from `discover`.
fn help_text() -> String {
    let skipped = skipped_dirs();
    let patterns = test_patterns();
    format!(
        "Usage: crapper [options] [path-or-filter ...]

Detect the language of each source file and score it with the CRAP metric
CRAP = CC² × (1 − coverage)³ + CC. Writes .metrics/crap.edn for uml-viewer
and prints a report sorted worst first.

Languages: Clojure (.clj .cljc .cljs .bb), Java (.java), Go (.go),
TypeScript and JavaScript (.ts .tsx .mts .cts .js .jsx .mjs .cjs),
Rust (.rs), Python (.py).
C# (.cs) uses the TypeScript rules. It skips .cs files below a folder named
obj, and test files named *Tests.cs or *Test.cs or below a *.Tests or *.Test
folder.
Blood (.blood) skips .blood files below a folder named .blood or .blood-cov,
and test files named tests.blood or ending _tests.blood or _spec.blood.

Options:
  -h, --help                    Print this help and exit.
  --version                     Print the version and exit.
  --root <path>                 Project root. Metrics are written here.
                                Default: the current directory.
  -s, --source-root <path>      Walk this tree instead of the project root.
                                May be repeated.
  --changed                     Analyze added and modified source files from
                                git status.
  --no-coverage                 Score complexity only. Coverage and CRAP are N/A.
  --use-existing-coverage       Read coverage already on disk. Do not rerun tests.
  --coverage-command <cmd>      Run this command instead of the per-language
                                coverage tools, then read the reports it wrote.
  --coverage-only               Run --coverage-command, print the paths of the
                                reports it wrote, one per line, and stop.
  --coverage-report <path>      Read this coverage report instead of running
                                coverage. May be repeated. The file name sets
                                the type: lcov.info, coverage.out, jacoco.xml.
  --coverage-basis <rule>       Coverage rule for LCOV rows: line, branch,
                                or auto. Default: auto.
  --explain <function>          Print how the coverage of a function was found
                                on stderr. May be repeated. Takes any non-empty
                                value, also one that starts with -; -h and
                                --help still print this help.
  --threshold <number>          Exit 2 when the worst CRAP score is above this.
  --lines <n,n,...>             Score only the functions that contain one of
                                these source lines. The report, the snapshot,
                                and --threshold see only those functions.

Exit codes:
  0  success
  1  usage error or another failure
  2  the worst CRAP score is above --threshold
  4  coverage command failed
  5  coverage report incomplete or in conflict
  6  no row to check against --threshold

Arguments:
  path              File or directory to analyze. Test paths are included when
                    you name them explicitly.
  filter            When the argument is not a path, only source files whose
                    path contains this text are analyzed.

With no paths, source files under the project root are analyzed. Directories
named {skipped} are skipped, as are {patterns}.

Coverage, when it is produced:
  Clojure      clj -M:cov --lcov, then Cloverage form counts or LCOV
  Java         Maven JaCoCo instruction coverage, for each pom.xml module
  Go           go test ./... -coverprofile=...
  TypeScript   npm run coverage, Vitest's own LCOV, or c8 around npm test
  Rust         cargo llvm-cov, or cargo tarpaulin, in the nearest Cargo.toml
  Python       coverage.py LCOV, via pytest or unittest, per project
  C#           dotnet test with the coverlet collector, per .sln or .slnx
  Blood        blood-cov --lcov <report> test, per nearest package.blood

uml-viewer joins .metrics/crap.edn on :namespace and :name.
  Clojure      the ns, and the defn name
  Java         package.Class, and the method name
  Go           import path, or import.path.Receiver for methods
  TypeScript   dotted module path, or module.Class for methods
  Rust         crate::module, or crate::module::Type for methods
  Python       dotted module path, or module.Class for methods
  C#           Ns.Type, and the method name
  Blood        namespace, and the function name
"
    )
}

fn skipped_dirs() -> String {
    let names: BTreeSet<&str> = SKIP_DIRS.iter().chain(TEST_DIRS.iter()).copied().collect();
    names.into_iter().collect::<Vec<_>>().join(", ")
}

fn test_patterns() -> String {
    let mut patterns = vec![format!("*{GO_TEST_SUFFIX}")];
    patterns.extend(
        CLOJURE_TEST_SUFFIXES
            .iter()
            .map(|suffix| format!("*{suffix}")),
    );
    patterns.extend(JS_TEST_SUFFIXES.iter().map(|suffix| format!("*{suffix}")));
    patterns.extend(
        ["test_*.py", "*_test.py", "conftest.py"]
            .iter()
            .map(|s| s.to_string()),
    );
    patterns.join(", ")
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub project_root: PathBuf,
    pub source_roots: Vec<String>,
    pub positionals: Vec<String>,
    pub no_coverage: bool,
    pub use_existing_coverage: bool,
    pub coverage_command: Option<String>,
    pub coverage_only: bool,
    pub coverage_reports: Vec<String>,
    pub coverage_basis: CoverageBasis,
    pub explain: Vec<String>,
    pub threshold: Option<f64>,
    pub changed: bool,
    pub lines: Option<BTreeSet<u32>>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            project_root: PathBuf::from("."),
            source_roots: Vec::new(),
            positionals: Vec::new(),
            no_coverage: false,
            use_existing_coverage: false,
            coverage_command: None,
            coverage_only: false,
            coverage_reports: Vec::new(),
            coverage_basis: CoverageBasis::Auto,
            explain: Vec::new(),
            threshold: None,
            changed: false,
            lines: None,
        }
    }
}

/// What the command line asked for: an analysis, or a help/usage message.
#[derive(Debug, Clone, PartialEq)]
pub enum Parsed {
    Analyze(Options),
    Help { message: String, exit_code: i32 },
}

/// Parses the arguments that follow the program name.
pub fn parse_args(args: &[String]) -> Parsed {
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        return Parsed::Help {
            message: help_text(),
            exit_code: 0,
        };
    }
    match parse_options(args).and_then(check_conflicts) {
        Ok(options) => Parsed::Analyze(options),
        Err(message) => Parsed::Help {
            message: format!("{message}\n\n{}", help_text()),
            exit_code: 1,
        },
    }
}

fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut options = Options::default();
    let mut index = 0;
    while index < args.len() {
        index += apply_option(&mut options, args, index)?;
    }
    Ok(options)
}

/// Sets a flag option. Returns whether `arg` is one.
fn apply_flag(options: &mut Options, arg: &str) -> bool {
    match arg {
        "--no-coverage" => options.no_coverage = true,
        "--use-existing-coverage" => options.use_existing_coverage = true,
        "--coverage-only" => options.coverage_only = true,
        "--changed" => options.changed = true,
        _ => return false,
    }
    true
}

/// Applies the option at `index` and returns how many arguments it used.
fn apply_option(options: &mut Options, args: &[String], index: usize) -> Result<usize, String> {
    let arg = args[index].as_str();
    if apply_flag(options, arg) {
        return Ok(1);
    }
    match arg {
        "--explain" => {
            options.explain.push(take_any(args, index, arg)?);
            return Ok(2);
        }
        "-s" | "--source-root" | "--root" | "--coverage-command" | "--coverage-report"
        | "--coverage-basis" | "--threshold" | "--lines" => {
            let value = take(args, index, arg)?;
            apply_value(options, arg, value)?;
            return Ok(2);
        }
        _ if arg.starts_with('-') => return Err(format!("Unknown option: {arg}")),
        _ => options.positionals.push(arg.to_string()),
    }
    Ok(1)
}

/// Stores the value of an option that takes one.
fn apply_value(options: &mut Options, option: &str, value: String) -> Result<(), String> {
    match option {
        "-s" | "--source-root" => options.source_roots.push(value),
        "--root" => options.project_root = PathBuf::from(value),
        "--coverage-command" => options.coverage_command = Some(value),
        "--coverage-report" => options.coverage_reports.push(value),
        _ => apply_parsed_value(options, option, &value)?,
    }
    Ok(())
}

/// Stores an option whose value needs parsing. `--threshold` is the default case.
fn apply_parsed_value(options: &mut Options, option: &str, value: &str) -> Result<(), String> {
    match option {
        "--coverage-basis" => options.coverage_basis = parse_coverage_basis(value)?,
        "--lines" => options.lines = Some(parse_lines(value)?),
        _ => options.threshold = Some(parse_threshold(value)?),
    }
    Ok(())
}

/// The value after `option`. An empty value or one that starts with `-` is missing.
fn take(args: &[String], index: usize, option: &str) -> Result<String, String> {
    match args.get(index + 1) {
        Some(value) if !value.is_empty() && !value.starts_with('-') => Ok(value.clone()),
        _ => Err(format!("{option} requires a value")),
    }
}

/// CR-47: `--explain` takes any non-empty value, also one that starts with `-`.
fn take_any(args: &[String], index: usize, option: &str) -> Result<String, String> {
    match args.get(index + 1) {
        Some(value) if !value.is_empty() => Ok(value.clone()),
        _ => Err(format!("{option} requires a value")),
    }
}

fn parse_threshold(raw: &str) -> Result<f64, String> {
    python_float(raw).ok_or_else(|| "--threshold requires a number".to_string())
}

/// CR-48: the coverage rule of `--coverage-basis`.
fn parse_coverage_basis(raw: &str) -> Result<CoverageBasis, String> {
    match raw {
        "line" => Ok(CoverageBasis::Line),
        "branch" => Ok(CoverageBasis::Branch),
        "auto" => Ok(CoverageBasis::Auto),
        _ => Err("--coverage-basis requires line, branch, or auto".to_string()),
    }
}

/// The line numbers of `--lines`: positive integers separated by commas. Empty items are skipped.
/// A number above `u32::MAX` becomes `u32::MAX`, which no function holds.
fn parse_lines(raw: &str) -> Result<BTreeSet<u32>, String> {
    let mut lines = BTreeSet::new();
    for item in raw
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let number = python_int(item).filter(|number| *number >= 1);
        let number = number.ok_or("--lines requires positive line numbers")?;
        lines.insert(u32::try_from(number).unwrap_or(u32::MAX));
    }
    if lines.is_empty() {
        return Err("--lines requires a line number".to_string());
    }
    Ok(lines)
}

fn check_conflicts(options: Options) -> Result<Options, String> {
    check_coverage_reports(&options)?;
    if options.coverage_only {
        if options.coverage_command.is_none() {
            return Err("--coverage-only requires --coverage-command".to_string());
        }
        if options.no_coverage {
            return Err("--coverage-only cannot be combined with --no-coverage".to_string());
        }
        if options.use_existing_coverage {
            return Err(
                "--coverage-only cannot be combined with --use-existing-coverage".to_string(),
            );
        }
    }
    if options.no_coverage && options.coverage_command.is_some() {
        return Err("--no-coverage cannot be combined with --coverage-command".to_string());
    }
    Ok(options)
}

/// CR-38: `--coverage-report` names the only coverage input, so it conflicts with every other
/// coverage source. The file name sets the report type, and any other name is a usage error.
/// The mode names the conflict inside `--coverage-only`, not its required command.
fn check_coverage_reports(options: &Options) -> Result<(), String> {
    if options.coverage_reports.is_empty() {
        return Ok(());
    }
    let conflicts = [
        (
            options.coverage_command.is_some() && !options.coverage_only,
            "--coverage-command",
        ),
        (options.use_existing_coverage, "--use-existing-coverage"),
        (options.no_coverage, "--no-coverage"),
        (options.coverage_only, "--coverage-only"),
    ];
    for (present, flag) in conflicts {
        if present {
            return Err(format!("--coverage-report cannot be combined with {flag}"));
        }
    }
    for path in &options.coverage_reports {
        if !is_supported_report(path) {
            return Err(format!("Report type is not supported: {path}"));
        }
    }
    Ok(())
}

/// CR-38: the type comes from the exact file name. Any other name, including one that ends in
/// `.html`, is not supported.
fn is_supported_report(path: &str) -> bool {
    matches!(
        Path::new(path).file_name().and_then(|name| name.to_str()),
        Some("lcov.info" | "coverage.out" | "jacoco.xml")
    )
}

/// A git call that failed. `code` is the status the process exits with.
#[derive(Debug)]
struct GitError {
    code: i32,
    message: String,
}

impl GitError {
    fn new(code: i32, message: String) -> Self {
        Self { code, message }
    }
}

/// Removes every `GIT_*` variable from `command`. A run inside a Git hook
/// must read the repository of the project (CR-20), not the repository
/// that set these variables, such as `GIT_DIR` or `GIT_INDEX_FILE`.
fn without_git_variables(command: &mut Command) -> &mut Command {
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().starts_with("GIT_") {
            command.env_remove(name);
        }
    }
    command
}

fn git(root: &Path, args: &[&str]) -> Result<Output, GitError> {
    without_git_variables(&mut Command::new("git"))
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .map_err(|error| GitError::new(1, error.to_string()))
}

fn git_stdout(output: Output) -> Result<String, GitError> {
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    let message = if stderr.is_empty() {
        "git status failed".to_string()
    } else {
        stderr
    };
    Err(GitError::new(exit_code(output.status), message))
}

fn exit_code(status: ExitStatus) -> i32 {
    status
        .code()
        .or_else(|| status.signal().map(|signal| -signal))
        .unwrap_or(1)
}

/// Added and modified files from git, including files in new directories.
///
/// Paths come from `git status -z`, which does not quote non-ASCII names.
/// They are resolved from the repository root, then limited to `root`, so
/// `--root` can be a subdirectory. Deleted files are left out.
fn changed_files(root: &Path) -> Result<Vec<PathBuf>, GitError> {
    let top_text = git_stdout(git(root, &["rev-parse", "--show-toplevel"])?)?;
    let top = PathBuf::from(top_text.trim());
    let status = git_stdout(git(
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
    )?)?;
    let limit = resolve(root);
    Ok(status
        .split('\0')
        .filter_map(|entry| entry.get(3..).filter(|rel| !rel.is_empty()))
        .map(|rel| resolve(&top.join(rel)))
        .filter(|path| path.is_file() && path.starts_with(&limit))
        .collect())
}

fn changed_source(root: &Path) -> Result<Vec<PathBuf>, GitError> {
    Ok(changed_files(root)?
        .into_iter()
        .filter(|path| {
            language_of(path).is_some() && !is_test_file(path) && !is_blood_output_path(path)
        })
        .collect())
}

/// Splits positional arguments into existing paths and text filters.
fn positionals(root: &Path, args: &[String]) -> (Vec<PathBuf>, Vec<String>) {
    let mut existing = Vec::new();
    let mut filters = Vec::new();
    for arg in args {
        let candidate = root.join(arg);
        if candidate.exists() {
            existing.push(resolve(&candidate));
        } else {
            filters.push(arg.clone());
        }
    }
    (existing, filters)
}

fn explicit_files(existing: &[PathBuf]) -> Vec<PathBuf> {
    existing
        .iter()
        .flat_map(|path| {
            if path.is_dir() {
                iter_source_files(std::slice::from_ref(path))
            } else if language_of(path).is_some() && !is_blood_output_path(path) {
                vec![path.clone()]
            } else {
                Vec::new()
            }
        })
        .collect()
}

fn selected(
    options: &Options,
    root: &Path,
    existing: &[PathBuf],
) -> Result<Vec<PathBuf>, GitError> {
    if options.changed {
        return changed_source(root);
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
        return Ok(explicit_files(existing));
    }
    Ok(iter_source_files(&[root.to_path_buf()]))
}

fn apply_filters(files: Vec<PathBuf>, filters: &[String]) -> Vec<PathBuf> {
    files
        .into_iter()
        .filter(|path| {
            let text = path.to_string_lossy();
            filters.is_empty() || filters.iter().any(|item| text.contains(item.as_str()))
        })
        .collect()
}

/// Resolves each path, then sorts by path text and removes duplicates.
fn sorted_unique(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut resolved: Vec<PathBuf> = files.iter().map(|path| resolve(path)).collect();
    resolved.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
    resolved.dedup();
    resolved
}

fn select_files(options: &Options) -> Result<Vec<PathBuf>, GitError> {
    let root = resolve(&options.project_root);
    let (existing, filters) = positionals(&root, &options.positionals);
    let files = apply_filters(selected(options, &root, &existing)?, &filters);
    Ok(sorted_unique(files))
}

fn resolve(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The coverage input of a scored run and whether its reports came from this run's commands.
struct CoverageInput {
    bundle: CoverageBundle,
    every_command_succeeded: bool,
}

fn coverage_bundle(
    options: &Options,
    root: &Path,
    files: &[PathBuf],
) -> Result<Option<CoverageInput>, CoverageError> {
    if options.no_coverage {
        return Ok(None);
    }
    if !options.coverage_reports.is_empty() {
        let paths: Vec<PathBuf> = options
            .coverage_reports
            .iter()
            .map(|path| resolve(&root.join(path)))
            .collect();
        let bundle = with_basis(
            load_named_bundle(&paths).map_err(CoverageError::Other)?,
            options.coverage_basis,
        );
        return Ok(Some(CoverageInput {
            bundle,
            every_command_succeeded: false,
        }));
    }
    if options.use_existing_coverage {
        let bundle = with_basis(
            load_bundle(root).map_err(CoverageError::from)?,
            options.coverage_basis,
        );
        return Ok(Some(CoverageInput {
            bundle,
            every_command_succeeded: false,
        }));
    }
    let every_command_succeeded = run_coverage(root, files, options.coverage_command.as_deref())?;
    let bundle = with_basis(
        load_bundle(root).map_err(CoverageError::from)?,
        options.coverage_basis,
    );
    Ok(Some(CoverageInput {
        bundle,
        every_command_succeeded,
    }))
}

/// CR-48: sets the coverage rule on a loaded bundle.
fn with_basis(mut bundle: CoverageBundle, basis: CoverageBasis) -> CoverageBundle {
    bundle.basis = basis;
    bundle
}

fn coverage_input(
    options: &Options,
    root: &Path,
    files: &[PathBuf],
) -> Result<Option<CoverageInput>, i32> {
    coverage_bundle(options, root, files).map_err(|error| match error {
        CoverageError::CommandFailed => COMMAND_FAILED_CODE,
        CoverageError::Other(message) => fail(&message),
    })
}

/// CR-45 item 2: the incomplete-report check ends the run with exit 5 only when every
/// coverage command of this run exited with 0 and at least one report is incomplete.
fn incomplete_check_fails(every_command_succeeded: bool, incomplete: &[PathBuf]) -> bool {
    every_command_succeeded && !incomplete.is_empty()
}

fn note_incomplete(incomplete: &[PathBuf]) {
    for path in incomplete {
        eprintln!("Coverage report is incomplete: {}", path.display());
    }
}

fn report_incomplete(bundle: Option<&CoverageBundle>, every_command_succeeded: bool) -> bool {
    let Some(bundle) = bundle else {
        return false;
    };
    let incomplete = bundle.incomplete_reports();
    note_incomplete(incomplete);
    incomplete_check_fails(every_command_succeeded, incomplete)
}

fn threshold_status(threshold: Option<f64>, entries: &[Entry]) -> i32 {
    let worst = entries
        .iter()
        .filter_map(|entry| entry.crap)
        .reduce(f64::max);
    match (threshold, worst) {
        (Some(_), _) if entries.is_empty() => {
            eprintln!("CRAP threshold cannot be checked: the table has no row");
            6
        }
        (Some(limit), Some(worst)) if worst > limit => {
            eprintln!("CRAP threshold exceeded: {worst:.1} > {limit:.1}");
            2
        }
        _ => 0,
    }
}

const MAX_LINE_NOTES: usize = 20;

/// The notes that name each line of `--lines` that no function holds, at most `MAX_LINE_NOTES`.
fn line_note_lines(notes: &[LineNote]) -> Vec<String> {
    let mut lines: Vec<String> = notes
        .iter()
        .take(MAX_LINE_NOTES)
        .map(|note| {
            if note.past_end {
                format!("Line {} is past the end of {}", note.line, note.path)
            } else {
                format!(
                    "Line {} is in no scored function of {}",
                    note.line, note.path
                )
            }
        })
        .collect();
    if notes.len() > MAX_LINE_NOTES {
        lines.push(format!("and {} more", notes.len() - MAX_LINE_NOTES));
    }
    lines
}

/// The reason that an empty table has no row. Without a function in the files, the table
/// is empty for that reason; otherwise `--lines` removed every function.
fn no_row_reason(functions: usize) -> &'static str {
    if functions == 0 {
        "No row: no source file holds a function"
    } else {
        "No row: no function holds a line of --lines"
    }
}

type Stamp = Option<(u64, SystemTime)>;

fn stamp(file: &Path) -> Stamp {
    fs::metadata(file)
        .ok()
        .and_then(|metadata| metadata.modified().ok().map(|time| (metadata.len(), time)))
}

/// The paths of the files whose size or modification time differ from `before`.
fn changed_sources(files: &[PathBuf], before: &[Stamp], root: &Path) -> Vec<String> {
    files
        .iter()
        .zip(before)
        .filter(|(file, before)| stamp(file) != **before)
        .map(|(file, _)| {
            file.strip_prefix(root)
                .unwrap_or(file.as_path())
                .display()
                .to_string()
        })
        .collect()
}

/// The note that names a selected source file that changed while coverage ran.
fn changed_source_note(path: &str) -> String {
    format!("Source file changed while coverage ran: {path}")
}

fn note_changed(changed: &[String]) {
    for path in changed {
        eprintln!("{}", changed_source_note(path));
    }
}

enum ExplainKind {
    Lcov,
    Form,
    Go,
    Jacoco,
}

/// CR-47: the stderr lines for every requested name, after the table.
fn explain_lines(
    analysis: &Analysis,
    bundle: Option<&CoverageBundle>,
    names: &[String],
) -> Vec<String> {
    let mut lines = Vec::new();
    for name in names {
        let mut matched_row = false;
        for row in &analysis.rows {
            if row.function.name != *name {
                continue;
            }
            matched_row = true;
            lines.extend(explain_block(row, bundle));
        }
        if !matched_row {
            lines.extend(explain_missing(name, &analysis.found));
        }
    }
    lines
}

fn explain_kind(row: &RowFacts, bundle: Option<&CoverageBundle>) -> ExplainKind {
    let function = &row.function;
    if function.language == "java" {
        ExplainKind::Jacoco
    } else if function.language == "go" {
        ExplainKind::Go
    } else if bundle.is_some_and(|bundle| bundle.uses_form_coverage(&function.path)) {
        ExplainKind::Form
    } else {
        ExplainKind::Lcov
    }
}

fn explain_block(row: &RowFacts, bundle: Option<&CoverageBundle>) -> Vec<String> {
    let function = &row.function;
    let mut lines = vec![
        format!("Explain {}", function.name),
        format!(
            "  file: {} {}-{} ({})",
            function.path, function.start_line, function.end_line, function.language
        ),
    ];
    match explain_kind(row, bundle) {
        ExplainKind::Lcov => explain_lcov(&mut lines, row, bundle),
        ExplainKind::Form => explain_form(&mut lines, row, bundle),
        ExplainKind::Go => explain_go(&mut lines, row, bundle),
        ExplainKind::Jacoco => explain_jacoco(&mut lines, row, bundle),
    }
    lines
}

fn coverage_summary(row: &RowFacts) -> (&'static str, i64, i64, i64) {
    match &row.detail {
        Some(detail) => (
            detail.basis.as_str(),
            detail.covered,
            detail.total,
            detail.branch_records,
        ),
        None => ("none", 0, 0, 0),
    }
}

fn basis_line(row: &RowFacts) -> String {
    let (basis, covered, total, _) = coverage_summary(row);
    format!("  basis: {basis} {covered}/{total}")
}

fn branches_line(row: &RowFacts) -> String {
    let (_, _, _, branch_records) = coverage_summary(row);
    let decision_points = row.function.complexity.saturating_sub(1);
    format!("  branches: {branch_records} records, {decision_points} decision points")
}

fn chosen_line(chosen: Option<String>) -> String {
    format!(
        "  chosen: {}",
        chosen.unwrap_or_else(|| "no match".to_string())
    )
}

fn push_each(
    lines: &mut Vec<String>,
    prefix: &str,
    values: impl IntoIterator<Item = impl std::fmt::Display>,
) {
    for value in values {
        lines.push(format!("{prefix}{value}"));
    }
}

fn explain_lcov(lines: &mut Vec<String>, row: &RowFacts, bundle: Option<&CoverageBundle>) {
    let path = &row.function.path;
    if let Some(bundle) = bundle {
        push_each(
            lines,
            "  reports: ",
            bundle
                .lcov_reports()
                .iter()
                .map(|(report, count)| format!("{report} {count} records")),
        );
        push_each(lines, "  matched: ", bundle.lcov_matched_keys(path));
        lines.push(chosen_line(bundle.lcov_chosen_key(path)));
    } else {
        lines.push(chosen_line(None));
    }
    lines.push(basis_line(row));
    lines.push(branches_line(row));
    push_each(
        lines,
        "  left out: ",
        row.nested
            .iter()
            .map(|(start, end)| format!("{start}-{end}")),
    );
}

fn explain_form(lines: &mut Vec<String>, row: &RowFacts, bundle: Option<&CoverageBundle>) {
    let path = &row.function.path;
    if let Some(bundle) = bundle {
        push_each(lines, "  reports: ", bundle.form_reports());
        push_each(lines, "  matched: ", bundle.form_matched_keys(path));
        lines.push(chosen_line(bundle.form_chosen_key(path)));
    } else {
        lines.push(chosen_line(None));
    }
    lines.push(basis_line(row));
    lines.push(branches_line(row));
    push_each(
        lines,
        "  left out: ",
        row.nested
            .iter()
            .map(|(start, end)| format!("{start}-{end}")),
    );
}

fn explain_go(lines: &mut Vec<String>, row: &RowFacts, bundle: Option<&CoverageBundle>) {
    let path = &row.function.path;
    if let Some(bundle) = bundle {
        push_each(lines, "  reports: ", bundle.go_reports());
        push_each(lines, "  matched: ", bundle.go_matched_keys(path));
        lines.push(chosen_line(bundle.go_chosen_key(path)));
    } else {
        lines.push(chosen_line(None));
    }
    lines.push(basis_line(row));
}

fn explain_jacoco(lines: &mut Vec<String>, row: &RowFacts, bundle: Option<&CoverageBundle>) {
    if let Some(bundle) = bundle {
        push_each(lines, "  reports: ", bundle.jacoco_reports());
        lines.push(chosen_line(bundle.java_chosen_class(&row.function)));
    } else {
        lines.push(chosen_line(None));
    }
    lines.push(basis_line(row));
}

fn explain_missing(name: &str, found: &[FoundFunction]) -> Vec<String> {
    let mut lines = vec![format!("No function named {name} in the table")];
    for function in found {
        lines.push(format!(
            "{}: {} {}-{} ({} lines)",
            function.path,
            function.name,
            function.start_line,
            function.end_line,
            function.file_lines
        ));
    }
    lines
}

fn show_help(message: &str, exit_code: i32) -> i32 {
    if exit_code == 0 {
        print!("{message}");
    } else {
        eprint!("{message}");
    }
    exit_code
}

fn fail(message: &str) -> i32 {
    eprintln!("{message}");
    1
}

/// A scored run: the analysis and the source files that changed while coverage ran.
struct Scored {
    analysis: Analysis,
    changed: Vec<String>,
    bundle: Option<CoverageBundle>,
}

fn selected_for_scoring(options: &Options) -> Result<Option<Vec<PathBuf>>, i32> {
    let files = match select_files(options) {
        Ok(files) => files,
        Err(error) => {
            eprintln!("{}", error.message);
            return Err(error.code);
        }
    };
    if files.is_empty() {
        println!("No source files to analyze.");
        eprintln!("No row: no source file was selected");
        return Ok(None);
    }
    Ok(Some(files))
}

fn analyze_selected(
    files: &[PathBuf],
    root: &Path,
    bundle: Option<&mut CoverageBundle>,
    lines: Option<&BTreeSet<u32>>,
) -> Result<Analysis, i32> {
    match analyze_files(files, root, bundle, lines) {
        Ok(analysis) => Ok(analysis),
        Err(AnalyzeError::Conflict(message)) => {
            eprintln!("{message}");
            Err(REPORT_FAILED_CODE)
        }
        Err(AnalyzeError::Other(message)) => Err(fail(&message)),
    }
}

/// Selects the files, runs coverage, and scores them. `Ok(None)` means there was nothing to analyze.
fn scored_entries(options: &Options, root: &Path) -> Result<Option<Scored>, i32> {
    let Some(files) = selected_for_scoring(options)? else {
        return Ok(None);
    };
    let before: Vec<Stamp> = files.iter().map(|file| stamp(file)).collect();
    let input = coverage_input(options, root, &files)?;
    let every_command_succeeded = input
        .as_ref()
        .is_some_and(|input| input.every_command_succeeded);
    let mut bundle = input.map(|input| input.bundle);
    let incomplete_fails = report_incomplete(bundle.as_ref(), every_command_succeeded);
    let changed = changed_sources(&files, &before, root);
    let analysis = match analyze_selected(&files, root, bundle.as_mut(), options.lines.as_ref()) {
        Ok(analysis) => analysis,
        Err(code) => {
            if code == REPORT_FAILED_CODE {
                note_changed(&changed);
            }
            return Err(code);
        }
    };
    if incomplete_fails {
        note_changed(&changed);
        return Err(REPORT_FAILED_CODE);
    }
    Ok(Some(Scored {
        analysis,
        changed,
        bundle,
    }))
}

/// Writes the metrics file, prints the report, and returns the threshold exit status.
fn report(options: &Options, root: &Path, scored: &Scored) -> i32 {
    let analysis = &scored.analysis;
    let entries = &analysis.entries;
    let metrics = match write_metrics(entries, root) {
        Ok(path) => path,
        Err(error) => return fail(&error.to_string()),
    };
    print!("{}", format_report(entries));
    for line in line_note_lines(&analysis.line_notes) {
        eprintln!("{line}");
    }
    note_changed(&scored.changed);
    eprintln!("Wrote {}", metrics.display());
    if entries.is_empty() {
        eprintln!("{}", no_row_reason(analysis.functions));
    }
    let status = threshold_status(options.threshold, entries);
    if !options.explain.is_empty() {
        for line in explain_lines(analysis, scored.bundle.as_ref(), &options.explain) {
            eprintln!("{line}");
        }
    }
    status
}

fn coverage_only_selection(options: &Options) -> Result<bool, i32> {
    let files = select_files(options).map_err(|error| fail(&error.message))?;
    if files.is_empty() {
        eprintln!("No source files. The coverage command did not run.");
        return Ok(false);
    }
    Ok(true)
}

fn run_coverage_only(root: &Path, command: &str) -> Result<(), i32> {
    match run_coverage_only_command(root, command) {
        Ok(()) => Ok(()),
        Err(CoverageError::CommandFailed) => Err(COMMAND_FAILED_CODE),
        Err(CoverageError::Other(message)) => Err(fail(&message)),
    }
}

/// `--coverage-only`: the report paths the command wrote, or the exit code of a failure.
/// `Ok(None)` means there were no source files, so the command did not run.
fn coverage_only_paths(options: &Options) -> Result<Option<Vec<PathBuf>>, i32> {
    if !coverage_only_selection(options)? {
        return Ok(None);
    }
    let root = resolve(&options.project_root);
    let command = options.coverage_command.as_deref().unwrap_or_default();
    run_coverage_only(&root, command)?;
    let paths = report_paths(&root).map_err(|message| fail(&message))?;
    let incomplete = incomplete_lcov_reports(&paths).map_err(|message| fail(&message))?;
    note_incomplete(&incomplete);
    if incomplete_check_fails(true, &incomplete) {
        return Err(REPORT_FAILED_CODE);
    }
    Ok(Some(paths))
}

/// `--coverage-only`: run the command, then print the report paths it wrote. Nothing is scored.
fn coverage_only(options: &Options) -> i32 {
    match coverage_only_paths(options) {
        Ok(Some(paths)) => {
            for path in paths {
                println!("{}", path.display());
            }
            0
        }
        Ok(None) => 0,
        Err(code) => code,
    }
}

fn analyze(options: &Options) -> i32 {
    let root = resolve(&options.project_root);
    recover_csharp(&root);
    if options.coverage_only {
        return coverage_only(options);
    }
    match scored_entries(options, &root) {
        Ok(Some(scored)) => report(options, &root, &scored),
        Ok(None) => 0,
        Err(code) => code,
    }
}

/// Runs the CLI with the arguments that follow the program name. Returns the exit code.
pub fn run(args: &[String]) -> i32 {
    if args.len() == 1 && args[0] == "--version" {
        let _ = writeln!(
            std::io::stdout(),
            "crapper {} (rust)",
            env!("CARGO_PKG_VERSION")
        );
        return 0;
    }
    match parse_args(args) {
        Parsed::Help { message, exit_code } => show_help(&message, exit_code),
        Parsed::Analyze(options) => analyze(&options),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|item| item.to_string()).collect()
    }

    // CR-1
    #[test]
    fn cr_1_help_text_names_the_skipped_dirs_and_test_patterns() {
        let help = help_text();
        assert!(help.starts_with("Usage: crapper"));
        assert!(help.contains("uml-viewer"));
        assert!(help.contains(".clj-kondo"));
        assert!(help.contains("*.test.cts"));
        assert!(help.contains("conftest.py"));
        assert!(help.contains("  4  coverage command failed"));
    }

    // CR-51
    #[test]
    fn cr_51_help_text_names_blood_test_rule_and_coverage_command() {
        let help = help_text();
        assert!(help.contains("Blood (.blood)"), "{help}");
        assert!(help.contains(".blood-cov"), "{help}");
        assert!(help.contains("tests.blood"), "{help}");
        assert!(help.contains("_tests.blood"), "{help}");
        assert!(help.contains("_spec.blood"), "{help}");
        assert!(help.contains("blood-cov --lcov"), "{help}");
    }

    // CR-2
    #[test]
    fn cr_2_help_anywhere_wins_and_exits_0() {
        let parsed = parse_args(&args(&["--root", "x", "--bogus", "-h"]));
        assert_eq!(
            parsed,
            Parsed::Help {
                message: help_text(),
                exit_code: 0
            }
        );
    }

    // CR-2
    #[test]
    fn cr_2_unknown_option_exits_1_with_message_and_help() {
        let parsed = parse_args(&args(&["--bogus"]));
        assert_eq!(
            parsed,
            Parsed::Help {
                message: format!("Unknown option: --bogus\n\n{}", help_text()),
                exit_code: 1,
            }
        );
    }

    // CR-2
    #[test]
    fn cr_2_take_rejects_missing_empty_and_dash_values() {
        assert!(take(&args(&["ok", "--opt", ""]), 1, "--opt").is_err());
        assert!(take(&args(&["--opt", "-1"]), 0, "--opt").is_err());
        assert!(take(&args(&["--opt"]), 0, "--opt").is_err());
        assert_eq!(
            take(&args(&["--opt", "value"]), 0, "--opt"),
            Ok("value".to_string())
        );
    }

    // CR-2
    #[test]
    fn cr_2_missing_value_exits_1_with_message() {
        let parsed = parse_args(&args(&["--root"]));
        assert_eq!(
            parsed,
            Parsed::Help {
                message: format!("--root requires a value\n\n{}", help_text()),
                exit_code: 1,
            }
        );
    }

    // CR-48
    #[test]
    fn cr_48_coverage_basis_accepts_line_branch_auto_and_defaults_to_auto() {
        for (value, expected) in [
            ("line", CoverageBasis::Line),
            ("branch", CoverageBasis::Branch),
            ("auto", CoverageBasis::Auto),
        ] {
            let Parsed::Analyze(options) = parse_args(&args(&["--coverage-basis", value])) else {
                panic!("expected an analysis for {value}");
            };
            assert_eq!(options.coverage_basis, expected, "value {value}");
        }
        let Parsed::Analyze(options) = parse_args(&[]) else {
            panic!("expected an analysis");
        };
        assert_eq!(options.coverage_basis, CoverageBasis::Auto);
    }

    // CR-48
    #[test]
    fn cr_48_coverage_basis_rejects_a_bad_value_with_the_help_text() {
        let parsed = parse_args(&args(&["--coverage-basis", "other"]));
        assert_eq!(
            parsed,
            Parsed::Help {
                message: format!(
                    "--coverage-basis requires line, branch, or auto\n\n{}",
                    help_text()
                ),
                exit_code: 1,
            }
        );
        assert!(help_text().contains("--coverage-basis <rule>"));
    }

    // CR-48
    #[test]
    fn cr_48_coverage_basis_requires_a_value() {
        for flags in [
            vec!["--coverage-basis"],
            vec!["--coverage-basis", ""],
            vec!["--coverage-basis", "-x"],
        ] {
            assert_eq!(
                parse_args(&args(&flags)),
                Parsed::Help {
                    message: format!("--coverage-basis requires a value\n\n{}", help_text()),
                    exit_code: 1,
                },
                "flags {flags:?}"
            );
        }
    }

    // CR-2
    #[test]
    fn cr_2_threshold_must_be_a_number() {
        let parsed = parse_args(&args(&["--threshold", "nope"]));
        assert_eq!(
            parsed,
            Parsed::Help {
                message: format!("--threshold requires a number\n\n{}", help_text()),
                exit_code: 1,
            }
        );
        let Parsed::Analyze(options) = parse_args(&args(&["--threshold", "5"])) else {
            panic!("expected an analysis");
        };
        assert_eq!(options.threshold, Some(5.0));
    }

    // CR-2
    #[test]
    fn cr_2_no_coverage_conflicts_with_coverage_command() {
        let parsed = parse_args(&args(&["--no-coverage", "--coverage-command", "true"]));
        assert_eq!(
            parsed,
            Parsed::Help {
                message: format!(
                    "--no-coverage cannot be combined with --coverage-command\n\n{}",
                    help_text()
                ),
                exit_code: 1,
            }
        );
    }

    // CR-37
    #[test]
    fn cr_37_coverage_only_requires_a_command_and_rejects_conflicts() {
        let cases = [
            (
                vec!["--coverage-only"],
                "--coverage-only requires --coverage-command",
            ),
            (
                vec![
                    "--coverage-only",
                    "--no-coverage",
                    "--coverage-command",
                    "true",
                ],
                "--coverage-only cannot be combined with --no-coverage",
            ),
            (
                vec![
                    "--coverage-only",
                    "--use-existing-coverage",
                    "--coverage-command",
                    "true",
                ],
                "--coverage-only cannot be combined with --use-existing-coverage",
            ),
        ];
        for (flags, message) in cases {
            assert_eq!(
                parse_args(&args(&flags)),
                Parsed::Help {
                    message: format!("{message}\n\n{}", help_text()),
                    exit_code: 1,
                },
                "flags {flags:?}"
            );
        }
    }

    // CR-38
    #[test]
    fn cr_38_coverage_report_repeats_and_keeps_the_given_order() {
        let flags = [
            "--coverage-report",
            "reports/lcov.info",
            "--coverage-report",
            "/abs/coverage.out",
            "--coverage-report",
            "reports/jacoco.xml",
        ];
        let Parsed::Analyze(options) = parse_args(&args(&flags)) else {
            panic!("expected an analysis");
        };
        assert_eq!(
            options.coverage_reports,
            args(&[
                "reports/lcov.info",
                "/abs/coverage.out",
                "reports/jacoco.xml"
            ])
        );
    }

    // CR-38
    #[test]
    fn cr_38_coverage_report_conflicts_with_every_other_coverage_source() {
        let cases = [
            (vec!["--coverage-command", "true"], "--coverage-command"),
            (vec!["--use-existing-coverage"], "--use-existing-coverage"),
            (vec!["--no-coverage"], "--no-coverage"),
            (
                vec!["--coverage-only", "--coverage-command", "true"],
                "--coverage-only",
            ),
        ];
        for (extra, other) in cases {
            let mut flags = vec!["--coverage-report", "reports/lcov.info"];
            flags.extend(extra);
            assert_eq!(
                parse_args(&args(&flags)),
                Parsed::Help {
                    message: format!(
                        "--coverage-report cannot be combined with {other}\n\n{}",
                        help_text()
                    ),
                    exit_code: 1,
                },
                "flags {flags:?}"
            );
        }
    }

    // CR-38
    #[test]
    fn cr_38_coverage_report_rejects_an_unsupported_file_name() {
        for name in [
            "report.txt",
            "lcov.out",
            "coverage.xml",
            "index.html",
            "reports/lcov.info.html",
        ] {
            assert_eq!(
                parse_args(&args(&["--coverage-report", name])),
                Parsed::Help {
                    message: format!("Report type is not supported: {name}\n\n{}", help_text()),
                    exit_code: 1,
                },
                "name {name:?}"
            );
        }
        for name in [
            "lcov.info",
            "reports/lcov.info",
            "/abs/coverage.out",
            "jacoco.xml",
        ] {
            let Parsed::Analyze(options) = parse_args(&args(&["--coverage-report", name])) else {
                panic!("{name}: expected an analysis");
            };
            assert_eq!(options.coverage_reports, args(&[name]), "name {name:?}");
        }
    }

    // CR-38
    #[test]
    fn cr_38_coverage_report_requires_a_value() {
        for flags in [vec!["--coverage-report"], vec!["--coverage-report", "-x"]] {
            assert_eq!(
                parse_args(&args(&flags)),
                Parsed::Help {
                    message: format!("--coverage-report requires a value\n\n{}", help_text()),
                    exit_code: 1,
                },
                "flags {flags:?}"
            );
        }
    }

    // CR-2
    #[test]
    fn cr_2_parse_reads_every_flag_value_and_positional() {
        let parsed = parse_args(&args(&[
            "--root",
            "proj",
            "-s",
            "src",
            "--source-root",
            "lib",
            "--changed",
            "--use-existing-coverage",
            "--coverage-command",
            "make cov",
            "--threshold",
            "7.5",
            "pkg/mod.py",
        ]));
        let Parsed::Analyze(options) = parsed else {
            panic!("expected an analysis");
        };
        assert_eq!(options.project_root, PathBuf::from("proj"));
        assert_eq!(options.source_roots, args(&["src", "lib"]));
        assert!(options.changed);
        assert!(options.use_existing_coverage);
        assert!(!options.no_coverage);
        assert_eq!(options.coverage_command.as_deref(), Some("make cov"));
        assert_eq!(options.threshold, Some(7.5));
        assert_eq!(options.positionals, args(&["pkg/mod.py"]));
    }

    // CR-2
    #[test]
    fn cr_2_defaults_to_the_current_directory_with_no_flags() {
        let Parsed::Analyze(options) = parse_args(&[]) else {
            panic!("expected an analysis");
        };
        assert_eq!(options, Options::default());
        assert_eq!(options.project_root, PathBuf::from("."));
    }

    // CR-2
    #[test]
    fn cr_2_skipped_dirs_are_sorted_and_joined() {
        let names = skipped_dirs();
        assert!(names.starts_with(".clj-kondo, .git, "));
        assert!(names.contains("__tests__"));
        assert!(names.ends_with("venv"));
    }

    // CR-17
    #[test]
    fn cr_17_worst_score_comparison_is_strict() {
        let entry = |crap: f64| Entry {
            name: "f".into(),
            namespace: "m".into(),
            complexity: 1,
            coverage: Some(0.0),
            crap: Some(crap),
            path: "m.py".into(),
            language: "python".into(),
            basis: crate::model::Basis::Line,
        };
        assert_eq!(threshold_status(Some(10.0), &[entry(10.0)]), 0);
        assert_eq!(threshold_status(Some(9.99), &[entry(10.0)]), 2);
        assert_eq!(threshold_status(Some(1.0), &[]), 6);
        assert_eq!(threshold_status(None, &[entry(10.0)]), 0);
    }

    // CR-2
    #[test]
    fn cr_2_threshold_accepts_single_underscores_between_digits() {
        let Parsed::Analyze(options) = parse_args(&args(&["--threshold", "1_0"])) else {
            panic!("expected an analysis");
        };
        assert_eq!(options.threshold, Some(10.0));
    }

    // CR-2, CR-13
    #[test]
    fn cr_2_cr_13_default_does_not_read_existing_coverage() {
        let Parsed::Analyze(options) = parse_args(&[]) else {
            panic!("expected an analysis");
        };
        assert!(!options.use_existing_coverage);
    }

    // CR-3
    #[test]
    fn cr_3_exit_code_is_the_status_or_the_negated_signal() {
        assert_eq!(exit_code(ExitStatus::from_raw(0x0100)), 1);
        assert_eq!(exit_code(ExitStatus::from_raw(0x0200)), 2);
        assert_eq!(exit_code(ExitStatus::from_raw(9)), -9);
    }

    // CR-3
    #[test]
    fn cr_3_exit_code_without_status_or_signal_is_1() {
        assert_eq!(exit_code(ExitStatus::from_raw(0x7f)), 1);
    }

    // CR-26
    #[test]
    fn cr_26_lines_parse_to_a_sorted_set_and_skip_empty_items() {
        let Parsed::Analyze(options) = parse_args(&args(&["--lines", " 9, 3,,3,+4_0 "])) else {
            panic!("expected an analysis");
        };
        assert_eq!(options.lines, Some(BTreeSet::from([3, 9, 40])));
        let Parsed::Analyze(options) = parse_args(&[]) else {
            panic!("expected an analysis");
        };
        assert_eq!(options.lines, None);
    }

    // CR-26
    #[test]
    fn cr_26_lines_above_u32_max_become_u32_max() {
        assert_eq!(
            parse_lines("99999999999999999999"),
            Ok(BTreeSet::from([u32::MAX]))
        );
        assert_eq!(parse_lines("1"), Ok(BTreeSet::from([1])));
    }

    // CR-26
    #[test]
    fn cr_26_lines_reject_zero_negative_and_non_numbers() {
        for value in ["0", "-1", "x", "1,0", "2.5", "1_", "_1"] {
            assert_eq!(
                parse_lines(value),
                Err("--lines requires positive line numbers".to_string()),
                "value {value:?}"
            );
        }
        for value in ["", " ", ",", " , ,"] {
            assert_eq!(
                parse_lines(value),
                Err("--lines requires a line number".to_string()),
                "value {value:?}"
            );
        }
    }

    // CR-46
    #[test]
    fn cr_46_line_note_lines_sums_up_only_more_than_twenty_notes() {
        let note = |line: u32| LineNote {
            path: "app.py".into(),
            line,
            past_end: line == 25,
        };
        let twenty: Vec<LineNote> = (1..=20).map(note).collect();
        let lines = line_note_lines(&twenty);
        assert_eq!(lines.len(), 20);
        assert_eq!(lines[19], "Line 20 is in no scored function of app.py");
        let mut twenty_one = twenty;
        twenty_one.push(note(21));
        let lines = line_note_lines(&twenty_one);
        assert_eq!(lines.len(), 21);
        assert_eq!(lines[20], "and 1 more");
        let past_end = line_note_lines(&[note(25)]);
        assert_eq!(past_end, vec!["Line 25 is past the end of app.py"]);
    }

    // CR-46
    #[test]
    fn cr_46_no_row_reason_names_the_missing_function_or_lines() {
        assert_eq!(no_row_reason(0), "No row: no source file holds a function");
        assert_eq!(
            no_row_reason(1),
            "No row: no function holds a line of --lines"
        );
    }

    // CR-46
    #[test]
    fn cr_46_changed_sources_names_a_file_whose_stamp_differs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let file = root.join("app.py");
        std::fs::write(&file, "x = 1\n").unwrap();
        let before = vec![stamp(&file)];
        assert!(changed_sources(std::slice::from_ref(&file), &before, root).is_empty());
        std::fs::write(&file, "x = 22\n").unwrap();
        assert_eq!(changed_sources(&[file], &before, root), vec!["app.py"]);
    }

    // CR-46
    #[test]
    fn cr_46_changed_source_note_names_the_path() {
        assert_eq!(
            changed_source_note("src/app.py"),
            "Source file changed while coverage ran: src/app.py"
        );
    }

    // CR-45
    #[test]
    fn cr_45_the_check_is_skipped_when_a_command_failed() {
        let incomplete = [PathBuf::from("coverage/lcov.info")];
        assert!(!incomplete_check_fails(false, &incomplete));
        assert!(!incomplete_check_fails(false, &[]));
    }

    // CR-45
    #[test]
    fn cr_45_the_check_runs_when_every_command_succeeded() {
        let incomplete = [PathBuf::from("coverage/lcov.info")];
        assert!(incomplete_check_fails(true, &incomplete));
        assert!(!incomplete_check_fails(true, &[]));
    }

    // CR-45: a named report is read without a coverage command of this run.
    #[test]
    fn cr_45_named_reports_do_not_count_as_a_successful_command() {
        let dir = tempfile::tempdir().expect("tempdir");
        let report = dir.path().join("coverage/lcov.info");
        std::fs::create_dir_all(report.parent().expect("parent")).expect("mkdir");
        std::fs::write(&report, "SF:app.py\nDA:1,1\n").expect("write report");
        let options = Options {
            project_root: dir.path().to_path_buf(),
            coverage_reports: vec!["coverage/lcov.info".to_string()],
            ..Default::default()
        };
        let input = coverage_bundle(&options, dir.path(), &[])
            .expect("bundle loads")
            .expect("coverage input");
        assert!(!input.every_command_succeeded);
        assert_eq!(input.bundle.incomplete_reports().len(), 1);
    }

    // CR-45: --coverage-only exits 5 when the command writes an incomplete report.
    #[test]
    fn cr_45_coverage_only_exits_5_for_an_incomplete_report() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("app.py"), "x = 1\n").expect("source");
        let options = Options {
            project_root: dir.path().to_path_buf(),
            coverage_only: true,
            coverage_command: Some(
                "mkdir -p coverage && printf 'SF:app.py\\nDA:1,1\\n' > coverage/lcov.info"
                    .to_string(),
            ),
            ..Default::default()
        };
        assert_eq!(coverage_only_paths(&options), Err(REPORT_FAILED_CODE));
    }

    // CR-46: --coverage-only with no source file does not run the coverage command.
    #[test]
    fn cr_46_coverage_only_with_no_source_file_does_not_run_the_command() {
        let dir = tempfile::tempdir().expect("tempdir");
        let options = Options {
            project_root: dir.path().to_path_buf(),
            coverage_only: true,
            coverage_command: Some("touch ran".to_string()),
            ..Default::default()
        };
        assert_eq!(coverage_only_paths(&options), Ok(None));
        assert!(!dir.path().join("ran").exists());
    }

    // CR-47: --explain takes any non-empty value, including one that starts with -, and repeats.
    #[test]
    fn cr_47_explain_takes_dash_values_and_repeats() {
        let Parsed::Analyze(options) = parse_args(&args(&[
            "--explain",
            "-main",
            "--explain",
            "choose",
            "--explain",
            "--threshold",
            "10",
        ])) else {
            panic!("expected an analysis");
        };
        assert_eq!(options.explain, ["-main", "choose", "--threshold"]);
        assert_eq!(options.positionals, ["10"]);
    }

    // CR-47: --explain with no value or an empty value is a usage error.
    #[test]
    fn cr_47_explain_requires_a_non_empty_value() {
        for flags in [vec!["--explain"], vec!["--explain", ""]] {
            assert_eq!(
                parse_args(&args(&flags)),
                Parsed::Help {
                    message: format!("--explain requires a value\n\n{}", help_text()),
                    exit_code: 1,
                },
                "flags {flags:?}"
            );
        }
    }

    fn explain_row(language: &str, name: &str) -> RowFacts {
        RowFacts {
            function: crate::model::Function {
                name: name.into(),
                namespace: "demo".into(),
                complexity: 2,
                start_line: 1,
                end_line: 4,
                path: "src/demo/app".into(),
                language: language.into(),
                jacoco_class: None,
            },
            nested: Vec::new(),
            detail: None,
        }
    }

    // CR-47: without a bundle each format prints chosen: no match and a none basis with zero counts.
    #[test]
    fn cr_47_explain_blocks_without_a_bundle_name_no_match() {
        for (language, name) in [
            ("python", "choose"),
            ("go", "Grade"),
            ("java", "place"),
            ("clojure", "choose"),
        ] {
            let row = explain_row(language, name);
            let lines = explain_block(&row, None);
            assert_eq!(lines[0], format!("Explain {name}"));
            assert_eq!(lines[2], "  chosen: no match");
            assert_eq!(lines[3], "  basis: none 0/0");
            assert!(
                !lines.iter().any(|line| line.starts_with("  reports: ")),
                "{lines:?}"
            );
            assert!(
                !lines.iter().any(|line| line.starts_with("  matched: ")),
                "{lines:?}"
            );
        }
    }
}
