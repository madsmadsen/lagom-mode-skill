// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of crapper src/crapper/runners.py.

use crate::discover::{SKIP_DIRS, is_test_file, language_of};
use crate::fs_util::resolve;
use crate::memory::MemoryLimit;
use crate::model::Language;
use crate::runner::{Command, SessionRun, nearest, nearest_marker, run_session};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ffi::OsStr;
use std::fmt::Write;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::process::Command as Process;
use std::time::{SystemTime, UNIX_EPOCH};

const MAVEN: &[&str] = &[
    "mvn",
    "-q",
    "org.jacoco:jacoco-maven-plugin:0.8.12:prepare-agent",
    "test",
    "org.jacoco:jacoco-maven-plugin:0.8.12:report",
];
const CLOJURE_LCOV: &[&str] = &["clj", "-M:cov", "--lcov"];
const CLOJURE_PLAIN: &[&str] = &["clj", "-M:cov"];
const COVERAGE_DIRS: &[&str] = &["typescript", "rust", "go", "python", "csharp", "blood"];
const VITEST_CONFIGS: &[&str] = &[
    "vitest.config.ts",
    "vitest.config.mts",
    "vitest.config.cts",
    "vitest.config.js",
    "vitest.config.mjs",
    "vitest.config.cjs",
];
const VITEST_PROVIDER: &str = "node_modules/@vitest/coverage-v8";
const MANIFESTS: &[&str] = &["package.json", "package-lock.json", "npm-shrinkwrap.json"];
const PYTHON_MARKERS: &[&str] = &[
    "pyproject.toml",
    "setup.cfg",
    "setup.py",
    "pytest.ini",
    "tox.ini",
];
const PYTEST_CONFIGS: &[&str] = &["pyproject.toml", "setup.cfg", "tox.ini"];
const COVER_ORDER: [Language; 8] = [
    Language::Clojure,
    Language::Java,
    Language::Go,
    Language::TypeScript,
    Language::Python,
    Language::Rust,
    Language::CSharp,
    Language::Blood,
];

type ManifestSnapshot = Vec<(PathBuf, Option<Vec<u8>>)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RustTool {
    LlvmCov,
    Tarpaulin,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PythonKind {
    Pytest,
    Unittest,
}

/// One planned action. Plans are pure data; `execute` interprets them.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Step {
    Notice(String),
    Run {
        command: Command,
        failure: Option<Failure>,
    },
    Disk(Disk),
    Require {
        check: Check,
        message: String,
    },
    Branch {
        check: Check,
        then: Vec<Step>,
        otherwise: Vec<Step>,
    },
}

/// The text printed when a planned command exits nonzero.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Failure {
    Text(String),
    Exit { before: String, after: String },
}

impl Failure {
    fn render(&self, code: i32) -> String {
        match self {
            Failure::Text(text) => text.clone(),
            Failure::Exit { before, after } => format!("{before}{code}{after}"),
        }
    }
}

/// A filesystem change applied by the executor.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Disk {
    Prepare(PathBuf),
    Reset(PathBuf),
    Remove(PathBuf),
    Restore(ManifestSnapshot),
    Clean(PathBuf),
    Clojure(PathBuf),
}

/// A probe that decides which branch a plan takes.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Check {
    /// The command exits zero.
    Command(Command),
    /// The last Run exited zero and the directory exists.
    Installed(PathBuf),
    /// The last Run exited zero.
    LastRunOk,
}

fn run(command: Command) -> Step {
    Step::Run {
        command,
        failure: None,
    }
}

/// Why the coverage run stops at once. A command that fails for another reason only warns
/// (MU-16), but a command that goes over the memory budget fails the run (MU-46 rule 8).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoverageStop {
    OverMemory,
    /// The memory of the command's group could not be read (MU-46 rule 15). The error text. It
    /// ends the run with exit 2.
    Unreadable(String),
}

/// Runs the coverage tools for the languages in `files`. Each command has the budget as its
/// limit (MU-46 rule 8), and the first command over it ends the run.
pub fn run_coverage(
    root: &Path,
    files: &[PathBuf],
    limit: MemoryLimit,
) -> Result<(), CoverageStop> {
    let root = resolve(root);
    let languages: BTreeSet<Language> = files.iter().filter_map(|file| language_of(file)).collect();
    for language in COVER_ORDER
        .into_iter()
        .filter(|language| languages.contains(language))
    {
        cover_language(language, &root, files, limit)?;
    }
    Ok(())
}

/// Finds an executable named `name` on the PATH, as `shutil.which` does.
pub fn which(name: &str) -> Option<PathBuf> {
    which_in(name, &env::var_os("PATH")?)
}

fn which_in(name: &str, path_var: &OsStr) -> Option<PathBuf> {
    env::split_paths(path_var)
        .map(|dir| dir.join(name))
        .find(|candidate| is_executable(candidate))
}

fn is_executable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn warn(message: &str) {
    eprintln!("{message}");
}

fn words(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|part| (*part).to_owned()).collect()
}

fn argv(parts: &[&str]) -> Command {
    Command::Argv(words(parts))
}

fn quote(part: &str) -> String {
    let safe = |c: char| c.is_ascii_alphanumeric() || "_@%+=:,./-".contains(c);
    if !part.is_empty() && part.chars().all(safe) {
        part.to_owned()
    } else {
        format!("'{}'", part.replace('\'', "'\"'\"'"))
    }
}

fn show(command: &Command) -> String {
    match command {
        Command::Shell(text) => text.clone(),
        Command::Argv(parts) => parts
            .iter()
            .map(|part| quote(part))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

fn process_for(command: &Command) -> Process {
    match command {
        Command::Shell(text) => {
            let mut process = Process::new("sh");
            process.arg("-c").arg(text);
            process
        }
        Command::Argv(parts) => {
            let mut process = Process::new(parts.first().map_or("", String::as_str));
            process.args(parts.iter().skip(1));
            process
        }
    }
}

/// The exit code that `run_shell` reports: the code, or the negative signal that ended the run.
fn session_code(run: SessionRun) -> i32 {
    run.signal.map_or(run.code, |signal| -signal)
}

/// Echoes `+ (cwd) command` to stderr, runs it with inherited output in its own session with no
/// standard input and the budget as its limit (MU-46 rule 8), returns its status. A run that the
/// memory limit killed is an error.
fn run_shell(command: &Command, cwd: &Path, limit: MemoryLimit) -> Result<i32, CoverageStop> {
    warn(&format!("+ ({}) {}", cwd.display(), show(command)));
    let pool = limit.pool();
    match run_session(process_for(command).current_dir(cwd), pool.share(0)) {
        Ok(SessionRun {
            unreadable: Some(error),
            ..
        }) => Err(CoverageStop::Unreadable(error)),
        Ok(run) if run.memory_killed => Err(CoverageStop::OverMemory),
        Ok(run) => Ok(session_code(run)),
        Err(error) => {
            warn(&format!("Coverage command failed to start: {error}"));
            Ok(127)
        }
    }
}

/// Every entry below `dir`, without following symlinked directories.
fn walk(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path.clone());
            }
            found.push(path);
        }
    }
    found
}

fn report_io(path: &Path, result: io::Result<()>) {
    if let Err(error) = result {
        warn(&format!("{}: {error}", path.display()));
    }
}

fn ensure_dir(path: &Path) {
    report_io(path, fs::create_dir_all(path));
}

fn clean_dir(path: &Path) {
    if path.exists() {
        report_io(path, fs::remove_dir_all(path));
    }
}

fn remove_file_if_present(path: &Path) {
    if path.exists() {
        report_io(path, fs::remove_file(path));
    }
}

fn report_dir(report: &Path) -> &Path {
    report.parent().unwrap_or(report)
}

/// Replaces the report's directory with an empty one.
fn prepare_report(report: &Path) {
    clean_dir(report_dir(report));
    ensure_dir(report_dir(report));
}

/// Keeps the report's directory but removes the report file a previous run left behind.
fn reset_report(report: &Path) {
    ensure_dir(report_dir(report));
    remove_file_if_present(report);
}

/// The warning for a planned command that exits nonzero, naming the language and module.
fn scored_exit(language: &str, module: &Path) -> Failure {
    Failure::Exit {
        before: format!("{language} coverage exited "),
        after: format!(
            " in {}. {language} coverage will score 0%.",
            module.display()
        ),
    }
}

/// Runs each module's plan from inside that module; with no modules, prints `none` instead.
fn cover_modules(
    root: &Path,
    modules: Vec<PathBuf>,
    none: &str,
    plan: fn(&Path) -> Vec<Step>,
    limit: MemoryLimit,
) -> Result<(), CoverageStop> {
    if modules.is_empty() {
        execute(&[Step::Notice(none.to_owned())], root, limit)?;
    }
    for module in &modules {
        execute(&plan(module), module, limit)?;
    }
    Ok(())
}

/// One language whose modules are the directories that hold a `marker` file.
struct Marked {
    extension: &'static str,
    marker: &'static str,
    none: &'static str,
    plan: fn(&Path) -> Vec<Step>,
}

const JAVA: Marked = Marked {
    extension: "java",
    marker: "pom.xml",
    none: "No pom.xml; skipping Java coverage.",
    plan: java_module_plan,
};

const GO: Marked = Marked {
    extension: "go",
    marker: "go.mod",
    none: "No go.mod; skipping Go coverage.",
    plan: go_module_plan,
};

/// Covers the modules that contain `files` with the language's extension and marker file.
fn cover_marked(
    root: &Path,
    files: &[PathBuf],
    marked: &Marked,
    limit: MemoryLimit,
) -> Result<(), CoverageStop> {
    let modules = modules_with(files, marked.extension, marked.marker, root);
    cover_modules(root, modules, marked.none, marked.plan, limit)
}

/// `target/coverage/<language>/lcov.info`, or a slug of the module path below the root.
fn coverage_report(root: &Path, module: &Path, language: Language) -> PathBuf {
    let root = resolve(root);
    let module = resolve(module);
    let base = root.join("target").join("coverage").join(language.name());
    match module.strip_prefix(&root) {
        Ok(relative) if !relative.as_os_str().is_empty() => base
            .join(posix(relative).replace('/', "__"))
            .join("lcov.info"),
        _ => base.join("lcov.info"),
    }
}

/// A relative path joined with `/`, the way Python's `as_posix` renders it.
fn posix(relative: &Path) -> String {
    relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn modules_with(files: &[PathBuf], extension: &str, marker: &str, root: &Path) -> Vec<PathBuf> {
    let modules: BTreeSet<PathBuf> = files
        .iter()
        .filter(|file| file.extension() == Some(OsStr::new(extension)))
        .filter_map(|file| nearest(file, marker, root))
        .collect();
    modules.into_iter().collect()
}

fn cover_language(
    language: Language,
    root: &Path,
    files: &[PathBuf],
    limit: MemoryLimit,
) -> Result<(), CoverageStop> {
    match language {
        Language::Clojure => cover_clojure(root, limit),
        Language::Java | Language::Go => cover_marked(root, files, marked_for(language), limit),
        Language::TypeScript => cover_typescript(root, files, limit),
        Language::Python => cover_python(root, files, limit),
        Language::Rust => cover_rust(root, files, limit),
        Language::CSharp => cover_csharp(root, files, limit),
        Language::Blood => cover_blood(root, files, limit),
    }
}

/// The module markers of the two languages that run a marked test command.
fn marked_for(language: Language) -> &'static Marked {
    if matches!(language, Language::Go) {
        &GO
    } else {
        &JAVA
    }
}

// Clojure

fn is_shared_report(coverage: &Path, path: &Path) -> bool {
    path.strip_prefix(coverage).is_ok_and(|relative| {
        relative
            .iter()
            .all(|part| !COVERAGE_DIRS.iter().any(|dir| part == *dir))
    })
}

fn remove_cloverage_html(coverage: &Path) {
    for path in walk(coverage) {
        let is_html = path.extension() == Some(OsStr::new("html"));
        if is_html && path.is_file() && is_shared_report(coverage, &path) {
            report_io(&path, fs::remove_file(&path));
        }
    }
}

fn remove_empty_dirs(coverage: &Path) {
    let mut directories: Vec<PathBuf> = walk(coverage)
        .into_iter()
        .filter(|path| path.is_dir())
        .collect();
    directories.sort();
    for path in directories
        .iter()
        .rev()
        .filter(|path| is_shared_report(coverage, path))
    {
        // A directory that still holds files stays, so a failed removal is expected.
        let _ = fs::remove_dir(path);
    }
}

/// Removes Cloverage's HTML and top-level lcov, keeping the other language reports.
fn clean_clojure(root: &Path) {
    let coverage = root.join("target").join("coverage");
    if !coverage.is_dir() {
        return;
    }
    remove_file_if_present(&coverage.join("lcov.info"));
    remove_cloverage_html(&coverage);
    remove_empty_dirs(&coverage);
}

fn clojure_plan(root: &Path) -> Vec<Step> {
    if !root.join("deps.edn").is_file() && !root.join("bb.edn").is_file() {
        return vec![Step::Notice(
            "No deps.edn or bb.edn; skipping Clojure coverage.".to_owned(),
        )];
    }
    vec![
        Step::Disk(Disk::Clojure(root.to_path_buf())),
        Step::Branch {
            check: Check::Command(argv(CLOJURE_LCOV)),
            then: Vec::new(),
            otherwise: vec![
                Step::Notice("clj -M:cov --lcov failed; retrying without --lcov.".to_owned()),
                Step::Run {
                    command: argv(CLOJURE_PLAIN),
                    failure: Some(Failure::Exit {
                        before: "Clojure coverage exited ".to_owned(),
                        after: ". Clojure coverage will score 0%.".to_owned(),
                    }),
                },
            ],
        },
    ]
}

fn cover_clojure(root: &Path, limit: MemoryLimit) -> Result<(), CoverageStop> {
    execute(&clojure_plan(root), root, limit).map(drop)
}

// Java

fn java_module_plan(module: &Path) -> Vec<Step> {
    vec![
        Step::Disk(Disk::Clean(module.join("target/site/jacoco"))),
        Step::Disk(Disk::Remove(module.join("target/jacoco.exec"))),
        Step::Run {
            command: argv(MAVEN),
            failure: Some(scored_exit("Java", module)),
        },
    ]
}

// Go

fn go_test_args(profile: &Path) -> Vec<String> {
    let mut args = words(&["go", "test", "./..."]);
    args.push(format!("-coverprofile={}", profile.display()));
    args
}

fn go_module_plan(module: &Path) -> Vec<Step> {
    let profile = module.join("target/coverage/go/coverage.out");
    vec![
        Step::Disk(Disk::Reset(profile.clone())),
        Step::Run {
            command: Command::Argv(go_test_args(&profile)),
            failure: Some(scored_exit("Go", module)),
        },
    ]
}

// TypeScript

fn package_json(package: &Path) -> Result<Option<Map<String, Value>>, String> {
    let path = package.join("package.json");
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(&path).map_err(|error| format!("{}: {error}", path.display()))?;
    let value: Value =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    match value {
        Value::Object(data) => Ok(Some(data)),
        _ => Err(format!("{}: expected a JSON object", path.display())),
    }
}

fn scripts_of(mut data: Map<String, Value>) -> Map<String, Value> {
    match data.remove("scripts") {
        Some(Value::Object(scripts)) => scripts,
        _ => Map::new(),
    }
}

fn uses_vitest(package: &Path, scripts: &Map<String, Value>) -> bool {
    let test_mentions = scripts
        .get("test")
        .is_some_and(|test| test.to_string().contains("vitest"));
    test_mentions
        || VITEST_CONFIGS
            .iter()
            .any(|name| package.join(name).is_file())
}

fn vitest_includes(package: &Path, files: &[PathBuf]) -> Vec<String> {
    let package = resolve(package);
    files
        .iter()
        .filter(|file| language_of(file) == Some(Language::TypeScript) && !is_test_file(file))
        .filter_map(|file| resolve(file).strip_prefix(&package).ok().map(posix))
        .collect()
}

fn vitest_coverage_command(package: &Path, files: &[PathBuf], report_dir: &Path) -> Vec<String> {
    let binary = package.join("node_modules/.bin/vitest");
    let mut command = if binary.is_file() {
        vec![binary.display().to_string()]
    } else {
        words(&["npx", "vitest"])
    };
    command.extend(words(&["run", "--coverage", "--coverage.reporter=lcov"]));
    command.push(format!(
        "--coverage.reportsDirectory={}",
        report_dir.display()
    ));
    command.push("--coverage.reportOnFailure=true".to_owned());
    command.extend(
        vitest_includes(package, files)
            .into_iter()
            .map(|include| format!("--coverage.include={include}")),
    );
    command
}

fn c8_command(report_dir: &Path) -> Vec<String> {
    let mut command = words(&["npx", "--yes", "c8", "--reporter=lcov", "--reports-dir"]);
    command.push(report_dir.display().to_string());
    command.extend(words(&["npm", "test"]));
    command
}

/// Argument vector that writes LCOV into `report_dir`; `None` when there is no test script.
fn typescript_command(
    package: &Path,
    files: &[PathBuf],
    report_dir: &Path,
) -> Result<Option<Vec<String>>, String> {
    let Some(data) = package_json(package)? else {
        return Ok(None);
    };
    let scripts = scripts_of(data);
    if scripts.contains_key("coverage") {
        return Ok(Some(words(&["npm", "run", "coverage"])));
    }
    if uses_vitest(package, &scripts) {
        return Ok(Some(vitest_coverage_command(package, files, report_dir)));
    }
    if !scripts.contains_key("test") {
        return Ok(None);
    }
    Ok(Some(c8_command(report_dir)))
}

fn vitest_version(package: &Path) -> Option<String> {
    let installed = package.join("node_modules/vitest/package.json");
    let text = fs::read_to_string(&installed).ok()?;
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(data)) => data.get("version")?.as_str().map(str::to_owned),
        Ok(_) => None,
        Err(error) => {
            warn(&format!("{}: {error}", installed.display()));
            None
        }
    }
}

fn vitest_provider_spec(version: Option<&str>) -> String {
    match version {
        Some(version) => format!("@vitest/coverage-v8@{version}"),
        None => "@vitest/coverage-v8".to_owned(),
    }
}

fn manifest_snapshot(package: &Path) -> ManifestSnapshot {
    MANIFESTS
        .iter()
        .map(|name| {
            let path = package.join(name);
            let content = fs::read(&path).ok();
            (path, content)
        })
        .collect()
}

fn restore_manifest(path: &Path, content: Option<&[u8]>) {
    match content {
        None => remove_file_if_present(path),
        Some(bytes) => {
            if fs::read(path).ok().as_deref() != Some(bytes) {
                report_io(path, fs::write(path, bytes));
            }
        }
    }
}

fn restore_manifests(snapshot: &ManifestSnapshot) {
    for (path, content) in snapshot {
        restore_manifest(path, content.as_deref());
    }
}

fn needs_vitest_provider(command: &[String]) -> bool {
    let custom_script = command
        .iter()
        .map(String::as_str)
        .take(3)
        .eq(["npm", "run", "coverage"]);
    !custom_script
        && command
            .iter()
            .any(|part| Path::new(part).file_name() == Some(OsStr::new("vitest")))
}

fn typescript_packages(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let root = resolve(root);
    let packages: BTreeSet<PathBuf> = files
        .iter()
        .filter(|file| language_of(file) == Some(Language::TypeScript))
        .filter_map(|file| nearest(file, "package.json", &root))
        .map(|package| resolve(&package))
        .collect();
    packages.into_iter().collect()
}

/// What a missing Vitest coverage provider needs: the pinned install spec and the manifests to restore.
struct ProviderSetup {
    spec: String,
    manifests: ManifestSnapshot,
}

fn provider_setup(package: &Path) -> ProviderSetup {
    ProviderSetup {
        spec: vitest_provider_spec(vitest_version(package).as_deref()),
        manifests: manifest_snapshot(package),
    }
}

/// Steps that install Vitest's coverage provider, restore the manifests, and require the provider.
fn vitest_provider_steps(package: &Path, setup: ProviderSetup) -> Vec<Step> {
    vec![
        Step::Notice(format!(
            "Installing {} so Vitest can write LCOV. package.json and the lockfile are restored afterward.",
            setup.spec
        )),
        run(argv(&[
            "npm",
            "install",
            "--no-save",
            "--no-package-lock",
            setup.spec.as_str(),
        ])),
        Step::Disk(Disk::Restore(setup.manifests)),
        Step::Require {
            check: Check::Installed(package.join(VITEST_PROVIDER)),
            message: "Vitest's coverage provider is missing. TypeScript coverage will score 0%."
                .to_owned(),
        },
    ]
}

/// The steps that cover one TypeScript package, or the message that explains why there are none.
fn typescript_plan(
    package: &Path,
    report: &Path,
    command: Result<Option<Vec<String>>, String>,
) -> Vec<Step> {
    let command = match command {
        Err(message) => return vec![Step::Notice(message)],
        Ok(None) => {
            return vec![Step::Notice(format!(
                "No package.json test script in {}; skipping TypeScript coverage.",
                package.display()
            ))];
        }
        Ok(Some(command)) => command,
    };
    let mut steps = if needs_vitest_provider(&command) && !package.join(VITEST_PROVIDER).is_dir() {
        vitest_provider_steps(package, provider_setup(package))
    } else {
        Vec::new()
    };
    steps.push(Step::Disk(Disk::Prepare(report.to_path_buf())));
    steps.push(Step::Run {
        command: Command::Argv(command),
        failure: Some(Failure::Exit {
            before: "TypeScript coverage exited ".to_owned(),
            after: format!(
                " in {}. TypeScript coverage will score 0%.",
                package.display()
            ),
        }),
    });
    steps
}

fn cover_typescript_package(
    root: &Path,
    files: &[PathBuf],
    package: &Path,
    limit: MemoryLimit,
) -> Result<(), CoverageStop> {
    let report = coverage_report(root, package, Language::TypeScript);
    let command = typescript_command(package, files, report_dir(&report));
    execute(&typescript_plan(package, &report, command), package, limit).map(drop)
}

fn cover_typescript(
    root: &Path,
    files: &[PathBuf],
    limit: MemoryLimit,
) -> Result<(), CoverageStop> {
    let packages = typescript_packages(root, files);
    if packages.is_empty() {
        warn("No package.json; skipping TypeScript coverage.");
        return Ok(());
    }
    for package in packages {
        cover_typescript_package(root, files, &package, limit)?;
    }
    Ok(())
}

// Python

fn python_roots(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let root = resolve(root);
    let roots: BTreeSet<PathBuf> = files
        .iter()
        .filter(|file| file.extension() == Some(OsStr::new("py")))
        .map(|file| resolve(&nearest_marker(file, &root, PYTHON_MARKERS)))
        .collect();
    roots.into_iter().collect()
}

fn python_executable(package: &Path) -> String {
    [".venv/bin/python", "venv/bin/python"]
        .iter()
        .map(|relative| package.join(relative))
        .find(|candidate| candidate.is_file())
        .map_or_else(
            || "python3".to_owned(),
            |candidate| candidate.display().to_string(),
        )
}

fn config_mentions_pytest(path: &Path) -> bool {
    fs::read(path).is_ok_and(|bytes| String::from_utf8_lossy(&bytes).contains("pytest"))
}

fn uses_pytest(package: &Path) -> bool {
    ["pytest.ini", "conftest.py"]
        .iter()
        .any(|name| package.join(name).is_file())
        || PYTEST_CONFIGS
            .iter()
            .any(|name| config_mentions_pytest(&package.join(name)))
}

/// A top-level module is named without `.py`, which coverage.py `--source` requires.
fn source_name(relative: &Path) -> String {
    let single = relative.components().count() == 1;
    let name = if single {
        relative.file_stem()
    } else {
        relative.iter().next()
    };
    name.map(|part| part.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn python_sources(package: &Path, files: &[PathBuf]) -> String {
    let package = resolve(package);
    let tops: BTreeSet<String> = files
        .iter()
        .filter(|file| file.extension() == Some(OsStr::new("py")) && !is_test_file(file))
        .filter_map(|file| resolve(file).strip_prefix(&package).ok().map(source_name))
        .collect();
    tops.into_iter().collect::<Vec<_>>().join(",")
}

fn python_coverage_commands(
    py: &str,
    kind: PythonKind,
    data_file: &Path,
    report: &Path,
    source: &str,
) -> (Vec<String>, Vec<String>) {
    let data = format!("--data-file={}", data_file.display());
    let mut run = words(&[py, "-m", "coverage", "run"]);
    run.push(data.clone());
    if !source.is_empty() {
        run.push(format!("--source={source}"));
    }
    run.extend(match kind {
        PythonKind::Pytest => words(&["-m", "pytest"]),
        PythonKind::Unittest => words(&["-m", "unittest", "discover", "-s", "."]),
    });
    let mut lcov = words(&[py, "-m", "coverage", "lcov"]);
    lcov.extend([data, "-o".to_owned(), report.display().to_string()]);
    (run, lcov)
}

/// Installs `module` with pip, after a notice that the project requirements are untouched.
fn install_module(py: &str, module: &str) -> Vec<Step> {
    vec![
        Step::Notice(format!(
            "Installing {module} for Python coverage. The project requirements are left unchanged."
        )),
        run(argv(&[
            py,
            "-m",
            "pip",
            "install",
            "--disable-pip-version-check",
            module,
        ])),
    ]
}

fn import_probe(py: &str, module: &str) -> Check {
    let probe = format!("import {module}");
    Check::Command(argv(&[py, "-c", probe.as_str()]))
}

/// Pytest when it imports, otherwise a notice and unittest discovery.
fn test_steps(
    py: &str,
    package: &Path,
    uses_pytest: bool,
    pytest_run: Command,
    unittest_run: Command,
) -> Vec<Step> {
    if !uses_pytest {
        return vec![run(unittest_run)];
    }
    let mut otherwise = install_module(py, "pytest");
    otherwise.push(Step::Branch {
        check: Check::LastRunOk,
        then: vec![run(pytest_run.clone())],
        otherwise: vec![
            Step::Notice(format!(
                "pytest is missing in {}. Falling back to unittest.",
                package.display()
            )),
            run(unittest_run),
        ],
    });
    vec![Step::Branch {
        check: import_probe(py, "pytest"),
        then: vec![run(pytest_run)],
        otherwise,
    }]
}

/// Everything before the test run: coverage present, report and data reset, then the tests.
/// The last Run in the plan is the test run, so `execute` returns its exit code.
fn python_run_plan(
    py: &str,
    package: &Path,
    uses_pytest: bool,
    data: &Path,
    report: &Path,
    source: &str,
) -> Vec<Step> {
    let command = |kind: PythonKind| {
        Command::Argv(python_coverage_commands(py, kind, data, report, source).0)
    };
    let mut install = install_module(py, "coverage");
    install.push(Step::Require {
        check: Check::LastRunOk,
        message: format!(
            "coverage is missing in {}. Python coverage will score 0%.",
            package.display()
        ),
    });
    let mut steps = vec![
        Step::Branch {
            check: import_probe(py, "coverage"),
            then: Vec::new(),
            otherwise: install,
        },
        Step::Disk(Disk::Reset(report.to_path_buf())),
        Step::Disk(Disk::Remove(data.to_path_buf())),
    ];
    steps.extend(test_steps(
        py,
        package,
        uses_pytest,
        command(PythonKind::Pytest),
        command(PythonKind::Unittest),
    ));
    steps
}

/// Records LCOV after the tests exited with `code`, and warns as the outcome requires.
fn python_record_plan(package: &Path, code: i32, data_exists: bool, lcov: Command) -> Vec<Step> {
    if !data_exists {
        return if code == 0 {
            Vec::new()
        } else {
            vec![Step::Notice(format!(
                "Python coverage exited {code} in {}. Python coverage will score 0%.",
                package.display()
            ))]
        };
    }
    let tests_warning = if code == 0 {
        Vec::new()
    } else {
        vec![Step::Notice(format!(
            "Python tests exited {code} in {}. Coverage was still recorded.",
            package.display()
        ))]
    };
    vec![
        Step::Run {
            command: lcov,
            failure: Some(Failure::Exit {
                before: "coverage lcov exited ".to_owned(),
                after: format!(" in {}. Python coverage will score 0%.", package.display()),
            }),
        },
        Step::Branch {
            check: Check::LastRunOk,
            then: tests_warning,
            otherwise: Vec::new(),
        },
    ]
}

fn cover_python_package(
    root: &Path,
    files: &[PathBuf],
    package: &Path,
    limit: MemoryLimit,
) -> Result<(), CoverageStop> {
    let report = coverage_report(root, package, Language::Python);
    let py = python_executable(package);
    let data = report_dir(&report).join(".coverage");
    let source = python_sources(package, files);
    let (_, lcov) = python_coverage_commands(&py, PythonKind::Unittest, &data, &report, &source);
    let plan = python_run_plan(&py, package, uses_pytest(package), &data, &report, &source);
    if let Some(code) = execute(&plan, package, limit)? {
        execute(
            &python_record_plan(package, code, data.exists(), Command::Argv(lcov)),
            package,
            limit,
        )?;
    }
    Ok(())
}

fn cover_python(root: &Path, files: &[PathBuf], limit: MemoryLimit) -> Result<(), CoverageStop> {
    for package in python_roots(root, files) {
        cover_python_package(root, files, &package, limit)?;
    }
    Ok(())
}

// Rust

fn rust_modules(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    resolved_modules(root, files, "rs", "Cargo.toml")
}

/// The resolved directories of the `marker` files above the `extension` sources.
fn resolved_modules(root: &Path, files: &[PathBuf], extension: &str, marker: &str) -> Vec<PathBuf> {
    let root = resolve(root);
    modules_with(files, extension, marker, &root)
        .into_iter()
        .map(|module| resolve(&module))
        .collect()
}

fn rust_coverage_command(tool: RustTool, report: &Path) -> Vec<String> {
    match tool {
        RustTool::LlvmCov => {
            let mut command = words(&["cargo", "llvm-cov", "--lcov", "--output-path"]);
            command.push(report.display().to_string());
            command
        }
        RustTool::Tarpaulin => {
            let mut command = words(&["cargo", "tarpaulin", "--out", "Lcov", "--output-dir"]);
            command.push(report_dir(report).display().to_string());
            command
        }
    }
}

fn installed_rust_tool(path_var: &OsStr) -> Option<RustTool> {
    if which_in("cargo-llvm-cov", path_var).is_some() {
        Some(RustTool::LlvmCov)
    } else if which_in("cargo-tarpaulin", path_var).is_some() {
        Some(RustTool::Tarpaulin)
    } else {
        None
    }
}

fn rust_install_notice() -> &'static str {
    "Neither cargo-llvm-cov nor cargo-tarpaulin is installed. Installing cargo-llvm-cov."
}

/// The ordered install steps; the notice always precedes the cargo install command.
fn rust_install_plan(has_rustup: bool) -> Vec<Step> {
    let mut plan = vec![Step::Notice(rust_install_notice().to_owned())];
    if has_rustup {
        plan.push(Step::Run {
            command: argv(&["rustup", "component", "add", "llvm-tools-preview"]),
            failure: Some(Failure::Text(
                "rustup component add llvm-tools-preview failed.".to_owned(),
            )),
        });
    }
    plan.push(run(argv(&[
        "cargo",
        "install",
        "cargo-llvm-cov",
        "--locked",
    ])));
    plan
}

/// Interprets a plan in order. Returns the last Run's status, or None when a Require stopped it.
/// A command over the memory budget is an error and stops the plan.
fn execute(steps: &[Step], cwd: &Path, limit: MemoryLimit) -> Result<Option<i32>, CoverageStop> {
    let mut last = 0;
    Ok(run_steps(steps, cwd, &mut last, limit)?.then_some(last))
}

fn run_steps(
    steps: &[Step],
    cwd: &Path,
    last: &mut i32,
    limit: MemoryLimit,
) -> Result<bool, CoverageStop> {
    for step in steps {
        if !run_step(step, cwd, last, limit)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Runs one step; false stops the plan.
fn run_step(
    step: &Step,
    cwd: &Path,
    last: &mut i32,
    limit: MemoryLimit,
) -> Result<bool, CoverageStop> {
    match step {
        Step::Notice(text) => {
            warn(text);
        }
        Step::Run { command, failure } => {
            *last = run_reported(command, cwd, failure.as_ref(), limit)?;
        }
        Step::Disk(disk) => run_disk(disk),
        Step::Require { check, message } => return require(check, message, cwd, *last, limit),
        Step::Branch {
            check,
            then,
            otherwise,
        } => return run_branch(check, then, otherwise, cwd, last, limit),
    }
    Ok(true)
}

/// Runs the then-steps when the check holds, the otherwise-steps when not.
fn run_branch(
    check: &Check,
    then: &[Step],
    otherwise: &[Step],
    cwd: &Path,
    last: &mut i32,
    limit: MemoryLimit,
) -> Result<bool, CoverageStop> {
    let branch = if holds(check, cwd, *last, limit)? {
        then
    } else {
        otherwise
    };
    run_steps(branch, cwd, last, limit)
}

fn require(
    check: &Check,
    message: &str,
    cwd: &Path,
    last: i32,
    limit: MemoryLimit,
) -> Result<bool, CoverageStop> {
    if holds(check, cwd, last, limit)? {
        return Ok(true);
    }
    warn(message);
    Ok(false)
}

fn holds(check: &Check, cwd: &Path, last: i32, limit: MemoryLimit) -> Result<bool, CoverageStop> {
    Ok(match check {
        Check::Command(command) => run_shell(command, cwd, limit)? == 0,
        Check::Installed(dir) => last == 0 && dir.is_dir(),
        Check::LastRunOk => last == 0,
    })
}

/// The warning for a planned command that exits nonzero; none on success or without failure text.
fn failure_text(failure: Option<&Failure>, code: i32) -> Option<String> {
    failure
        .filter(|_| code != 0)
        .map(|failure| failure.render(code))
}

/// Runs a planned command, printing its failure text when it exits nonzero.
fn run_reported(
    command: &Command,
    cwd: &Path,
    failure: Option<&Failure>,
    limit: MemoryLimit,
) -> Result<i32, CoverageStop> {
    let code = run_shell(command, cwd, limit)?;
    if let Some(text) = failure_text(failure, code) {
        warn(&text);
    }
    Ok(code)
}

fn run_disk(disk: &Disk) {
    match disk {
        Disk::Prepare(report) => prepare_report(report),
        Disk::Reset(report) => reset_report(report),
        Disk::Remove(path) => remove_file_if_present(path),
        Disk::Restore(snapshot) => restore_manifests(snapshot),
        Disk::Clean(dir) => clean_dir(dir),
        Disk::Clojure(root) => clean_clojure(root),
    }
}

/// The LLVM tool when the install exited zero and cargo-llvm-cov is now on the PATH.
fn llvm_cov_after_install(install: Option<i32>, found: bool) -> Option<RustTool> {
    (install == Some(0) && found).then_some(RustTool::LlvmCov)
}

fn install_llvm_cov(limit: MemoryLimit) -> Result<Option<RustTool>, CoverageStop> {
    let plan = rust_install_plan(which("rustup").is_some());
    let cwd = env::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let installed = execute(&plan, &cwd, limit)?;
    if let Some(tool) = llvm_cov_after_install(installed, which("cargo-llvm-cov").is_some()) {
        return Ok(Some(tool));
    }
    warn("Rust coverage will score 0%.");
    Ok(None)
}

fn rust_kind(limit: MemoryLimit) -> Result<Option<RustTool>, CoverageStop> {
    let path_var = env::var_os("PATH").unwrap_or_default();
    match installed_rust_tool(&path_var) {
        Some(tool) => Ok(Some(tool)),
        None => install_llvm_cov(limit),
    }
}

fn rust_module_plan(root: &Path, module: &Path, tool: RustTool) -> Vec<Step> {
    let report = coverage_report(root, module, Language::Rust);
    vec![
        Step::Disk(Disk::Reset(report.clone())),
        Step::Run {
            command: Command::Argv(rust_coverage_command(tool, &report)),
            failure: Some(scored_exit("Rust", module)),
        },
    ]
}

fn cover_rust_module(
    root: &Path,
    module: &Path,
    tool: RustTool,
    limit: MemoryLimit,
) -> Result<(), CoverageStop> {
    execute(&rust_module_plan(root, module, tool), module, limit).map(drop)
}

fn cover_rust(root: &Path, files: &[PathBuf], limit: MemoryLimit) -> Result<(), CoverageStop> {
    let modules = rust_modules(root, files);
    if modules.is_empty() {
        warn("No Cargo.toml; skipping Rust coverage.");
        return Ok(());
    }
    let Some(tool) = rust_kind(limit)? else {
        return Ok(());
    };
    for module in modules {
        cover_rust_module(root, &module, tool, limit)?;
    }
    Ok(())
}

// Blood

fn blood_modules(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    resolved_modules(root, files, "blood", "package.blood")
}

fn blood_coverage_command(report: &Path) -> Command {
    Command::Argv(vec![
        "blood-cov".to_owned(),
        "--lcov".to_owned(),
        report.display().to_string(),
        "test".to_owned(),
    ])
}

fn blood_unavailable() -> &'static str {
    "blood-cov is not installed. Blood coverage will score 0%."
}

/// Runs `blood-cov` for each `package.blood` module. The injected `exec`, `notify`, and
/// `available` closures let a test check the run without the tool.
fn cover_blood_with(
    root: &Path,
    files: &[PathBuf],
    exec: &mut Exec<'_>,
    notify: &mut dyn FnMut(&str),
    available: &mut dyn FnMut(&str) -> bool,
) -> Result<(), CoverageStop> {
    let root = resolve(root);
    let modules = blood_modules(&root, files);
    if modules.is_empty() {
        notify("No package.blood; skipping Blood coverage.");
        return Ok(());
    }
    if !available("blood-cov") {
        notify(blood_unavailable());
        return Ok(());
    }
    for module in &modules {
        cover_blood_module(&root, module, exec, notify)?;
    }
    Ok(())
}

fn cover_blood_module(
    root: &Path,
    module: &Path,
    exec: &mut Exec<'_>,
    notify: &mut dyn FnMut(&str),
) -> Result<(), CoverageStop> {
    let report = coverage_report(root, module, Language::Blood);
    reset_report(&report);
    let code = exec(&blood_coverage_command(&report), module)?;
    if let Some(message) = failure_text(Some(&scored_exit("Blood", module)), code) {
        notify(&message);
    }
    Ok(())
}

fn cover_blood(root: &Path, files: &[PathBuf], limit: MemoryLimit) -> Result<(), CoverageStop> {
    cover_blood_with(
        root,
        files,
        &mut |command, cwd| run_shell(command, cwd, limit),
        &mut warn,
        &mut |name| which(name).is_some(),
    )
}

// C#

const COLLECTOR: &str = "XPlat Code Coverage";
const LCOV_FORMAT: &str =
    "DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov";
const COVERAGE_INFO: &str = "coverage.info";
const CSHARP_RESTORE: &str = ".mutator-csharp-restore";
const CRAPPER_RESTORE: &str = ".crapper-csharp-restore";
const PID_FILE: &str = "pid.txt";
const ABSENT_FILE: &str = "absent.txt";
const ROOT_MIRROR: &str = "root";
const ABOVE_MIRROR: &str = "above";

/// Runs the coverlet coverage of each solution that holds a selected C# file, then merges the
/// report of each test project into one `lcov.info` (MU-45). A test project without the
/// collector gets it for one short window: the files are copied to a snapshot, restored from
/// a drop guard, and recovered by the next run after a kill (MU-45).
fn cover_csharp(root: &Path, files: &[PathBuf], limit: MemoryLimit) -> Result<(), CoverageStop> {
    cover_csharp_with(
        root,
        files,
        &mut |command, dir| run_shell(command, dir, limit),
        &mut warn,
        &mut live_process,
    )
}

/// What a C# command runner gives: the exit code, or the stop of a memory kill.
type Exec<'a> = dyn FnMut(&Command, &Path) -> Result<i32, CoverageStop> + 'a;

fn cover_csharp_with(
    root: &Path,
    files: &[PathBuf],
    exec: &mut Exec<'_>,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(i32) -> bool,
) -> Result<(), CoverageStop> {
    let root = resolve(root);
    clean_csharp_reports(&root);
    let units = solution_units(&root, files);
    if units.is_empty() {
        notify("No .sln or .slnx; skipping C# coverage.");
        return Ok(());
    }
    for unit in &units {
        cover_unit_with(&root, unit, exec, notify, check)?;
    }
    Ok(())
}

/// Recover the snapshot folder of a killed mutator run at the start of every run (MU-45).
pub fn recover_csharp(root: &Path) {
    recover_with(root, &mut live_process, &mut warn);
}

/// Remove every C# report of an earlier run, so that no unit of this run, and no unit that
/// this run no longer visits, can score its functions with stale hits (MU-45).
fn clean_csharp_reports(root: &Path) {
    clean_dir(&root.join("target").join("coverage").join("csharp"));
}

/// The nearest folder of each selected C# file that holds one or more solution files.
fn solution_units(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let mut units = BTreeSet::new();
    for file in files {
        if language_of(file) != Some(Language::CSharp) {
            continue;
        }
        if let Some(unit) = nearest_solution(file, root) {
            units.insert(unit);
        }
    }
    units.into_iter().collect()
}

fn nearest_solution(file: &Path, root: &Path) -> Option<PathBuf> {
    let mut current = resolve(file).parent()?.to_path_buf();
    loop {
        if !solutions_in(&current).is_empty() {
            return Some(current);
        }
        if current == *root {
            return None;
        }
        current = current.parent()?.to_path_buf();
    }
}

fn solutions_in(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && is_solution(path))
        .collect();
    found.sort();
    found
}

pub(crate) fn is_solution(path: &Path) -> bool {
    matches!(
        path.extension().and_then(OsStr::to_str),
        Some("sln" | "slnx")
    )
}

fn cover_unit_with(
    root: &Path,
    unit: &Path,
    exec: &mut Exec<'_>,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(i32) -> bool,
) -> Result<(), CoverageStop> {
    let report = coverage_report(root, unit, Language::CSharp);
    let Some(report_dir) = report.parent().map(Path::to_path_buf) else {
        return Ok(());
    };
    let solutions = solutions_in(unit);
    let [solution] = solutions.as_slice() else {
        notify(&format!(
            "More than one .sln or .slnx in {}. Skipping C# coverage there.",
            unit.display()
        ));
        return Ok(());
    };
    if let Err(error) = fs::create_dir_all(&report_dir) {
        notify(&format!(
            "Could not prepare {}: {error}",
            report_dir.display()
        ));
        return Ok(());
    }
    run_unit(
        UnitRun {
            root,
            unit,
            solution,
            report: &report,
            report_dir: &report_dir,
        },
        exec,
        notify,
        check,
    )
}

/// One solution of one unit, with the report paths of the run.
struct UnitRun<'a> {
    root: &'a Path,
    unit: &'a Path,
    solution: &'a Path,
    report: &'a Path,
    report_dir: &'a Path,
}

/// Install the collector when the unit needs it, run `dotnet test`, and merge the reports.
fn run_unit(
    run: UnitRun<'_>,
    exec: &mut Exec<'_>,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(i32) -> bool,
) -> Result<(), CoverageStop> {
    let raw = run.report_dir.join("raw");
    let installed = match install_collector(run.root, run.unit, run.solution, exec, notify, check)?
    {
        Install::None => false,
        Install::Skipped => return Ok(()),
        Install::Ready(mut guard) => {
            guard.restore();
            true
        }
    };
    let code = exec(
        &dotnet_test_command(run.solution, &raw, installed),
        run.unit,
    )?;
    if let Some(message) = failure_text(Some(&scored_exit("C#", run.unit)), code) {
        notify(&message);
    }
    let reports = coverage_info_files(&raw);
    if reports.is_empty() {
        notify(&format!(
            "dotnet test wrote no coverage.info for {}. C# coverage will score 0%.",
            run.unit.display()
        ));
    } else {
        write_merged(&reports, run.report);
    }
    clean_dir(&raw);
    Ok(())
}

fn dotnet_test_command(solution: &Path, raw: &Path, no_restore: bool) -> Command {
    let mut parts = vec![
        "dotnet".to_string(),
        "test".to_string(),
        solution.display().to_string(),
    ];
    if no_restore {
        parts.push("--no-restore".to_string());
    }
    parts.extend([
        "--collect".to_string(),
        COLLECTOR.to_string(),
        "--results-directory".to_string(),
        raw.display().to_string(),
        "--".to_string(),
        LCOV_FORMAT.to_string(),
    ]);
    Command::Argv(parts)
}

/// Each `coverage.info` in the folder of one test project directly under `raw`.
fn coverage_info_files(raw: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(raw) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path().join(COVERAGE_INFO))
        .filter(|path| path.is_file())
        .collect();
    found.sort();
    found
}

/// One source file's merged LCOV record.
#[derive(Default)]
struct Merged {
    lines: BTreeMap<u32, u64>,
    branches: BTreeMap<(u32, String, String), u64>,
}

fn write_merged(reports: &[PathBuf], report: &Path) {
    attempt(
        &format!("Could not write {}", report.display()),
        fs::write(report, merge_lcov(reports)),
    );
}

/// The text of one LCOV report with the hits of each line and each branch added up.
/// Only `SF`, `DA`, `BRDA`, and `end_of_record` lines are written again (MU-45).
fn merge_lcov(reports: &[PathBuf]) -> String {
    let mut merged: BTreeMap<String, Merged> = BTreeMap::new();
    for report in reports {
        let Ok(text) = fs::read_to_string(report) else {
            continue;
        };
        merge_report(&text, &mut merged);
    }
    render_merged(&merged)
}

fn merge_report(text: &str, merged: &mut BTreeMap<String, Merged>) {
    let mut source: Option<String> = None;
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("SF:") {
            merged.entry(path.to_string()).or_default();
            source = Some(path.to_string());
        } else if let Some(hits) = line.strip_prefix("DA:") {
            if let Some(record) = source.as_ref().and_then(|path| merged.get_mut(path)) {
                add_line_hit(hits, record);
            }
        } else if let Some(hits) = line.strip_prefix("BRDA:") {
            if let Some(record) = source.as_ref().and_then(|path| merged.get_mut(path)) {
                add_branch_hit(hits, record);
            }
        }
    }
}

fn add_line_hit(text: &str, record: &mut Merged) {
    let Some((line, rest)) = text.split_once(',') else {
        return;
    };
    let Some(hits) = rest.split(',').next() else {
        return;
    };
    if let (Ok(line), Ok(hits)) = (line.parse::<u32>(), hits.parse::<u64>()) {
        *record.lines.entry(line).or_default() += hits;
    }
}

fn add_branch_hit(text: &str, record: &mut Merged) {
    let mut parts = text.splitn(4, ',');
    let (Some(line), Some(block), Some(branch), Some(hits)) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return;
    };
    if let (Ok(line), Ok(hits)) = (line.parse::<u32>(), hits.parse::<u64>()) {
        *record
            .branches
            .entry((line, block.to_string(), branch.to_string()))
            .or_default() += hits;
    }
}

fn render_merged(merged: &BTreeMap<String, Merged>) -> String {
    let mut text = String::new();
    for (path, record) in merged {
        let _ = writeln!(text, "SF:{path}");
        for (line, hits) in &record.lines {
            let _ = writeln!(text, "DA:{line},{hits}");
        }
        for ((line, block, branch), hits) in &record.branches {
            let _ = writeln!(text, "BRDA:{line},{block},{branch},{hits}");
        }
        text.push_str("end_of_record\n");
    }
    text
}

/// The outcome of the collector install of one unit.
enum Install {
    /// No test project lacks the collector; the test run does the implicit restore.
    None,
    /// The collector is installed and the project files are back; the guard is ready to drop.
    Ready(Guard),
    /// The unit is skipped with a warning.
    Skipped,
}

/// A file of the snapshot, with the bytes from before the adds. `mirror` is the name of
/// its `before/` and `after/` copy: the path below the root below `root/`, or the path of a
/// file above the root below `above/` (MU-45).
struct SnapshotFile {
    path: PathBuf,
    mirror: PathBuf,
    before: Option<Vec<u8>>,
}

/// Puts each snapshot file back, deletes each file that was absent, and deletes the
/// snapshot folder. It runs on a normal end, on an early return, and on a panic (MU-45).
struct Guard {
    root: PathBuf,
    files: Option<Vec<SnapshotFile>>,
}

impl Guard {
    fn restore(&mut self) {
        let Some(files) = self.files.take() else {
            return;
        };
        for file in &files {
            restore_snapshot_file(&self.root, file);
        }
        delete_snapshot(&self.root);
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        self.restore();
    }
}

fn install_collector(
    root: &Path,
    unit: &Path,
    solution: &Path,
    exec: &mut Exec<'_>,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(i32) -> bool,
) -> Result<Install, CoverageStop> {
    let projects = projects_without_collector(root, unit);
    if projects.is_empty() {
        return Ok(Install::None);
    }
    let Some(files) = snapshot_for_install(root, unit, &projects, notify, check) else {
        return Ok(Install::Skipped);
    };
    let mut guard = Guard {
        root: root.to_path_buf(),
        files: Some(files),
    };
    write_before(&guard);
    if !add_collectors(&mut guard, &projects, unit, exec, notify)?
        || !restore_packages(&mut guard, solution, unit, exec, notify)?
    {
        return Ok(Install::Skipped);
    }
    Ok(Install::Ready(guard))
}

/// Checks that the install may go on, claims the snapshot folder, and snapshots the project
/// files. None means that the unit is skipped with a warning.
fn snapshot_for_install(
    root: &Path,
    unit: &Path,
    projects: &[PathBuf],
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(i32) -> bool,
) -> Option<Vec<SnapshotFile>> {
    if let Some((project, path)) = linked_change(root, projects) {
        notify(&install_warning(
            &project,
            &format!("{} is a symbolic link", path.display()),
        ));
        return None;
    }
    if !claim_install(root, unit, notify, check) {
        return None;
    }
    match snapshot_files(root, projects) {
        Ok(files) => Some(files),
        // A file that exists but cannot be read is not absent: the guard would delete it.
        Err((path, error)) => {
            notify(&snapshot_read_warning(&path, &error));
            delete_snapshot(root);
            None
        }
    }
}

/// Adds the collector to each project. False after a failed add, with the files put back.
fn add_collectors(
    guard: &mut Guard,
    projects: &[PathBuf],
    unit: &Path,
    exec: &mut Exec<'_>,
    notify: &mut dyn FnMut(&str),
) -> Result<bool, CoverageStop> {
    for project in projects {
        notify(&install_notice(project));
        let code = exec(&add_command(project), unit)?;
        if code != 0 {
            write_after(guard);
            notify(&install_warning(
                project,
                &format!("dotnet add package exit {code}"),
            ));
            guard.restore();
            return Ok(false);
        }
    }
    write_after(guard);
    Ok(true)
}

/// Restores the packages of the solution. False after a failed restore, with the files put back.
fn restore_packages(
    guard: &mut Guard,
    solution: &Path,
    unit: &Path,
    exec: &mut Exec<'_>,
    notify: &mut dyn FnMut(&str),
) -> Result<bool, CoverageStop> {
    let code = exec(&restore_command(solution), unit)?;
    if code != 0 {
        guard.restore();
        if let Some(message) = failure_text(Some(&scored_exit("C#", unit)), code) {
            notify(&message);
        }
    }
    Ok(code == 0)
}

/// Claims the own snapshot folder and then checks the crapper folder. `false` means that the
/// unit is skipped with a warning (MU-45).
fn claim_install(
    root: &Path,
    unit: &Path,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(i32) -> bool,
) -> bool {
    if !claim(root, unit, notify) {
        return false;
    }
    if let Some(pid) = live_other(&crapper_restore(root), check) {
        notify(&crapper_busy_warning(root, unit, pid));
        delete_snapshot(root);
        return false;
    }
    true
}

/// The test projects below the unit that do not name the collector, directly or in
/// a `Directory.Build.props` up to the project root (MU-45).
fn projects_without_collector(root: &Path, unit: &Path) -> Vec<PathBuf> {
    let mut projects = Vec::new();
    collect_projects(unit, &mut projects);
    projects.sort();
    projects.retain(|project| !collector_present(root, project));
    projects
}

/// Reads the test project files below the unit. The search enters no link to a folder and
/// keeps no link to a project file: the add would change the file that the link names,
/// which can sit outside the unit, and recovery refuses a link at the last part (MU-45).
fn collect_projects(dir: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_dir() {
            if !skip_project_dir(&path) {
                collect_projects(&path, found);
            }
        } else if !file_type.is_symlink() && is_project_file(&path) && is_test_project(&path) {
            found.push(path);
        }
    }
}

fn skip_project_dir(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .is_some_and(|name| SKIP_DIRS.contains(&name) || name == "bin" || name == "obj")
}

fn is_project_file(path: &Path) -> bool {
    matches!(path.extension().and_then(OsStr::to_str), Some("csproj"))
}

pub(crate) fn is_test_project(path: &Path) -> bool {
    let Ok(text) = fs::read_to_string(path) else {
        return false;
    };
    text.contains("Microsoft.NET.Test.Sdk") || mstest_sdk(&text)
}

fn mstest_sdk(text: &str) -> bool {
    project_tag(text).contains("Sdk=\"MSTest.Sdk")
}

/// The attributes of the `<Project>` element, or the empty string when there is none.
fn project_tag(text: &str) -> &str {
    text.split_once("<Project")
        .and_then(|(_, rest)| rest.split_once('>'))
        .map_or("", |(head, _)| head)
}

fn collector_present(root: &Path, project: &Path) -> bool {
    names_collector(project)
        || build_props(project, root)
            .iter()
            .any(|props| names_collector(props))
}

fn names_collector(path: &Path) -> bool {
    fs::read_to_string(path).is_ok_and(|text| text.contains("coverlet.collector"))
}

fn build_props(project: &Path, root: &Path) -> Vec<PathBuf> {
    let start = project.parent().unwrap_or(root);
    ancestor_dirs(start, root)
        .into_iter()
        .map(|folder| folder.join("Directory.Build.props"))
        .filter(|path| path.is_file())
        .collect()
}

/// The folder and each folder above it up to the project root.
fn ancestor_dirs(start: &Path, root: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut current = start.to_path_buf();
    loop {
        dirs.push(current.clone());
        if current == *root {
            break;
        }
        let Some(parent) = current.parent() else {
            break;
        };
        current = parent.to_path_buf();
    }
    dirs
}

/// The files that the adds can change: the project file, the lock file beside it, each
/// central package file up to the project root, and the nearest central package file above
/// the root when the range up to the root holds none (MU-45).
fn snapshot_paths(root: &Path, project: &Path) -> Vec<PathBuf> {
    let mut paths = vec![project.to_path_buf()];
    let folder = project.parent().unwrap_or(root);
    paths.push(folder.join("packages.lock.json"));
    let dirs = ancestor_dirs(folder, root);
    for dir in &dirs {
        paths.push(dir.join("Directory.Packages.props"));
    }
    if !holds_central_packages(&dirs) {
        paths.extend(props_above(root));
    }
    paths
}

fn holds_central_packages(dirs: &[PathBuf]) -> bool {
    dirs.iter()
        .any(|dir| dir.join("Directory.Packages.props").is_file())
}

/// The first file that the adds can change and that is a link, with the project that needs
/// the add. The add would change the file that the link names, often outside the unit, and
/// recovery follows no link, so the unit gets no add (MU-45).
fn linked_change(root: &Path, projects: &[PathBuf]) -> Option<(PathBuf, PathBuf)> {
    projects.iter().find_map(|project| {
        snapshot_paths(root, project)
            .into_iter()
            .find(|path| is_link(path))
            .map(|path| (project.clone(), path))
    })
}

/// The nearest `Directory.Packages.props` above the project root. The add takes the
/// nearest central package file above the project, with no stop at the root (EVIDENCE §4).
fn props_above(root: &Path) -> Option<PathBuf> {
    let mut current = root.parent()?.to_path_buf();
    loop {
        let candidate = current.join("Directory.Packages.props");
        if candidate.is_file() {
            return Some(candidate);
        }
        current = current.parent()?.to_path_buf();
    }
}

/// The snapshot files of the projects, or the first file that exists but cannot be read.
fn snapshot_files(
    root: &Path,
    projects: &[PathBuf],
) -> Result<Vec<SnapshotFile>, (PathBuf, io::Error)> {
    let mut paths: Vec<PathBuf> = projects
        .iter()
        .flat_map(|project| snapshot_paths(root, project))
        .collect();
    paths.sort();
    paths.dedup();
    paths
        .into_iter()
        .map(|path| snapshot_file(root, path))
        .collect()
}

/// A file that does not exist is recorded as absent. A file that exists and cannot be read
/// is an error: the snapshot would record it as absent, and the guard would delete it.
fn snapshot_file(root: &Path, path: PathBuf) -> Result<SnapshotFile, (PathBuf, io::Error)> {
    let mirror = mirror_of(root, &path);
    let before = match fs::read(&path) {
        Ok(bytes) => Some(bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err((path, error)),
    };
    Ok(SnapshotFile {
        path,
        mirror,
        before,
    })
}

/// The name of a copy below `before/` and `after/`: the path below the root below `root/`,
/// or the absolute path of a file above the root without its leading `/` below `above/`,
/// so that the two name spaces never meet (MU-45).
fn mirror_of(root: &Path, path: &Path) -> PathBuf {
    match path.strip_prefix(root) {
        Ok(relative) => Path::new(ROOT_MIRROR).join(relative),
        Err(_) => Path::new(ABOVE_MIRROR).join(path.strip_prefix("/").unwrap_or(path)),
    }
}

/// The path that a copy name restores: the root and the name below `root/`, or the absolute
/// path of a file below `above/` (MU-45).
fn snapshot_dest(root: &Path, mirror: &Path) -> PathBuf {
    match mirror.strip_prefix(ABOVE_MIRROR) {
        Ok(rest) => Path::new("/").join(rest),
        Err(_) => root.join(mirror.strip_prefix(ROOT_MIRROR).unwrap_or(mirror)),
    }
}

/// Claim the own snapshot folder with one rename, so that no run ever sees it without its
/// `pid.txt`. A folder that already exists belongs to another mutator run (MU-45). A
/// temporary folder that the run cannot make gives its real error, not the warning of
/// another run (MU-45).
fn claim(root: &Path, unit: &Path, notify: &mut dyn FnMut(&str)) -> bool {
    let tmp = sibling_restore(root, "tmp", own_pid());
    if let Err(error) = make_claim_folder(root, &tmp) {
        let _ = fs::remove_dir_all(&tmp);
        notify(&format!(
            "Could not make the C# snapshot folder {}: {error}",
            own_restore(root).display()
        ));
        return false;
    }
    if fs::rename(&tmp, own_restore(root)).is_ok() {
        return true;
    }
    let _ = fs::remove_dir_all(&tmp);
    let holder = read_pid(&own_restore(root).join(PID_FILE));
    notify(&mutator_busy_warning(root, unit, holder));
    false
}

/// Makes the own `.tmp-<pid>` folder with its `pid.txt`. Only a dead run with this process
/// ID can have left the folders that it deletes (MU-45).
fn make_claim_folder(root: &Path, tmp: &Path) -> io::Result<()> {
    let pid = own_pid();
    fs::create_dir_all(root.join("target"))?;
    let _ = fs::remove_dir_all(sibling_restore(root, "old", pid));
    let _ = fs::remove_dir_all(tmp);
    fs::create_dir(tmp)?;
    fs::write(tmp.join(PID_FILE), pid.to_string())
}

fn write_before(guard: &Guard) {
    let entries: Vec<(&Path, Option<&[u8]>)> = guard
        .files
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(|file| (file.mirror.as_path(), file.before.as_deref()))
        .collect();
    let restore = own_restore(&guard.root);
    write_copies(&restore, "before", &entries, &mut || {});
}

fn write_after(guard: &Guard) {
    let entries: Vec<(&Path, Option<Vec<u8>>)> = guard
        .files
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(|file| (file.mirror.as_path(), fs::read(&file.path).ok()))
        .collect();
    let refs: Vec<(&Path, Option<&[u8]>)> = entries
        .iter()
        .map(|(mirror, bytes)| (*mirror, bytes.as_deref()))
        .collect();
    let restore = own_restore(&guard.root);
    write_copies(&restore, "after", &refs, &mut || {});
}

/// Writes the `before/` or `after/` copies. Another run can delete or claim the snapshot
/// folder during the install window. The folder then stays gone, and no copy makes it again
/// without the `pid.txt` of this run (MU-45). `window` runs before the temporary folder is
/// made and before each copy, so that a test can delete the folder in that window.
fn write_copies(
    restore: &Path,
    name: &str,
    entries: &[(&Path, Option<&[u8]>)],
    window: &mut dyn FnMut(),
) {
    if !owns(restore) {
        return;
    }
    let tmp = restore.join(format!("{name}.tmp"));
    let folder = restore.join(name);
    let _ = fs::remove_dir_all(&tmp);
    let _ = fs::remove_dir_all(&folder);
    window();
    if fs::create_dir(&tmp).is_err() {
        return;
    }
    let mut absent = Vec::new();
    for (relative, bytes) in entries {
        window();
        match bytes {
            Some(bytes) => {
                let path = tmp.join(relative);
                if !make_dirs(&tmp, relative) {
                    return;
                }
                attempt(
                    &format!("Could not copy {}", path.display()),
                    fs::write(&path, bytes),
                );
            }
            None => absent.push(relative.to_string_lossy().into_owned()),
        }
    }
    attempt(
        &format!("Could not write {}", tmp.join(ABSENT_FILE).display()),
        fs::write(tmp.join(ABSENT_FILE), absent.join("\n")),
    );
    attempt(
        &format!("Could not store {}", folder.display()),
        fs::rename(&tmp, &folder),
    );
}

/// Whether the folder is still the snapshot folder of this run. Another run renames it away
/// and makes its own, so a copy must not write into that one (MU-45).
fn owns(restore: &Path) -> bool {
    restore.is_dir() && read_pid(&restore.join(PID_FILE)) == Some(own_pid())
}

/// Makes the folders of one copy below `tmp`, one component at a time, so that a snapshot
/// folder that another run deleted stays gone. `create_dir_all` would make it again (MU-45).
fn make_dirs(tmp: &Path, relative: &Path) -> bool {
    let mut path = tmp.to_path_buf();
    for part in relative.parent().into_iter().flat_map(Path::components) {
        path.push(part);
        if fs::create_dir(&path).is_err() && !path.is_dir() {
            return false;
        }
    }
    true
}

fn add_command(project: &Path) -> Command {
    Command::Argv(vec![
        "dotnet".to_string(),
        "add".to_string(),
        project.display().to_string(),
        "package".to_string(),
        "coverlet.collector".to_string(),
    ])
}

fn restore_command(solution: &Path) -> Command {
    Command::Argv(vec![
        "dotnet".to_string(),
        "restore".to_string(),
        solution.display().to_string(),
    ])
}

fn install_notice(project: &Path) -> String {
    format!(
        "Installing coverlet.collector in {} so dotnet test can write LCOV. The project files are restored before the test run.",
        project.display()
    )
}

/// The warning of an install that runs no add, with the reason in the parentheses (MU-45).
fn install_warning(project: &Path, reason: &str) -> String {
    format!(
        "coverlet.collector could not be added to {} ({reason}). C# coverage will score 0%.",
        project.display()
    )
}

/// The warning of an install that reads a file it cannot copy. The guard would delete a file
/// that it records as absent, so the run adds nothing and changes nothing (MU-45).
fn snapshot_read_warning(path: &Path, error: &io::Error) -> String {
    format!(
        "coverlet.collector could not be added: cannot read {}: {error}. C# coverage will score 0%.",
        path.display()
    )
}

fn mutator_busy_warning(root: &Path, unit: &Path, pid: Option<i32>) -> String {
    format!(
        "Another mutator run (process {}) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
        process_name(pid),
        root.display(),
        unit.display(),
        own_restore(root).display()
    )
}

fn crapper_busy_warning(root: &Path, unit: &Path, pid: i32) -> String {
    format!(
        "A crapper run (process {}) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
        pid,
        root.display(),
        unit.display(),
        crapper_restore(root).display()
    )
}

fn process_name(pid: Option<i32>) -> String {
    pid.map_or_else(|| "unknown".to_string(), |pid| pid.to_string())
}

fn own_restore(root: &Path) -> PathBuf {
    root.join("target").join(CSHARP_RESTORE)
}

fn crapper_restore(root: &Path) -> PathBuf {
    root.join("target").join(CRAPPER_RESTORE)
}

/// The `.tmp-<pid>` and `.old-<pid>` folders beside the snapshot folder. The run deletes a
/// left folder of one of these names only for a dead run (MU-45).
fn sibling_restore(root: &Path, kind: &str, pid: i32) -> PathBuf {
    root.join("target")
        .join(format!("{CSHARP_RESTORE}.{kind}-{pid}"))
}

fn kept_restore(root: &Path) -> PathBuf {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_secs())
        .unwrap_or_default();
    root.join("target")
        .join(format!("{CSHARP_RESTORE}-kept-{seconds}"))
}

fn own_pid() -> i32 {
    std::process::id() as i32
}

/// The null signal 0 written without a literal: a `0` written here would give the
/// mutation gate a `1` mutant, and `1` is SIGHUP (MU-45, EVIDENCE §45).
fn live_process(pid: i32) -> bool {
    let result = unsafe { libc::kill(pid, libc::c_int::default()) };
    result == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn read_pid(path: &Path) -> Option<i32> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_pid(&text))
}

/// A whole number above 0 that fits `i32`; anything else counts as dead.
fn parse_pid(text: &str) -> Option<i32> {
    let pid = text.trim().parse::<i32>().ok()?;
    (pid > 0).then_some(pid)
}

fn live_pid(folder: &Path, check: &mut dyn FnMut(i32) -> bool) -> Option<i32> {
    let pid = read_pid(&folder.join(PID_FILE))?;
    check(pid).then_some(pid)
}

/// The process ID of a live run that holds `folder`, or `None`. A folder whose `pid.txt`
/// names this process is dead: this run has not claimed it, and no other live process has
/// its process ID (MU-45).
fn live_other(folder: &Path, check: &mut dyn FnMut(i32) -> bool) -> Option<i32> {
    live_pid(folder, check).filter(|pid| *pid != own_pid())
}

fn recover_with(root: &Path, check: &mut dyn FnMut(i32) -> bool, notify: &mut dyn FnMut(&str)) {
    let root = resolve(root);
    let restore = own_restore(&root);
    if live_other(&restore, check).is_some() {
        delete_leftovers(&root, check);
        return;
    }
    let before = restore.join("before");
    if before.is_dir() {
        recover_snapshot(&root, &restore, &before, notify);
    } else {
        delete_snapshot(&root);
    }
    delete_leftovers(&root, check);
}

fn recover_snapshot(root: &Path, restore: &Path, before: &Path, notify: &mut dyn FnMut(&str)) {
    let after = restore.join("after");
    let before_absent = absent_set(root, before);
    let after_absent = absent_set(root, &after);
    let after_present = after.is_dir();
    let mut kept = Vec::new();
    for relative in snapshot_names(root, before, &before_absent) {
        // Another run can recover and delete the folder between the listing and this read.
        let Some(before_bytes) = copy_at(before, &relative, &before_absent) else {
            continue;
        };
        let dest = snapshot_dest(root, &relative);
        let current = fs::read(&dest).ok();
        if current == before_bytes {
            continue;
        }
        let ours = match snapshot_ours(
            &relative,
            &after,
            after_present,
            &after_absent,
            current.as_deref(),
        ) {
            Some(ours) => ours,
            // A copy that recovery needs is gone, so recovery goes on with the next file.
            None => continue,
        };
        // A file that recovery cannot restore, because a link on the way would take the write
        // outside the root, counts as left: the kept folder holds its bytes from before the
        // run, and the message names it (MU-45).
        if !ours || !restore_snapshot(root, &dest, before_bytes.as_deref(), notify) {
            kept.push(relative);
        }
    }
    finish_recovery(root, restore, &kept, notify);
}

/// Whether the file still holds the bytes that the killed run left. A file below the root is
/// ours when the folder has no `after/`, or when the file equals its `after/` copy. A file
/// above the root is ours only when `after/` holds its copy and the file equals it: the
/// install snapshots above the root only a file that exists and does not remove one, so
/// recovery neither makes nor deletes a file there (MU-45). `None` means that a copy that
/// recovery needs is gone.
fn snapshot_ours(
    relative: &Path,
    after: &Path,
    after_present: bool,
    after_absent: &BTreeSet<PathBuf>,
    current: Option<&[u8]>,
) -> Option<bool> {
    let after_bytes = if after_present {
        Some(copy_at(after, relative, after_absent)?)
    } else {
        None
    };
    if relative.starts_with(ABOVE_MIRROR) {
        let Some(Some(bytes)) = after_bytes else {
            return Some(false);
        };
        return Some(Some(bytes.as_slice()) == current);
    }
    match after_bytes {
        Some(bytes) => Some(bytes.as_deref() == current),
        None => Some(true),
    }
}

/// The bytes of a saved copy, or `None` when the folder records the file as absent. The
/// outer `None` means that the copy itself is gone, because another run recovered the
/// folder, so recovery goes on with the next file (MU-45).
fn copy_at(folder: &Path, relative: &Path, absent: &BTreeSet<PathBuf>) -> Option<Option<Vec<u8>>> {
    if absent.contains(relative) {
        return Some(None);
    }
    fs::read(folder.join(relative)).ok().map(Some)
}

fn snapshot_names(root: &Path, before: &Path, absent: &BTreeSet<PathBuf>) -> BTreeSet<PathBuf> {
    let mut names = absent.clone();
    walk_files(root, before, before, &mut names);
    names
}

/// Whether a copy below `before/` or `after/` names a file that the install copies: a
/// relative path with no parent step whose last part is `*.csproj`, `packages.lock.json`,
/// or `Directory.Packages.props`. A name below `above/` counts only for a central package
/// file in a folder above the root, the only file above the root that the add takes.
/// Recovery ignores each other name, so a project that ships a snapshot folder changes no
/// file that the install does not copy (MU-45).
fn snapshot_copy_name(root: &Path, mirror: &Path) -> bool {
    let plain = mirror
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    let last = mirror
        .file_name()
        .and_then(OsStr::to_str)
        .unwrap_or_default();
    if !plain {
        return false;
    }
    match mirror.strip_prefix(ABOVE_MIRROR) {
        Ok(rest) => is_props_above(root, rest),
        Err(_) => {
            last == "Directory.Packages.props"
                || last == "packages.lock.json"
                || last.ends_with(".csproj")
        }
    }
}

/// Whether a path below `above/` is the central package file that `props_above` returns: the
/// nearest one above the root, which exists. A snapshot folder can name no other file above
/// the root, so recovery writes only that file, and makes and deletes none there (MU-45).
fn is_props_above(root: &Path, rest: &Path) -> bool {
    props_above(root).is_some_and(|props| props == Path::new("/").join(rest))
}

fn walk_files(root: &Path, base: &Path, dir: &Path, found: &mut BTreeSet<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            walk_files(root, base, &path, found);
        } else if path.file_name().and_then(OsStr::to_str) == Some(ABSENT_FILE) {
            continue;
        } else if let Ok(relative) = path.strip_prefix(base) {
            if snapshot_copy_name(root, relative) {
                found.insert(relative.to_path_buf());
            }
        }
    }
}

fn absent_set(root: &Path, folder: &Path) -> BTreeSet<PathBuf> {
    fs::read_to_string(folder.join(ABSENT_FILE))
        .map(|text| {
            text.lines()
                .filter(|line| !line.is_empty())
                .map(PathBuf::from)
                // The install records no absent file above the root, so a line there changes
                // no file (MU-45).
                .filter(|name| !name.starts_with(ABOVE_MIRROR) && snapshot_copy_name(root, name))
                .collect()
        })
        .unwrap_or_default()
}

/// Restores one left file, and returns whether it wrote or deleted it. A destination whose
/// last part is a link, or whose folder below the root is one, stays as it is: another file
/// answers to the name, and recovery must not change it through the link (MU-45).
fn restore_snapshot(
    root: &Path,
    path: &Path,
    bytes: Option<&[u8]>,
    notify: &mut dyn FnMut(&str),
) -> bool {
    if is_link(path) || !put_bytes(root, path, bytes) {
        return false;
    }
    notify(&format!(
        "Restored {} from an interrupted C# coverage run.",
        path.display()
    ));
    true
}

fn restore_snapshot_file(root: &Path, file: &SnapshotFile) {
    put_bytes(root, &file.path, file.before.as_deref());
}

/// Writes the bytes of a restored file, or deletes a file that was absent. It makes only
/// the folders below the root, one component at a time, so a snapshot name cannot make a
/// folder outside it (MU-45).
fn put_bytes(root: &Path, path: &Path, bytes: Option<&[u8]>) -> bool {
    if let Ok(rest) = path.strip_prefix(root) {
        if !rest
            .parent()
            .is_some_and(|folder| make_dirs_below(root, folder))
        {
            return false;
        }
    }
    match bytes {
        Some(bytes) => {
            attempt(
                &format!("Could not restore {}", path.display()),
                fs::write(path, bytes),
            );
        }
        None => remove_file_if_present(path),
    }
    true
}

/// Makes each folder below the root on the way to `rest`, one component at a time, so a
/// name cannot make a folder outside the root. A link is no folder: the write would leave
/// the root (MU-45).
fn make_dirs_below(root: &Path, rest: &Path) -> bool {
    let mut path = root.to_path_buf();
    for part in rest.components() {
        path.push(part);
        let ready = match fs::symlink_metadata(&path) {
            Ok(meta) => meta.is_dir(),
            Err(_) => fs::create_dir(&path).is_ok(),
        };
        if !ready {
            return false;
        }
    }
    true
}

/// Whether the path is a symbolic link. `symlink_metadata` reads the name, not its target.
fn is_link(path: &Path) -> bool {
    matches!(
        fs::symlink_metadata(path),
        Ok(meta) if meta.file_type().is_symlink()
    )
}

fn finish_recovery(root: &Path, restore: &Path, kept: &[PathBuf], notify: &mut dyn FnMut(&str)) {
    if kept.is_empty() {
        delete_snapshot(root);
        return;
    }
    let folder = kept_restore(root);
    match fs::rename(restore, &folder) {
        Ok(()) => {}
        // Another run recovered the folder first, so there is no kept folder to name.
        Err(error) if error.kind() == io::ErrorKind::NotFound => return,
        Err(error) => {
            notify(&format!("Could not keep {}: {error}", folder.display()));
            return;
        }
    }
    for relative in kept {
        notify(&format!(
            "{} changed after an interrupted C# coverage run. It is not restored. Its bytes from before that run are in {}.",
            snapshot_dest(root, relative).display(),
            folder.display()
        ));
    }
}

/// Delete the snapshot folder through a `.old-<pid>` name, so that the snapshot name never
/// names a half-deleted folder (MU-45).
fn delete_snapshot(root: &Path) {
    delete_snapshot_with(root, own_pid());
}

fn delete_snapshot_with(root: &Path, pid: i32) {
    let restore = own_restore(root);
    if restore.exists() {
        let old = sibling_restore(root, "old", pid);
        delete_dir(&old);
        if fs::rename(&restore, &old).is_ok() {
            delete_dir(&old);
        }
    }
}

fn delete_dir(path: &Path) {
    let _ = fs::remove_dir_all(path);
}

/// The `.tmp-<n>` and `.old-<n>` folders of runs that are gone (MU-45).
fn delete_leftovers(root: &Path, check: &mut dyn FnMut(i32) -> bool) {
    let Ok(entries) = fs::read_dir(root.join("target")) else {
        return;
    };
    for entry in entries.flatten() {
        match leftover_pid(&entry.file_name().to_string_lossy()) {
            Leftover::Pid(pid) => {
                if !check(pid) {
                    delete_dir(&entry.path());
                }
            }
            Leftover::Dead => delete_dir(&entry.path()),
            Leftover::None => {}
        }
    }
}

enum Leftover {
    None,
    Dead,
    Pid(i32),
}

fn leftover_pid(name: &str) -> Leftover {
    let rest = name
        .strip_prefix(&format!("{CSHARP_RESTORE}.tmp-"))
        .or_else(|| name.strip_prefix(&format!("{CSHARP_RESTORE}.old-")));
    match rest {
        Some(text) => parse_pid(text).map_or(Leftover::Dead, Leftover::Pid),
        None => Leftover::None,
    }
}

fn attempt(what: &str, result: io::Result<()>) {
    if let Err(error) = result {
        warn(&format!("{what}: {error}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::MemoryBudget;
    use crate::model::LineSet;
    use tempfile::tempdir;

    /// A limit that no test command reaches: the budget is the whole address space.
    fn roomy() -> MemoryLimit {
        MemoryLimit::system(MemoryBudget::fixed(u64::MAX, u64::MAX))
    }

    fn write(root: &Path, relative: &str, text: &str) -> PathBuf {
        let path = root.join(relative);
        fs::create_dir_all(report_dir(&path)).expect("create test directory");
        fs::write(&path, text).expect("write test file");
        path
    }

    fn fake_tool(dir: &Path, name: &str, mode: u32) {
        let path = write(dir, name, "#!/bin/sh\n");
        fs::set_permissions(&path, fs::Permissions::from_mode(mode)).expect("set tool mode");
    }

    #[test]
    fn mu_10_vitest_package_uses_its_own_coverage_not_c8() {
        // MU-10: a Vitest package runs Vitest's own LCOV coverage, never c8.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        write(root, "package.json", r#"{"scripts":{"test":"vitest run"}}"#);
        write(root, "vitest.config.ts", "export default {}\n");
        let source = write(root, "src/book.ts", "export function plan() { return 1 }\n");
        let test = write(root, "src/book.test.ts", "import { plan } from './book'\n");
        let report = root.join("target/coverage/typescript");
        let command = typescript_command(root, &[source, test], &report)
            .expect("valid package.json")
            .expect("package has a test script");
        let text = command.join(" ");
        assert!(!text.contains("c8"));
        assert!(text.contains("vitest run --coverage"));
        assert!(text.contains("--coverage.reporter=lcov"));
        assert!(text.contains(&format!("--coverage.reportsDirectory={}", report.display())));
        assert!(text.contains("--coverage.include=src/book.ts"));
        assert!(!text.contains("book.test.ts"));
    }

    #[test]
    fn mu_10_existing_coverage_script_is_left_alone() {
        // MU-10: a project's own `coverage` script is run as is.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        write(
            root,
            "package.json",
            r#"{"scripts":{"coverage":"vitest run --coverage","test":"vitest run"}}"#,
        );
        assert_eq!(
            typescript_command(root, &[], &root.join("coverage")),
            Ok(Some(words(&["npm", "run", "coverage"])))
        );
    }

    #[test]
    fn mu_10_node_test_script_still_uses_c8() {
        // MU-10: a plain node test script is wrapped in c8 with LCOV output.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        write(
            root,
            "package.json",
            r#"{"scripts":{"test":"node --test"}}"#,
        );
        let report = root.join("target/coverage/typescript");
        let report_text = report.display().to_string();
        assert_eq!(
            typescript_command(root, &[], &report),
            Ok(Some(words(&[
                "npx",
                "--yes",
                "c8",
                "--reporter=lcov",
                "--reports-dir",
                &report_text,
                "npm",
                "test",
            ])))
        );
    }

    #[test]
    fn mu_10_missing_test_script_or_package_json_has_no_coverage_command() {
        // MU-10: without a package.json or a test script there is no coverage command.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let report = root.join("cov");
        assert_eq!(typescript_command(root, &[], &report), Ok(None));
        write(root, "package.json", r#"{"scripts": {}}"#);
        assert_eq!(typescript_command(root, &[], &report), Ok(None));
        write(root, "package.json", r#"{"scripts": ["nope"]}"#);
        assert_eq!(typescript_command(root, &[], &report), Ok(None));
    }

    #[test]
    fn mu_10_invalid_package_json_is_an_error_not_a_missing_script() {
        // MU-10: unreadable or non-object package.json is reported as an Err.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let report = root.join("cov");
        write(root, "package.json", "{");
        let error = typescript_command(root, &[], &report).expect_err("invalid JSON");
        assert!(error.contains("package.json"));
        write(root, "package.json", "[]");
        let error = typescript_command(root, &[], &report).expect_err("array is not an object");
        assert!(error.contains("expected a JSON object"));
    }

    #[test]
    fn mu_10_vitest_include_skips_a_file_outside_the_package() {
        // MU-10: only source files inside the package become coverage includes.
        let tmp = tempdir().expect("tempdir");
        let outside_dir = tempdir().expect("tempdir");
        let package = tmp.path().join("web");
        let inside = write(&package, "src/app.ts", "export const n = 1\n");
        let outside = write(outside_dir.path(), "elsewhere.ts", "export const m = 2\n");
        assert_eq!(
            vitest_includes(&package, &[inside, outside]),
            vec!["src/app.ts".to_owned()]
        );
    }

    #[test]
    fn mu_10_rust_module_is_the_nearest_cargo_package() {
        // MU-10: a Rust source belongs to the nearest Cargo.toml above it.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        write(root, "src-tauri/Cargo.toml", "[package]\nname = \"demo\"\n");
        let lib = write(root, "src-tauri/src/lib.rs", "pub fn read_text() {}\n");
        assert_eq!(
            rust_modules(root, &[lib]),
            vec![resolve(&root.join("src-tauri"))]
        );
    }

    #[test]
    fn mu_10_python_package_without_pytest_uses_unittest() {
        // MU-10: a setup.py project without pytest runs unittest discovery.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        write(
            root,
            "setup.py",
            "from setuptools import setup\nsetup(name='demo')\n",
        );
        let source = write(root, "demo/app.py", "def run():\n    return 1\n");
        assert!(!uses_pytest(root));
        let (run, _lcov) = python_coverage_commands(
            "python3",
            PythonKind::Unittest,
            Path::new("data"),
            Path::new("out"),
            "demo",
        );
        assert!(run.ends_with(&words(&["-m", "unittest", "discover", "-s", "."])));
        assert_eq!(python_roots(root, &[source]), vec![resolve(root)]);
    }

    #[test]
    fn mu_10_python_project_uses_pytest_and_coverage_lcov() {
        // MU-10: a pytest project records coverage with --source and writes lcov.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        write(
            root,
            "pyproject.toml",
            "[tool.pytest.ini_options]\ntestpaths = ['tests']\n",
        );
        let source = write(root, "src/demo/box.py", "def choose(x):\n    return x\n");
        let test = write(
            root,
            "tests/test_box.py",
            "def test_choose():\n    assert True\n",
        );
        assert_eq!(
            python_roots(root, std::slice::from_ref(&source)),
            vec![resolve(root)]
        );
        assert!(uses_pytest(root));
        assert_eq!(python_sources(root, &[source, test.clone()]), "src");
        assert!(is_test_file(&test));
        let data = root.join("target/coverage/python/.coverage");
        let report = root.join("target/coverage/python/lcov.info");
        let data_arg = format!("--data-file={}", data.display());
        let report_arg = report.display().to_string();
        let (run, lcov) =
            python_coverage_commands("python3", PythonKind::Pytest, &data, &report, "src");
        assert_eq!(
            run,
            words(&[
                "python3",
                "-m",
                "coverage",
                "run",
                data_arg.as_str(),
                "--source=src",
                "-m",
                "pytest",
            ])
        );
        assert_eq!(
            lcov,
            words(&[
                "python3",
                "-m",
                "coverage",
                "lcov",
                data_arg.as_str(),
                "-o",
                report_arg.as_str(),
            ])
        );
    }

    #[test]
    fn mu_10_python_executable_prefers_a_project_venv() {
        // MU-10: a project's .venv interpreter is preferred over python3.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let binary = write(root, ".venv/bin/python", "");
        assert_eq!(python_executable(root), binary.display().to_string());
        let bare = tempdir().expect("tempdir");
        assert_eq!(python_executable(bare.path()), "python3");
    }

    #[test]
    fn mu_10_python_sources_ignore_a_file_outside_the_package() {
        // MU-10: a Python file outside the package never adds a --source entry.
        let tmp = tempdir().expect("tempdir");
        let outside_dir = tempdir().expect("tempdir");
        let inside = write(tmp.path(), "src/app.py", "def run():\n    return 1\n");
        let outside = write(outside_dir.path(), "crapper-outside.py", "x = 1\n");
        assert_eq!(python_sources(tmp.path(), &[inside, outside]), "src");
    }

    #[test]
    fn mu_10_python_sources_name_a_top_level_module_without_its_suffix() {
        // MU-10: a top-level module is named without .py for --source.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let module = root.join("carddav.py");
        let test = root.join("test_carddav.py");
        assert_eq!(python_sources(root, &[module, test]), "carddav");
    }

    #[test]
    fn mu_10_rust_coverage_command_for_each_tool() {
        // MU-10: each Rust tool gets its absolute LCOV output path or directory.
        let report = PathBuf::from("/tmp/bookwriter/target/coverage/rust/src-tauri/lcov.info");
        let report_text = report.display().to_string();
        assert_eq!(
            rust_coverage_command(RustTool::LlvmCov, &report),
            words(&["cargo", "llvm-cov", "--lcov", "--output-path", &report_text])
        );
        let tarpaulin = PathBuf::from("/tmp/book/target/coverage/rust/lcov.info");
        assert_eq!(
            rust_coverage_command(RustTool::Tarpaulin, &tarpaulin),
            words(&[
                "cargo",
                "tarpaulin",
                "--out",
                "Lcov",
                "--output-dir",
                "/tmp/book/target/coverage/rust",
            ])
        );
    }

    #[test]
    fn mu_10_nested_module_coverage_report_is_slugged() {
        // MU-10: a nested module's report is slugged; the root module keeps the plain path.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let module = root.join("src-tauri");
        fs::create_dir_all(&module).expect("create module");
        let base = resolve(root).join("target/coverage/rust");
        assert_eq!(
            coverage_report(root, &module, Language::Rust),
            base.join("src-tauri/lcov.info")
        );
        assert_eq!(
            coverage_report(root, root, Language::Rust),
            base.join("lcov.info")
        );
    }

    #[test]
    fn mu_10_go_coverprofile_stays_one_argument() {
        // MU-10: a profile path with a space stays one -coverprofile argument.
        let profile = Path::new("/tmp/my module/target/coverage/go/coverage.out");
        assert_eq!(
            go_test_args(profile),
            words(&[
                "go",
                "test",
                "./...",
                "-coverprofile=/tmp/my module/target/coverage/go/coverage.out",
            ])
        );
    }

    #[test]
    fn mu_10_clean_clojure_keeps_other_language_reports() {
        // MU-10: Clojure cleanup removes Cloverage output and keeps other languages' reports.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let coverage = root.join("target/coverage");
        write(root, "target/coverage/old/index.html", "x");
        write(root, "target/coverage/notes.txt", "keep");
        write(root, "target/coverage/notes/keep.txt", "keep");
        write(root, "target/coverage/python/index.html", "py");
        write(root, "target/coverage/lcov.info", "old");
        clean_clojure(root);
        assert!(!coverage.join("old").exists());
        assert!(!coverage.join("lcov.info").exists());
        assert!(coverage.join("notes.txt").is_file());
        assert!(coverage.join("notes/keep.txt").is_file());
        assert!(coverage.join("python/index.html").is_file());
    }

    #[test]
    fn mu_10_clean_dir_removes_a_tree_and_ignores_a_missing_one() {
        // MU-10: a stale report directory is removed; a missing one is not an error.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        write(root, "target/coverage/x.txt", "x");
        clean_dir(&root.join("target/coverage"));
        assert!(!root.join("target/coverage").exists());
        clean_dir(&root.join("missing"));
    }

    #[test]
    fn mu_10_manifests_are_restored_after_an_install() {
        // MU-10: manifests return to their snapshot after a provider install.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let package_json = write(root, "package.json", "{\"name\":\"demo\"}\n");
        let lock = write(root, "package-lock.json", "{\"lockfileVersion\":3}\n");
        let snapshot = manifest_snapshot(root);
        fs::write(&package_json, "{\"name\":\"changed\"}\n").expect("change manifest");
        fs::remove_file(&lock).expect("remove lock");
        write(root, "npm-shrinkwrap.json", "{}\n");
        restore_manifests(&snapshot);
        assert_eq!(
            fs::read_to_string(&package_json).expect("read manifest"),
            "{\"name\":\"demo\"}\n"
        );
        assert_eq!(
            fs::read_to_string(&lock).expect("read lock"),
            "{\"lockfileVersion\":3}\n"
        );
        assert!(!root.join("npm-shrinkwrap.json").exists());
    }

    #[test]
    fn mu_10_vitest_version_is_read_from_the_installed_package() {
        // MU-10: the installed Vitest version is read; unreadable versions are None.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        assert_eq!(vitest_version(root), None);
        write(root, "node_modules/vitest/package.json", "{not json");
        assert_eq!(vitest_version(root), None);
        write(
            root,
            "node_modules/vitest/package.json",
            "{\"version\": \"4.1.11\"}\n",
        );
        assert_eq!(vitest_version(root), Some("4.1.11".to_owned()));
    }

    #[test]
    fn mu_10_vitest_provider_is_pinned_to_the_installed_version() {
        // MU-10: the provider install is pinned to the installed Vitest version when known.
        assert_eq!(
            vitest_provider_spec(Some("4.1.11")),
            "@vitest/coverage-v8@4.1.11"
        );
        assert_eq!(vitest_provider_spec(None), "@vitest/coverage-v8");
    }

    #[test]
    fn mu_10_echo_quotes_argv_like_shlex() {
        // MU-10: the echoed command quotes argv parts the way shlex.quote does.
        assert_eq!(quote("plain-arg.rs"), "plain-arg.rs");
        assert_eq!(quote("a b"), "'a b'");
        assert_eq!(quote("it's"), "'it'\"'\"'s'");
        assert_eq!(quote(""), "''");
        assert_eq!(show(&argv(&["true", "a;touch x"])), "true 'a;touch x'");
        assert_eq!(show(&Command::Shell("exit 3".to_owned())), "exit 3");
    }

    #[test]
    fn mu_10_run_shell_returns_status_and_never_splits_argv() {
        // MU-10: a shell string returns its status, a missing program is 127, and an
        // argument vector never runs a second command.
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        assert_eq!(
            run_shell(&Command::Shell("exit 3".to_owned()), root, roomy()),
            Ok(3)
        );
        assert_eq!(
            run_shell(&argv(&["mu-no-such-program-xyz"]), root, roomy()),
            Ok(127)
        );
        let marker = root.join("pwned");
        let marker_arg = format!("a;touch {}", marker.display());
        assert_eq!(
            run_shell(&argv(&["true", marker_arg.as_str()]), root, roomy()),
            Ok(0)
        );
        assert!(!marker.exists());
    }

    #[test]
    fn mu_11_empty_path_finds_neither_rust_tool() {
        // MU-11: with an empty PATH directory neither cargo-llvm-cov nor cargo-tarpaulin is found.
        let tmp = tempdir().expect("tempdir");
        let path = tmp.path().as_os_str();
        assert_eq!(which_in("cargo-llvm-cov", path), None);
        assert_eq!(which_in("cargo-tarpaulin", path), None);
        assert_eq!(installed_rust_tool(path), None);
    }

    #[test]
    fn mu_11_which_in_needs_an_executable_file() {
        // MU-11: a file without the executable bit is not a tool on the PATH.
        let tmp = tempdir().expect("tempdir");
        fake_tool(tmp.path(), "cargo-llvm-cov", 0o644);
        assert_eq!(which_in("cargo-llvm-cov", tmp.path().as_os_str()), None);
        fake_tool(tmp.path(), "cargo-llvm-cov", 0o755);
        assert_eq!(
            which_in("cargo-llvm-cov", tmp.path().as_os_str()),
            Some(tmp.path().join("cargo-llvm-cov"))
        );
    }

    #[test]
    fn mu_11_installed_tool_prefers_llvm_cov() {
        // MU-11: an installed cargo-llvm-cov wins over cargo-tarpaulin.
        let tmp = tempdir().expect("tempdir");
        let path = tmp.path().as_os_str();
        fake_tool(tmp.path(), "cargo-tarpaulin", 0o755);
        assert_eq!(installed_rust_tool(path), Some(RustTool::Tarpaulin));
        fake_tool(tmp.path(), "cargo-llvm-cov", 0o755);
        assert_eq!(installed_rust_tool(path), Some(RustTool::LlvmCov));
    }

    #[test]
    fn mu_11_install_notice_names_the_tool_it_installs() {
        // MU-11: the notice text says neither tool is installed and names cargo-llvm-cov.
        assert_eq!(
            rust_install_notice(),
            "Neither cargo-llvm-cov nor cargo-tarpaulin is installed. Installing cargo-llvm-cov."
        );
    }

    #[test]
    fn mu_11_notice_is_emitted_before_the_install_command() {
        // MU-11: the install plan prints the notice before any install command runs.
        let install = Step::Run {
            command: argv(&["cargo", "install", "cargo-llvm-cov", "--locked"]),
            failure: None,
        };
        let rustup = Step::Run {
            command: argv(&["rustup", "component", "add", "llvm-tools-preview"]),
            failure: Some(Failure::Text(
                "rustup component add llvm-tools-preview failed.".to_owned(),
            )),
        };
        let notice = Step::Notice(rust_install_notice().to_owned());
        assert_eq!(
            rust_install_plan(true),
            vec![notice.clone(), rustup, install.clone()]
        );
        assert_eq!(rust_install_plan(false), vec![notice, install]);
    }

    // MU-10: a lookup error or a missing test script produces only a notice, never a command.
    #[test]
    fn mu_10_typescript_plan_without_command_only_notices() {
        let package = Path::new("pkg");
        let report = Path::new("pkg/target/coverage/typescript/lcov.info");
        assert_eq!(
            typescript_plan(package, report, Err("bad json".to_owned())),
            vec![Step::Notice("bad json".to_owned())]
        );
        assert_eq!(
            typescript_plan(package, report, Ok(None)),
            vec![Step::Notice(
                "No package.json test script in pkg; skipping TypeScript coverage.".to_owned()
            )]
        );
    }

    // MU-10: without a missing provider, the plan prepares the report and runs the command.
    #[test]
    fn mu_10_typescript_plan_without_provider_prepares_then_runs() {
        let package = Path::new("pkg");
        let report = Path::new("pkg/target/coverage/typescript/lcov.info");
        let steps = typescript_plan(package, report, Ok(Some(words(&["npm", "test"]))));
        assert_eq!(
            steps,
            vec![
                Step::Disk(Disk::Prepare(report.to_path_buf())),
                Step::Run {
                    command: Command::Argv(words(&["npm", "test"])),
                    failure: Some(Failure::Exit {
                        before: "TypeScript coverage exited ".to_owned(),
                        after: " in pkg. TypeScript coverage will score 0%.".to_owned(),
                    }),
                },
            ]
        );
    }

    // MU-10: with no provider installed, the plan installs it, restores manifests, requires it, then runs.
    #[test]
    fn mu_10_typescript_plan_with_provider_installs_before_running() {
        let package = Path::new("pkg");
        let report = Path::new("pkg/target/coverage/typescript/lcov.info");
        let manifests: ManifestSnapshot = MANIFESTS
            .iter()
            .map(|name| (package.join(name), None))
            .collect();
        let steps = typescript_plan(package, report, Ok(Some(words(&["npx", "vitest"]))));
        assert_eq!(
            steps,
            vec![
                Step::Notice(
                    "Installing @vitest/coverage-v8 so Vitest can write LCOV. package.json and the lockfile are restored afterward.".to_owned()
                ),
                Step::Run {
                    command: argv(&[
                        "npm",
                        "install",
                        "--no-save",
                        "--no-package-lock",
                        "@vitest/coverage-v8",
                    ]),
                    failure: None,
                },
                Step::Disk(Disk::Restore(manifests)),
                Step::Require {
                    check: Check::Installed(package.join(VITEST_PROVIDER)),
                    message: "Vitest's coverage provider is missing. TypeScript coverage will score 0%.".to_owned(),
                },
                Step::Disk(Disk::Prepare(report.to_path_buf())),
                Step::Run {
                    command: Command::Argv(words(&["npx", "vitest"])),
                    failure: Some(Failure::Exit {
                        before: "TypeScript coverage exited ".to_owned(),
                        after: " in pkg. TypeScript coverage will score 0%.".to_owned(),
                    }),
                },
            ]
        );
    }

    // MU-10: without pytest, the Python run plan is coverage check, reset, remove, then unittest.
    #[test]
    fn mu_10_python_run_plan_without_pytest_runs_unittest_last() {
        let package = Path::new("pkg");
        let data = Path::new("pkg/target/coverage/python/.coverage");
        let report = Path::new("pkg/target/coverage/python/lcov.info");
        let steps = python_run_plan("python3", package, false, data, report, "src");
        let (unittest, _) =
            python_coverage_commands("python3", PythonKind::Unittest, data, report, "src");
        assert_eq!(steps.len(), 4);
        assert!(matches!(steps[0], Step::Branch { .. }));
        assert_eq!(steps[1], Step::Disk(Disk::Reset(report.to_path_buf())));
        assert_eq!(steps[2], Step::Disk(Disk::Remove(data.to_path_buf())));
        assert_eq!(
            steps[3],
            Step::Run {
                command: Command::Argv(unittest),
                failure: None,
            }
        );
    }

    // MU-10: with pytest in use, the run plan ends in a branch that picks pytest or falls back.
    #[test]
    fn mu_10_python_run_plan_with_pytest_branches_at_the_end() {
        let package = Path::new("pkg");
        let data = Path::new("pkg/target/coverage/python/.coverage");
        let report = Path::new("pkg/target/coverage/python/lcov.info");
        let steps = python_run_plan("python3", package, true, data, report, "src");
        assert_eq!(steps.len(), 4);
        assert!(matches!(steps[3], Step::Branch { .. }));
    }

    // MU-10: no data file and a zero exit records nothing and warns nothing.
    #[test]
    fn mu_10_python_record_plan_without_data_and_success_is_empty() {
        let package = Path::new("pkg");
        let lcov = argv(&["coverage", "lcov"]);
        assert_eq!(python_record_plan(package, 0, false, lcov), Vec::new());
    }

    // MU-10: no data file and a nonzero exit reports the exit code.
    #[test]
    fn mu_10_python_record_plan_without_data_reports_nonzero_exit() {
        let package = Path::new("pkg");
        let lcov = argv(&["coverage", "lcov"]);
        assert_eq!(
            python_record_plan(package, 3, false, lcov),
            vec![Step::Notice(
                "Python coverage exited 3 in pkg. Python coverage will score 0%.".to_owned()
            )]
        );
    }

    // MU-10: with data, LCOV runs and a zero test exit adds no warning.
    #[test]
    fn mu_10_python_record_plan_with_data_and_success_records_lcov() {
        let package = Path::new("pkg");
        let lcov = argv(&["coverage", "lcov"]);
        assert_eq!(
            python_record_plan(package, 0, true, lcov.clone()),
            vec![
                Step::Run {
                    command: lcov,
                    failure: Some(Failure::Exit {
                        before: "coverage lcov exited ".to_owned(),
                        after: " in pkg. Python coverage will score 0%.".to_owned(),
                    }),
                },
                Step::Branch {
                    check: Check::LastRunOk,
                    then: Vec::new(),
                    otherwise: Vec::new(),
                },
            ]
        );
    }

    // MU-10: with data and a nonzero test exit, LCOV is still recorded and the test exit is warned.
    #[test]
    fn mu_10_python_record_plan_with_data_warns_about_failed_tests() {
        let package = Path::new("pkg");
        let lcov = argv(&["coverage", "lcov"]);
        let steps = python_record_plan(package, 2, true, lcov);
        assert_eq!(
            steps[1],
            Step::Branch {
                check: Check::LastRunOk,
                then: vec![Step::Notice(
                    "Python tests exited 2 in pkg. Coverage was still recorded.".to_owned()
                )],
                otherwise: Vec::new(),
            }
        );
    }

    // MU-10: failure text renders the exit code only for the Exit form.
    #[test]
    fn mu_10_failure_render_uses_code_only_for_exit() {
        assert_eq!(Failure::Text("plain".to_owned()).render(9), "plain");
        let exit = Failure::Exit {
            before: "a ".to_owned(),
            after: " b".to_owned(),
        };
        assert_eq!(exit.render(9), "a 9 b");
    }

    // MU-10: execute returns the last Run's status.
    #[test]
    fn mu_10_execute_returns_last_run_status() {
        let steps = vec![
            run(Command::Shell("exit 3".to_owned())),
            run(Command::Shell("exit 5".to_owned())),
        ];
        assert_eq!(execute(&steps, Path::new("."), roomy()), Ok(Some(5)));
    }

    // MU-10: a failed Require stops the plan and execute returns None.
    #[test]
    fn mu_10_execute_require_failure_aborts_plan() {
        let steps = vec![
            Step::Require {
                check: Check::Command(Command::Shell("exit 1".to_owned())),
                message: "missing".to_owned(),
            },
            Step::Notice("never printed".to_owned()),
        ];
        assert_eq!(execute(&steps, Path::new("."), roomy()), Ok(None));
    }

    // MU-10: a Branch runs the then-steps when its check holds and the otherwise-steps when not.
    #[test]
    fn mu_10_execute_branch_picks_then_or_otherwise() {
        let branch = |exit: &str| {
            vec![Step::Branch {
                check: Check::Command(Command::Shell(exit.to_owned())),
                then: vec![run(Command::Shell("exit 5".to_owned()))],
                otherwise: vec![run(Command::Shell("exit 6".to_owned()))],
            }]
        };
        assert_eq!(
            execute(&branch("exit 0"), Path::new("."), roomy()),
            Ok(Some(5))
        );
        assert_eq!(
            execute(&branch("exit 1"), Path::new("."), roomy()),
            Ok(Some(6))
        );
    }

    // MU-10: Installed holds only when the last run succeeded and the directory exists.
    #[test]
    fn mu_10_installed_check_needs_success_and_directory() {
        let dir = tempdir().unwrap();
        let present = Check::Installed(dir.path().to_path_buf());
        let absent = Check::Installed(dir.path().join("missing"));
        assert!(holds(&present, dir.path(), 0, roomy()).unwrap());
        assert!(!holds(&present, dir.path(), 2, roomy()).unwrap());
        assert!(!holds(&absent, dir.path(), 0, roomy()).unwrap());
    }

    // MU-10: a Require over Installed aborts when the last run failed, even with the directory present.
    #[test]
    fn mu_10_execute_installed_require_aborts_after_failed_install() {
        let dir = tempdir().unwrap();
        let steps = vec![
            run(Command::Shell("exit 2".to_owned())),
            Step::Require {
                check: Check::Installed(dir.path().to_path_buf()),
                message: "missing".to_owned(),
            },
        ];
        assert_eq!(execute(&steps, dir.path(), roomy()), Ok(None));
    }

    // MU-10: Disk::Remove deletes the file; Disk::Reset keeps the directory but drops the report.
    #[test]
    fn mu_10_disk_steps_remove_and_reset_files() {
        let dir = tempdir().unwrap();
        let data = dir.path().join(".coverage");
        let report = dir.path().join("lcov.info");
        fs::write(&data, b"x").unwrap();
        fs::write(&report, b"x").unwrap();
        let steps = vec![
            Step::Disk(Disk::Remove(data.clone())),
            Step::Disk(Disk::Reset(report.clone())),
        ];
        assert_eq!(execute(&steps, dir.path(), roomy()), Ok(Some(0)));
        assert!(!data.exists());
        assert!(!report.exists());
        assert!(dir.path().is_dir());
    }

    // MU-10: Disk::Prepare creates the report's directory.
    #[test]
    fn mu_10_disk_prepare_creates_report_directory() {
        let dir = tempdir().unwrap();
        let report = dir.path().join("target/lcov.info");
        execute(&[Step::Disk(Disk::Prepare(report))], dir.path(), roomy()).unwrap();
        assert!(dir.path().join("target").is_dir());
    }

    // MU-10: Disk::Restore rewrites recorded manifests and removes those that were absent.
    #[test]
    fn mu_10_disk_restore_rewrites_or_removes_manifests() {
        let dir = tempdir().unwrap();
        let kept = dir.path().join("package.json");
        let added = dir.path().join("package-lock.json");
        fs::write(&kept, b"changed").unwrap();
        fs::write(&added, b"new").unwrap();
        let snapshot: ManifestSnapshot = vec![
            (kept.clone(), Some(b"original".to_vec())),
            (added.clone(), None),
        ];
        execute(&[Step::Disk(Disk::Restore(snapshot))], dir.path(), roomy()).unwrap();
        assert_eq!(fs::read(&kept).unwrap(), b"original");
        assert!(!added.exists());
    }

    // MU-10: without deps.edn or bb.edn, Clojure only prints the skip notice.
    #[test]
    fn mu_10_clojure_plan_without_markers_only_notices() {
        let dir = tempdir().unwrap();
        assert_eq!(
            clojure_plan(dir.path()),
            vec![Step::Notice(
                "No deps.edn or bb.edn; skipping Clojure coverage.".to_owned()
            )]
        );
    }

    // MU-10: with deps.edn, Clojure cleans its report, tries the lcov alias, then falls back.
    #[test]
    fn mu_10_clojure_plan_with_markers_cleans_then_falls_back() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("deps.edn"), b"{}").unwrap();
        let plan = clojure_plan(dir.path());
        assert_eq!(plan.len(), 2);
        assert_eq!(plan[0], Step::Disk(Disk::Clojure(dir.path().to_path_buf())));
        assert_eq!(
            plan[1],
            Step::Branch {
                check: Check::Command(argv(CLOJURE_LCOV)),
                then: Vec::new(),
                otherwise: vec![
                    Step::Notice("clj -M:cov --lcov failed; retrying without --lcov.".to_owned()),
                    Step::Run {
                        command: argv(CLOJURE_PLAIN),
                        failure: Some(Failure::Exit {
                            before: "Clojure coverage exited ".to_owned(),
                            after: ". Clojure coverage will score 0%.".to_owned(),
                        }),
                    },
                ],
            }
        );
    }

    // MU-10: a Java module cleans its JaCoCo report, removes the exec file, then runs Maven.
    #[test]
    fn mu_10_java_module_plan_cleans_then_runs_maven() {
        let module = Path::new("svc");
        assert_eq!(
            java_module_plan(module),
            vec![
                Step::Disk(Disk::Clean(module.join("target/site/jacoco"))),
                Step::Disk(Disk::Remove(module.join("target/jacoco.exec"))),
                Step::Run {
                    command: argv(MAVEN),
                    failure: Some(Failure::Exit {
                        before: "Java coverage exited ".to_owned(),
                        after: " in svc. Java coverage will score 0%.".to_owned(),
                    }),
                },
            ]
        );
    }

    // MU-10: a Go module resets its profile, then runs go test writing that profile.
    #[test]
    fn mu_10_go_module_plan_resets_profile_then_tests() {
        let module = Path::new("svc");
        let profile = module.join("target/coverage/go/coverage.out");
        assert_eq!(
            go_module_plan(module),
            vec![
                Step::Disk(Disk::Reset(profile.clone())),
                Step::Run {
                    command: Command::Argv(go_test_args(&profile)),
                    failure: Some(Failure::Exit {
                        before: "Go coverage exited ".to_owned(),
                        after: " in svc. Go coverage will score 0%.".to_owned(),
                    }),
                },
            ]
        );
    }

    // MU-10: a Rust module resets its report, then runs the chosen coverage tool.
    #[test]
    fn mu_10_rust_module_plan_resets_report_then_runs_tool() {
        let root = Path::new("/root");
        let module = Path::new("/root/crate");
        let report = coverage_report(root, module, Language::Rust);
        assert_eq!(
            rust_module_plan(root, module, RustTool::LlvmCov),
            vec![
                Step::Disk(Disk::Reset(report.clone())),
                Step::Run {
                    command: Command::Argv(rust_coverage_command(RustTool::LlvmCov, &report)),
                    failure: Some(Failure::Exit {
                        before: "Rust coverage exited ".to_owned(),
                        after: " in /root/crate. Rust coverage will score 0%.".to_owned(),
                    }),
                },
            ]
        );
    }

    // MU-10: scored_exit names the language and module in its exit line.
    #[test]
    fn mu_10_scored_exit_names_language_and_module() {
        assert_eq!(
            scored_exit("Go", Path::new("svc")).render(4),
            "Go coverage exited 4 in svc. Go coverage will score 0%."
        );
    }

    // MU-10: cover_modules runs one plan inside each module.
    #[test]
    fn mu_10_cover_modules_runs_plan_in_each_module() {
        fn prepare_out(module: &Path) -> Vec<Step> {
            vec![Step::Disk(Disk::Prepare(module.join("out/lcov.info")))]
        }
        let dir = tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        cover_modules(
            dir.path(),
            vec![a.clone(), b.clone()],
            "none",
            prepare_out,
            roomy(),
        )
        .unwrap();
        assert!(a.join("out").is_dir());
        assert!(b.join("out").is_dir());
    }

    // MU-10: with no modules, cover_modules prints the notice and plans nothing.
    #[test]
    fn mu_10_cover_modules_without_modules_plans_nothing() {
        fn never(_: &Path) -> Vec<Step> {
            panic!("no module should be planned")
        }
        let dir = tempdir().unwrap();
        cover_modules(dir.path(), Vec::new(), "none", never, roomy()).unwrap();
    }

    // MU-10: the Clojure, Java, Go, and Rust entry points skip when their markers are absent.
    #[test]
    fn mu_10_entry_points_skip_without_markers() {
        let dir = tempdir().unwrap();
        cover_clojure(dir.path(), roomy()).unwrap();
        cover_language(Language::Java, dir.path(), &[], roomy()).unwrap();
        cover_language(Language::Go, dir.path(), &[], roomy()).unwrap();
        cover_rust(dir.path(), &[], roomy()).unwrap();
        assert!(!dir.path().join("target").exists());
    }

    // MU-10: Disk::Clean empties a directory and Disk::Clojure drops the top-level lcov.
    #[test]
    fn mu_10_disk_clean_and_clojure_remove_reports() {
        let dir = tempdir().unwrap();
        let cleaned = dir.path().join("jacoco");
        fs::create_dir_all(&cleaned).unwrap();
        fs::write(cleaned.join("index.html"), b"x").unwrap();
        let lcov = dir.path().join("target/coverage/lcov.info");
        fs::create_dir_all(lcov.parent().unwrap()).unwrap();
        fs::write(&lcov, b"x").unwrap();
        let steps = vec![
            Step::Disk(Disk::Clean(cleaned.clone())),
            Step::Disk(Disk::Clojure(dir.path().to_path_buf())),
        ];
        execute(&steps, dir.path(), roomy()).unwrap();
        assert!(!cleaned.join("index.html").exists());
        assert!(!lcov.exists());
    }

    // MU-11: each Language arm reaches its own coverage function; with no files, every arm only skips.
    #[test]
    fn mu_11_cover_language_each_arm_skips_without_files() {
        let dir = tempdir().unwrap();
        for language in [
            Language::Clojure,
            Language::Java,
            Language::Go,
            Language::TypeScript,
            Language::Python,
            Language::Rust,
        ] {
            cover_language(language, dir.path(), &[], roomy()).unwrap();
        }
        assert!(!dir.path().join("target").exists());
    }

    // MU-41: a C# unit has no coverlet run until MU-45 gives the C# arm its rules, so
    // `cover_language` leaves the project as it was. The item test command runs only the tests
    // whose names hold `mu_41_csharp` or `mu_33_ac_31_csharp`, so this test visits every arm of
    // the dispatch to keep the function measured; the behavior tests of the six language runs
    // are `mu_10` and `mu_11` in this module.
    #[test]
    fn mu_41_csharp_cover_language_runs_no_coverlet_step() {
        let dir = tempdir().unwrap();
        let file = write(dir.path(), "src/Board.cs", "class Board { }\n");
        let before = fs::read(&file).unwrap();
        for language in [
            Language::Clojure,
            Language::Java,
            Language::Go,
            Language::TypeScript,
            Language::Python,
            Language::Rust,
            Language::CSharp,
        ] {
            cover_language(language, dir.path(), &[], roomy()).unwrap();
        }
        cover_language(
            Language::CSharp,
            dir.path(),
            std::slice::from_ref(&file),
            roomy(),
        )
        .unwrap();
        assert_eq!(fs::read(&file).unwrap(), before, "a tool changed the file");
        assert!(!dir.path().join("target").exists(), "a tool made a target");
    }

    // MU-11: a TypeScript package with no test script plans only a notice, so no tool runs.
    #[test]
    fn mu_11_cover_typescript_skips_package_without_test_script() {
        let dir = tempdir().unwrap();
        fs::write(
            dir.path().join("package.json"),
            br#"{"scripts":{"build":"tsc"}}"#,
        )
        .unwrap();
        fs::create_dir_all(dir.path().join("src")).unwrap();
        let file = dir.path().join("src/index.ts");
        fs::write(&file, b"export {};").unwrap();
        cover_typescript(dir.path(), &[file], roomy()).unwrap();
        assert!(!dir.path().join("target").exists());
    }

    // MU-11: a package.json that is not an object plans only the lookup error, so no tool runs.
    #[test]
    fn mu_11_cover_typescript_package_reports_bad_package_json() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("package.json"), b"[1]").unwrap();
        cover_typescript_package(dir.path(), &[], dir.path(), roomy()).unwrap();
        assert!(!dir.path().join("target").exists());
    }

    // MU-11: with no TypeScript files, cover_typescript warns and plans no package.
    #[test]
    fn mu_11_cover_typescript_without_files_warns_and_returns() {
        let dir = tempdir().unwrap();
        cover_typescript(dir.path(), &[], roomy()).unwrap();
        assert!(!dir.path().join("target").exists());
    }

    // MU-12: a command killed by a signal reports the negated signal number.
    #[test]
    fn mu_12_signal_exit_is_negative_signal_number() {
        let tmp = tempdir().expect("tempdir");
        assert_eq!(
            run_shell(
                &Command::Shell("kill -9 $$".to_owned()),
                tmp.path(),
                roomy()
            ),
            Ok(-9)
        );
    }

    // MU-12: a failure text is printed only for a nonzero exit, rendered with that code.
    #[test]
    fn mu_12_failure_text_only_for_nonzero_exit() {
        let text = Failure::Text("broke".to_owned());
        let exit = Failure::Exit {
            before: "exit ".to_owned(),
            after: "!".to_owned(),
        };
        assert_eq!(failure_text(Some(&text), 0), None);
        assert_eq!(failure_text(Some(&text), 1), Some("broke".to_owned()));
        assert_eq!(failure_text(Some(&exit), 2), Some("exit 2!".to_owned()));
        assert_eq!(failure_text(None, 2), None);
    }

    // MU-12: a Vitest package is detected by its test script or by a vitest config file.
    #[test]
    fn mu_12_uses_vitest_by_test_script_or_config() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let node = scripts_of(
            serde_json::from_str(r#"{"scripts":{"test":"node --test"}}"#).expect("json"),
        );
        let vitest =
            scripts_of(serde_json::from_str(r#"{"scripts":{"test":"vitest run"}}"#).expect("json"));
        assert!(!uses_vitest(root, &node));
        assert!(uses_vitest(root, &vitest));
        write(root, "vitest.config.ts", "export default {}\n");
        assert!(uses_vitest(root, &node));
    }

    // MU-12: TypeScript packages come only from TypeScript sources, never from other languages.
    #[test]
    fn mu_12_typescript_packages_ignore_other_languages() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        write(root, "web/package.json", "{}");
        write(root, "svc/package.json", "{}");
        let app = write(root, "web/src/app.ts", "export const n = 1\n");
        let lib = write(root, "svc/src/lib.rs", "pub fn run() {}\n");
        assert_eq!(
            typescript_packages(root, &[app, lib]),
            vec![resolve(&root.join("web"))]
        );
    }

    // MU-12: an LLVM install counts only when it exits zero and cargo-llvm-cov is then found.
    #[test]
    fn mu_12_llvm_cov_needs_zero_exit_and_a_found_binary() {
        assert_eq!(
            llvm_cov_after_install(Some(0), true),
            Some(RustTool::LlvmCov)
        );
        assert_eq!(llvm_cov_after_install(Some(0), false), None);
        assert_eq!(llvm_cov_after_install(Some(1), true), None);
        assert_eq!(llvm_cov_after_install(None, true), None);
    }

    // MU-12: a Require passes when its check holds and returns false when it does not.
    #[test]
    fn mu_12_require_passes_only_when_check_holds() {
        let dir = tempdir().expect("tempdir");
        assert!(require(&Check::LastRunOk, "unused", dir.path(), 0, roomy()).unwrap());
        assert!(!require(&Check::LastRunOk, "unused", dir.path(), 1, roomy()).unwrap());
    }

    // MU-12: LastRunOk holds only for a zero exit status.
    #[test]
    fn mu_12_last_run_ok_holds_only_for_zero() {
        let dir = tempdir().expect("tempdir");
        assert!(holds(&Check::LastRunOk, dir.path(), 0, roomy()).unwrap());
        assert!(!holds(&Check::LastRunOk, dir.path(), 1, roomy()).unwrap());
    }

    // MU-48: blood-cov runs once per package.blood module with the LCOV report path, and a
    // failing run warns with the Blood failure text.
    #[test]
    fn mu_48_blood_coverage_runs_blood_cov_per_package() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "package.blood", "");
        write(&root, "svc/package.blood", "");
        let files = vec![
            write(&root, "src/app.blood", "fn app() {}\n"),
            write(&root, "svc/src/line.blood", "fn line() {}\n"),
        ];
        let stale = write(&root, "target/coverage/blood/lcov.info", "stale");
        let mut calls: Vec<(Command, PathBuf)> = Vec::new();
        let mut codes = [0, 3].into_iter();
        let mut warnings = Vec::new();
        let mut exec = |command: &Command, cwd: &Path| -> Result<i32, CoverageStop> {
            calls.push((command.clone(), cwd.to_path_buf()));
            Ok(codes.next().unwrap_or(0))
        };
        cover_blood_with(
            &root,
            &files,
            &mut exec,
            &mut |message| warnings.push(message.to_string()),
            &mut |name| {
                assert_eq!(name, "blood-cov");
                true
            },
        )
        .unwrap();
        let root_report = coverage_report(&root, &root, Language::Blood);
        let svc = root.join("svc");
        let svc_report = coverage_report(&root, &svc, Language::Blood);
        assert_eq!(
            calls,
            [
                (blood_coverage_command(&root_report), root.clone()),
                (blood_coverage_command(&svc_report), svc.clone()),
            ]
        );
        assert!(!stale.exists());
        assert_eq!(
            warnings,
            [format!(
                "Blood coverage exited 3 in {}. Blood coverage will score 0%.",
                svc.display()
            )]
        );
        let report = PathBuf::from("/tmp/my module/target/coverage/blood/lcov.info");
        assert_eq!(
            blood_coverage_command(&report),
            Command::Argv(vec![
                "blood-cov".to_owned(),
                "--lcov".to_owned(),
                "/tmp/my module/target/coverage/blood/lcov.info".to_owned(),
                "test".to_owned(),
            ])
        );
    }

    // MU-48: a project without package.blood warns and runs nothing; a missing blood-cov tool
    // warns that Blood coverage scores 0% and runs nothing.
    #[test]
    fn mu_48_blood_coverage_skips_without_package_or_tool() {
        let empty = tempdir().unwrap();
        cover_language(Language::Blood, empty.path(), &[], roomy()).unwrap();
        assert!(!empty.path().join("target").exists());
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let app = write(&root, "src/app.blood", "fn app() {}\n");
        let files = std::slice::from_ref(&app);
        let calls = std::cell::Cell::new(0);
        let mut warnings = Vec::new();
        let mut exec = |_: &Command, _: &Path| -> Result<i32, CoverageStop> {
            calls.set(calls.get() + 1);
            Ok(0)
        };
        cover_blood_with(
            &root,
            files,
            &mut exec,
            &mut |message| warnings.push(message.to_string()),
            &mut |_| panic!("no tool lookup without package.blood"),
        )
        .unwrap();
        assert_eq!(calls.get(), 0);
        assert_eq!(warnings, ["No package.blood; skipping Blood coverage."]);
        write(&root, "package.blood", "");
        warnings.clear();
        cover_blood_with(
            &root,
            files,
            &mut exec,
            &mut |message| warnings.push(message.to_string()),
            &mut |name| {
                assert_eq!(name, "blood-cov");
                false
            },
        )
        .unwrap();
        assert_eq!(calls.get(), 0);
        assert_eq!(warnings, [blood_unavailable()]);
        assert!(!root.join("target").exists());
    }

    // C# coverage (MU-45)

    type Calls = Vec<(Command, PathBuf)>;

    /// The reports folder of a `dotnet test` argument vector.
    fn raw_of(command: &Command) -> PathBuf {
        let Command::Argv(parts) = command else {
            panic!("expected an argument vector");
        };
        let at = parts
            .iter()
            .position(|part| part == "--results-directory")
            .expect("--results-directory");
        PathBuf::from(&parts[at + 1])
    }

    fn write_report(raw: &Path, guid: &str, text: &str) {
        write(raw, &format!("{guid}/{COVERAGE_INFO}"), text);
    }

    fn lcov(root: &Path) -> PathBuf {
        root.join("target/coverage/csharp/lcov.info")
    }

    /// Runs the C# coverage with a fake `exec` and collects every warning it prints.
    fn cover_with(
        root: &Path,
        files: &[PathBuf],
        exec: &mut dyn FnMut(&Command, &Path) -> i32,
    ) -> Vec<String> {
        cover_with_check(root, files, exec, &mut |_pid| false)
    }

    fn cover_with_check(
        root: &Path,
        files: &[PathBuf],
        exec: &mut dyn FnMut(&Command, &Path) -> i32,
        check: &mut dyn FnMut(i32) -> bool,
    ) -> Vec<String> {
        let mut warnings = Vec::new();
        cover_csharp_with(
            root,
            files,
            &mut |command, dir| Ok(exec(command, dir)),
            &mut |message| warnings.push(message.to_string()),
            check,
        )
        .unwrap();
        warnings
    }

    fn recover_messages(root: &Path, check: &mut dyn FnMut(i32) -> bool) -> Vec<String> {
        let mut messages = Vec::new();
        recover_with(root, check, &mut |message| {
            messages.push(message.to_string())
        });
        messages
    }

    fn argv_of(command: &Command) -> Vec<String> {
        match command {
            Command::Argv(parts) => parts.clone(),
            Command::Shell(text) => vec![text.clone()],
        }
    }

    fn is_add(command: &Command) -> bool {
        argv_of(command).get(1).map(String::as_str) == Some("add")
    }

    fn is_restore(command: &Command) -> bool {
        argv_of(command).get(1).map(String::as_str) == Some("restore")
    }

    fn is_test(command: &Command) -> bool {
        argv_of(command).get(1).map(String::as_str) == Some("test")
    }

    fn add_argv(project: &Path) -> Vec<String> {
        [
            "dotnet",
            "add",
            &project.display().to_string(),
            "package",
            "coverlet.collector",
        ]
        .iter()
        .map(|part| (*part).to_string())
        .collect()
    }

    fn test_project(root: &Path, relative: &str) -> PathBuf {
        write(
            root,
            relative,
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.14.2\" />\n  </ItemGroup>\n</Project>\n",
        )
    }

    fn mstest_project(root: &Path, relative: &str, sdk: &str) -> PathBuf {
        write(
            root,
            relative,
            &format!("<Project Sdk=\"{sdk}\">\n</Project>\n"),
        )
    }

    fn append(path: &Path, extra: &str) {
        let text = fs::read_to_string(path).unwrap();
        fs::write(path, format!("{text}{extra}")).unwrap();
    }

    fn drop_final_newline(path: &Path) {
        let text = fs::read_to_string(path).unwrap();
        fs::write(path, text.trim_end_matches('\n')).unwrap();
    }

    fn dead(_pid: i32) -> bool {
        false
    }

    /// The single `-kept-` folder of `target/`, which a recovery of a left file leaves.
    fn kept_folder(root: &Path) -> PathBuf {
        let kept: Vec<String> = fs::read_dir(root.join("target"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(&format!("{CSHARP_RESTORE}-kept-")))
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        root.join("target").join(&kept[0])
    }

    /// A left snapshot folder, with `before/`, as a killed run leaves it.
    fn left_snapshot(root: &Path, pid: Option<&str>) -> PathBuf {
        let folder = own_restore(root);
        fs::create_dir_all(folder.join("before")).unwrap();
        if let Some(pid) = pid {
            fs::write(folder.join(PID_FILE), pid).unwrap();
        }
        folder
    }

    // MU-45: a project with no solution has no unit, so nothing runs and the warning names
    // the missing solution. A directory with a solution name is no solution, a file of
    // another language makes no unit, and the search stops at the project root.
    #[test]
    fn mu_45_csharp_warns_and_skips_without_a_solution() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, std::slice::from_ref(&board), &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            0
        });
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);

        fs::create_dir_all(root.join("Fake.sln")).unwrap();
        let mut calls = Calls::new();
        let warnings = cover_with(
            &root,
            &[root.join("src/Demo/Board.cs")],
            &mut |command, cwd| {
                calls.push((command.clone(), cwd.to_path_buf()));
                0
            },
        );
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);

        let outer = root.join("outer");
        write(&outer, "Outer.sln", "");
        let inner = outer.join("inner");
        let board = write(&inner, "Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&inner, &[board], &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            0
        });
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);

        let other = resolve(&tempdir().unwrap().keep());
        fs::write(other.join("Demo.sln"), "").unwrap();
        let app = write(&other, "src/app.py", "print(1)\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&other, &[app], &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            0
        });
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);
    }

    // MU-45: a skipped run leaves no stale report, so its functions cannot score with the
    // hits of an earlier run.
    #[test]
    fn mu_45_csharp_clears_a_stale_report_without_a_solution() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(
            &root,
            "target/coverage/csharp/lcov.info",
            "SF:src/Demo/Board.cs\nDA:1,9\nend_of_record\n",
        );
        write(
            &root,
            "target/coverage/csharp/svc/lcov.info",
            "SF:svc/src/Board.cs\nDA:1,9\nend_of_record\n",
        );
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        cover_with(&root, &[board], &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            0
        });
        assert!(calls.is_empty());
        assert!(!root.join("target/coverage/csharp").exists());
    }

    // MU-45: a unit that this run no longer visits loses its report, so its functions cannot
    // score with the hits of an earlier run while another unit runs.
    #[test]
    fn mu_45_csharp_clears_a_stale_report_of_a_skipped_unit() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "a/Demo.sln", "");
        write(
            &root,
            "target/coverage/csharp/lcov.info",
            "SF:a/src/One.cs\nDA:1,9\nend_of_record\n",
        );
        write(
            &root,
            "target/coverage/csharp/b/lcov.info",
            "SF:b/src/Two.cs\nDA:1,9\nend_of_record\n",
        );
        let files = vec![
            write(&root, "a/src/One.cs", "class One {}\n"),
            write(&root, "b/src/Two.cs", "class Two {}\n"),
        ];
        let warnings = cover_with(&root, &files, &mut |command, _: &Path| {
            write_report(
                &raw_of(command),
                "one",
                "SF:a/src/One.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert!(warnings.is_empty());
        assert_eq!(
            fs::read_to_string(root.join("target/coverage/csharp/a/lcov.info")).unwrap(),
            "SF:a/src/One.cs\nDA:1,1\nend_of_record\n"
        );
        assert!(!root.join("target/coverage/csharp/b").exists());
        assert!(!lcov(&root).exists());
    }

    // MU-45: the run goes to the nearest solution, in the unit, with the collector and the
    // LCOV format; a non-zero exit warns and still reads the coverage of the run.
    #[test]
    fn mu_45_csharp_runs_dotnet_test_at_the_nearest_solution() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/deep/Board.cs", "class Board {}\n");
        let raw = root.join("target/coverage/csharp/raw");
        let expected = Command::Argv(vec![
            "dotnet".to_string(),
            "test".to_string(),
            root.join("Demo.sln").display().to_string(),
            "--collect".to_string(),
            "XPlat Code Coverage".to_string(),
            "--results-directory".to_string(),
            raw.display().to_string(),
            "--".to_string(),
            LCOV_FORMAT.to_string(),
        ]);
        let mut calls = Calls::new();
        let warnings = cover_with(&root, std::slice::from_ref(&board), &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/deep/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert!(warnings.is_empty());
        assert_eq!(calls, vec![(expected, root.clone())]);

        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(command),
                "two",
                "SF:src/Demo/deep/Board.cs\nDA:1,4\nend_of_record\n",
            );
            1
        });
        assert_eq!(calls.len(), 1);
        assert_eq!(
            warnings,
            vec![format!(
                "C# coverage exited 1 in {}. C# coverage will score 0%.",
                root.display()
            )]
        );
        assert_eq!(
            fs::read_to_string(lcov(&root)).unwrap(),
            "SF:src/Demo/deep/Board.cs\nDA:1,4\nend_of_record\n"
        );
    }

    // MU-45: each solution runs one time, in its own folder, for all files that it holds.
    #[test]
    fn mu_45_csharp_runs_each_solution_once() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        write(&root, "svc/Other.sln", "");
        let files = vec![
            write(&root, "src/One.cs", "class One {}\n"),
            write(&root, "src/Two.cs", "class Two {}\n"),
            write(&root, "svc/src/Three.cs", "class Three {}\n"),
        ];
        let mut calls = Calls::new();
        cover_with(&root, &files, &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(command),
                "one",
                "SF:src/One.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        let cwds: Vec<PathBuf> = calls.iter().map(|(_, cwd)| cwd.clone()).collect();
        assert_eq!(cwds, vec![root.clone(), root.join("svc")]);
    }

    // MU-45: a folder with two solutions, a .sln and a .slnx, is skipped with a warning
    // that names the folder, and its stale report is gone.
    #[test]
    fn mu_45_csharp_warns_and_skips_two_solutions_in_one_folder() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        write(&root, "Demo.slnx", "");
        write(
            &root,
            "target/coverage/csharp/lcov.info",
            "SF:src/Demo/Board.cs\nDA:1,9\nend_of_record\n",
        );
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            0
        });
        assert!(calls.is_empty());
        assert_eq!(
            warnings,
            vec![format!(
                "More than one .sln or .slnx in {}. Skipping C# coverage there.",
                root.display()
            )]
        );
        assert!(!root.join("target/coverage/csharp").exists());
    }

    // MU-45: the report of each test project is merged into one lcov.info that keeps each
    // SF path as coverlet wrote it, and the raw folder is deleted.
    #[test]
    fn mu_45_csharp_merges_project_reports() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            let raw = raw_of(command);
            write_report(
                &raw,
                "aaaaaaaa-0000-4000-8000-000000000001",
                "SF:src/Demo/Board.cs\nDA:6,1\nBRDA:6,0,0,1\nend_of_record\n",
            );
            write_report(
                &raw,
                "bbbbbbbb-0000-4000-8000-000000000002",
                "SF:src/Demo/Board.cs\nDA:6,2\nDA:5,1\nBRDA:6,0,1,0\nend_of_record\n",
            );
            0
        });
        assert!(warnings.is_empty());
        assert_eq!(
            fs::read_to_string(lcov(&root)).unwrap(),
            "SF:src/Demo/Board.cs\nDA:5,1\nDA:6,3\nBRDA:6,0,0,1\nBRDA:6,0,1,0\nend_of_record\n"
        );
        assert!(!root.join("target/coverage/csharp/raw").exists());
    }

    // MU-45: the merged file holds only SF, DA, BRDA, and end_of_record lines, with the hits
    // of each line and each branch added up, and the other LCOV lines left out. Coverlet
    // writes integer hits only (EVIDENCE §31), so the test feeds integer hits only.
    #[test]
    fn mu_45_csharp_merge_adds_line_and_branch_hits() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        cover_with(&root, &[board], &mut |command, _: &Path| {
            let raw = raw_of(command);
            write_report(
                &raw,
                "first",
                "TN:coverlet\nSF:Demo/Board.cs\nFN:6,Add\nFNDA:1,Add\nDA:6,1\nDA:7,2\nBRDA:6,0,0,2\nend_of_record\n",
            );
            write_report(
                &raw,
                "second",
                "SF:Demo/Other.cs\nDA:2,1\nend_of_record\nSF:Demo/Board.cs\nDA:6,3\nDA:8,1\nBRDA:6,0,0,5\n",
            );
            0
        });
        let text = fs::read_to_string(lcov(&root)).unwrap();
        assert!(text.lines().all(|line| line.starts_with("SF:")
            || line.starts_with("DA:")
            || line.starts_with("BRDA:")
            || line == "end_of_record"));
        assert_eq!(
            text,
            "SF:Demo/Board.cs\nDA:6,4\nDA:7,2\nDA:8,1\nBRDA:6,0,0,7\nend_of_record\n\
             SF:Demo/Other.cs\nDA:2,1\nend_of_record\n"
        );
    }

    // MU-45: an exit 0 that wrote no coverage.info warns with the unit name, writes no
    // lcov.info, and leaves every function of the unit at 0%.
    #[test]
    fn mu_45_csharp_missing_report_gives_no_coverage() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            write(&raw_of(command), "notes.txt", "no report\n");
            0
        });
        assert_eq!(
            warnings,
            vec![format!(
                "dotnet test wrote no coverage.info for {}. C# coverage will score 0%.",
                root.display()
            )]
        );
        assert!(!lcov(&root).exists());
        assert!(root.join("target/coverage/csharp").is_dir());
    }

    // MU-45: `lines_with` reads the DA lines of a C# lcov.info as for TypeScript, and a
    // named report gives the C# file its lines.
    #[test]
    fn mu_45_csharp_reads_lcov() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let report = root.join("target/coverage/csharp/lcov.info");
        write(
            &root,
            "target/coverage/csharp/lcov.info",
            &format!(
                "SF:{}\nDA:6,1\nDA:7,2\nBRDA:7,0,0,3\nend_of_record\n",
                board.display()
            ),
        );
        let expected: LineSet = [6, 7].into_iter().collect();
        assert_eq!(
            crate::coverage::covered_lines(&root, &board, Language::CSharp),
            Some(expected.clone())
        );
        assert_eq!(
            crate::coverage::covered_lines_named(
                std::slice::from_ref(&report),
                &board,
                Language::CSharp
            ),
            Some(expected)
        );
    }

    // MU-45: a project that names the collector in its file or in a
    // Directory.Build.props gets no install, and the test run does not say --no-restore.
    #[test]
    fn mu_45_csharp_no_install_when_the_collector_is_present() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        write(
            &root,
            "tests/Demo.Tests/Demo.Tests.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.14.2\" />\n    <PackageReference Include=\"coverlet.collector\" Version=\"10.1.1\" />\n  </ItemGroup>\n</Project>\n",
        );
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert!(warnings.is_empty());
        assert_eq!(calls.len(), 1);
        assert!(is_test(&calls[0].0));
        let argv = argv_of(&calls[0].0);
        assert_eq!(argv[3], "--collect");
        assert!(!argv.contains(&"--no-restore".to_string()));
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a collector in a Directory.Build.props above the project counts as present, so
    // the unit gets no install.
    #[test]
    fn mu_45_csharp_collector_in_directory_build_props_is_present() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        write(
            &root,
            "Directory.Build.props",
            "<Project>\n  <ItemGroup>\n    <PackageReference Include=\"coverlet.collector\" Version=\"10.1.1\" />\n  </ItemGroup>\n</Project>\n",
        );
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(command),
                "two",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert!(warnings.is_empty());
        assert_eq!(calls.len(), 1);
        assert!(is_test(&calls[0].0));
        assert!(!own_restore(&root).exists());
    }

    // MU-45: an MSTest.Sdk project is a test project with and without a version, so both
    // get the add; a class library without a test marker, a link, and a file that is not
    // text get none.
    #[test]
    fn mu_45_csharp_mstest_sdk_project_is_a_test_project() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let versioned = mstest_project(&root, "a/Versioned/Versioned.csproj", "MSTest.Sdk/3.6.4");
        let plain = mstest_project(&root, "b/Plain/Plain.csproj", "MSTest.Sdk");
        write(
            &root,
            "lib/Lib/Lib.csproj",
            "<Project Sdk=\"Microsoft.NET.Sdk\">\n</Project>\n",
        );
        for folder in ["bin/BinTests", "obj/ObjTests", "target/TargetTests"] {
            test_project(&root, &format!("{folder}/Tests.csproj"));
        }
        fs::create_dir_all(root.join("broken")).unwrap();
        std::os::unix::fs::symlink("missing.csproj", root.join("broken/Broken.csproj")).unwrap();
        fs::write(root.join("broken/NotUtf8.csproj"), [0xff, 0xfe]).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            calls.push((command.clone(), root.clone()));
            if is_add(command) {
                append(&PathBuf::from(&argv_of(command)[2]), "<!-- added -->\n");
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(warnings.len(), 2);
        let added: Vec<Vec<String>> = calls
            .iter()
            .filter(|(command, _)| is_add(command))
            .map(|(command, _)| argv_of(command))
            .collect();
        assert_eq!(added, vec![add_argv(&versioned), add_argv(&plain)]);
    }

    // MU-45: the add is announced, it takes no version, the project file is back before
    // the test run, and the test run says --no-restore.
    #[test]
    fn mu_45_csharp_installs_the_collector_and_announces_it() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let raw = root.join("target/coverage/csharp/raw");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            calls.push((command.clone(), root.clone()));
            if is_add(command) {
                append(&project, "<!-- coverlet.collector -->\n");
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            assert_eq!(fs::read(&project).unwrap(), original);
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            1
        });
        assert_eq!(
            warnings,
            vec![
                install_notice(&project),
                format!(
                    "C# coverage exited 1 in {}. C# coverage will score 0%.",
                    root.display()
                )
            ]
        );
        assert_eq!(calls.len(), 3);
        assert_eq!(argv_of(&calls[0].0), add_argv(&project));
        assert_eq!(
            argv_of(&calls[2].0),
            vec![
                "dotnet".to_string(),
                "test".to_string(),
                root.join("Demo.sln").display().to_string(),
                "--no-restore".to_string(),
                "--collect".to_string(),
                "XPlat Code Coverage".to_string(),
                "--results-directory".to_string(),
                raw.display().to_string(),
                "--".to_string(),
                LCOV_FORMAT.to_string(),
            ]
        );
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(!own_restore(&root).exists());
        assert!(root.join("target").is_dir());
    }

    // MU-45: the add, the restore, and the test run go in that order, and the file holds
    // its first bytes when the test run starts.
    #[test]
    fn mu_45_csharp_installs_restores_puts_back_then_tests_without_restore() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut seen = Vec::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            let argv = argv_of(command);
            seen.push(argv[1].clone());
            match argv[1].as_str() {
                "add" => {
                    append(&project, "<!-- coverlet.collector -->\n");
                    0
                }
                "restore" => 0,
                _ => {
                    assert_eq!(fs::read(&project).unwrap(), original);
                    assert!(argv.contains(&"--no-restore".to_string()));
                    write_report(
                        &raw_of(command),
                        "one",
                        "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
                    );
                    0
                }
            }
        });
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(seen, vec!["add", "restore", "test"]);
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a test run after an install that writes no coverage.info warns and writes no report.
    #[test]
    fn mu_45_csharp_install_without_a_report_warns() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                append(&project, "<!-- coverlet.collector -->\n");
            }
            0
        });
        assert_eq!(
            warnings,
            vec![
                install_notice(&project),
                format!(
                    "dotnet test wrote no coverage.info for {}. C# coverage will score 0%.",
                    root.display()
                )
            ]
        );
        assert!(!lcov(&root).exists());
    }

    // MU-45: two test projects of one solution share one snapshot, which is written once
    // before the first add and once after the second, and both files are back at the test.
    #[test]
    fn mu_45_csharp_two_test_projects_share_one_snapshot() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let first = test_project(&root, "a/ATests/ATests.csproj");
        let second = test_project(&root, "b/BTests/BTests.csproj");
        let props = write(
            &root,
            "Directory.Packages.props",
            "<Project>\n  <ItemGroup>\n  </ItemGroup>\n</Project>\n",
        );
        let first_original = fs::read(&first).unwrap();
        let second_original = fs::read(&second).unwrap();
        let props_original = fs::read(&props).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut adds = 0;
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                adds += 1;
                let before = own_restore(&root).join("before");
                assert!(before.is_dir());
                assert!(!own_restore(&root).join("after").is_dir());
                let snapshot = before.join("root/a/ATests/ATests.csproj");
                assert_eq!(fs::read(&snapshot).unwrap(), first_original);
                append(&first, "<!-- coverlet.collector -->\n");
                append(&second, "<!-- coverlet.collector -->\n");
                append(
                    &props,
                    "<PackageVersion Include=\"coverlet.collector\" />\n",
                );
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            assert_eq!(fs::read(&first).unwrap(), first_original);
            assert_eq!(fs::read(&second).unwrap(), second_original);
            assert_eq!(fs::read(&props).unwrap(), props_original);
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(warnings.len(), 2);
        assert_eq!(adds, 2);
        assert_eq!(fs::read(&first).unwrap(), first_original);
        assert_eq!(fs::read(&second).unwrap(), second_original);
        assert_eq!(fs::read(&props).unwrap(), props_original);
    }

    // MU-45: the snapshot reaches each Directory.Packages.props from the project folder up
    // to the project root, and each one comes back.
    #[test]
    fn mu_45_csharp_snapshot_reaches_the_project_root() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "app/tests/Tests/Tests.csproj");
        let upper = write(
            &root,
            "app/Directory.Packages.props",
            "<Project>\n  <ItemGroup>\n  </ItemGroup>\n</Project>\n",
        );
        let top = write(
            &root,
            "Directory.Packages.props",
            "<Project>\n  <ItemGroup>\n  </ItemGroup>\n</Project>\n",
        );
        let upper_original = fs::read(&upper).unwrap();
        let top_original = fs::read(&top).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                append(&project, "<!-- coverlet.collector -->\n");
                append(
                    &upper,
                    "<PackageVersion Include=\"coverlet.collector\" />\n",
                );
                append(&top, "<PackageVersion Include=\"coverlet.collector\" />\n");
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            assert_eq!(fs::read(&upper).unwrap(), upper_original);
            assert_eq!(fs::read(&top).unwrap(), top_original);
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&upper).unwrap(), upper_original);
        assert_eq!(fs::read(&top).unwrap(), top_original);
    }

    // MU-45: the add walks above the project root for a central package file, so the
    // snapshot holds the nearest Directory.Packages.props above the root under `above/`,
    // and the guard puts its bytes back.
    #[test]
    fn mu_45_csharp_snapshot_holds_the_props_above_the_root() {
        let tmp = tempdir().unwrap();
        let repo = resolve(tmp.path());
        let root = repo.join("src");
        fs::create_dir_all(&root).unwrap();
        let root = resolve(&root);
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Tests/Tests.csproj");
        let above = write(
            &repo,
            "Directory.Packages.props",
            "<Project>\n  <ItemGroup>\n  </ItemGroup>\n</Project>\n",
        );
        let original = fs::read(&above).unwrap();
        let mirror = own_restore(&root)
            .join("before/above")
            .join(above.strip_prefix("/").unwrap());
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                assert_eq!(fs::read(&mirror).unwrap(), original);
                append(&project, "<!-- coverlet.collector -->\n");
                drop_final_newline(&above);
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            assert_eq!(fs::read(&above).unwrap(), original);
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&above).unwrap(), original);
    }

    // MU-45: a central package file up to the root is the nearest one that the add takes, so
    // no file above the root joins the snapshot.
    #[test]
    fn mu_45_csharp_snapshot_stops_at_a_props_below_the_root() {
        let tmp = tempdir().unwrap();
        let repo = resolve(tmp.path());
        let root = repo.join("src");
        fs::create_dir_all(&root).unwrap();
        let root = resolve(&root);
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Tests/Tests.csproj");
        let props = write(
            &root,
            "Directory.Packages.props",
            "<Project>\n  <ItemGroup>\n  </ItemGroup>\n</Project>\n",
        );
        let above = write(&repo, "Directory.Packages.props", "above");
        let original = fs::read(&props).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                assert!(!own_restore(&root).join("before/above").exists());
                append(&props, "<!-- coverlet.collector -->\n");
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            assert_eq!(fs::read(&props).unwrap(), original);
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&props).unwrap(), original);
        assert_eq!(fs::read_to_string(&above).unwrap(), "above");
    }

    // MU-45: recovery restores a file above the root from the `above/` mirror of its
    // absolute path, and the message names that absolute path.
    #[test]
    fn mu_45_csharp_next_run_restores_a_props_above_the_root() {
        let tmp = tempdir().unwrap();
        let repo = resolve(tmp.path());
        let root = repo.join("src");
        fs::create_dir_all(&root).unwrap();
        let root = resolve(&root);
        let above = write(&repo, "Directory.Packages.props", "edited");
        let folder = left_snapshot(&root, Some("999"));
        let mirror = format!(
            "before/above/{}",
            above.strip_prefix("/").unwrap().display()
        );
        write(&folder, &mirror, "original");
        let after = format!("after/above/{}", above.strip_prefix("/").unwrap().display());
        write(&folder, &after, "edited");
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                above.display()
            )]
        );
        assert_eq!(fs::read_to_string(&above).unwrap(), "original");
        assert!(!own_restore(&root).exists());

        let folder = left_snapshot(&root, Some("999"));
        write(&folder, &mirror, "original");
        write(&folder, &after, "edited");
        fs::write(&above, "user").unwrap();
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(fs::read_to_string(&above).unwrap(), "user");
        let kept: Vec<String> = fs::read_dir(root.join("target"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(&format!("{CSHARP_RESTORE}-kept-")))
            .collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(
            messages,
            vec![format!(
                "{} changed after an interrupted C# coverage run. It is not restored. Its bytes from before that run are in {}.",
                above.display(),
                root.join("target").join(&kept[0]).display()
            )]
        );
    }

    // MU-45: the lock file beside the project file joins the snapshot, because the add
    // rewrites it (EVIDENCE §14), and it comes back.
    #[test]
    fn mu_45_csharp_snapshot_holds_the_lock_file() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let lock = write(
            &root,
            "tests/Demo.Tests/packages.lock.json",
            "{\"version\": 1}\n",
        );
        let original = fs::read(&lock).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                append(&project, "<!-- coverlet.collector -->\n");
                fs::write(&lock, "{\"version\": 1, \"coverlet.collector\": {}}\n").unwrap();
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            assert_eq!(fs::read(&lock).unwrap(), original);
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&lock).unwrap(), original);
    }

    // MU-45: the restore writes bytes, not XML, so it puts back the final newline that the
    // add strips from Directory.Packages.props (EVIDENCE §4).
    #[test]
    fn mu_45_csharp_restore_keeps_the_final_newline() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let props = write(
            &root,
            "Directory.Packages.props",
            "<Project>\n  <ItemGroup>\n  </ItemGroup>\n</Project>\n",
        );
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                append(&project, "<!-- coverlet.collector -->\n");
                drop_final_newline(&props);
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            assert!(
                fs::read_to_string(&props)
                    .unwrap()
                    .ends_with("</Project>\n")
            );
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert!(
            fs::read_to_string(&props)
                .unwrap()
                .ends_with("</Project>\n")
        );
    }

    // MU-45: a failed add warns with the project and the exit code, restores the files, and
    // runs no dotnet restore and no dotnet test.
    #[test]
    fn mu_45_csharp_failed_add_warns_and_skips() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            calls.push((command.clone(), root.clone()));
            if is_add(command) {
                append(&project, "<!-- coverlet.collector -->\n");
                return 1;
            }
            0
        });
        assert_eq!(
            warnings,
            vec![
                install_notice(&project),
                format!(
                    "coverlet.collector could not be added to {} (dotnet add package exit 1). C# coverage will score 0%.",
                    project.display()
                )
            ]
        );
        assert_eq!(fs::read(&project).unwrap(), original);
        assert_eq!(calls.len(), 1);
        assert!(
            calls
                .iter()
                .all(|(command, _)| !is_restore(command) && !is_test(command))
        );
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a failed dotnet restore puts the files back, gives the shared exit warning, and
    // runs no dotnet test.
    #[test]
    fn mu_45_csharp_failed_restore_puts_back_and_warns() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            calls.push((command.clone(), root.clone()));
            if is_add(command) {
                append(&project, "<!-- coverlet.collector -->\n");
                return 0;
            }
            4
        });
        assert_eq!(
            warnings,
            vec![
                install_notice(&project),
                format!(
                    "C# coverage exited 4 in {}. C# coverage will score 0%.",
                    root.display()
                )
            ]
        );
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(calls.iter().all(|(command, _)| !is_test(command)));
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a panic in the injected exec still runs the drop guard and puts the files back.
    #[test]
    fn mu_45_csharp_restores_on_a_panic() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cover_with(&root, &[board], &mut |command, _: &Path| {
                if is_add(command) {
                    append(&project, "<!-- coverlet.collector -->\n");
                    panic!("the add died");
                }
                0
            })
        }));
        assert!(outcome.is_err());
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(!own_restore(&root).exists());
    }

    // MU-45: the project search does not go into a link to a folder, so a link back to the
    // unit ends, and a test project behind a link gets no add while the real one gets one.
    #[test]
    fn mu_45_csharp_project_search_does_not_follow_a_link() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let outside = resolve(&tempdir().unwrap().keep());
        test_project(&outside, "Other/Other.csproj");
        std::os::unix::fs::symlink(&outside, root.join("linked")).unwrap();
        std::os::unix::fs::symlink(&root, root.join("tests/again")).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut added = Vec::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                added.push(argv_of(command)[2].clone());
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(added, vec![project.display().to_string()]);
        assert_eq!(warnings, vec![install_notice(&project)]);
    }

    // MU-45: the project search keeps no project file that is a link, so the add never
    // changes the file that the link names, one project gets one add, and a killed run
    // leaves no name that recovery refuses and blames on the user.
    #[test]
    fn mu_45_csharp_project_search_skips_a_linked_project_file() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let outside = resolve(&tempdir().unwrap().keep());
        let target = test_project(&outside, "T.csproj");
        let original = fs::read(&target).unwrap();
        fs::create_dir_all(root.join("tests")).unwrap();
        std::os::unix::fs::symlink(&project, root.join("tests/Alias.csproj")).unwrap();
        std::os::unix::fs::symlink(&target, root.join("tests/Outside.csproj")).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut added = Vec::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                added.push(argv_of(command)[2].clone());
                return 0;
            }
            if is_restore(command) {
                return 0;
            }
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(added, vec![project.display().to_string()]);
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&target).unwrap(), original);
    }

    // MU-45: a lock file that is a link stops the install, because the add would change the
    // file that the link names and recovery follows no link. No add runs, the warning names
    // the file, and the file that the link names keeps its bytes.
    #[test]
    fn mu_45_csharp_install_skips_a_linked_lock_file() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let outside = resolve(&tempdir().unwrap().keep());
        let target = write(&outside, "packages.lock.json", "{}\n");
        let original = fs::read(&target).unwrap();
        let link = root.join("tests/Demo.Tests/packages.lock.json");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            calls.push((command.clone(), root.clone()));
            0
        });
        assert!(calls.is_empty());
        assert_eq!(
            warnings,
            vec![format!(
                "coverlet.collector could not be added to {} ({} is a symbolic link). C# coverage will score 0%.",
                project.display(),
                link.display()
            )]
        );
        assert_eq!(fs::read(&target).unwrap(), original);
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a central package file above the root that is a link stops the install too, so
    // the add writes through no link and the file that the link names keeps its bytes.
    #[test]
    fn mu_45_csharp_install_skips_a_linked_props_above_the_root() {
        let tmp = tempdir().unwrap();
        let outer = resolve(tmp.path());
        let root = outer.join("repo");
        fs::create_dir_all(&root).unwrap();
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let target = write(&outer, "shared.props", "<Project>\n</Project>\n");
        let original = fs::read(&target).unwrap();
        let link = outer.join("Directory.Packages.props");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            calls.push((command.clone(), root.clone()));
            0
        });
        assert!(calls.is_empty());
        assert_eq!(
            warnings,
            vec![format!(
                "coverlet.collector could not be added to {} ({} is a symbolic link). C# coverage will score 0%.",
                project.display(),
                link.display()
            )]
        );
        assert_eq!(fs::read(&target).unwrap(), original);
        assert!(!own_restore(&root).exists());
    }

    // MU-45: another mutator run holds the own snapshot folder, so the claim fails, the temp
    // folder goes, and the warning names the process and the folder.
    #[test]
    fn mu_45_csharp_install_skips_while_another_run_holds_the_snapshot() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let holder = own_restore(&root);
        fs::create_dir_all(&holder).unwrap();
        fs::write(holder.join(PID_FILE), "1").unwrap();
        let mut calls = Calls::new();
        let mut checked = false;
        let warnings = cover_with_check(
            &root,
            &[board],
            &mut |command, _: &Path| {
                calls.push((command.clone(), root.clone()));
                0
            },
            &mut |_pid| {
                checked = true;
                true
            },
        );
        assert!(calls.is_empty());
        assert!(!checked);
        assert_eq!(
            warnings,
            vec![format!(
                "Another mutator run (process 1) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
                root.display(),
                root.display(),
                own_restore(&root).display()
            )]
        );
        assert_eq!(fs::read_to_string(holder.join(PID_FILE)).unwrap(), "1");
        assert!(!sibling_restore(&root, "tmp", own_pid()).exists());
    }

    // MU-45: a holder folder without a readable pid.txt counts as another run, names
    // `unknown`, and skips the unit with no add.
    #[test]
    fn mu_45_csharp_install_warns_unknown_for_a_folder_without_a_pid() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let holder = own_restore(&root);
        fs::create_dir_all(&holder).unwrap();
        fs::write(holder.join(PID_FILE), "").unwrap();
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            calls.push((command.clone(), root.clone()));
            0
        });
        assert!(calls.is_empty());
        assert_eq!(
            warnings,
            vec![format!(
                "Another mutator run (process unknown) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
                root.display(),
                root.display(),
                own_restore(&root).display()
            )]
        );
    }

    // MU-45: a claim that cannot make its temporary folder reports the real error, not the
    // warning of another mutator run, and the unit is skipped.
    #[test]
    fn mu_45_csharp_claim_failure_names_the_real_error() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(sibling_restore(&root, "tmp", own_pid()), "stuck").unwrap();
        let mut warnings = Vec::new();
        let claimed = claim(&root, &root, &mut |message| {
            warnings.push(message.to_string())
        });
        assert!(!claimed);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with(&format!(
                "Could not make the C# snapshot folder {}: ",
                own_restore(&root).display()
            )),
            "{warnings:?}"
        );
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a live crapper run holds its snapshot folder, so the own folder goes in the
    // delete order, no add runs, and the warning names the crapper folder and its process.
    // The check sees the own pid.txt first, which pins the order that keeps both tools safe.
    #[test]
    fn mu_45_csharp_install_backs_off_from_a_live_crapper_run() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let crapper = crapper_restore(&root);
        fs::create_dir_all(&crapper).unwrap();
        fs::write(crapper.join(PID_FILE), "777").unwrap();
        let own = own_pid();
        let own_pid_text = own.to_string();
        let mut calls = Calls::new();
        let warnings = cover_with_check(
            &root,
            &[board],
            &mut |command, _: &Path| {
                calls.push((command.clone(), root.clone()));
                0
            },
            &mut |pid| {
                assert_eq!(
                    fs::read_to_string(own_restore(&root).join(PID_FILE)).unwrap(),
                    own_pid_text
                );
                pid == 777
            },
        );
        assert!(calls.is_empty());
        assert_eq!(
            warnings,
            vec![format!(
                "A crapper run (process 777) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
                root.display(),
                root.display(),
                crapper_restore(&root).display()
            )]
        );
        assert!(!own_restore(&root).exists());
        let leftovers: Vec<String> = fs::read_dir(root.join("target"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(CSHARP_RESTORE))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    // MU-45: a dead crapper folder, or one with an empty pid.txt, does not stop the install,
    // and no byte of it changes.
    #[test]
    fn mu_45_csharp_install_ignores_a_dead_crapper_folder() {
        for pid in ["777", ""] {
            let tmp = tempdir().unwrap();
            let root = resolve(tmp.path());
            write(&root, "Demo.sln", "");
            let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
            let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
            let crapper = crapper_restore(&root);
            fs::create_dir_all(crapper.join("before")).unwrap();
            fs::write(crapper.join(PID_FILE), pid).unwrap();
            fs::write(crapper.join("before/keep.txt"), "keep\n").unwrap();
            let crapper_bytes = fs::read(crapper.join(PID_FILE)).unwrap();
            let mut adds = 0;
            let mut seen_pid = None;
            let warnings = cover_with_check(
                &root,
                &[board],
                &mut |command, _: &Path| {
                    if is_add(command) {
                        adds += 1;
                        append(&project, "<!-- coverlet.collector -->\n");
                        return 0;
                    }
                    if is_restore(command) {
                        return 0;
                    }
                    write_report(
                        &raw_of(command),
                        "one",
                        "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
                    );
                    0
                },
                &mut |pid| {
                    seen_pid = Some(pid);
                    false
                },
            );
            assert_eq!(warnings, vec![install_notice(&project)]);
            assert_eq!(adds, 1);
            assert_eq!(seen_pid, if pid.is_empty() { None } else { Some(777) });
            assert_eq!(fs::read(crapper.join(PID_FILE)).unwrap(), crapper_bytes);
            assert_eq!(
                fs::read_to_string(crapper.join("before/keep.txt")).unwrap(),
                "keep\n"
            );
        }
    }

    // MU-45: a crapper folder whose pid.txt names this process is dead, as the own folder is.
    // The process ID belongs to this run, so no crapper run holds the folder, and the install
    // goes on instead of deleting its claim and warning about a crapper run of its own ID.
    #[test]
    fn mu_45_csharp_install_ignores_a_crapper_folder_of_its_own_process() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let crapper = crapper_restore(&root);
        fs::create_dir_all(&crapper).unwrap();
        fs::write(crapper.join(PID_FILE), own_pid().to_string()).unwrap();
        let crapper_bytes = fs::read(crapper.join(PID_FILE)).unwrap();
        let mut adds = 0;
        let mut seen = Vec::new();
        let warnings = cover_with_check(
            &root,
            &[board],
            &mut |command, _: &Path| {
                if is_add(command) {
                    adds += 1;
                    append(&project, "<!-- coverlet.collector -->\n");
                }
                if is_test(command) {
                    write_report(
                        &raw_of(command),
                        "one",
                        "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
                    );
                }
                0
            },
            &mut |pid| {
                seen.push(pid);
                true
            },
        );
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(adds, 1);
        assert_eq!(seen, vec![own_pid()]);
        assert_eq!(fs::read(crapper.join(PID_FILE)).unwrap(), crapper_bytes);
    }

    // MU-45: the next run restores a folder that a killed run left: both copies, a half
    // written after/, the dead tmp and old folders, and its own pid folders are kept.
    #[test]
    fn mu_45_csharp_next_run_restores_a_left_snapshot() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let project = write(&root, "tests/T/T.csproj", "original");
        let lock = root.join("tests/T/packages.lock.json");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        write(&folder, "after/root/tests/T/T.csproj", "edited");
        write(
            &folder,
            "before/absent.txt",
            "root/tests/T/packages.lock.json",
        );
        write(&folder, "after/root/tests/T/packages.lock.json", "created");
        fs::write(&project, "edited").unwrap();
        fs::write(&lock, "created").unwrap();
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(
            messages,
            vec![
                format!(
                    "Restored {} from an interrupted C# coverage run.",
                    project.display()
                ),
                format!(
                    "Restored {} from an interrupted C# coverage run.",
                    lock.display()
                )
            ]
        );
        assert_eq!(fs::read_to_string(&project).unwrap(), "original");
        assert!(!lock.exists());
        assert!(!own_restore(&root).exists());

        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        write(&folder, "after.tmp/notes.txt", "half\n");
        fs::write(&project, "edited").unwrap();
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                project.display()
            )]
        );
        assert_eq!(fs::read_to_string(&project).unwrap(), "original");
        assert!(!own_restore(&root).exists());

        let dead_tmp = sibling_restore(&root, "tmp", 424242);
        let dead_old = sibling_restore(&root, "old", 424242);
        let bad = root
            .join("target")
            .join(format!("{CSHARP_RESTORE}.tmp-abc"));
        for dir in [&dead_tmp, &dead_old, &bad] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("note.txt"), "left\n").unwrap();
        }
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty());
        assert!(!dead_tmp.exists());
        assert!(!dead_old.exists());
        assert!(!bad.exists());

        let own = own_pid();
        let own_tmp = sibling_restore(&root, "tmp", own);
        let own_old = sibling_restore(&root, "old", own);
        for dir in [&own_tmp, &own_old] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("note.txt"), "own\n").unwrap();
        }
        let messages = recover_messages(&root, &mut |pid| pid == own);
        assert!(messages.is_empty());
        assert!(own_tmp.exists());
        assert!(own_old.exists());

        write(&root, "Demo.sln", "");
        let test = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let warnings = cover_with_check(
            &root,
            &[board],
            &mut |command, _: &Path| {
                if is_add(command) {
                    append(&test, "<!-- coverlet.collector -->\n");
                    return 0;
                }
                if is_restore(command) {
                    return 0;
                }
                write_report(
                    &raw_of(command),
                    "one",
                    "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
                );
                0
            },
            &mut |pid| pid == own,
        );
        assert_eq!(warnings, vec![install_notice(&test)]);
        let leftovers: Vec<String> = fs::read_dir(root.join("target"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(CSHARP_RESTORE))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    // MU-45: a file that the user changed after the killed run keeps its bytes, and the
    // folder gets the -kept- name that the warning names.
    #[test]
    fn mu_45_csharp_left_snapshot_keeps_a_file_the_user_changed() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let project = write(&root, "tests/T/T.csproj", "user");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        write(&folder, "after/root/tests/T/T.csproj", "edited");
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(fs::read_to_string(&project).unwrap(), "user");
        assert!(!own_restore(&root).exists());
        let kept = kept_folder(&root);
        assert_eq!(
            messages,
            vec![format!(
                "{} changed after an interrupted C# coverage run. It is not restored. Its bytes from before that run are in {}.",
                project.display(),
                kept.display()
            )]
        );
    }

    // MU-45: a half restored folder counts a file that equals its before copy as restored,
    // with no message, and restores the file that equals its after copy.
    #[test]
    fn mu_45_csharp_half_restored_files_count_as_restored() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let project = write(&root, "tests/T/T.csproj", "original");
        let props = write(&root, "Directory.Packages.props", "original");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        write(&folder, "after/root/tests/T/T.csproj", "edited");
        write(&folder, "before/root/Directory.Packages.props", "original");
        write(&folder, "after/root/Directory.Packages.props", "edited");
        fs::write(&props, "edited").unwrap();
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                props.display()
            )]
        );
        assert_eq!(fs::read_to_string(&project).unwrap(), "original");
        assert_eq!(fs::read_to_string(&props).unwrap(), "original");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: an empty pid.txt, a bad one, 0, -1, and none at all count as dead with no call
    // to the live check, and recovery restores the files and deletes the folder.
    #[test]
    fn mu_45_csharp_empty_pid_file_counts_as_dead() {
        for pid in [Some(""), Some("abc"), Some("0"), Some("-1"), None] {
            let tmp = tempdir().unwrap();
            let root = resolve(tmp.path());
            let project = write(&root, "tests/T/T.csproj", "edited");
            let folder = left_snapshot(&root, pid);
            write(&folder, "before/root/tests/T/T.csproj", "original");
            write(&folder, "after/root/tests/T/T.csproj", "edited");
            let mut calls = 0;
            let messages = recover_messages(&root, &mut |_| {
                calls += 1;
                true
            });
            assert_eq!(calls, 0, "pid {pid:?}");
            assert_eq!(
                messages,
                vec![format!(
                    "Restored {} from an interrupted C# coverage run.",
                    project.display()
                )]
            );
            assert_eq!(fs::read_to_string(&project).unwrap(), "original");
            assert!(!own_restore(&root).exists());
        }
    }

    // MU-45: a live run keeps its files and its folder, and recovery prints nothing.
    #[test]
    fn mu_45_csharp_recovery_skips_a_live_run() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let project = write(&root, "tests/T/T.csproj", "edited");
        let folder = left_snapshot(&root, Some("1"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        write(&folder, "after/root/tests/T/T.csproj", "edited");
        let mut seen = Vec::new();
        let messages = recover_messages(&root, &mut |pid| {
            seen.push(pid);
            true
        });
        assert!(messages.is_empty());
        assert_eq!(seen, vec![1]);
        assert_eq!(fs::read_to_string(&project).unwrap(), "edited");
        assert!(own_restore(&root).exists());
    }

    // MU-45: a left folder whose pid.txt names this process is dead, because this run has not
    // claimed it: recovery restores it instead of warning that this process is another run.
    #[test]
    fn mu_45_csharp_recovery_restores_a_left_snapshot_of_its_own_process() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let project = write(&root, "tests/T/T.csproj", "edited");
        let folder = left_snapshot(&root, Some(&own_pid().to_string()));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        write(&folder, "after/root/tests/T/T.csproj", "edited");
        let mut seen = Vec::new();
        let messages = recover_messages(&root, &mut |pid| {
            seen.push(pid);
            true
        });
        assert_eq!(seen, vec![own_pid()]);
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                project.display()
            )]
        );
        assert_eq!(fs::read_to_string(&project).unwrap(), "original");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a project file that exists but cannot be read stops the install, because the
    // snapshot would record it as absent and the guard would delete it. No add runs.
    #[test]
    fn mu_45_csharp_unreadable_snapshot_file_skips_without_deleting_it() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let lock = write(&root, "tests/Demo.Tests/packages.lock.json", "{\n}\n");
        fs::set_permissions(&lock, fs::Permissions::from_mode(0o000)).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let warnings = cover_with(&root, &[board], &mut |command, cwd| {
            calls.push((command.clone(), cwd.to_path_buf()));
            0
        });
        assert!(calls.is_empty(), "{calls:?}");
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with(&format!(
                "coverlet.collector could not be added: cannot read {}: ",
                lock.display()
            )),
            "{warnings:?}"
        );
        assert!(
            warnings[0].ends_with("C# coverage will score 0%."),
            "{warnings:?}"
        );
        assert!(lock.exists());
        assert!(!own_restore(&root).exists());
        fs::set_permissions(&lock, fs::Permissions::from_mode(0o644)).unwrap();
    }

    // MU-45: recovery never reads, restores, renames, or deletes the crapper folder or its
    // tmp and old folders.
    #[test]
    fn mu_45_csharp_recovery_never_touches_the_crapper_folder() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "tests/T/T.csproj", "original");
        let crapper = crapper_restore(&root);
        write(&crapper, "pid.txt", "999");
        write(&crapper, "before/tests/T/T.csproj", "original");
        write(&crapper, "after/tests/T/T.csproj", "edited");
        let crapper_tmp = root
            .join("target")
            .join(format!("{CRAPPER_RESTORE}.tmp-999"));
        let crapper_old = root
            .join("target")
            .join(format!("{CRAPPER_RESTORE}.old-999"));
        for dir in [&crapper_tmp, &crapper_old] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("note.txt"), "keep\n").unwrap();
        }
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty());
        for (path, expected) in [
            (crapper.join(PID_FILE), "999"),
            (crapper.join("before/tests/T/T.csproj"), "original"),
            (crapper.join("after/tests/T/T.csproj"), "edited"),
            (crapper_tmp.join("note.txt"), "keep\n"),
            (crapper_old.join("note.txt"), "keep\n"),
        ] {
            assert_eq!(fs::read_to_string(path).unwrap(), expected);
        }
    }

    // MU-45: the real check calls this process alive.
    #[test]
    fn mu_45_csharp_live_check_finds_this_process() {
        assert!(live_process(own_pid()));
    }

    // MU-45: an ended child that its parent has waited for is dead (EVIDENCE §44).
    #[test]
    fn mu_45_csharp_live_check_calls_an_ended_child_dead() {
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg("exit 0")
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        child.wait().unwrap();
        assert!(!live_process(pid));
    }

    // MU-45: EPERM means that the process exists (EVIDENCE §44).
    #[test]
    fn mu_45_csharp_live_check_counts_eperm_as_alive() {
        let result = unsafe { libc::kill(1, libc::c_int::default()) };
        let error = io::Error::last_os_error().raw_os_error();
        if result != -1 || error != Some(libc::EPERM) {
            eprintln!("skipping: PID 1 does not give EPERM here");
            return;
        }
        assert!(live_process(1));
    }

    // MU-45: every run recovers a left folder at its start, also a run with no coverage.
    #[test]
    fn mu_45_csharp_runs_recovery_at_the_start_of_every_run() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "app.py", "def run():\n    return 1\n");
        let props = write(&root, "Directory.Packages.props", "edited");
        let folder = left_snapshot(&root, Some(""));
        write(&folder, "before/root/Directory.Packages.props", "original");
        write(&folder, "after/root/Directory.Packages.props", "edited");
        let code = crate::cli::run(&[
            "--scan".to_string(),
            "--no-coverage".to_string(),
            "--root".to_string(),
            root.display().to_string(),
        ]);
        assert_eq!(code, 0);
        assert_eq!(fs::read_to_string(&props).unwrap(), "original");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: recovery restores only the three file names that the install copies, so a
    // project that ships a snapshot folder cannot make a run write or delete another file.
    #[test]
    fn mu_45_csharp_recovery_restores_only_the_snapshot_names() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let project = write(&root, "tests/T/T.csproj", "edited");
        let foreign = write(&root, "app.py", "user");
        let notes = write(&root, "notes.txt", "user");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        write(&folder, "after/root/tests/T/T.csproj", "edited");
        write(&folder, "before/root/app.py", "original");
        write(&folder, "after/root/app.py", "edited");
        write(&folder, "before/absent.txt", "root/notes.txt");
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                project.display()
            )]
        );
        assert_eq!(fs::read_to_string(&project).unwrap(), "original");
        assert_eq!(fs::read_to_string(&foreign).unwrap(), "user");
        assert_eq!(fs::read_to_string(&notes).unwrap(), "user");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a name that is absolute, holds a parent step, or names a file outside the
    // snapshot names restores no file and deletes no file.
    #[test]
    fn mu_45_csharp_recovery_refuses_a_name_outside_the_root() {
        let tmp = tempdir().unwrap();
        let root = resolve(&tmp.path().join("repo"));
        fs::create_dir_all(&root).unwrap();
        let outside = resolve(&tempdir().unwrap().keep());
        let victim = write(&outside, "victim.txt", "user");
        let central = write(&outside, "Directory.Packages.props", "user");
        let sibling = root.parent().unwrap().join("sibling.txt");
        fs::write(&sibling, "user").unwrap();
        let folder = left_snapshot(&root, Some("999"));
        let absent = format!(
            "{}\n{}\nroot/../sibling.txt",
            victim.display(),
            central.display()
        );
        write(&folder, "before/absent.txt", &absent);
        let rest = victim.strip_prefix("/").unwrap().display();
        write(&folder, &format!("before/above/{rest}"), "original");
        write(&folder, &format!("after/above/{rest}"), "edited");
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty(), "{messages:?}");
        assert_eq!(fs::read_to_string(&victim).unwrap(), "user");
        assert_eq!(fs::read_to_string(&central).unwrap(), "user");
        assert_eq!(fs::read_to_string(&sibling).unwrap(), "user");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a name below `above/` is accepted only for a central package file in a folder
    // above the root, so a snapshot folder that a project ships writes and deletes no file
    // in another folder, and makes no folder on the way.
    #[test]
    fn mu_45_csharp_recovery_refuses_a_props_above_a_foreign_folder() {
        let tmp = tempdir().unwrap();
        let root = resolve(&tmp.path().join("repo"));
        fs::create_dir_all(&root).unwrap();
        let outside = resolve(&tempdir().unwrap().keep());
        let central = write(&outside, "Directory.Packages.props", "user");
        let made = outside.join("made/on/the/way/Directory.Packages.props");
        let folder = left_snapshot(&root, Some("999"));
        for path in [&central, &made] {
            let rest = path.strip_prefix("/").unwrap();
            write(
                &folder,
                &format!(
                    "before/above/{}/Directory.Packages.props",
                    rest.parent().unwrap().display()
                ),
                "original",
            );
        }
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty(), "{messages:?}");
        assert_eq!(fs::read_to_string(&central).unwrap(), "user");
        assert!(!made.exists());
        assert!(!outside.join("made").exists());
        assert!(!own_restore(&root).exists());

        let folder = left_snapshot(&root, Some("999"));
        let rest = central.strip_prefix("/").unwrap();
        write(
            &folder,
            "before/absent.txt",
            &format!(
                "above/{}/Directory.Packages.props",
                rest.parent().unwrap().display()
            ),
        );
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty(), "{messages:?}");
        assert_eq!(fs::read_to_string(&central).unwrap(), "user");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: the install snapshots above the root only a file that exists, so an `above/`
    // name is restored only from an `after/` copy that the adds left. A folder with no
    // `after/` keeps the bytes of the file that the adds wrote and gets the kept name.
    #[test]
    fn mu_45_csharp_recovery_keeps_an_above_props_without_after() {
        let tmp = tempdir().unwrap();
        let dir = resolve(tmp.path());
        let holder = dir.join("holder");
        let root = holder.join("repo");
        fs::create_dir_all(&root).unwrap();
        let root = resolve(&root);
        let props = write(&holder, "Directory.Packages.props", "edited");
        let folder = left_snapshot(&root, Some("999"));
        let rest = props.strip_prefix("/").unwrap();
        write(
            &folder,
            &format!("before/above/{}", rest.display()),
            "original",
        );
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(fs::read_to_string(&props).unwrap(), "edited");
        assert!(!own_restore(&root).exists());
        let kept = kept_folder(&root);
        assert_eq!(
            messages,
            vec![format!(
                "{} changed after an interrupted C# coverage run. It is not restored. Its bytes from before that run are in {}.",
                props.display(),
                kept.display()
            )]
        );
    }

    // MU-45: the install records no absent file above the root, so a dead folder that names a
    // central package file in an ancestor folder where it does not exist leaves it absent.
    #[test]
    fn mu_45_csharp_recovery_creates_no_props_above_the_root() {
        let tmp = tempdir().unwrap();
        let dir = resolve(tmp.path());
        let holder = dir.join("holder");
        let root = holder.join("repo");
        fs::create_dir_all(&root).unwrap();
        let root = resolve(&root);
        let props = holder.join("Directory.Packages.props");
        let folder = left_snapshot(&root, Some("999"));
        let rest = props.strip_prefix("/").unwrap();
        write(
            &folder,
            &format!("before/above/{}", rest.display()),
            "original",
        );
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty(), "{messages:?}");
        assert!(!props.exists());
        assert!(!own_restore(&root).exists());
    }

    // MU-45: a line of the absent list changes no file above the root, because the install
    // never snapshots an absent file there and makes no folder on the way.
    #[test]
    fn mu_45_csharp_recovery_keeps_an_above_props_named_absent() {
        let tmp = tempdir().unwrap();
        let dir = resolve(tmp.path());
        let holder = dir.join("holder");
        let root = holder.join("repo");
        fs::create_dir_all(&root).unwrap();
        let root = resolve(&root);
        let props = write(&holder, "Directory.Packages.props", "user");
        let folder = left_snapshot(&root, Some("999"));
        let rest = props.strip_prefix("/").unwrap();
        write(
            &folder,
            "before/absent.txt",
            &format!("above/{}", rest.display()),
        );
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty(), "{messages:?}");
        assert_eq!(fs::read_to_string(&props).unwrap(), "user");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: an `above/` name counts only for the nearest central package file above the
    // root, so a dead folder that names a farther ancestor folder writes no file there.
    #[test]
    fn mu_45_csharp_recovery_ignores_a_props_above_a_far_folder() {
        let tmp = tempdir().unwrap();
        let dir = resolve(tmp.path());
        let holder = dir.join("holder");
        let root = holder.join("repo");
        fs::create_dir_all(&root).unwrap();
        let root = resolve(&root);
        let nearest = write(&holder, "Directory.Packages.props", "nearest");
        let far = dir.join("Directory.Packages.props");
        let folder = left_snapshot(&root, Some("999"));
        let rest = far.strip_prefix("/").unwrap();
        write(
            &folder,
            &format!("before/above/{}", rest.display()),
            "original",
        );
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty(), "{messages:?}");
        assert!(!far.exists());
        assert_eq!(fs::read_to_string(&nearest).unwrap(), "nearest");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: recovery refuses a destination below the root whose last part is a link, so a
    // project that ships a linked project file cannot make it write outside the root. The
    // refused file counts as left: the folder gets the kept name, and the message names the
    // file and the folder that holds its bytes from before the run.
    #[test]
    fn mu_45_csharp_recovery_refuses_a_symlinked_project_file() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let outside = resolve(&tempdir().unwrap().keep());
        let target = write(&outside, "Outside.csproj", "outside");
        fs::create_dir_all(root.join("tests/T")).unwrap();
        let link = root.join("tests/T/T.csproj");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(fs::read_to_string(&target).unwrap(), "outside");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(!own_restore(&root).exists());
        let kept = kept_folder(&root);
        assert_eq!(
            messages,
            vec![format!(
                "{} changed after an interrupted C# coverage run. It is not restored. Its bytes from before that run are in {}.",
                link.display(),
                kept.display()
            )]
        );
        assert_eq!(
            fs::read_to_string(kept.join("before/root/tests/T/T.csproj")).unwrap(),
            "original"
        );
    }

    // MU-45: recovery refuses a destination below the root whose folder on the way is a
    // link, so a name like `root/<link>/Directory.Packages.props` writes no file outside
    // the root. The refused file counts as left, with its before copy in the kept folder.
    #[test]
    fn mu_45_csharp_recovery_refuses_a_props_below_a_linked_folder() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let outside = resolve(&tempdir().unwrap().keep());
        let target = write(&outside, "Directory.Packages.props", "user");
        let link = root.join("link");
        std::os::unix::fs::symlink(&outside, &link).unwrap();
        let folder = left_snapshot(&root, Some("999"));
        write(
            &folder,
            "before/root/link/Directory.Packages.props",
            "original",
        );
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(fs::read_to_string(&target).unwrap(), "user");
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert!(!own_restore(&root).exists());
        let kept = kept_folder(&root);
        assert_eq!(
            messages,
            vec![format!(
                "{} changed after an interrupted C# coverage run. It is not restored. Its bytes from before that run are in {}.",
                link.join("Directory.Packages.props").display(),
                kept.display()
            )]
        );
        assert_eq!(
            fs::read_to_string(kept.join("before/root/link/Directory.Packages.props")).unwrap(),
            "original"
        );
    }

    // MU-45: recovery makes the folders below the root that are gone, so a project file
    // whose folder a user deleted comes back.
    #[test]
    fn mu_45_csharp_recovery_makes_the_folders_below_the_root() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        let project = root.join("tests/T/T.csproj");
        assert!(!project.exists());
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                project.display()
            )]
        );
        assert_eq!(fs::read_to_string(&project).unwrap(), "original");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: recovery does not follow a symbolic link in `before/`, so a hostile folder
    // cannot make it read or write through the link.
    #[test]
    fn mu_45_csharp_recovery_does_not_follow_a_symlink() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let outside = resolve(&tempdir().unwrap().keep());
        let secret = write(&outside, "Secret.csproj", "outside");
        let folder = left_snapshot(&root, Some("999"));
        fs::create_dir_all(folder.join("before/root")).unwrap();
        std::os::unix::fs::symlink(&outside, folder.join("before/root/link")).unwrap();
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty(), "{messages:?}");
        assert!(!root.join("link").exists());
        assert_eq!(fs::read_to_string(&secret).unwrap(), "outside");
        assert!(!own_restore(&root).exists());
    }

    // MU-45: another run recovers the same dead folder and deletes it in the middle of this
    // recovery. A copy that is gone is not a file that did not exist: the run leaves the
    // file, goes on with the next one, and names no kept folder that is gone.
    #[test]
    fn mu_45_csharp_recovery_goes_on_when_the_folder_is_deleted() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let first = write(&root, "a/A/ATests.csproj", "edited");
        let second = write(&root, "b/B/BTests.csproj", "user");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/a/A/ATests.csproj", "original");
        write(&folder, "after/root/a/A/ATests.csproj", "edited");
        write(&folder, "before/root/b/B/BTests.csproj", "original");
        write(&folder, "after/root/b/B/BTests.csproj", "edited");
        let mut messages = Vec::new();
        let gone = folder.clone();
        recover_with(&root, &mut dead, &mut |message| {
            messages.push(message.to_string());
            let _ = fs::remove_dir_all(&gone);
        });
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                first.display()
            )]
        );
        assert_eq!(fs::read_to_string(&first).unwrap(), "original");
        assert_eq!(fs::read_to_string(&second).unwrap(), "user");
        assert!(!folder.exists());
        let kept: Vec<String> = fs::read_dir(root.join("target"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(&format!("{CSHARP_RESTORE}-kept-")))
            .collect();
        assert!(kept.is_empty(), "{kept:?}");

        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let user_file = write(&root, "a/A/ATests.csproj", "user");
        let restored = write(&root, "b/B/BTests.csproj", "edited");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/a/A/ATests.csproj", "original");
        write(&folder, "after/root/a/A/ATests.csproj", "edited");
        write(&folder, "before/root/b/B/BTests.csproj", "original");
        write(&folder, "after/root/b/B/BTests.csproj", "edited");
        let mut messages = Vec::new();
        let gone = folder.clone();
        recover_with(&root, &mut dead, &mut |message| {
            messages.push(message.to_string());
            let _ = fs::remove_dir_all(&gone);
        });
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                restored.display()
            )]
        );
        assert_eq!(fs::read_to_string(&user_file).unwrap(), "user");
        assert_eq!(fs::read_to_string(&restored).unwrap(), "original");
        assert!(!folder.exists());
    }

    // MU-45: a copy of after/ that is gone is not a file that the run changed: recovery
    // leaves the file and goes on with the next one.
    #[test]
    fn mu_45_csharp_recovery_skips_a_file_whose_after_copy_is_gone() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let first = write(&root, "a/A/ATests.csproj", "edited");
        let second = write(&root, "b/B/BTests.csproj", "user");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/a/A/ATests.csproj", "original");
        write(&folder, "after/root/a/A/ATests.csproj", "edited");
        write(&folder, "before/root/b/B/BTests.csproj", "original");
        write(&folder, "after/root/b/B/BTests.csproj", "edited");
        let mut messages = Vec::new();
        let after = folder.join("after");
        recover_with(&root, &mut dead, &mut |message| {
            messages.push(message.to_string());
            let _ = fs::remove_dir_all(&after);
        });
        assert_eq!(
            messages,
            vec![format!(
                "Restored {} from an interrupted C# coverage run.",
                first.display()
            )]
        );
        assert_eq!(fs::read_to_string(&first).unwrap(), "original");
        assert_eq!(fs::read_to_string(&second).unwrap(), "user");
        assert!(!folder.exists());
    }

    // MU-45: the install copies the project files only after it owns the snapshot folder and
    // has read the crapper folder, so a run that restores during that time is not kept.
    #[test]
    fn mu_45_csharp_install_takes_the_before_copy_after_the_live_check() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read_to_string(&project).unwrap();
        fs::write(&project, format!("{original}<!-- other run -->\n")).unwrap();
        write(&root, "target/.crapper-csharp-restore/pid.txt", "424242");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut checked = Vec::new();
        let warnings = cover_with_check(
            &root,
            &[board],
            &mut |command, _: &Path| {
                if is_add(command) {
                    append(&project, "<!-- coverlet.collector -->\n");
                    return 0;
                }
                if is_restore(command) {
                    return 0;
                }
                write_report(
                    &raw_of(command),
                    "one",
                    "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
                );
                0
            },
            &mut |pid| {
                checked.push(pid);
                // The dead run restores the project files while this run waits for the folder.
                fs::write(&project, &original).unwrap();
                false
            },
        );
        assert_eq!(checked, vec![424242]);
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read_to_string(&project).unwrap(), original);
    }

    // MU-45: a run that recovers the folder during the install window deletes it, and the
    // install does not make it again without the pid.txt of its run.
    #[test]
    fn mu_45_csharp_install_does_not_recreate_a_deleted_snapshot_folder() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let folder = own_restore(&root);
        let mut seen = Vec::new();
        let warnings = cover_with(&root, &[board], &mut |command, _: &Path| {
            if is_add(command) {
                append(&project, "<!-- coverlet.collector -->\n");
                fs::remove_dir_all(&folder).unwrap();
                return 0;
            }
            if is_restore(command) {
                seen.push(folder.exists());
                return 0;
            }
            write_report(
                &raw_of(command),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(seen, vec![false]);
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(!folder.exists());
    }

    // MU-45: a copy never makes the snapshot folder again when another run deletes it during
    // the copy writes, so no run can take the new folder for a dead run's folder. It writes
    // nothing into the folder of another run either.
    #[test]
    fn mu_45_csharp_snapshot_copy_does_not_make_the_folder_again() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let restore = own_restore(&root);
        let first = Path::new("root/tests/T/T.csproj");
        let second = Path::new("root/tests/L/L.csproj");
        let third = Path::new("root/tests/M/MTests.csproj");
        let entries: [(&Path, Option<&[u8]>); 3] = [
            (first, Some(b"original")),
            (second, Some(b"original")),
            (third, Some(b"original")),
        ];
        let leftovers = || -> Vec<String> {
            fs::read_dir(root.join("target"))
                .unwrap()
                .flatten()
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .filter(|name| name.starts_with(CSHARP_RESTORE))
                .collect()
        };

        fs::create_dir_all(&restore).unwrap();
        fs::write(restore.join(PID_FILE), own_pid().to_string()).unwrap();
        let mut windows = 0;
        write_copies(&restore, "before", &entries, &mut || {
            windows += 1;
            if windows == 1 {
                fs::remove_dir_all(&restore).unwrap();
            }
        });
        assert_eq!(windows, 1);
        assert!(!restore.exists());
        assert!(leftovers().is_empty());

        fs::create_dir_all(&restore).unwrap();
        fs::write(restore.join(PID_FILE), own_pid().to_string()).unwrap();
        let mut windows = 0;
        write_copies(&restore, "before", &entries, &mut || {
            windows += 1;
            if windows == 3 {
                fs::remove_dir_all(&restore).unwrap();
            }
        });
        assert_eq!(windows, 3);
        assert!(!restore.exists());
        assert!(leftovers().is_empty());

        fs::create_dir_all(&restore).unwrap();
        fs::write(restore.join(PID_FILE), "999").unwrap();
        let mut windows = 0;
        write_copies(&restore, "before", &entries, &mut || windows += 1);
        assert_eq!(windows, 0);
        assert!(restore.join(PID_FILE).is_file());
        assert!(!restore.join("before").exists());
        assert!(!restore.join("before.tmp").exists());
    }

    // MU-45: a project in a folder named `above` below the root comes back at its own path,
    // and a central package file above the root comes back at its absolute path, because the
    // copies of the two name spaces sit below `root/` and `above/`.
    #[test]
    fn mu_45_csharp_recovery_restores_a_file_in_a_folder_named_above() {
        let tmp = tempdir().unwrap();
        let repo = resolve(tmp.path());
        let root = repo.join("src");
        fs::create_dir_all(&root).unwrap();
        let root = resolve(&root);
        let project = write(&root, "above/Tests/Tests.csproj", "edited");
        let below = write(&root, "Directory.Packages.props", "edited");
        let above = write(&repo, "Directory.Packages.props", "edited");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/above/Tests/Tests.csproj", "original");
        write(&folder, "after/root/above/Tests/Tests.csproj", "edited");
        write(&folder, "before/root/Directory.Packages.props", "original");
        write(&folder, "after/root/Directory.Packages.props", "edited");
        let rest = above.strip_prefix("/").unwrap().display();
        write(&folder, &format!("before/above/{rest}"), "original");
        write(&folder, &format!("after/above/{rest}"), "edited");
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(
            messages,
            vec![
                format!(
                    "Restored {} from an interrupted C# coverage run.",
                    above.display()
                ),
                format!(
                    "Restored {} from an interrupted C# coverage run.",
                    below.display()
                ),
                format!(
                    "Restored {} from an interrupted C# coverage run.",
                    project.display()
                ),
            ]
        );
        assert_eq!(fs::read_to_string(&project).unwrap(), "original");
        assert_eq!(fs::read_to_string(&below).unwrap(), "original");
        assert_eq!(fs::read_to_string(&above).unwrap(), "original");
        assert!(!own_restore(&root).exists());
    }

    /// A command that holds `megabytes` of touched memory for a while.
    fn holding(megabytes: u64) -> Command {
        Command::Shell(format!(
            "python3 -c \"import time; b = bytearray({megabytes} * 1024 * 1024); b[::4096] = b'x' * len(b[::4096]); time.sleep(30)\""
        ))
    }

    fn small() -> MemoryLimit {
        MemoryLimit::system(MemoryBudget::fixed(u64::MAX, 32 * 1024 * 1024))
    }

    // AC-44 case 10 (MU-46 rule 8): a command, a probe and an install that go over the budget stop
    // the plan with the memory error, and no later step runs.
    #[test]
    fn mu_46_a_probe_and_an_install_over_the_budget_stop_the_plan() {
        let dir = tempdir().unwrap();
        let marker = dir.path().join("later");
        let later = Step::Run {
            command: Command::Shell(format!("touch '{}'", marker.display())),
            failure: None,
        };
        let probe = Step::Branch {
            check: Check::Command(holding(200)),
            then: Vec::new(),
            otherwise: Vec::new(),
        };
        let command = run(holding(200));
        for step in [probe, command] {
            let steps = vec![step, later.clone()];
            assert_eq!(
                execute(&steps, dir.path(), small()),
                Err(CoverageStop::OverMemory)
            );
            assert!(!marker.exists(), "a step ran after the memory kill");
        }
        let required = [Step::Require {
            check: Check::Command(holding(200)),
            message: "never".to_owned(),
        }];
        assert_eq!(
            execute(&required, dir.path(), small()),
            Err(CoverageStop::OverMemory)
        );
        assert_eq!(
            run_reported(&holding(200), dir.path(), None, small()),
            Err(CoverageStop::OverMemory)
        );
    }

    fn refusing(_pgid: i32) -> std::io::Result<u64> {
        Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))
    }

    // MU-46 rule 15: a command whose group cannot be read stops the plan with the error, and no
    // later step runs. The stop is not the memory kill of rule 8.
    #[test]
    fn mu_46_a_language_command_that_cannot_be_read_stops_the_plan() {
        let dir = tempdir().unwrap();
        let marker = dir.path().join("later");
        let steps = vec![
            run(Command::Shell("sleep 30".to_owned())),
            run(Command::Shell(format!("touch '{}'", marker.display()))),
        ];
        let limit = MemoryLimit {
            budget: MemoryBudget::fixed(u64::MAX, u64::MAX),
            read: refusing,
        };
        assert_eq!(
            execute(&steps, dir.path(), limit),
            Err(CoverageStop::Unreadable("permission denied".to_owned()))
        );
        assert!(!marker.exists(), "a step ran after the stop");
    }

    // AC-44 case 10 (MU-46 rule 8): a memory kill in one module ends the run, so the next module
    // does not run, and a command that fails for another reason does not end it (MU-16).
    #[test]
    fn mu_46_a_memory_kill_ends_the_coverage_of_every_module() {
        fn hold(_: &Path) -> Vec<Step> {
            vec![
                run(holding(200)),
                run(Command::Shell("touch ran".to_owned())),
            ]
        }
        let dir = tempdir().unwrap();
        let modules = vec![dir.path().join("a"), dir.path().join("b")];
        for module in &modules {
            fs::create_dir(module).unwrap();
        }
        let result = cover_modules(dir.path(), modules.clone(), "none", hold, small());
        assert_eq!(result, Err(CoverageStop::OverMemory));
        assert!(modules.iter().all(|module| !module.join("ran").exists()));
        fn fail(module: &Path) -> Vec<Step> {
            vec![
                run(Command::Shell("exit 3".to_owned())),
                Step::Disk(Disk::Prepare(module.join("out/lcov.info"))),
            ]
        }
        assert_eq!(
            cover_modules(dir.path(), modules.clone(), "none", fail, small()),
            Ok(())
        );
        assert!(modules.iter().all(|module| module.join("out").is_dir()));
    }

    // AC-44 case 10 (MU-46 rule 8): the C# chain passes a memory kill of any of its commands on,
    // and the guard puts the project files back.
    #[test]
    fn mu_46_a_csharp_command_over_the_budget_stops_the_run() {
        let dir = tempdir().unwrap();
        write(dir.path(), "App.sln", "");
        let file = write(dir.path(), "src/Board.cs", "class Board { }\n");
        let mut calls = 0;
        let result = cover_csharp_with(
            dir.path(),
            &[file],
            &mut |_, _| {
                calls += 1;
                Err(CoverageStop::OverMemory)
            },
            &mut |_| {},
            &mut |_| false,
        );
        assert_eq!(result, Err(CoverageStop::OverMemory));
        assert_eq!(calls, 1, "the run stopped at the first command");
    }
}
