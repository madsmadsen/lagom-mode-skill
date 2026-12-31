// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of src/mutator/workers.py.
//!
//! Each worker is a directory under target/mutation-workers, or under
//! target/.csharp/mutation-workers for a C# file. Project files are linked in. The file under test
//! is a private copy, so workers can mutate it at the same time without touching the original
//! tree. The overlay is removed when the file's mutants finish.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::num::NonZeroUsize;
use std::os::unix::fs as unix_fs;
use std::panic::resume_unwind;
use std::path::{Path, PathBuf};
use std::str;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use regex::Regex;

use crate::discover::SKIP_DIRS;
use crate::engine::timeout_for;
use crate::fs_util::holds_extension;
use crate::memory::{self, MemoryBudget, MemoryPool, MemoryReader, MemoryShare};
use crate::model::{Site, Status};
use crate::narrow::{self, CheckResult, Surefire, TestCheck};
use crate::runner::{Command, CommandResult, CommandRunner};
use crate::sites::apply_site;

// Build output and the worker tree itself must not be shared. A link to `target` would point a
// worker at the directory that contains the worker.
const BLOOD_OUTPUTS: &[&str] = &[".blood", ".blood-cov"];

const SKIP_LINK: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".idea",
    ".venv",
    "venv",
    "target",
    "dist",
    "build",
    "out",
    "coverage",
    ".metrics",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".clj-kondo",
    ".gradle",
];

// Playwright writes its results and reports into these directories by default. A worker must not
// link them, or the workers share the output of the project. A project-specific output name is not
// listed here.
const OUTPUT_DIRS: &[&str] = &["test-results", "playwright-report"];

// The root MSBuild and NuGet files of a C# project. A C# worker leaves them to the root project
// files: it neither links nor copies them, so MSBuild and NuGet walk up to the originals (MU-44).
// The names match in any letter case.
const CSHARP_ROOT_FILES: &[&str] = &[
    "global.json",
    "Directory.Build.props",
    "Directory.Build.targets",
    "Directory.Packages.props",
    "NuGet.config",
];

// The build output folders that each C# project folder builds into (MU-44).
const CSHARP_OUTPUTS: &[&str] = &["bin", "obj"];

const CONFIGS: &[&str] = &[
    "deps.edn",
    "bb.edn",
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "settings.gradle",
    "go.mod",
    "go.sum",
    "package.json",
    "package-lock.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "tsconfig.json",
    "Cargo.toml",
    "Cargo.lock",
    "package.blood",
    "pyproject.toml",
    "pytest.ini",
    "setup.cfg",
    "setup.py",
    "conftest.py",
    "requirements.txt",
    "Pipfile",
    "poetry.lock",
];

const EXTENSIONS: &[&str] = &[".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs"];

/// A run that takes this share of its timeout is repeated (MU-21).
const NEAR_TIMEOUT: f64 = 0.9;

/// Node, and Vite in front of it, resolve a relative import from the real path of the module.
/// A symlinked test therefore loads the original source.
/// A lone '.' or '..' names the index file of a directory (MU-22, issue 29 of the original).
static SPECIFIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:from|import|require)\s*\(?\s*['"](\.[^'"]*)['"]"#)
        .expect("specifier pattern is valid")
});

static RUN_COUNTER: AtomicU64 = AtomicU64::new(0);

/// The two kinds of fast command: the user command of MU-39, or the matching-test guess of
/// MU-47.
#[derive(Clone, Copy, Debug)]
pub enum FastCommand<'a> {
    /// The command of `--fast-test-command` (MU-39).
    User(&'a Command),
    /// The guessed matching test of MU-47.
    Guess {
        command: &'a Command,
        check: TestCheck,
        surefire: Option<&'a Surefire>,
    },
}

struct Plan<'a> {
    root: &'a Path,
    relative: &'a str,
    text: &'a str,
    runner: &'a CommandRunner,
    command: &'a Command,
    fast: Option<FastCommand<'a>>,
    cwd: &'a Path,
    timeout: Duration,
    pool: &'a MemoryPool,
    file_key: &'a str,
}

/// The mutants of one file, shared by the worker threads of one run.
struct Shared<'a> {
    plan: Plan<'a>,
    queue: Mutex<VecDeque<&'a Site>>,
    results: Mutex<BTreeMap<String, Status>>,
    guess_kills: Mutex<usize>,
}

/// Deletes the run directory when dropped, also when a worker thread panics.
struct RunDir(PathBuf);

impl Drop for RunDir {
    fn drop(&mut self) {
        let _ = delete_tree(&self.0);
    }
}

fn processors() -> usize {
    thread::available_parallelism()
        .map(NonZeroUsize::get)
        .unwrap_or_default()
}

/// Half the cores, at least one. No run uses more workers than this.
fn worker_cap() -> usize {
    cap_for(processors())
}

fn cap_for(cores: usize) -> usize {
    (cores / 2).max(1)
}

/// The default of --max-workers (MU-46 rule 2).
const DEFAULT_WORKERS: usize = 3;

/// The smaller of the sites, half the cores, and --max-workers, which is 3 unless given.
pub fn worker_count(site_count: usize, requested: Option<usize>) -> usize {
    count_for(site_count, requested, worker_cap())
}

fn count_for(site_count: usize, requested: Option<usize>, cap: usize) -> usize {
    let limit = requested.unwrap_or(DEFAULT_WORKERS);
    site_count.min(cap).min(limit).max(1)
}

/// Whether a relative source path names a C# file.
fn is_csharp(relative: &str) -> bool {
    Path::new(relative).extension().and_then(OsStr::to_str) == Some("cs")
}

/// The parent folder of the run directories. A C# run uses `target/.csharp/mutation-workers`, so the
/// SDK project at the root leaves the worker tree out of its compile glob (D16, MU-44).
pub fn run_dir_parent(root: &Path, relative: &str) -> PathBuf {
    if is_csharp(relative) {
        root.join("target").join(".csharp").join("mutation-workers")
    } else {
        root.join("target").join("mutation-workers")
    }
}

/// Creates a fresh `run-<unique>` directory under `parent`.
pub fn new_run_dir(parent: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(parent)?;
    let directory = parent.join(format!("run-{}", unique_suffix()));
    fs::create_dir(&directory)?;
    Ok(directory)
}

fn unique_suffix() -> String {
    let counter = RUN_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}-{counter}", std::process::id())
}

/// Removes a tree. A link is removed itself and its target is never followed.
pub fn delete_tree(path: &Path) -> io::Result<()> {
    if path.is_symlink() {
        return fs::remove_file(path);
    }
    if !path.exists() {
        return Ok(());
    }
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            delete_tree(&entry?.path())?;
        }
        return fs::remove_dir(path);
    }
    fs::remove_file(path)
}

fn link_to(link: &Path, target: &Path) -> io::Result<()> {
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent)?;
    }
    unix_fs::symlink(target.canonicalize()?, link)
}

fn in_skip_list(name: &OsStr, extra: &[&str]) -> bool {
    SKIP_LINK
        .iter()
        .chain(BLOOD_OUTPUTS)
        .chain(extra)
        .any(|skipped| OsStr::new(skipped) == name)
}

fn copy_configs(worker: &Path, root: &Path, relative: &str) -> io::Result<()> {
    for name in CONFIGS {
        let source = root.join(name);
        if *name != relative && source.is_file() {
            fs::write(worker.join(name), fs::read(&source)?)?;
        }
    }
    Ok(())
}

fn link_children(worker_dir: &Path, real_dir: &Path, skip: &[&str]) -> io::Result<()> {
    if !real_dir.is_dir() {
        return Ok(());
    }
    for entry in fs::read_dir(real_dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let destination = worker_dir.join(&name);
        if in_skip_list(&name, skip) || destination.is_symlink() || destination.exists() {
            continue;
        }
        link_to(&destination, &entry.path())?;
    }
    Ok(())
}

fn expand_directory(link: &Path, real_dir: &Path) -> io::Result<()> {
    if !real_dir.is_dir() {
        return Ok(());
    }
    fs::remove_file(link)?;
    fs::create_dir(link)?;
    link_children(link, real_dir, &[])
}

fn prepare_dir(current: &Path, real: &Path) -> io::Result<()> {
    if current.is_symlink() {
        expand_directory(current, real)
    } else if !current.exists() {
        fs::create_dir_all(current)
    } else {
        Ok(())
    }
}

fn specifiers(text: &str) -> impl Iterator<Item = &str> {
    SPECIFIER
        .captures_iter(text)
        .filter_map(|captures| captures.get(1))
        .map(|group| group.as_str().split(['?', '#']).next().unwrap_or_default())
}

fn is_source(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str).is_some_and(|ext| {
        EXTENSIONS
            .iter()
            .any(|known| known.strip_prefix('.') == Some(ext))
    })
}

fn stem_of(base: &Path) -> PathBuf {
    if is_source(base) {
        base.with_extension("")
    } else {
        base.to_path_buf()
    }
}

fn with_suffix(stem: &Path, ext: &str) -> PathBuf {
    let mut name = stem.as_os_str().to_os_string();
    name.push(ext);
    PathBuf::from(name)
}

fn candidates(directory: &Path, specifier: &str) -> Vec<PathBuf> {
    let base = directory.join(specifier);
    let stem = stem_of(&base);
    let mut names = vec![base];
    names.extend(EXTENSIONS.iter().map(|ext| with_suffix(&stem, ext)));
    names.extend(
        EXTENSIONS
            .iter()
            .map(|ext| stem.join(format!("index{ext}"))),
    );
    names
}

/// Files that `importer` reaches through a relative import, as canonical paths under `root`.
fn imported_files(importer: &Path, root: &Path) -> BTreeSet<PathBuf> {
    let (Ok(text), Some(directory)) = (fs::read_to_string(importer), importer.parent()) else {
        return BTreeSet::new();
    };
    specifiers(&text)
        .flat_map(|specifier| candidates(directory, specifier))
        .filter_map(|candidate| candidate.canonicalize().ok())
        .filter(|path| path.starts_with(root) && path.is_file())
        .collect()
}

fn keep_dir(name: &OsStr) -> bool {
    !in_skip_list(name, &["node_modules"])
}

/// Files under `root` that `wanted` accepts. A directory is entered only when `keep` accepts it.
fn files_under(root: &Path, keep: fn(&OsStr) -> bool, wanted: fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                if keep(&entry.file_name()) {
                    pending.push(path);
                }
            } else if wanted(&path) {
                found.push(path);
            }
        }
    }
    found
}

fn source_files(root: &Path) -> Vec<PathBuf> {
    files_under(root, keep_dir, is_source)
}

/// The HTML walk skips the output directories of MU-28 too.
fn keep_html_dir(name: &OsStr) -> bool {
    keep_dir(name) && !OUTPUT_DIRS.iter().any(|dir| OsStr::new(dir) == name)
}

fn is_html(path: &Path) -> bool {
    path.extension().and_then(OsStr::to_str) == Some("html")
}

/// Relative posix paths of the HTML files of the project (MU-29).
fn html_files(root: &Path) -> BTreeSet<String> {
    files_under(root, keep_html_dir, is_html)
        .iter()
        .filter_map(|path| relative_posix(path, root).ok())
        .collect()
}

/// Maps every imported file to the set of modules that import it.
fn reverse_graph(root: &Path) -> io::Result<BTreeMap<PathBuf, BTreeSet<PathBuf>>> {
    let mut reverse: BTreeMap<PathBuf, BTreeSet<PathBuf>> = BTreeMap::new();
    for file in source_files(root) {
        let source = file.canonicalize()?;
        for imported in imported_files(&source, root) {
            reverse.entry(imported).or_default().insert(source.clone());
        }
    }
    Ok(reverse)
}

fn posix(path: &Path) -> String {
    path.to_string_lossy()
        .replace(std::path::MAIN_SEPARATOR, "/")
}

fn relative_posix(path: &Path, root: &Path) -> io::Result<String> {
    path.strip_prefix(root).map(posix).map_err(io::Error::other)
}

/// Modules that reach `relative` through a relative import, as posix paths under `root`.
///
/// Those modules have to be real files in the worker. A symlink would send Node back to the
/// original tree.
fn importers_of(root: &Path, relative: &str) -> io::Result<BTreeSet<String>> {
    let root = root.canonicalize()?;
    let target = root.join(relative).canonicalize()?;
    let reverse = reverse_graph(&root)?;
    let mut found: BTreeSet<PathBuf> = BTreeSet::new();
    let mut pending = vec![target.clone()];
    while let Some(current) = pending.pop() {
        for importer in reverse.get(&current).into_iter().flatten() {
            if *importer != target && found.insert(importer.clone()) {
                pending.push(importer.clone());
            }
        }
    }
    found
        .iter()
        .map(|path| relative_posix(path, &root))
        .collect()
}

fn copy_importer(worker: &Path, root: &Path, relative: &str) -> io::Result<()> {
    let mut real = root.to_path_buf();
    let mut current = worker.to_path_buf();
    let directories = Path::new(relative)
        .parent()
        .into_iter()
        .flat_map(Path::components);
    for segment in directories {
        real.push(segment);
        current.push(segment);
        prepare_dir(&current, &real)?;
    }
    let destination = worker.join(relative);
    if destination.is_symlink() {
        fs::remove_file(&destination)?;
    } else if destination.exists() {
        return Ok(());
    }
    fs::write(&destination, fs::read(root.join(relative))?)
}

/// Real directories along the source path. Every sibling is a link.
fn overlay(worker: &Path, root: &Path, relative: &str, original: &[u8]) -> io::Result<()> {
    let segments: Vec<&str> = relative.split('/').collect();
    for (depth, pair) in segments.windows(2).enumerate() {
        let rel_dir: PathBuf = segments[..=depth].iter().collect();
        link_children(&worker.join(&rel_dir), &root.join(&rel_dir), &[pair[1]])?;
    }
    let destination = worker.join(relative);
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(destination, original)
}

fn build_worker(
    worker: &Path,
    root: &Path,
    relative: &str,
    original: &[u8],
    copies: &BTreeSet<String>,
    cwd: &Path,
) -> io::Result<()> {
    fs::create_dir_all(worker)?;
    if is_blood(relative) {
        return build_blood_worker(worker, root, relative, original);
    }
    copy_configs(worker, root, relative)?;
    if is_csharp(relative) {
        return build_csharp_worker(worker, root, relative, original, cwd);
    }
    let first = relative.split('/').next().unwrap_or_default();
    link_children(worker, root, &[first])?;
    overlay(worker, root, relative, original)?;
    for copy in copies {
        copy_importer(worker, root, copy)?;
    }
    Ok(())
}

/// Whether `relative` names a Blood source file.
fn is_blood(relative: &str) -> bool {
    Path::new(relative).extension().and_then(OsStr::to_str) == Some("blood")
}

/// Builds a Blood worker with real copies of the package or workspace files, because `blood
/// test` refuses any symbolic link in a package. The `.blood`, `.blood-cov`, and `target`
/// folders stay out, as for every worker.
fn build_blood_worker(
    worker: &Path,
    root: &Path,
    relative: &str,
    original: &[u8],
) -> io::Result<()> {
    let source_root = blood_project_root(root, relative);
    let destination = blood_destination(worker, root, &source_root);
    copy_real_tree(&source_root, &destination)?;
    let source = worker.join(relative);
    if let Some(parent) = source.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(source, original)
}

/// The shallowest directory from the project root to the source that holds `package.blood` or
/// `workspace.blood`, or the project root when there is no marker.
fn blood_project_root(root: &Path, relative: &str) -> PathBuf {
    root.join(relative)
        .ancestors()
        .skip(1)
        .take_while(|dir| dir.starts_with(root))
        .filter(|dir| is_blood_project(dir))
        .last()
        .map_or_else(|| root.to_path_buf(), Path::to_path_buf)
}

fn is_blood_project(dir: &Path) -> bool {
    dir.join("package.blood").is_file() || dir.join("workspace.blood").is_file()
}

fn blood_destination(worker: &Path, root: &Path, source: &Path) -> PathBuf {
    source
        .strip_prefix(root)
        .map_or_else(|_| worker.to_path_buf(), |relative| worker.join(relative))
}

/// Copies each directory as a real directory and each regular file as a real file, skipping
/// the worker skip list (`target`, `.blood`, `.blood-cov`, `.git`, and the other build output).
fn copy_real_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        if !in_skip_list(&entry.file_name(), &[]) {
            copy_real_entry(&entry, to)?;
        }
    }
    Ok(())
}

/// Copies one directory entry into `to`. A symlink or a special file is left out.
fn copy_real_entry(entry: &fs::DirEntry, to: &Path) -> io::Result<()> {
    let kind = entry.file_type()?;
    let destination = to.join(entry.file_name());
    if kind.is_dir() {
        copy_real_tree(&entry.path(), &destination)?;
    } else if kind.is_file() {
        fs::copy(entry.path(), destination)?;
    }
    Ok(())
}

/// Whether `name` has this file extension, as in `has_extension(name, "csproj")`.
fn has_extension(name: &OsStr, extension: &str) -> bool {
    Path::new(name).extension().and_then(OsStr::to_str) == Some(extension)
}

/// Whether `name` is one of the root MSBuild and NuGet files, in any letter case (MU-44).
fn is_root_msbuild_name(name: &OsStr) -> bool {
    CSHARP_ROOT_FILES.iter().any(|known| {
        name.to_str()
            .is_some_and(|text| text.eq_ignore_ascii_case(known))
    })
}

/// Whether the search enters a directory: it skips SKIP_DIRS, `bin`, and `obj` (MU-44).
fn keep_project_dir(name: &OsStr) -> bool {
    !SKIP_DIRS
        .iter()
        .chain(CSHARP_OUTPUTS)
        .any(|known| OsStr::new(known) == name)
}

/// The folders at `root` and below that hold a `*.csproj` file, as posix paths relative to the root.
/// The empty path names the root. The search skips SKIP_DIRS, `bin`, and `obj` (MU-44).
fn project_folders(root: &Path) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(dir) = pending.pop() {
        let real = root.join(&dir);
        if holds_extension(&real, &["csproj"]) {
            found.insert(posix(&dir));
        }
        let Ok(entries) = fs::read_dir(&real) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            if keep_project_dir(&name) && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(dir.join(name));
            }
        }
    }
    found
}

/// Removes the links to the root MSBuild and NuGet files of a C# worker, so MSBuild and NuGet walk
/// up to the originals (MU-44).
fn remove_csharp_root_files(worker: &Path, root: &Path) -> io::Result<()> {
    for entry in fs::read_dir(root)? {
        let name = entry?.file_name();
        if is_root_msbuild_name(&name) {
            let link = worker.join(&name);
            if link.is_symlink() {
                fs::remove_file(&link)?;
            }
        }
    }
    Ok(())
}

/// Makes `relative` a real folder in the worker, with a real folder for each parent (MU-44).
fn make_real(worker: &Path, root: &Path, relative: &Path) -> io::Result<PathBuf> {
    let mut real = root.to_path_buf();
    let mut current = worker.to_path_buf();
    for segment in relative.components() {
        real.push(segment);
        current.push(segment);
        prepare_dir(&current, &real)?;
    }
    Ok(current)
}

/// The folder where the test command runs, as a posix path below the root, when it lies inside the
/// root. The empty path names the root (MU-44).
fn command_folder(root: &Path, cwd: &Path) -> Option<String> {
    let root = root.canonicalize().ok()?;
    let cwd = cwd.canonicalize().ok()?;
    cwd.strip_prefix(&root).ok().map(posix)
}

/// The folder of a posix file path, as a posix path. The empty path names the root.
fn parent_dir(relative: &str) -> String {
    Path::new(relative).parent().map(posix).unwrap_or_default()
}

/// Makes `relative` a real folder in the worker. A project folder gets an empty real `bin` and `obj`
/// (MU-44). The root and the folder of the test command drop their link to `TestResults`.
fn prepare_csharp_folder(
    worker: &Path,
    root: &Path,
    relative: &str,
    project: bool,
    solution: bool,
) -> io::Result<()> {
    let dir = make_real(worker, root, Path::new(relative))?;
    if project {
        for name in CSHARP_OUTPUTS {
            let path = dir.join(*name);
            if path.is_symlink() {
                fs::remove_file(&path)?;
            }
            fs::create_dir_all(&path)?;
        }
    }
    if solution {
        let results = dir.join("TestResults");
        if results.is_symlink() {
            fs::remove_file(&results)?;
        }
    }
    Ok(())
}

/// Whether a C# worker copies `name` from a real folder: the project files of a project folder, the
/// solution files of the root and of the test-command folder, and the MSBuild and NuGet files of a
/// folder below the root (MU-44).
fn copies_csharp_file(name: &OsStr, project: bool, solution: bool, nested: bool) -> bool {
    (project && has_extension(name, "csproj"))
        || (solution && (has_extension(name, "sln") || has_extension(name, "slnx")))
        || (nested && is_root_msbuild_name(name))
}

/// Copies the C# files of one real folder (MU-44).
fn copy_csharp_files(
    worker: &Path,
    root: &Path,
    relative: &str,
    project: bool,
    solution: bool,
) -> io::Result<()> {
    let nested = !relative.is_empty();
    for entry in fs::read_dir(root.join(relative))? {
        let entry = entry?;
        let name = entry.file_name();
        if !entry.file_type()?.is_file() {
            continue;
        }
        if copies_csharp_file(&name, project, solution, nested) {
            copy_importer(worker, root, &posix(&Path::new(relative).join(&name)))?;
        }
    }
    Ok(())
}

/// The real folders of a C# worker: each project folder, the test-command folder, the folder of the
/// mutated file, and each parent of those. The empty path names the root (MU-44).
fn csharp_folders(
    relative: &str,
    projects: &BTreeSet<String>,
    command: Option<&str>,
) -> BTreeSet<String> {
    let mut folders = projects.clone();
    if let Some(folder) = command {
        folders.insert(folder.to_string());
    }
    folders.insert(parent_dir(relative));
    for folder in folders.clone() {
        for ancestor in Path::new(&folder).ancestors() {
            folders.insert(posix(ancestor));
        }
    }
    folders
}

/// Builds a worker of a C# file (MU-44). The root and each folder that holds a `*.csproj` file are
/// real, and each project folder builds into its own `bin` and `obj`. The root MSBuild and NuGet
/// files stay out of the worker, so MSBuild and NuGet walk up to the originals.
fn build_csharp_worker(
    worker: &Path,
    root: &Path,
    relative: &str,
    original: &[u8],
    cwd: &Path,
) -> io::Result<()> {
    let first = relative.split('/').next().unwrap_or_default();
    let projects = project_folders(root);
    let command = command_folder(root, cwd);
    link_children(worker, root, &[first])?;
    remove_csharp_root_files(worker, root)?;
    overlay(worker, root, relative, original)?;
    for folder in csharp_folders(relative, &projects, command.as_deref()) {
        let project = projects.contains(&folder);
        let solution = folder.is_empty() || command.as_deref() == Some(folder.as_str());
        prepare_csharp_folder(worker, root, &folder, project, solution)?;
        copy_csharp_files(worker, root, &folder, project, solution)?;
    }
    Ok(())
}

/// The names of the JavaScript and TypeScript files that lie directly in `dir`. A link is not a
/// file here, so it is never copied (MU-30).
fn module_names(dir: &Path) -> io::Result<Vec<String>> {
    let mut names = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        let is_module = is_source(Path::new(&name)) && entry.file_type()?.is_file();
        if let Some(text) = name.to_str().filter(|_| is_module) {
            names.push(text.to_owned());
        }
    }
    Ok(names)
}

/// Files that `starts` reach through relative imports, transitively, as posix paths under `root`.
/// The starts are part of the result. A file is visited once, so an import cycle ends (MU-30).
fn import_closure(root: &Path, starts: &BTreeSet<String>) -> BTreeSet<String> {
    let Ok(root) = root.canonicalize() else {
        return starts.clone();
    };
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut pending: Vec<PathBuf> = starts
        .iter()
        .filter_map(|relative| root.join(relative).canonicalize().ok())
        .collect();
    while let Some(current) = pending.pop() {
        if seen.insert(current.clone()) {
            pending.extend(imported_files(&current, &root));
        }
    }
    seen.iter()
        .filter_map(|path| relative_posix(path, &root).ok())
        .collect()
}

/// The modules that import `relative`, the HTML files of the project, and the JavaScript and
/// TypeScript files that lie directly in its root, with every file that those reach through
/// relative imports, as posix paths. Each of them is a real file in a worker (MU-17, MU-29, MU-30).
/// The file under test is never in the set.
fn copied_files(root: &Path, relative: &str) -> io::Result<BTreeSet<String>> {
    let mut copies = importers_of(root, relative)?;
    copies.extend(html_files(root));
    let modules: BTreeSet<String> = module_names(root)?.into_iter().collect();
    copies.extend(import_closure(root, &modules));
    copies.remove(relative);
    Ok(copies)
}

/// The directory where the command runs, mapped into the worker. None unless that directory lies
/// inside the worker and is not the worker root. A directory outside the worker is the real
/// project.
fn inside_dir(worker: &Path, root: &Path, cwd: &Path) -> io::Result<Option<PathBuf>> {
    let inside = worker.canonicalize()?;
    let mapped = mapped_cwd(worker, root, cwd);
    Ok((mapped != inside && mapped.starts_with(&inside)).then_some(mapped))
}

/// Copies the JavaScript and TypeScript files that lie directly in the directory where the command
/// runs, and the files that those reach through relative imports, when that directory lies inside
/// the worker (MU-30). The file under test is not copied: the overlay has written it, and
/// `copy_importer` keeps a real file.
fn copy_command_modules(worker: &Path, root: &Path, cwd: &Path) -> io::Result<()> {
    if inside_dir(worker, root, cwd)?.is_none() {
        return Ok(());
    }
    let real = cwd.canonicalize()?;
    let dir = relative_posix(&real, &root.canonicalize()?)?;
    let modules: BTreeSet<String> = module_names(&real)?
        .iter()
        .map(|name| format!("{dir}/{name}"))
        .collect();
    import_closure(root, &modules)
        .iter()
        .try_for_each(|copy| copy_importer(worker, root, copy))
}

/// Builds `count` worker overlays under `base`, each holding a private copy of `relative`.
pub fn create_workers(
    base: &Path,
    root: &Path,
    relative: &str,
    original: &[u8],
    count: usize,
    cwd: &Path,
) -> io::Result<Vec<PathBuf>> {
    let copies = copied_files(root, relative)?;
    (0..count)
        .map(|index| -> io::Result<PathBuf> {
            let worker = base.join(format!("worker-{index}"));
            build_worker(&worker, root, relative, original, &copies, cwd)?;
            Ok(worker)
        })
        .collect()
}

/// Maps `cwd` from the project root into the worker. Outside the root, the worker is used.
pub fn mapped_cwd(worker: &Path, root: &Path, cwd: &Path) -> PathBuf {
    let Some(relative) = cwd
        .canonicalize()
        .ok()
        .zip(root.canonicalize().ok())
        .and_then(|(cwd, root)| cwd.strip_prefix(root).ok().map(Path::to_path_buf))
    else {
        return worker.to_path_buf();
    };
    let joined = worker.join(relative);
    joined.canonicalize().unwrap_or(joined)
}

/// Whether the mutant's run is near enough to its timeout that it must run again (MU-21).
/// A run that the memory limit killed is not run again (MU-25, MU-46).
pub fn needs_second_run(first: &CommandResult, timeout: Duration) -> bool {
    !first.memory_killed
        && (first.timed_out || first.seconds >= NEAR_TIMEOUT * timeout.as_secs_f64())
}

/// A timed-out or failing run kills the mutant. A passing run lets it survive. A run that the
/// memory limit killed lets it survive, whatever its code says (MU-46 rule 12).
pub fn outcome_of(result: &CommandResult) -> Status {
    if !result.memory_killed && (result.timed_out || result.code != 0) {
        Status::Killed
    } else {
        Status::Survived
    }
}

/// True when a guessed run of pytest or unittest exited with code 5: it collected or ran no
/// test. The full command decides the mutant then (MU-47 rule 4, R46).
fn no_test_exit(check: TestCheck, result: &CommandResult) -> bool {
    !result.timed_out
        && result.code == 5
        && matches!(check, TestCheck::Pytest | TestCheck::Unittest)
}

/// Runs the command in `cwd` with the slot `slot` of the pool. A run that gave way beside other
/// commands waits until another command ends and runs again (MU-46 rule 11). The time of the wait
/// is not part of the timeout.
fn run_until_it_stays(
    runner: &CommandRunner,
    command: &Command,
    cwd: &Path,
    timeout: Option<Duration>,
    share: MemoryShare<'_>,
) -> CommandResult {
    loop {
        let result = runner.run_limited(command, cwd, timeout, share);
        match result.gave_way {
            Some(seen) => share.wait_after(seen),
            None => return result,
        }
    }
}

/// Runs the command in `cwd`. A run near its timeout runs again with twice the timeout (MU-21).
/// Returns the final result and the timeout that the final run used.
fn run_checked(
    runner: &CommandRunner,
    command: &Command,
    cwd: &Path,
    limits: Limits,
    slot: usize,
) -> (CommandResult, Duration) {
    let share = limits.pool.share(slot);
    let first = run_until_it_stays(runner, command, cwd, Some(limits.timeout), share);
    if !needs_second_run(&first, limits.timeout) {
        return (first, limits.timeout);
    }
    let timeout = limits.timeout * 2;
    (
        run_until_it_stays(runner, command, cwd, Some(timeout), share),
        timeout,
    )
}

/// One mutant run and whether the guessed matching test killed it.
struct MutantRun {
    result: CommandResult,
    by_guess: bool,
}

/// Writes one mutant into the worker, runs the fast command and then the full command, and
/// restores the original text. MU-39 rule 3: a kill by the fast command ends the mutant, and a
/// pass hands it to the full command.
fn run_mutant(
    directory: &Path,
    plan: &Plan<'_>,
    mutated: &str,
    slot: usize,
) -> io::Result<MutantRun> {
    let destination = directory.join(plan.relative);
    fs::write(&destination, mutated)?;
    let cwd = mapped_cwd(directory, plan.root, plan.cwd);
    let limits = Limits {
        timeout: plan.timeout,
        pool: plan.pool,
    };
    let result = mutant_result(plan, &cwd, limits, slot);
    fs::write(&destination, plan.text)?;
    Ok(result)
}

/// The result of one mutant: the fast command first, and the full command only when the fast
/// command killed nothing. A memory kill of the user fast command ends the mutant too (MU-46
/// rule 12). A memory kill of the guessed command goes on to the full command (MU-47 rule 6).
fn mutant_result(plan: &Plan<'_>, cwd: &Path, limits: Limits, slot: usize) -> MutantRun {
    match plan.fast {
        Some(FastCommand::User(fast)) => {
            let (fast_result, _) = run_checked(plan.runner, fast, cwd, limits, slot);
            if fast_result.memory_killed || outcome_of(&fast_result) == Status::Killed {
                return MutantRun {
                    result: fast_result,
                    by_guess: false,
                };
            }
        }
        Some(FastCommand::Guess { command, check, .. }) => {
            let (fast_result, _) = run_checked(plan.runner, command, cwd, limits, slot);
            if outcome_of(&fast_result) == Status::Killed && !no_test_exit(check, &fast_result) {
                return MutantRun {
                    result: fast_result,
                    by_guess: true,
                };
            }
        }
        None => {}
    }
    let (result, _) = run_checked(plan.runner, plan.command, cwd, limits, slot);
    MutantRun {
        result,
        by_guess: false,
    }
}

fn execute(
    directory: &Path,
    site: &Site,
    plan: &Plan<'_>,
    slot: usize,
) -> io::Result<(Status, bool)> {
    if plan.text.get(site.start..site.end) != Some(site.original.as_str()) {
        eprintln!(
            "Skipped {}:{} {}; source bytes moved",
            plan.file_key,
            site.line,
            site.description()
        );
        return Ok((Status::Survived, false));
    }
    let mutated = apply_site(plan.text, site.start, site.end, &site.mutant);
    let run = run_mutant(directory, plan, &mutated, slot)?;
    let status = outcome_of(&run.result);
    let by_guess = matches!(status, Status::Killed)
        .then_some(run.by_guess)
        .unwrap_or_default();
    Ok((status, by_guess))
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn next_site<'a>(queue: &Mutex<VecDeque<&'a Site>>) -> Option<&'a Site> {
    lock(queue).pop_front()
}

fn report(file_key: &str, site: &Site) {
    eprintln!("{file_key}:{} {}", site.line, site.description());
}

fn drain(directory: &Path, shared: &Shared<'_>, slot: usize) {
    while shared.plan.pool.stopped().is_none()
        && let Some(site) = next_site(&shared.queue)
    {
        if shared.plan.runner.verbose {
            report(shared.plan.file_key, site);
        }
        let (status, by_guess) = execute(directory, site, &shared.plan, slot)
            .unwrap_or_else(|error| panic!("mutant {} failed: {error}", site.mutation_id));
        if by_guess {
            *lock(&shared.guess_kills) += 1;
        }
        lock(&shared.results).insert(site.mutation_id.clone(), status);
    }
}

fn or_fail<T>(result: io::Result<T>, what: &str) -> T {
    result.unwrap_or_else(|error| panic!("mutation workers: {what} failed: {error}"))
}

fn relative_key(root: &Path, source: &Path) -> io::Result<String> {
    relative_posix(&source.canonicalize()?, &root.canonicalize()?)
}

/// What ends a mutant's test run: its time and the memory pool that its process group shares with
/// the other running commands (MU-46).
#[derive(Clone, Copy, Debug)]
pub struct Limits<'a> {
    pub timeout: Duration,
    pub pool: &'a MemoryPool,
}

/// Where the mutant timeout comes from (MU-15, MU-38 rule 4).
#[derive(Clone, Copy, Debug)]
pub enum Baseline {
    /// MU-15: a root baseline measured the timeout. Each worker baseline gets that timeout and
    /// the second run of MU-21.
    Root(Duration),
    /// MU-38 rule 4: the sole worker baseline measured the timeout, as its time times the factor.
    Worker(f64),
}

/// The commands and limits of one file's mutants (MU-27, MU-39).
pub struct RunSpec<'a> {
    /// The full test command.
    pub command: &'a Command,
    /// The user fast test command of MU-39 or the guessed command of MU-47.
    pub fast: Option<FastCommand<'a>>,
    /// The directory where the commands run, mapped into each worker.
    pub cwd: &'a Path,
    pub baseline: Baseline,
    /// The budget of the run, shared by all running commands (MU-46).
    pub memory: MemoryBudget,
    /// Reads the memory of a process group.
    pub read_memory: MemoryReader,
}

/// Why `run_mutants` and the baselines ran no mutant.
#[derive(Debug)]
pub enum Halt {
    /// The unmutated command failed in a worker (MU-27).
    Failure(WorkerFailure),
    /// The memory of a group could not be read, which ends the run (MU-46 rule 15). The error text.
    Unreadable(String),
}

impl Halt {
    /// The failure of a worker, for tests. A halt for the memory read is not one.
    #[cfg(test)]
    fn failure(self) -> WorkerFailure {
        match self {
            Self::Failure(failure) => failure,
            Self::Unreadable(error) => panic!("the memory read failed: {error}"),
        }
    }
}

/// The unmutated command failed in a worker (MU-27).
#[derive(Debug)]
pub struct WorkerFailure {
    /// The lowest failing worker index.
    pub worker: usize,
    /// `exit code <c>`, `timed out after <s> seconds`, or `memory limit of <m> MiB`.
    pub reason: String,
    /// The full output of the failing run.
    pub output: String,
    /// The command that failed, as the message shows it (MU-39 rule 1).
    pub command: String,
    /// True only when more than one worker ran and worker 0 passes when run alone after the failure.
    pub passes_alone: bool,
    /// The run was killed because its own memory was over the budget (MU-46 rule 5).
    pub memory_killed: bool,
}

/// Whether a run fails the baseline: it timed out, was killed for memory, or exited non-zero.
fn failed(result: &CommandResult) -> bool {
    result.timed_out || result.memory_killed || result.code != 0
}

/// The reason for a failed run. A timeout wins over a memory kill, which wins over the exit code.
fn reason_of(result: &CommandResult, timeout: Duration, limits: Limits) -> String {
    if result.timed_out {
        format!("timed out after {} seconds", timeout.as_secs())
    } else if result.memory_killed {
        memory::limit_reason(limits.pool.budget())
    } else {
        format!("exit code {}", result.code)
    }
}

/// Runs the unmutated command in every worker at the same time, one thread per worker.
fn run_all(
    directories: &[PathBuf],
    root: &Path,
    cwd: &Path,
    runner: &CommandRunner,
    command: &Command,
    limits: Limits,
) -> Vec<(CommandResult, Duration)> {
    thread::scope(|scope| {
        let handles: Vec<_> = directories
            .iter()
            .enumerate()
            .map(|(slot, directory)| {
                let worker_cwd = mapped_cwd(directory, root, cwd);
                scope.spawn(move || run_checked(runner, command, &worker_cwd, limits, slot))
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    })
}

/// Whether worker 0 passes when it runs alone after a failure. False when only one worker ran.
fn passes_alone(
    directories: &[PathBuf],
    root: &Path,
    cwd: &Path,
    runner: &CommandRunner,
    command: &Command,
    limits: Limits,
) -> bool {
    match directories {
        [first, _, ..] => {
            let worker_cwd = mapped_cwd(first, root, cwd);
            let (result, _) = run_checked(runner, command, &worker_cwd, limits, 0);
            !failed(&result)
        }
        _ => false,
    }
}

/// Runs the unmutated command in each worker at the same time (MU-27, AC-21). Returns the failure
/// of the lowest failing worker, or None when every worker passes.
pub fn check_workers(
    directories: &[PathBuf],
    root: &Path,
    cwd: &Path,
    runner: &CommandRunner,
    commands: &[&Command],
    limits: Limits,
) -> Option<Halt> {
    commands
        .iter()
        .find_map(|command| check_command(directories, root, cwd, runner, command, limits))
}

/// Runs one unmutated command in every worker at the same time.
fn check_command(
    directories: &[PathBuf],
    root: &Path,
    cwd: &Path,
    runner: &CommandRunner,
    command: &Command,
    limits: Limits,
) -> Option<Halt> {
    let runs = run_all(directories, root, cwd, runner, command, limits);
    // The children of the other workers died by signal 9, so a stop wins over their results.
    if let Some(error) = limits.pool.stopped() {
        return Some(Halt::Unreadable(error));
    }
    let (worker, (result, timeout)) = runs
        .iter()
        .enumerate()
        .find(|(_, (result, _))| failed(result))?;
    Some(Halt::Failure(WorkerFailure {
        worker,
        reason: reason_of(result, *timeout, limits),
        output: result.output.clone(),
        command: crate::runner::display_command(command),
        passes_alone: !result.memory_killed
            && passes_alone(directories, root, cwd, runner, command, limits),
        memory_killed: result.memory_killed,
    }))
}

/// The baseline of a run with one worker (MU-38 rule 3). Each command runs once in the worker, in
/// order, with no timeout, with the memory limit of MU-25, and without the second run of MU-21.
/// Returns the seconds of the full command, or the failure of the first command that fails.
fn sole_baseline(
    directory: &Path,
    root: &Path,
    cwd: &Path,
    runner: &CommandRunner,
    commands: &[&Command],
    pool: &MemoryPool,
) -> Result<f64, Halt> {
    let worker_cwd = mapped_cwd(directory, root, cwd);
    let limits = Limits {
        timeout: Duration::ZERO,
        pool,
    };
    let mut full_seconds = None;
    for command in commands {
        let result = runner.run_limited(command, &worker_cwd, None, pool.share(0));
        if let Some(error) = result.unreadable {
            return Err(Halt::Unreadable(error));
        }
        if failed(&result) {
            return Err(Halt::Failure(WorkerFailure {
                worker: 0,
                reason: reason_of(&result, limits.timeout, limits),
                output: result.output.clone(),
                command: crate::runner::display_command(command),
                passes_alone: false,
                memory_killed: result.memory_killed,
            }));
        }
        full_seconds.get_or_insert(result.seconds);
    }
    Ok(full_seconds.unwrap_or_default())
}

/// Removes the output links of MU-28 from the worker root and from the directory where the command
/// runs. Only links are removed, and the target of a link is never touched. The command directory
/// counts only when it lies inside the worker. A directory outside the worker is the real project.
fn drop_output_links(worker: &Path, root: &Path, cwd: &Path) -> io::Result<()> {
    let mut dirs = vec![worker.to_path_buf()];
    dirs.extend(inside_dir(worker, root, cwd)?);
    for dir in &dirs {
        for name in OUTPUT_DIRS {
            let link = dir.join(name);
            if link.is_symlink() {
                fs::remove_file(link)?;
            }
        }
    }
    Ok(())
}

/// The result of one file's mutants: a halt and the mutants the guess killed (MU-47).
#[derive(Debug, Default)]
pub struct RunOutcome {
    pub halt: Option<Halt>,
    pub guess_killed: usize,
}

/// Mutates `sites` in parallel overlays of `root`. The source stays put. First the unmutated
/// command runs in every worker, or in the sole worker (MU-27, MU-38). If one of those runs
/// fails, no mutant runs and the failure is returned.
/// Before that, each worker drops its output links (MU-28) and copies the JavaScript and
/// TypeScript files of the command directory (MU-30).
#[allow(clippy::too_many_arguments)]
pub fn run_mutants(
    root: &Path,
    source: &Path,
    original: &[u8],
    sites: &[Site],
    count: usize,
    runner: &CommandRunner,
    spec: &RunSpec<'_>,
    file_key: &str,
    outcomes: &mut BTreeMap<String, Status>,
) -> Option<Halt> {
    run_mutants_counted(
        root, source, original, sites, count, runner, spec, file_key, outcomes,
    )
    .halt
}

/// Runs the mutants of one file and keeps the MU-47 count of mutants that the guess killed.
#[allow(clippy::too_many_arguments)]
pub fn run_mutants_counted(
    root: &Path,
    source: &Path,
    original: &[u8],
    sites: &[Site],
    count: usize,
    runner: &CommandRunner,
    spec: &RunSpec<'_>,
    file_key: &str,
    outcomes: &mut BTreeMap<String, Status>,
) -> RunOutcome {
    if sites.is_empty() {
        return RunOutcome::default();
    }
    let text =
        str::from_utf8(original).unwrap_or_else(|error| panic!("{file_key} is not UTF-8: {error}"));
    let relative = or_fail(relative_key(root, source), "source path");
    let pool = MemoryPool::new(spec.memory.budget, count, spec.read_memory);
    let setup = match setup_run(root, &relative, original, count, runner, spec, &pool) {
        Ok(setup) => setup,
        Err(halt) => {
            return RunOutcome {
                halt: Some(halt),
                guess_killed: 0,
            };
        }
    };
    let shared = Shared {
        plan: Plan {
            root,
            relative: &relative,
            text,
            runner,
            command: spec.command,
            fast: setup.fast,
            cwd: spec.cwd,
            timeout: setup.timeout,
            pool: &pool,
            file_key,
        },
        queue: Mutex::new(sites.iter().collect()),
        results: Mutex::new(BTreeMap::new()),
        guess_kills: Mutex::new(0),
    };
    thread::scope(|scope| {
        for (slot, directory) in setup.directories.iter().enumerate() {
            let shared = &shared;
            scope.spawn(move || drain(directory, shared, slot));
        }
    });
    let guess_killed = shared
        .guess_kills
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let results = shared
        .results
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner);
    let halt = collect_results(&pool, results, outcomes);
    RunOutcome { halt, guess_killed }
}

/// The run folder, worker folders, fast command and timeout of a file.
struct Setup<'a> {
    _run: RunDir,
    directories: Vec<PathBuf>,
    fast: Option<FastCommand<'a>>,
    timeout: Duration,
}

impl Setup<'_> {
    /// Prints the notice of a dropped guess before any mutant runs.
    fn drop_guess(&self, reason: &str) {
        eprintln!("Matching test dropped: {reason}");
    }
}

/// Creates the run folders and proves the guess or runs the baseline before any mutant.
fn setup_run<'a>(
    root: &Path,
    relative: &str,
    original: &[u8],
    count: usize,
    runner: &CommandRunner,
    spec: &RunSpec<'a>,
    pool: &MemoryPool,
) -> Result<Setup<'a>, Halt> {
    let run = RunDir(or_fail(
        new_run_dir(&run_dir_parent(root, relative)),
        "run directory",
    ));
    let directories = or_fail(
        prepare_workers(root, &run, relative, original, count, spec.cwd),
        "worker overlays",
    );
    let mut setup = Setup {
        _run: run,
        directories,
        fast: spec.fast,
        timeout: Duration::ZERO,
    };
    setup.timeout = match spec.fast {
        Some(FastCommand::Guess {
            command,
            check,
            surefire,
        }) => setup_guess(
            &mut setup, root, relative, original, count, runner, spec, pool, command, check,
            surefire,
        )?,
        _ => baseline_timeout(&setup.directories, root, runner, spec, pool)?,
    };
    Ok(setup)
}

/// Proves a guess and sets the timeout; a failed full proof starts new folders.
#[allow(clippy::too_many_arguments)]
fn setup_guess<'a>(
    setup: &mut Setup<'a>,
    root: &Path,
    relative: &str,
    original: &[u8],
    count: usize,
    runner: &CommandRunner,
    spec: &RunSpec<'a>,
    pool: &MemoryPool,
    command: &Command,
    check: TestCheck,
    surefire: Option<&Surefire>,
) -> Result<Duration, Halt> {
    if let Some(timeout) = collection_guess(setup, root, runner, spec, pool, command, check)? {
        return Ok(timeout);
    }
    let proofs = prove_guess(
        &setup.directories,
        root,
        runner,
        spec,
        pool,
        command,
        check,
        surefire,
    )?;
    if let Some(proof) = proofs.iter().find(|proof| proof.full_failed) {
        setup.drop_guess("the full command failed after the guess");
        setup._run = RunDir(or_fail(
            new_run_dir(&run_dir_parent(root, relative)),
            "run directory",
        ));
        setup.directories = or_fail(
            prepare_workers(root, &setup._run, relative, original, count, spec.cwd),
            "worker overlays",
        );
        setup.fast = None;
        return second_baseline(
            &setup.directories,
            root,
            runner,
            spec,
            pool,
            proof.guess_seconds,
        );
    }
    if let Some(reason) = proofs.iter().find_map(|proof| proof.drop.clone()) {
        setup.drop_guess(&reason);
        setup.fast = None;
    }
    Ok(match spec.baseline {
        Baseline::Root(timeout) => timeout,
        Baseline::Worker(factor) => {
            timeout_for_sum(proofs[0].guess_seconds, proofs[0].full_seconds, factor)
        }
    })
}

/// Runs the pytest collection check before the proof. It returns the mutant timeout when the
/// check dropped the guess.
#[allow(clippy::too_many_arguments)]
fn collection_guess(
    setup: &mut Setup<'_>,
    root: &Path,
    runner: &CommandRunner,
    spec: &RunSpec<'_>,
    pool: &MemoryPool,
    command: &Command,
    check: TestCheck,
) -> Result<Option<Duration>, Halt> {
    if !matches!(check, TestCheck::Pytest) {
        return Ok(None);
    }
    let timeout = match spec.baseline {
        Baseline::Root(timeout) => Some(timeout),
        Baseline::Worker(_) => None,
    };
    let worker = mapped_cwd(&setup.directories[0], root, spec.cwd);
    let Some(reason) = collection_drop(&worker, runner, spec.command, command, timeout, pool)?
    else {
        return Ok(None);
    };
    setup.drop_guess(&reason);
    setup.fast = None;
    Ok(Some(baseline_timeout(
        &setup.directories,
        root,
        runner,
        spec,
        pool,
    )?))
}

/// Runs the pytest collection check of MU-47 in the first worker folder, once for the file. It
/// drops the guess when a command fails, or when the guessed list holds a test that the full
/// list leaves out.
fn collection_drop(
    cwd: &Path,
    runner: &CommandRunner,
    command: &Command,
    guess: &Command,
    timeout: Option<Duration>,
    pool: &MemoryPool,
) -> Result<Option<String>, Halt> {
    let full = proof_guess(
        runner,
        &narrow::collect_command(command),
        cwd,
        timeout,
        pool,
        0,
    )?;
    if failed(&full) {
        return Ok(Some(
            "the full command failed the collection check".to_owned(),
        ));
    }
    let guessed = proof_guess(
        runner,
        &narrow::collect_command(guess),
        cwd,
        timeout,
        pool,
        0,
    )?;
    if failed(&guessed) {
        return Ok(Some(
            "the guessed command failed the collection check".to_owned(),
        ));
    }
    Ok(narrow::collection_problem(&full.output, &guessed.output))
}

/// Creates the worker folders of `run` and prepares each one for the mutants.
fn prepare_workers(
    root: &Path,
    run: &RunDir,
    relative: &str,
    original: &[u8],
    count: usize,
    cwd: &Path,
) -> io::Result<Vec<PathBuf>> {
    let directories = create_workers(&run.0, root, relative, original, count, cwd)?;
    for directory in &directories {
        drop_output_links(directory, root, cwd)?;
        copy_command_modules(directory, root, cwd)?;
    }
    Ok(directories)
}

/// What the proof runs of one worker found (MU-47 rule 3).
struct Proof {
    drop: Option<String>,
    full_failed: bool,
    guess_seconds: f64,
    full_seconds: f64,
}

/// Runs the four proof commands of MU-47 rule 3 in every worker at the same time.
#[allow(clippy::too_many_arguments)]
fn prove_guess(
    directories: &[PathBuf],
    root: &Path,
    runner: &CommandRunner,
    spec: &RunSpec<'_>,
    pool: &MemoryPool,
    guess: &Command,
    check: TestCheck,
    surefire: Option<&Surefire>,
) -> Result<Vec<Proof>, Halt> {
    let timeout = match spec.baseline {
        Baseline::Root(timeout) => Some(timeout),
        Baseline::Worker(_) => None,
    };
    let worker_dirs: Vec<PathBuf> = directories
        .iter()
        .map(|directory| mapped_cwd(directory, root, spec.cwd))
        .collect();
    let proofs = thread::scope(|scope| {
        let handles: Vec<_> = worker_dirs
            .iter()
            .enumerate()
            .map(|(slot, worker_dir)| {
                scope.spawn(move || {
                    prove_worker(
                        worker_dir,
                        runner,
                        spec.command,
                        guess,
                        check,
                        surefire,
                        timeout,
                        pool,
                        slot,
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|handle| handle.join().unwrap_or_else(|panic| resume_unwind(panic)))
            .collect::<Vec<_>>()
    });
    let mut found = Vec::new();
    for proof in proofs {
        found.push(proof?);
    }
    if let Some(error) = pool.stopped() {
        return Err(Halt::Unreadable(error));
    }
    Ok(found)
}

/// One guessed proof run of MU-47 rule 3, with the Surefire cases of a Java guess.
struct GuessedRun {
    result: CommandResult,
    drop: Option<String>,
    cases: Option<BTreeSet<TestCase>>,
}

/// Runs the proof commands of one worker in order: guess, guess, full, guess.
#[allow(clippy::too_many_arguments)]
fn prove_worker(
    cwd: &Path,
    runner: &CommandRunner,
    command: &Command,
    guess: &Command,
    check: TestCheck,
    surefire: Option<&Surefire>,
    timeout: Option<Duration>,
    pool: &MemoryPool,
    slot: usize,
) -> Result<Proof, Halt> {
    let (guess_seconds, mut drop, guesses) =
        first_two_guesses(runner, guess, cwd, timeout, pool, slot, check, surefire)?;
    let (full, full_cases) =
        proof_full_checked(runner, command, cwd, timeout, pool, slot, surefire)?;
    let full_seconds = full.seconds;
    if failed(&full) {
        return Ok(Proof {
            drop: None,
            full_failed: true,
            guess_seconds,
            full_seconds,
        });
    }
    let (compare, full_set) = if drop.is_none() {
        full_drop(full_cases, &guesses)
    } else {
        (None, None)
    };
    if compare.is_some() {
        drop = compare;
    }
    if drop.is_none() {
        let third = proof_guess_checked(runner, guess, cwd, timeout, pool, slot, check, surefire)?;
        drop = third.drop;
        if let (None, Some(full), Some(guessed)) = (&drop, &full_set, &third.cases) {
            drop = missing_case(guessed, full);
        }
    }
    Ok(Proof {
        drop,
        full_failed: false,
        guess_seconds,
        full_seconds,
    })
}

/// Runs the first guessed proof run and, when it passes, the second.
#[allow(clippy::too_many_arguments)]
fn first_two_guesses(
    runner: &CommandRunner,
    guess: &Command,
    cwd: &Path,
    timeout: Option<Duration>,
    pool: &MemoryPool,
    slot: usize,
    check: TestCheck,
    surefire: Option<&Surefire>,
) -> Result<(f64, Option<String>, Vec<BTreeSet<TestCase>>), Halt> {
    let first = proof_guess_checked(runner, guess, cwd, timeout, pool, slot, check, surefire)?;
    let seconds = first.result.seconds;
    let mut drop = first.drop;
    let mut guesses: Vec<BTreeSet<TestCase>> = first.cases.into_iter().collect();
    if drop.is_none() {
        let second = proof_guess_checked(runner, guess, cwd, timeout, pool, slot, check, surefire)?;
        drop = second.drop;
        guesses.extend(second.cases);
    }
    Ok((seconds, drop, guesses))
}

/// The full Surefire cases and the drop when a guessed case is missing.
fn full_drop(
    full_cases: FullCases,
    guesses: &[BTreeSet<TestCase>],
) -> (Option<String>, Option<BTreeSet<TestCase>>) {
    match full_cases {
        Some(Ok(cases)) => {
            let drop = guesses.iter().find_map(|g| missing_case(g, &cases));
            (drop, Some(cases))
        }
        Some(Err(reason)) => (Some(reason), None),
        None => (None, None),
    }
}

/// One checked guessed proof run, including the Surefire reports of a Java guess.
#[allow(clippy::too_many_arguments)]
fn proof_guess_checked(
    runner: &CommandRunner,
    guess: &Command,
    cwd: &Path,
    timeout: Option<Duration>,
    pool: &MemoryPool,
    slot: usize,
    check: TestCheck,
    surefire: Option<&Surefire>,
) -> Result<GuessedRun, Halt> {
    let delete_problem = surefire.and_then(|surefire| {
        delete_surefire_reports(cwd, surefire)
            .err()
            .map(|_| "the Surefire reports of the matching class could not be deleted".to_owned())
    });
    let result = proof_guess(runner, guess, cwd, timeout, pool, slot)?;
    if let Some(surefire) = surefire {
        if let Some(reason) = delete_problem.or_else(|| result_problem(&result, pool.budget())) {
            return Ok(GuessedRun {
                result,
                drop: Some(reason),
                cases: None,
            });
        }
        return Ok(match read_surefire_cases(cwd, surefire) {
            Ok(cases) if cases.is_empty() => GuessedRun {
                result,
                drop: Some("the guessed command ran no test".to_owned()),
                cases: None,
            },
            Ok(cases) => GuessedRun {
                result,
                drop: None,
                cases: Some(cases),
            },
            Err(reason) => GuessedRun {
                result,
                drop: Some(reason),
                cases: None,
            },
        });
    }
    let drop = delete_problem.or_else(|| guess_problem(&result, check, pool.budget()));
    Ok(GuessedRun {
        result,
        drop,
        cases: None,
    })
}

/// The Surefire cases of a full proof run, or why they could not be read.
type FullCases = Option<Result<BTreeSet<TestCase>, String>>;

/// One checked full proof run, with the Surefire cases of a Java guess.
fn proof_full_checked(
    runner: &CommandRunner,
    command: &Command,
    cwd: &Path,
    timeout: Option<Duration>,
    pool: &MemoryPool,
    slot: usize,
    surefire: Option<&Surefire>,
) -> Result<(CommandResult, FullCases), Halt> {
    let delete_problem = surefire.and_then(|surefire| {
        delete_surefire_reports(cwd, surefire)
            .err()
            .map(|_| "the Surefire reports of the matching class could not be deleted".to_owned())
    });
    let full = proof_full(runner, command, cwd, timeout, pool, slot)?;
    if failed(&full) {
        return Ok((full, None));
    }
    let Some(surefire) = surefire else {
        return Ok((full, None));
    };
    if let Some(reason) = delete_problem {
        return Ok((full, Some(Err(reason))));
    }
    Ok((full, Some(read_surefire_cases(cwd, surefire))))
}

/// Why the guessed cases are not all in the full cases.
fn missing_case(guessed: &BTreeSet<TestCase>, full: &BTreeSet<TestCase>) -> Option<String> {
    guessed
        .iter()
        .any(|case| !full.contains(case))
        .then(|| "the guessed command runs a test that the full command leaves out".to_owned())
}

/// One non-skipped Surefire test case, compared by class and method name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct TestCase {
    class: String,
    method: String,
}

/// One XML start or end tag with its attribute pairs.
struct Tag<'a> {
    name: &'a str,
    closing: bool,
    self_closed: bool,
    attrs: Vec<(&'a str, &'a str)>,
    end: usize,
}

impl<'a> Tag<'a> {
    /// The value of the attribute `wanted`, if the tag has it.
    fn attr(&self, wanted: &str) -> Option<&'a str> {
        self.attrs
            .iter()
            .find(|(name, _)| *name == wanted)
            .map(|(_, value)| *value)
    }
}

/// The non-skipped test cases of a Surefire report XML text.
fn report_cases(text: &str) -> Result<BTreeSet<TestCase>, String> {
    let mut cases = BTreeSet::new();
    let mut pos = 0;
    while let Some(tag) = next_tag(text, pos) {
        pos = tag.end;
        if tag.closing || tag.name != "testcase" {
            continue;
        }
        let (skipped, end) = testcase_span(text, &tag);
        pos = end;
        if !skipped {
            cases.insert(test_case(&tag)?);
        }
    }
    Ok(cases)
}

/// Whether a test case is skipped, and the index after its closing tag.
fn testcase_span(text: &str, tag: &Tag<'_>) -> (bool, usize) {
    let skipped = tag.attr("skipped").is_some();
    if tag.self_closed {
        return (skipped, tag.end);
    }
    let (child_skipped, end) = content_span(text, tag.end);
    (skipped || child_skipped, end)
}

/// Whether the content of a paired test case holds a skipped child, and the index after the
/// closing test case tag.
fn content_span(text: &str, start: usize) -> (bool, usize) {
    let mut skipped = false;
    let mut depth = 0usize;
    let mut pos = start;
    while let Some(inner) = next_tag(text, pos) {
        pos = inner.end;
        if inner.closing {
            if depth == 0 {
                break;
            }
            depth -= 1;
        } else {
            if depth == 0 && inner.name == "skipped" {
                skipped = true;
            }
            if !inner.self_closed {
                depth += 1;
            }
        }
    }
    (skipped, pos)
}

/// The class and method of a test case tag.
fn test_case(tag: &Tag<'_>) -> Result<TestCase, String> {
    let (Some(class), Some(method)) = (tag.attr("classname"), tag.attr("name")) else {
        return Err("a Surefire test case has no class or method name".to_owned());
    };
    Ok(TestCase {
        class: class.to_owned(),
        method: method.to_owned(),
    })
}

/// The next tag in `text` at or after `from`, skipping comments, CDATA and declarations.
fn next_tag(text: &str, from: usize) -> Option<Tag<'_>> {
    let mut start = from + text[from..].find('<')?;
    while let Some(end) = special_end(text, start) {
        start = end + text[end..].find('<')?;
    }
    parse_tag(text, start)
}

/// The index after a comment, CDATA or declaration that starts at `text[start]`, or `None`
/// for an element tag.
fn special_end(text: &str, start: usize) -> Option<usize> {
    let rest = &text[start..];
    if let Some(after) = rest.strip_prefix("<!--") {
        return after.find("-->").map(|end| start + 4 + end + 3);
    }
    if let Some(after) = rest.strip_prefix("<![CDATA[") {
        return after.find("]]>").map(|end| start + 9 + end + 3);
    }
    if rest.starts_with("<?") || rest.starts_with("<!") {
        return rest[2..].find('>').map(|end| start + 2 + end + 1);
    }
    None
}

/// Parses the tag that starts at `text[start]` (a `<`), with its attribute pairs.
fn parse_tag(text: &str, start: usize) -> Option<Tag<'_>> {
    let mut pos = start + 1;
    let closing = text.as_bytes().get(pos) == Some(&b'/');
    if closing {
        pos += 1;
    }
    let name_start = pos;
    while let Some(byte) = text.as_bytes().get(pos) {
        if byte.is_ascii_whitespace() || matches!(byte, b'>' | b'/') {
            break;
        }
        pos += 1;
    }
    let name = &text[name_start..pos];
    if name.is_empty() {
        return None;
    }
    if closing {
        let end = pos + text[pos..].find('>')? + 1;
        return Some(Tag {
            name,
            closing,
            self_closed: false,
            attrs: Vec::new(),
            end,
        });
    }
    let (attrs, self_closed, end) = parse_attrs(text, pos)?;
    Some(Tag {
        name,
        closing,
        self_closed,
        attrs,
        end,
    })
}

/// Reads the attributes of a start tag from `pos` up to its closing `>`.
fn parse_attrs<'a>(
    text: &'a str,
    mut pos: usize,
) -> Option<(Vec<(&'a str, &'a str)>, bool, usize)> {
    let mut attrs = Vec::new();
    loop {
        pos = skip_ws(text, pos);
        if text.as_bytes().get(pos) == Some(&b'>') {
            return Some((attrs, false, pos + 1));
        }
        if text.as_bytes().get(pos..pos + 2) == Some(b"/>") {
            return Some((attrs, true, pos + 2));
        }
        let (name, value, next) = parse_attr(text, pos)?;
        attrs.push((name, value));
        pos = next;
    }
}

/// Reads one `name="value"` attribute of a start tag and the index after it.
fn parse_attr<'a>(text: &'a str, mut pos: usize) -> Option<(&'a str, &'a str, usize)> {
    let name_start = pos;
    while text
        .as_bytes()
        .get(pos)
        .is_some_and(|byte| !byte.is_ascii_whitespace() && !matches!(byte, b'=' | b'>' | b'/'))
    {
        pos += 1;
    }
    let name = &text[name_start..pos];
    pos = skip_ws(text, pos);
    if name.is_empty() || text.as_bytes().get(pos) != Some(&b'=') {
        return None;
    }
    pos = skip_ws(text, pos + 1);
    let quote = *text.as_bytes().get(pos)?;
    if quote != b'"' && quote != b'\'' {
        return None;
    }
    let value_start = pos + 1;
    let value_end = value_start + text[value_start..].find(quote as char)?;
    Some((name, &text[value_start..value_end], value_end + 1))
}

/// The index of the first byte at or after `pos` that is not XML whitespace.
fn skip_ws(text: &str, mut pos: usize) -> usize {
    while text
        .as_bytes()
        .get(pos)
        .is_some_and(u8::is_ascii_whitespace)
    {
        pos += 1;
    }
    pos
}

/// The report folder below `cwd`, only when every folder on the way is a real folder.
fn real_reports_dir(cwd: &Path, reports: &Path) -> Option<PathBuf> {
    let mut current = cwd.to_path_buf();
    for part in reports.iter() {
        current.push(part);
        let meta = fs::symlink_metadata(&current).ok()?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return None;
        }
    }
    Some(current)
}

/// True for the Surefire report XML files of `class` and its nested classes.
fn is_surefire_report(name: &str, class: &str) -> bool {
    let Some(rest) = name
        .strip_prefix("TEST-")
        .and_then(|rest| rest.strip_suffix(".xml"))
    else {
        return false;
    };
    rest == class
        || rest
            .strip_prefix(class)
            .is_some_and(|tail| tail.starts_with('$'))
}

/// Deletes the Surefire reports of `surefire` inside `cwd`, never through a link.
fn delete_surefire_reports(cwd: &Path, surefire: &Surefire) -> io::Result<()> {
    let Some(dir) = real_reports_dir(cwd, &surefire.reports) else {
        return Ok(());
    };
    let entries = fs::read_dir(&dir)?;
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        if name
            .to_str()
            .is_some_and(|name| is_surefire_report(name, &surefire.class))
        {
            delete_report_file(entry.path())?;
        }
    }
    Ok(())
}

/// Deletes one Surefire report file when it is a real file, never a link.
fn delete_report_file(path: PathBuf) -> io::Result<()> {
    let meta = fs::symlink_metadata(&path)?;
    if meta.file_type().is_file() {
        fs::remove_file(path)?;
    }
    Ok(())
}

/// Reads the non-skipped Surefire test cases of `surefire` inside `cwd`, never through a link.
fn read_surefire_cases(cwd: &Path, surefire: &Surefire) -> Result<BTreeSet<TestCase>, String> {
    let Some(dir) = real_reports_dir(cwd, &surefire.reports) else {
        return Ok(BTreeSet::new());
    };
    let entries =
        fs::read_dir(&dir).map_err(|_| "the Surefire report folder cannot be read".to_owned())?;
    let mut cases = BTreeSet::new();
    for entry in entries {
        let entry = entry.map_err(|_| "the Surefire report folder cannot be read".to_owned())?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if !is_surefire_report(name, &surefire.class) {
            continue;
        }
        let meta = fs::symlink_metadata(entry.path())
            .map_err(|_| "a Surefire report cannot be read".to_owned())?;
        if !meta.file_type().is_file() {
            continue;
        }
        let text = fs::read_to_string(entry.path())
            .map_err(|_| "a Surefire report cannot be read".to_owned())?;
        cases.extend(report_cases(&text)?);
    }
    Ok(cases)
}

/// Runs one guessed proof run, once, with the proof timeout. MU-21 does not apply to it.
fn proof_guess(
    runner: &CommandRunner,
    guess: &Command,
    cwd: &Path,
    timeout: Option<Duration>,
    pool: &MemoryPool,
    slot: usize,
) -> Result<CommandResult, Halt> {
    let result = run_until_it_stays(runner, guess, cwd, timeout, pool.share(slot));
    if let Some(error) = result.unreadable {
        return Err(Halt::Unreadable(error));
    }
    Ok(result)
}

/// Runs the full command of the proof. With more than one worker it is the worker baseline of
/// MU-27 and gets the second run of MU-21. With one worker it has no timeout and no second run.
fn proof_full(
    runner: &CommandRunner,
    command: &Command,
    cwd: &Path,
    timeout: Option<Duration>,
    pool: &MemoryPool,
    slot: usize,
) -> Result<CommandResult, Halt> {
    let result = match timeout {
        Some(timeout) => {
            let limits = Limits { timeout, pool };
            run_checked(runner, command, cwd, limits, slot).0
        }
        None => run_until_it_stays(runner, command, cwd, None, pool.share(slot)),
    };
    if let Some(error) = result.unreadable {
        return Err(Halt::Unreadable(error));
    }
    Ok(result)
}

/// The reason a guessed proof run of its own outcome drops the guess (MU-47 rule 4).
fn result_problem(result: &CommandResult, budget: u64) -> Option<String> {
    if result.timed_out {
        return Some("the guessed command timed out".to_owned());
    }
    if result.memory_killed {
        return Some(memory::limit_reason(budget));
    }
    if result.code != 0 {
        return Some(format!("exit code {}", result.code));
    }
    None
}

/// The reason a guessed proof run drops the guess (MU-47 rule 4), or None when it passed.
fn guess_problem(result: &CommandResult, check: TestCheck, budget: u64) -> Option<String> {
    if let Some(reason) = result_problem(result, budget) {
        return Some(reason);
    }
    match narrow::check_output(check, &result.output) {
        CheckResult::Ran => None,
        CheckResult::NoTest => Some("the guessed command ran no test".to_owned()),
        CheckResult::Unreadable => {
            Some("the output of the guessed command could not be read".to_owned())
        }
    }
}

/// Runs the baseline of MU-27 again in new worker folders after the full run of rule 3 failed
/// (MU-47 rule 5). Returns the mutant timeout.
fn second_baseline(
    directories: &[PathBuf],
    root: &Path,
    runner: &CommandRunner,
    spec: &RunSpec<'_>,
    pool: &MemoryPool,
    first_guess_seconds: f64,
) -> Result<Duration, Halt> {
    let commands = [spec.command];
    match spec.baseline {
        Baseline::Root(timeout) => {
            let limits = Limits { timeout, pool };
            match check_workers(directories, root, spec.cwd, runner, &commands, limits) {
                Some(halt) => Err(halt),
                None => Ok(timeout),
            }
        }
        Baseline::Worker(factor) => {
            sole_baseline(&directories[0], root, spec.cwd, runner, &commands, pool)
                .map(|seconds| timeout_for_sum(first_guess_seconds, seconds, factor))
        }
    }
}

/// The timeout after the first guessed run and the full run, times the timeout factor.
fn timeout_for_sum(first: f64, second: f64, factor: f64) -> Duration {
    timeout_for(first + second, factor)
}

/// Adds the results of the workers to `outcomes`. A stop wins over them, because the children of
/// the workers died by signal 9 (MU-46 rule 15).
fn collect_results(
    pool: &MemoryPool,
    results: BTreeMap<String, Status>,
    outcomes: &mut BTreeMap<String, Status>,
) -> Option<Halt> {
    if let Some(error) = pool.stopped() {
        return Some(Halt::Unreadable(error));
    }
    outcomes.extend(results);
    None
}

/// The timeout of the mutant runs from the baseline: the root baseline in every worker (MU-27),
/// or the baseline of the sole worker (MU-38). The failure or the stop is the error.
fn baseline_timeout(
    directories: &[PathBuf],
    root: &Path,
    runner: &CommandRunner,
    spec: &RunSpec<'_>,
    pool: &MemoryPool,
) -> Result<Duration, Halt> {
    let user_fast = match spec.fast {
        Some(FastCommand::User(command)) => Some(command),
        _ => None,
    };
    let commands: Vec<&Command> =
        user_fast.map_or_else(|| vec![spec.command], |fast| vec![spec.command, fast]);
    match spec.baseline {
        Baseline::Root(timeout) => {
            let limits = Limits { timeout, pool };
            match check_workers(directories, root, spec.cwd, runner, &commands, limits) {
                Some(halt) => Err(halt),
                None => Ok(timeout),
            }
        }
        Baseline::Worker(factor) => {
            sole_baseline(&directories[0], root, spec.cwd, runner, &commands, pool)
                .map(|seconds| timeout_for(seconds, factor))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(root: &Path, relative: &str, text: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// A real copy of `relative` in the worker. Its canonical path lies inside the worker. A link
    /// of a directory on the way would resolve it to the project, so the check does not stop at the
    /// last component.
    fn assert_real_copy(worker: &Path, root: &Path, relative: &str) {
        let copied = worker.join(relative);
        let inside = worker.canonicalize().unwrap().join(relative);
        assert_eq!(copied.canonicalize().unwrap(), inside, "{relative}");
        assert_eq!(
            fs::read(&copied).unwrap(),
            fs::read(root.join(relative)).unwrap()
        );
    }

    fn site(start: usize, end: usize, original: &str, mutant: &str, id: &str) -> Site {
        Site {
            file: "src/x.txt".into(),
            namespace: "demo".into(),
            form_id: "defn/x".into(),
            name: "x".into(),
            line: 1,
            start,
            end,
            original: original.into(),
            mutant: mutant.into(),
            category: "test".into(),
            mutation_id: id.into(),
            anchor_line: 1,
        }
    }

    fn roomy() -> MemoryBudget {
        MemoryBudget::fixed(u64::MAX, 4 << 30)
    }

    /// A pool that no run reaches the budget of, with room for the workers of a test.
    fn roomy_pool() -> MemoryPool {
        MemoryPool::new(u64::MAX, 8, memory::group_memory_bytes)
    }

    fn result(code: i32, timed_out: bool) -> CommandResult {
        CommandResult {
            code,
            timed_out,
            memory_killed: false,
            gave_way: None,
            unreadable: None,
            seconds: 0.0,
            output: String::new(),
            signal: None,
            start_error: None,
        }
    }

    // MU-17: worker count is the minimum of sites, half the cores, and the requested cap.
    #[test]
    fn mu_17_worker_count_follows_sites_half_the_cores_and_the_requested_cap() {
        let cap = (processors() / 2).max(1);
        assert_eq!(worker_cap(), cap);
        assert_eq!(worker_count(1000, None), cap.min(3));
        assert_eq!(worker_count(1000, Some(10_000)), cap);
        assert_eq!(worker_count(10, Some(1)), 1);
        assert_eq!(worker_count(2, Some(8)), cap.min(2));
        assert_eq!(worker_count(0, None), 1);
    }

    #[test]
    fn mu_46_default_workers_is_three() {
        assert_eq!(count_for(1000, None, 100), 3);
    }

    #[test]
    fn mu_46_workers_do_not_depend_on_the_cap() {
        // The only inputs are the sites, the cores, and the flag. An explicit value replaces 3.
        assert_eq!(count_for(1000, Some(5), 100), 5);
        assert_eq!(count_for(1000, Some(1), 100), 1);
        assert_eq!(count_for(1000, None, 100), count_for(1000, None, 10));
    }

    #[test]
    fn mu_46_default_workers_stay_under_half_the_cores_and_the_sites() {
        assert_eq!(count_for(1000, None, 2), 2);
        assert_eq!(count_for(1000, None, cap_for(1)), 1);
        assert_eq!(count_for(2, None, 100), 2);
        assert_eq!(count_for(0, None, 100), 1);
        assert_eq!(count_for(1000, Some(10_000), 4), 4);
    }

    // MU-17: half the cores, and at least one worker on a host with 0, 1, or 2 cores.
    #[test]
    fn mu_17_cap_for_is_half_the_cores_and_at_least_one() {
        let caps: Vec<usize> = [0, 1, 2, 3, 4, 9]
            .iter()
            .map(|cores| cap_for(*cores))
            .collect();
        assert_eq!(caps, vec![1, 1, 1, 1, 2, 4]);
    }

    // MU-17: workers keep a private copy of the file and link the rest of the project.
    #[test]
    fn mu_17_workers_keep_a_private_copy_and_link_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def place(x):\n    return x > 0\n");
        put(root, "src/other.py", "kept = True\n");
        put(root, "tests/keep.txt", "keep");
        put(root, "pyproject.toml", "[project]\nname = 'demo'\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let workers = create_workers(&base, root, "src/demo.py", &original, 2, root).unwrap();
        assert_eq!(workers.len(), 2);
        for worker in &workers {
            let private = worker.join("src/demo.py");
            assert!(private.is_file() && !private.is_symlink());
            assert_eq!(fs::read(&private).unwrap(), original);
            assert!(worker.join("src/other.py").is_symlink());
            assert!(worker.join("tests").is_symlink());
            assert_eq!(
                fs::read_to_string(worker.join("tests/keep.txt")).unwrap(),
                "keep"
            );
            let config = worker.join("pyproject.toml");
            assert!(config.is_file() && !config.is_symlink());
        }
        fs::write(workers[0].join("src/demo.py"), "changed\n").unwrap();
        assert_eq!(fs::read(workers[1].join("src/demo.py")).unwrap(), original);

        delete_tree(&base).unwrap();
        assert_eq!(fs::read(root.join("src/demo.py")).unwrap(), original);
        assert_eq!(
            fs::read_to_string(root.join("src/other.py")).unwrap(),
            "kept = True\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("tests/keep.txt")).unwrap(),
            "keep"
        );
        assert!(!base.exists());
    }

    // MU-17: config files are copied, except the file under test, which is overlaid.
    #[test]
    fn mu_17_config_files_are_copied_and_the_source_config_is_overlaid() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "Cargo.toml", "[package]\n");
        put(root, "setup.py", "print('real')\n");
        let original = fs::read(root.join("setup.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "setup.py", &original, 1, root).unwrap()[0].clone();
        let copied = worker.join("Cargo.toml");
        assert!(copied.is_file() && !copied.is_symlink());
        assert_eq!(fs::read_to_string(copied).unwrap(), "[package]\n");
        let overlaid = worker.join("setup.py");
        assert!(overlaid.is_file() && !overlaid.is_symlink());
        assert_eq!(fs::read(overlaid).unwrap(), original);
        delete_tree(&base).unwrap();
    }

    // MU-48: a Blood worker copies package.blood and never copies or links the generated
    // `.blood` and `.blood-cov` folders.
    #[test]
    fn mu_48_blood_worker_skips_blood_output_dirs() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "package.blood", "[package]\n");
        put(root, "app.blood", "fn app() { 1 > 0 }\n");
        put(root, ".blood/hidden.blood", "fn hidden() {}\n");
        put(root, ".blood-cov/work/copy.blood", "fn copy() {}\n");
        put(root, ".blood-cov/work/page.html", "<div>x</div>\n");
        let original = fs::read(root.join("app.blood")).unwrap();
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "app.blood", &original, 1, root).unwrap()[0].clone();
        assert!(fs::symlink_metadata(worker.join(".blood")).is_err());
        assert!(fs::symlink_metadata(worker.join(".blood-cov")).is_err());
        assert!(!worker.join(".blood-cov/work/page.html").exists());
        let package = worker.join("package.blood");
        assert!(package.is_file() && !package.is_symlink());
        assert_eq!(fs::read_to_string(package).unwrap(), "[package]\n");
        let source = worker.join("app.blood");
        assert!(source.is_file() && !source.is_symlink());
        assert_eq!(fs::read(source).unwrap(), original);
        delete_tree(&base).unwrap();

        let nested_root = tempfile::tempdir().unwrap();
        let nested = nested_root.path();
        put(nested, "svc/package.blood", "[package]\n");
        put(nested, "svc/src/app.blood", "fn app() { 1 > 0 }\n");
        let nested_original = fs::read(nested.join("svc/src/app.blood")).unwrap();
        let nested_base = new_run_dir(&nested.join("target/mutation-workers")).unwrap();
        let nested_worker = create_workers(
            &nested_base,
            nested,
            "svc/src/app.blood",
            &nested_original,
            1,
            &nested.join("svc"),
        )
        .unwrap()[0]
            .clone();
        let package = nested_worker.join("svc/package.blood");
        assert!(package.is_file() && !package.is_symlink());
        assert_eq!(fs::read_to_string(package).unwrap(), "[package]\n");
        let source = nested_worker.join("svc/src/app.blood");
        assert!(source.is_file() && !source.is_symlink());
        assert_eq!(fs::read(source).unwrap(), nested_original);
        delete_tree(&nested_base).unwrap();
    }

    // MU-48: every file and directory of a Blood package or workspace in a worker is a real
    // copy, with no symbolic link among them, and `.blood`, `.blood-cov`, and `target` stay out.
    // MU-48: the worker copies the shallowest directory that holds a Blood manifest.
    #[test]
    fn mu_48_blood_project_root_is_the_shallowest_manifest_directory() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "svc/package.blood", "[package]\n");
        put(root, "svc/lib/package.blood", "[package]\n");
        assert_eq!(
            blood_project_root(root, "svc/lib/src/app.blood"),
            root.join("svc")
        );
        put(root, "workspace.blood", "[workspace]\n");
        assert_eq!(blood_project_root(root, "svc/lib/src/app.blood"), root);
        let bare = tempfile::tempdir().unwrap();
        assert_eq!(
            blood_project_root(bare.path(), "src/app.blood"),
            bare.path()
        );
    }

    #[test]
    fn mu_48_blood_worker_has_no_symlinks_in_package_or_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "workspace.blood", "[workspace]\n");
        put(root, "package.blood", "[package]\n");
        put(root, "package.lock", "lock\n");
        put(root, "notes.txt", "notes\n");
        put(root, "src/app.blood", "fn app() { 1 > 0 }\n");
        put(root, "src/app_tests.blood", "test \"app\" {}\n");
        put(root, "src/deep/helper.blood", "fn helper() {}\n");
        put(root, "syntax/package.blood", "[package]\n");
        put(root, "syntax/codec.blood", "fn codec() {}\n");
        put(root, "syntax/codec_tests.blood", "test \"codec\" {}\n");
        put(root, ".blood/hidden.blood", "fn hidden() {}\n");
        put(root, ".blood-cov/work/copy.blood", "fn copy() {}\n");
        put(root, "target/old.blood", "fn old() {}\n");
        let original = fs::read(root.join("src/app.blood")).unwrap();
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/app.blood", &original, 1, root).unwrap()[0].clone();
        assert_no_symlinks(&worker);
        for relative in [
            "workspace.blood",
            "package.blood",
            "package.lock",
            "notes.txt",
            "src/app.blood",
            "src/app_tests.blood",
            "src/deep/helper.blood",
            "syntax/package.blood",
            "syntax/codec.blood",
            "syntax/codec_tests.blood",
        ] {
            let path = worker.join(relative);
            assert!(path.is_file() && !path.is_symlink(), "{relative}");
            assert_eq!(
                fs::read(&path).unwrap(),
                fs::read(root.join(relative)).unwrap(),
                "{relative}"
            );
        }
        for relative in [".blood", ".blood-cov", "target"] {
            assert!(
                fs::symlink_metadata(worker.join(relative)).is_err(),
                "{relative} is in the worker"
            );
        }
        delete_tree(&base).unwrap();
    }

    fn assert_no_symlinks(dir: &Path) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = fs::symlink_metadata(&path).unwrap().file_type();
            assert!(!kind.is_symlink(), "symlink {}", path.display());
            if kind.is_dir() {
                assert_no_symlinks(&path);
            }
        }
    }

    // MU-17: a module reached by a relative import is copied, not linked, so Node loads the copy.
    #[test]
    fn mu_17_relative_imports_are_copied_not_linked() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/find.mjs", "export const value = \"real\"\n");
        put(
            root,
            "src/find.test.mjs",
            "import { value } from \"./find.mjs\";\n",
        );
        put(root, "src/notes.mjs", "export const notes = 1\n");
        put(
            root,
            "src/main.mjs",
            "import { value } from \"./find.mjs\";\n",
        );
        put(
            root,
            "src/app.test.mjs",
            "import { main } from \"./main.mjs\";\n",
        );
        put(
            root,
            "tests/use.mjs",
            "import { value } from \"../src/find.mjs\";\n",
        );
        put(root, "tests/other.test.mjs", "export const n = 1\n");
        let source = root.join("src/find.mjs");
        let original = fs::read(&source).unwrap();

        let expected: BTreeSet<String> = [
            "src/app.test.mjs",
            "src/find.test.mjs",
            "src/main.mjs",
            "tests/use.mjs",
        ]
        .iter()
        .map(|path| path.to_string())
        .collect();
        assert_eq!(importers_of(root, "src/find.mjs").unwrap(), expected);

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/find.mjs", &original, 1, root).unwrap()[0].clone();
        for relative in expected {
            let copied = worker.join(&relative);
            assert!(copied.is_file() && !copied.is_symlink(), "{relative}");
        }
        assert!((worker.join("src/notes.mjs")).is_symlink());
        assert!(!worker.join("tests").is_symlink());
        assert!(worker.join("tests/other.test.mjs").is_symlink());
        delete_tree(&base).unwrap();
        assert_eq!(fs::read(source).unwrap(), original);
    }

    // MU-22: the specifiers `'.'` and `'..'` are relative imports of the `index` file.
    #[test]
    fn mu_22_dot_and_dot_dot_imports_reach_the_index_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        put(
            &root,
            "src/calc/index.ts",
            "export const big = (x) => x > 10;\n",
        );
        put(
            &root,
            "src/calc/index.test.ts",
            "import { big } from '.';\n",
        );
        put(
            &root,
            "src/calc/sub/deep.test.ts",
            "const { big } = require(\"..\");\n",
        );
        put(&root, "src/calc/other.test.ts", "import x from './none';\n");
        let expected: BTreeSet<String> = ["src/calc/index.test.ts", "src/calc/sub/deep.test.ts"]
            .iter()
            .map(|path| path.to_string())
            .collect();
        assert_eq!(importers_of(&root, "src/calc/index.ts").unwrap(), expected);
    }

    // MU-17: each run directory is new and lives under target/mutation-workers.
    #[test]
    fn mu_17_run_dirs_are_unique_and_live_under_target() {
        let dir = tempfile::tempdir().unwrap();
        let first = new_run_dir(&dir.path().join("target/mutation-workers")).unwrap();
        let second = new_run_dir(&dir.path().join("target/mutation-workers")).unwrap();
        assert_ne!(first, second);
        assert_eq!(
            first.parent().unwrap(),
            dir.path().join("target/mutation-workers")
        );
        assert!(first.is_dir() && second.is_dir());
        delete_tree(&first).unwrap();
        delete_tree(&second).unwrap();
    }

    // MU-17: deleting a worker tree removes its links and leaves the link targets intact.
    #[test]
    fn mu_17_delete_tree_never_follows_a_link() {
        let dir = tempfile::tempdir().unwrap();
        put(dir.path(), "real/keep.txt", "keep");
        let base = dir.path().join("base");
        fs::create_dir_all(&base).unwrap();
        std::os::unix::fs::symlink(dir.path().join("real"), base.join("link")).unwrap();

        delete_tree(&base).unwrap();
        assert!(!base.exists());
        assert_eq!(
            fs::read_to_string(dir.path().join("real/keep.txt")).unwrap(),
            "keep"
        );
        delete_tree(&dir.path().join("missing")).unwrap();
    }

    // MU-17: each mutant is seen by the command in a worker copy, the source is untouched, and
    // the worker tree is empty afterwards.
    #[test]
    fn mu_17_mutants_run_in_worker_copies_and_the_source_stays_put() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/x.txt", "a > b\nextra\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let sites = [
            site(2, 3, ">", "<", "killed-id"),
            site(6, 11, "extra", "x-tra", "survived-id"),
        ];
        let command = Command::Shell(r#"grep -q "a > b" src/x.txt"#.to_string());
        let mut outcomes = BTreeMap::new();

        run_mutants(
            root,
            &source,
            &original,
            &sites,
            worker_count(sites.len(), None),
            &CommandRunner::default(),
            &RunSpec {
                command: &command,
                fast: None,
                cwd: root,
                baseline: Baseline::Root(Duration::from_secs(20)),
                memory: roomy(),
                read_memory: memory::group_memory_bytes,
            },
            "src/x.txt",
            &mut outcomes,
        );

        assert_eq!(outcomes.get("killed-id"), Some(&Status::Killed));
        assert_eq!(outcomes.get("survived-id"), Some(&Status::Survived));
        assert_eq!(fs::read(&source).unwrap(), original);
        assert_eq!(
            fs::read_dir(root.join("target/mutation-workers"))
                .unwrap()
                .count(),
            0
        );
    }

    // MU-17: a site whose source bytes moved since discovery is reported and survives.
    #[test]
    fn mu_17_a_site_whose_source_bytes_moved_survives() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/x.txt", "a > b\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let sites = [site(2, 3, "zzz", "<", "moved-id")];
        let command = Command::Shell(r#"grep -q "a > b" src/x.txt"#.to_string());
        let mut outcomes = BTreeMap::new();

        run_mutants(
            root,
            &source,
            &original,
            &sites,
            1,
            &CommandRunner::default(),
            &RunSpec {
                command: &command,
                fast: None,
                cwd: root,
                baseline: Baseline::Worker(10.0),
                memory: roomy(),
                read_memory: memory::group_memory_bytes,
            },
            "src/x.txt",
            &mut outcomes,
        );

        assert_eq!(outcomes.get("moved-id"), Some(&Status::Survived));
        assert_eq!(fs::read(&source).unwrap(), original);
    }

    // R10: the mutant timeout adds the first guessed run and the full run before the factor.
    #[test]
    fn mu_47_shared_timeout_adds_first_and_full_runs() {
        assert_eq!(timeout_for_sum(2.0, 3.0, 1.0), Duration::from_secs(5));
    }

    // R41: execute reports no guess kill when a moved site survives the check.
    #[test]
    fn mu_47_shared_moved_site_reports_no_guess_kill() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/x.txt", "a > b\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let sites = [site(2, 3, "zzz", "<", "moved-id")];
        let command = Command::Shell("true".to_owned());
        let mut outcomes = BTreeMap::new();
        let outcome = run_mutants_counted(
            root,
            &source,
            &original,
            &sites,
            1,
            &CommandRunner::default(),
            &RunSpec {
                command: &command,
                fast: None,
                cwd: root,
                baseline: Baseline::Worker(10.0),
                memory: roomy(),
                read_memory: memory::group_memory_bytes,
            },
            "src/x.txt",
            &mut outcomes,
        );
        assert_eq!(outcomes.get("moved-id"), Some(&Status::Survived));
        assert_eq!(outcome.guess_killed, 0);
    }

    // MU-39, MU-47: the user fast command is not the matching-test guess, so its kills do not
    // count as guess kills.
    #[test]
    fn mu_47_shared_user_fast_command_kills_do_not_count_as_guess_kills() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/x.txt", "a > b\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let sites = [site(2, 3, ">", "<", "user-kill")];
        let command = Command::Shell("exit 0".to_owned());
        let fast = Command::Shell("grep -q 'a > b' src/x.txt".to_owned());
        let mut outcomes = BTreeMap::new();
        let outcome = run_mutants_counted(
            root,
            &source,
            &original,
            &sites,
            1,
            &CommandRunner::default(),
            &RunSpec {
                command: &command,
                fast: Some(FastCommand::User(&fast)),
                cwd: root,
                baseline: Baseline::Worker(10.0),
                memory: roomy(),
                read_memory: memory::group_memory_bytes,
            },
            "src/x.txt",
            &mut outcomes,
        );
        assert!(outcome.halt.is_none(), "{:?}", outcome.halt);
        assert_eq!(outcomes.get("user-kill"), Some(&Status::Killed));
        assert_eq!(outcome.guess_killed, 0);
    }

    // MU-21: a timed-out mutant gets a second run, whatever its seconds say.
    #[test]
    fn mu_21_a_timed_out_run_needs_a_second_run() {
        assert!(needs_second_run(
            &result(124, true),
            Duration::from_secs(10)
        ));
    }

    // MU-21: a run at 0.89 of its timeout is not repeated, a run at 0.9 of it is.
    #[test]
    fn mu_21_a_run_within_ten_percent_of_the_timeout_needs_a_second_run() {
        let timeout = Duration::from_secs(10);
        let took = |seconds| CommandResult {
            seconds,
            ..result(0, false)
        };
        assert!(!needs_second_run(&took(8.9), timeout));
        assert!(needs_second_run(&took(9.0), timeout));
    }

    // MU-21: a fast run that did not time out is not repeated.
    #[test]
    fn mu_21_a_fast_run_is_not_repeated() {
        let fast = CommandResult {
            seconds: 0.01,
            ..result(0, false)
        };
        assert!(!needs_second_run(&fast, Duration::from_secs(10)));
    }

    // MU-25: a run that the memory limit killed is never run again, even near its timeout.
    #[test]
    fn mu_25_a_memory_kill_needs_no_second_run() {
        let killed = CommandResult {
            memory_killed: true,
            gave_way: None,
            timed_out: true,
            seconds: 99.0,
            ..result(137, false)
        };
        assert!(!needs_second_run(&killed, Duration::from_secs(10)));
        assert_eq!(outcome_of(&killed), Status::Survived);
    }

    fn refusing(_pgid: i32) -> io::Result<u64> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    // MU-46 rule 15: when a group cannot be read, the stop wins over the results of the other
    // workers, whose children died by signal 9 and would count as killed mutants.
    #[test]
    fn mu_46_the_stop_flag_wins_over_the_results_of_the_other_workers() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        put(&root, "src/x.txt", "a > b\nc > d\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let sites = [site(2, 3, ">", "<", "one"), site(8, 9, ">", "<", "two")];
        let command = Command::Shell("grep -q 'a > b' src/x.txt || sleep 30".to_owned());
        let mut outcomes = BTreeMap::new();
        let halt = run_mutants(
            &root,
            &source,
            &original,
            &sites,
            2,
            &CommandRunner::default(),
            &RunSpec {
                command: &command,
                fast: None,
                cwd: &root,
                baseline: Baseline::Root(Duration::from_secs(60)),
                memory: MemoryBudget::fixed(u64::MAX, u64::MAX),
                read_memory: refusing,
            },
            "src/x.txt",
            &mut outcomes,
        );
        assert!(
            matches!(&halt, Some(Halt::Unreadable(error)) if error == "permission denied"),
            "{halt:?}"
        );
        assert!(outcomes.is_empty(), "no result of a killed worker counts");
    }

    // MU-46 rule 15: in the baseline of every worker the stop wins too, and it is no failure.
    #[test]
    fn mu_46_a_worker_baseline_that_cannot_be_read_stops_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let workers = create_workers(&base, root, "src/demo.py", &original, 2, root).unwrap();
        let command = Command::Shell("sleep 30".to_owned());
        let pool = MemoryPool::new(u64::MAX, 2, refusing);
        let halt = check_workers(
            &workers,
            root,
            root,
            &CommandRunner::default(),
            &[&command],
            limits(20, &pool),
        );
        assert!(matches!(&halt, Some(Halt::Unreadable(_))), "{halt:?}");
        delete_tree(&base).unwrap();
    }

    // MU-46 rule 15: the baseline of the sole worker returns the error and no failure.
    #[test]
    fn mu_46_the_sole_worker_baseline_that_cannot_be_read_returns_the_error() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let command = Command::Shell("sleep 30".to_owned());
        let pool = MemoryPool::new(u64::MAX, 1, refusing);
        let halt = sole_baseline(
            root,
            root,
            root,
            &CommandRunner::default(),
            &[&command],
            &pool,
        );
        assert!(
            matches!(&halt, Err(Halt::Unreadable(error)) if error == "permission denied"),
            "{halt:?}"
        );
    }

    // MU-46 rule 15: a stop wins over the results of the workers, and no stop keeps them.
    #[test]
    fn mu_46_collect_results_lets_a_stop_win() {
        let results = || BTreeMap::from([("a".to_owned(), Status::Killed)]);
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        let mut outcomes = BTreeMap::new();
        assert!(collect_results(&pool, results(), &mut outcomes).is_none());
        assert_eq!(outcomes, results());
        let mut stopped = BTreeMap::new();
        pool.share(0).stop("denied".to_owned());
        let halt = collect_results(&pool, results(), &mut stopped);
        assert!(matches!(&halt, Some(Halt::Unreadable(error)) if error == "denied"));
        assert!(stopped.is_empty());
    }

    // MU-38, MU-27: the timeout comes from the root baseline as it is, or from the sole worker's
    // seconds times the factor, and a failing baseline is the error.
    #[test]
    fn mu_46_baseline_timeout_follows_the_baseline_kind() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let workers = create_workers(&base, root, "src/demo.py", &original, 2, root).unwrap();
        let pool = roomy_pool();
        let run = |command: &Command, baseline| {
            let spec = RunSpec {
                command,
                fast: None,
                cwd: root,
                baseline,
                memory: MemoryBudget::fixed(u64::MAX, u64::MAX),
                read_memory: memory::group_memory_bytes,
            };
            baseline_timeout(&workers, root, &CommandRunner::default(), &spec, &pool)
        };
        let pass = Command::Shell("exit 0".to_owned());
        let fail = Command::Shell("exit 1".to_owned());
        let fixed = Duration::from_secs(42);
        assert_eq!(run(&pass, Baseline::Root(fixed)).unwrap(), fixed);
        assert!(matches!(
            run(&fail, Baseline::Root(fixed)),
            Err(Halt::Failure(_))
        ));
        assert!(run(&pass, Baseline::Worker(10.0)).unwrap() >= Duration::from_secs(2));
        assert!(matches!(
            run(&fail, Baseline::Worker(10.0)),
            Err(Halt::Failure(_))
        ));
        delete_tree(&base).unwrap();
    }

    // MU-46 rule 15: a worker does not start a mutant after the stop, and the mutant stays in
    // the queue.
    #[test]
    fn mu_46_drain_starts_no_mutant_after_the_stop() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/x.txt", "a > b\n");
        let site = site(2, 3, ">", "<", "one");
        let command = Command::Shell("exit 0".to_owned());
        let pool = roomy_pool();
        pool.share(0).stop("denied".to_owned());
        let shared = Shared {
            plan: Plan {
                root,
                relative: "src/x.txt",
                text: "a > b\n",
                runner: &CommandRunner::default(),
                command: &command,
                fast: None,
                cwd: root,
                timeout: Duration::from_secs(5),
                pool: &pool,
                file_key: "src/x.txt",
            },
            queue: Mutex::new(VecDeque::from([&site])),
            results: Mutex::new(BTreeMap::new()),
            guess_kills: Mutex::new(0),
        };
        drain(root, &shared, 0);
        assert_eq!(lock(&shared.queue).len(), 1);
        assert!(lock(&shared.results).is_empty());
    }

    /// The marker that a test command makes for its own group: `<temp>/mu46-marked-<pgid>`. The
    /// shell is the leader of its group, so its `$$` is the group id.
    fn marker_path(pgid: i32) -> PathBuf {
        PathBuf::from(format!("{}{pgid}", marker_prefix()))
    }

    fn marker_prefix() -> String {
        std::env::temp_dir()
            .join("mu46-marked-")
            .to_string_lossy()
            .into_owned()
    }

    /// Reads 2 bytes for a group whose command made its marker, and 0 before that. A command that
    /// stays under a budget of 1 byte until it marks itself no longer depends on how fast the
    /// host allocates or on when the poll comes.
    fn marked_reader(pgid: i32) -> io::Result<u64> {
        Ok(if marker_path(pgid).exists() { 2 } else { 0 })
    }

    /// Shell text that makes the marker of its group, then runs `rest`.
    fn marking(rest: &str) -> String {
        format!("touch '{}'$$; {rest}", marker_prefix())
    }

    /// Removes the markers of the groups that the log names (one `$$` for each line).
    fn clean_markers(log: &Path) {
        for pid in fs::read_to_string(log).unwrap_or_default().lines() {
            let _ = fs::remove_file(marker_path(pid.trim().parse().unwrap_or_default()));
        }
    }

    // MU-25, MU-46 rule 12: a mutant over the memory limit survives, and its test command runs
    // once. The name keeps "killed" because the approved entry `max-memory-limit` names it.
    #[test]
    fn mu_25_a_mutant_over_the_memory_limit_is_killed_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        put(&root, "src/x.txt", "a > b\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let log = dir.path().join("runs.log");
        let sites = [site(2, 3, ">", "<", "big-id")];
        let command = Command::Shell(format!(
            "grep -q 'a > b' src/x.txt || {{ echo $$ >> '{0}'; {1}; }}",
            log.display(),
            marking("sleep 30")
        ));
        let mut outcomes = BTreeMap::new();

        run_mutants(
            &root,
            &source,
            &original,
            &sites,
            1,
            &CommandRunner::default(),
            &RunSpec {
                command: &command,
                fast: None,
                cwd: &root,
                baseline: Baseline::Root(Duration::from_secs(60)),
                memory: MemoryBudget::fixed(u64::MAX, 1),
                read_memory: marked_reader,
            },
            "src/x.txt",
            &mut outcomes,
        );

        assert_eq!(outcomes.get("big-id"), Some(&Status::Survived));
        assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 1);
        clean_markers(&log);
    }

    // MU-46 rule 12: a run that the memory killed lets its mutant survive, whatever its code or
    // its timeout says.
    #[test]
    fn mu_46_a_mutant_killed_for_its_own_memory_counts_as_survived() {
        let killed = CommandResult {
            memory_killed: true,
            ..result(137, false)
        };
        assert_eq!(outcome_of(&killed), Status::Survived);
        let late = CommandResult {
            memory_killed: true,
            ..result(124, true)
        };
        assert_eq!(outcome_of(&late), Status::Survived);
        assert_eq!(outcome_of(&result(137, false)), Status::Killed);
    }

    static FIRST_READ_A: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
    static FIRST_READ_B: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

    /// The first read of a group is 60 bytes, and every later read is 0.
    fn sixty_once(flag: &std::sync::atomic::AtomicBool) -> io::Result<u64> {
        Ok(if flag.swap(false, Ordering::SeqCst) {
            60
        } else {
            0
        })
    }

    fn sixty_once_a(_pgid: i32) -> io::Result<u64> {
        sixty_once(&FIRST_READ_A)
    }

    fn sixty_once_b(_pgid: i32) -> io::Result<u64> {
        sixty_once(&FIRST_READ_B)
    }

    /// Waits until `condition` holds, at most 20 seconds. False when it never held.
    fn wait_until(condition: impl Fn() -> bool) -> bool {
        let deadline = std::time::Instant::now() + Duration::from_secs(20);
        while !condition() {
            if std::time::Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
        true
    }

    /// A command that logs a line for each run. The first run stays alive until the pool kills it,
    /// and the second run exits with `code`, so the test does not depend on when a poll comes.
    fn gives_way_once(dir: &Path, code: i32) -> Command {
        Command::Shell(format!(
            "echo run >> '{0}'; [ \"$(wc -l < '{0}')\" -ge 2 ] || sleep 30; exit {code}",
            dir.join("runs.log").display()
        ))
    }

    /// Slot 0 holds 60 of a budget of 100. A command in slot 1 reads 60 at its first read, so it
    /// gives way. Slot 0 ends only after slot 1 gave way, so the run again has to wait for that
    /// end. Returns its final result and whether slot 0 had ended.
    fn run_beside_a_neighbor(
        reader: MemoryReader,
        command: &Command,
        dir: &Path,
    ) -> (CommandResult, bool) {
        let pool = MemoryPool::new(100, 2, reader);
        pool.share(0).start(0);
        assert_eq!(pool.share(0).store(60), memory::Decision::Keep);
        let log = dir.join("runs.log");
        let ended = std::sync::atomic::AtomicBool::new(false);
        thread::scope(|scope| {
            scope.spawn(|| {
                // The command started (a log line), and then slot 1 gave way (one slot active).
                wait_until(|| fs::read_to_string(&log).is_ok_and(|text| !text.is_empty()));
                wait_until(|| pool.counts().1 == 1);
                ended.store(true, Ordering::SeqCst);
                pool.share(0).end();
            });
            let runner = CommandRunner::default();
            let (result, _) = run_checked(&runner, command, dir, limits(60, &pool), 1);
            (result, ended.load(Ordering::SeqCst))
        })
    }

    // MU-46 rule 11: a command that gave way beside another command waits until that command
    // ends, and then runs again.
    #[test]
    fn mu_46_a_kill_with_another_command_active_is_run_again_later() {
        let dir = tempfile::tempdir().unwrap();
        let command = gives_way_once(dir.path(), 0);
        let (result, neighbor_ended) = run_beside_a_neighbor(sixty_once_a, &command, dir.path());
        assert!(neighbor_ended, "the run did not wait for the neighbor");
        assert!(!result.memory_killed && result.gave_way.is_none());
        assert_eq!(result.code, 0);
        let log = fs::read_to_string(dir.path().join("runs.log")).unwrap();
        assert_eq!(log.lines().count(), 2);
    }

    // MU-46 rule 11: a run again that stays under the budget gives its own test result.
    #[test]
    fn mu_46_a_run_again_that_stays_under_the_budget_keeps_its_result() {
        let dir = tempfile::tempdir().unwrap();
        let command = gives_way_once(dir.path(), 3);
        let (result, _) = run_beside_a_neighbor(sixty_once_b, &command, dir.path());
        assert_eq!(result.code, 3);
        assert!(!result.memory_killed);
        assert_eq!(outcome_of(&result), Status::Killed);
    }

    /// One mutant `>` to `<` whose test command sleeps for ever when the mutant is in, with a
    /// budget of 1 byte. The baseline passes before the first read.
    fn run_over_budget_mutant(fast: Option<&Command>, command: &Command) -> Status {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        put(&root, "src/x.txt", "a > b\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let sites = [site(2, 3, ">", "<", "big-id")];
        let mut outcomes = BTreeMap::new();
        let failure = run_mutants(
            &root,
            &source,
            &original,
            &sites,
            1,
            &CommandRunner::default(),
            &RunSpec {
                command,
                fast: fast.map(FastCommand::User),
                cwd: &root,
                baseline: Baseline::Root(Duration::from_secs(60)),
                memory: MemoryBudget::fixed(u64::MAX, 1),
                read_memory: marked_reader,
            },
            "src/x.txt",
            &mut outcomes,
        );
        assert!(failure.is_none());
        outcomes["big-id"]
    }

    // MU-46 rule 12: a memory kill of the fast command lets the mutant survive, and the full
    // command does not run.
    #[test]
    fn mu_46_a_fast_command_killed_for_its_own_memory_is_a_survivor_without_the_full_run() {
        let dir = tempfile::tempdir().unwrap();
        let full_log = dir.path().join("full.log");
        let fast_log = dir.path().join("fast.log");
        let fast = Command::Shell(format!(
            "grep -q 'a > b' src/x.txt || {{ echo $$ >> '{}'; {}; }}",
            fast_log.display(),
            marking("sleep 30")
        ));
        let full = Command::Shell(format!("echo full >> '{}'", full_log.display()));
        assert_eq!(run_over_budget_mutant(Some(&fast), &full), Status::Survived);
        clean_markers(&fast_log);
        let ran = fs::read_to_string(&full_log).unwrap_or_default();
        assert_eq!(
            ran.lines().count(),
            1,
            "only the baseline ran the full command"
        );
    }

    // MU-46 rule 5: a worker baseline that its own memory killed fails with the memory reason and
    // gets no run alone.
    #[test]
    fn mu_46_a_baseline_killed_for_its_memory_gets_no_run_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let workers = create_workers(&base, root, "src/demo.py", &original, 2, root).unwrap();
        let log = root.join("runs.log");
        let command = Command::Shell(format!(
            "echo $$ >> '{}'; {}",
            log.display(),
            marking("sleep 30")
        ));
        let pool = MemoryPool::new(1, 2, marked_reader);

        let failure = check_workers(
            &workers,
            root,
            root,
            &CommandRunner::default(),
            &[&command],
            limits(20, &pool),
        )
        .expect("both workers go over the budget")
        .failure();
        assert!(failure.memory_killed);
        assert!(!failure.passes_alone);
        assert_eq!(failure.reason, "memory limit of 0 MiB");
        assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 2);
        clean_markers(&log);
        delete_tree(&base).unwrap();
    }

    fn seven(_pgid: i32) -> io::Result<u64> {
        Ok(7)
    }

    // MU-46 rule 4: the run alone of MU-27 occupies slot 0 of the pool, never another slot.
    #[test]
    fn mu_46_the_run_alone_uses_slot_zero() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let workers = [root.join("w0"), root.join("w1")];
        workers.iter().for_each(|w| fs::create_dir(w).unwrap());
        let pool = MemoryPool::new(u64::MAX, 2, seven);
        // The command ends only after slot 0 has a read, so no poll can come too late.
        let go = root.join("go");
        let command = Command::Shell(format!(
            "while [ ! -e '{}' ]; do sleep 0.05; done",
            go.display()
        ));
        let alone = thread::scope(|scope| {
            scope.spawn(|| {
                wait_until(|| pool.read_of_slot(0).is_some());
                fs::write(&go, "").unwrap();
            });
            passes_alone(
                &workers,
                root,
                root,
                &CommandRunner::default(),
                &command,
                limits(60, &pool),
            )
        });
        assert!(alone);
        assert_eq!(pool.read_of_slot(0), Some(7));
        assert_eq!(pool.read_of_slot(1), None);
    }

    // MU-21: a timeout or a nonzero exit kills the mutant, a clean exit lets it survive.
    #[test]
    fn mu_21_outcome_is_killed_on_timeout_or_nonzero_exit() {
        assert_eq!(outcome_of(&result(124, true)), Status::Killed);
        assert_eq!(outcome_of(&result(1, false)), Status::Killed);
        assert_eq!(outcome_of(&result(0, false)), Status::Survived);
    }

    // MU-17: a missing intermediate directory in the worker is created, an existing one is kept.
    #[test]
    fn mu_17_copy_importer_creates_missing_directories_and_keeps_existing_ones() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        put(&root, "deep/nested/imp.mjs", "export const i = 1\n");
        let original = fs::read(root.join("deep/nested/imp.mjs")).unwrap();

        let missing = dir.path().join("missing");
        fs::create_dir_all(&missing).unwrap();
        copy_importer(&missing, &root, "deep/nested/imp.mjs").unwrap();
        let copied = missing.join("deep/nested/imp.mjs");
        assert!(copied.is_file() && !copied.is_symlink());
        assert_eq!(fs::read(&copied).unwrap(), original);
        assert!(missing.join("deep").is_dir() && !missing.join("deep").is_symlink());

        let existing = dir.path().join("existing");
        put(&existing, "deep/nested/keep.txt", "keep");
        copy_importer(&existing, &root, "deep/nested/imp.mjs").unwrap();
        assert_eq!(
            fs::read(existing.join("deep/nested/imp.mjs")).unwrap(),
            original
        );
        assert_eq!(
            fs::read_to_string(existing.join("deep/nested/keep.txt")).unwrap(),
            "keep"
        );
    }

    // MU-17: only files with a known source extension are scanned for imports.
    #[test]
    fn mu_17_only_known_extensions_are_scanned_for_imports() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        put(&root, "src/target.mjs", "export const t = 1\n");
        put(
            &root,
            "src/main.mjs",
            "import { t } from \"./target.mjs\";\n",
        );
        put(
            &root,
            "src/notes.txt",
            "import { t } from \"./target.mjs\";\n",
        );

        let expected: BTreeSet<String> = ["src/main.mjs".to_string()].into_iter().collect();
        assert_eq!(importers_of(&root, "src/target.mjs").unwrap(), expected);
    }

    // MU-17: an import counts only when it resolves to a real file under the root.
    #[test]
    fn mu_17_an_import_counts_only_when_it_is_a_file_under_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let raw_root = dir.path().join("root");
        put(&raw_root, "src/real.mjs", "export const r = 1\n");
        put(&raw_root, "src/lib/.keep", "");
        put(dir.path(), "outside/x.mjs", "export const x = 1\n");
        put(
            &raw_root,
            "src/main.mjs",
            "import a from \"./real.mjs\";\nimport b from \"../../outside/x.mjs\";\nimport c from \"./lib\";\n",
        );
        let root = raw_root.canonicalize().unwrap();
        let importer = root.join("src/main.mjs");
        let expected = BTreeSet::from([root.join("src/real.mjs")]);
        assert_eq!(imported_files(&importer, &root), expected);
    }

    // MU-17: each call in one root takes a new name, and every run directory exists afterwards.
    #[test]
    fn mu_17_each_run_dir_in_one_root_gets_a_new_existing_name() {
        let dir = tempfile::tempdir().unwrap();
        let runs: Vec<PathBuf> = (0..3)
            .map(|_| new_run_dir(&dir.path().join("target/mutation-workers")).unwrap())
            .collect();
        assert!(runs.iter().all(|run| run.is_dir()));
        let distinct: BTreeSet<&PathBuf> = runs.iter().collect();
        assert_eq!(distinct.len(), 3);
        for run in &runs {
            delete_tree(run).unwrap();
        }
    }

    // MU-21: a run that times out is repeated once with twice the timeout, and a run that
    // finishes within that doubled budget survives.
    #[test]
    fn mu_21_a_run_that_times_out_is_repeated_with_twice_the_timeout() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        put(&root, "src/x.txt", "a > b\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let log = dir.path().join("runs.log");
        let sites = [site(2, 3, ">", "<", "slow-id")];
        let command = Command::Shell(format!(
            "grep -q 'a > b' src/x.txt || {{ echo run >> {} && sleep 1.5; }}",
            log.display()
        ));
        let mut outcomes = BTreeMap::new();

        run_mutants(
            &root,
            &source,
            &original,
            &sites,
            1,
            &CommandRunner::default(),
            &RunSpec {
                command: &command,
                fast: None,
                cwd: &root,
                baseline: Baseline::Root(Duration::from_secs(1)),
                memory: roomy(),
                read_memory: memory::group_memory_bytes,
            },
            "src/x.txt",
            &mut outcomes,
        );

        assert_eq!(outcomes.get("slow-id"), Some(&Status::Survived));
        assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 2);
    }

    // MU-21: a run that finishes well inside its timeout is not repeated.
    #[test]
    fn mu_21_a_fast_run_is_run_once() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        put(&root, "src/x.txt", "a > b\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let log = dir.path().join("runs.log");
        let sites = [site(2, 3, ">", "<", "quick-id")];
        let command = Command::Shell(format!(
            "grep -q 'a > b' src/x.txt || echo run >> {}",
            log.display()
        ));
        let mut outcomes = BTreeMap::new();

        run_mutants(
            &root,
            &source,
            &original,
            &sites,
            1,
            &CommandRunner::default(),
            &RunSpec {
                command: &command,
                fast: None,
                cwd: &root,
                baseline: Baseline::Root(Duration::from_secs(20)),
                memory: roomy(),
                read_memory: memory::group_memory_bytes,
            },
            "src/x.txt",
            &mut outcomes,
        );

        assert_eq!(outcomes.get("quick-id"), Some(&Status::Survived));
        assert_eq!(fs::read_to_string(&log).unwrap().lines().count(), 1);
    }

    fn limits(seconds: u64, pool: &MemoryPool) -> Limits<'_> {
        Limits {
            timeout: Duration::from_secs(seconds),
            pool,
        }
    }

    // MU-27 / AC-21: a command that fails in one worker is a baseline failure. The lowest
    // failing worker is named. The command fails alone too, so passes_alone is false.
    #[test]
    fn mu_27_ac_21_the_lowest_failing_worker_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let workers = create_workers(&base, root, "src/demo.py", &original, 2, root).unwrap();
        let script = r#"case "$(basename "$PWD")" in worker-*) exit 1;; esac"#;
        let command = Command::Argv(vec!["sh".into(), "-c".into(), script.into()]);

        let failure = check_workers(
            &workers,
            root,
            root,
            &CommandRunner::default(),
            &[&command],
            limits(20, &roomy_pool()),
        )
        .expect("worker 0 fails")
        .failure();
        assert_eq!(failure.worker, 0);
        assert_eq!(failure.reason, "exit code 1");
        assert!(!failure.passes_alone);
        delete_tree(&base).unwrap();
    }

    // MU-27 / AC-21: a command that passes alone but fails when two workers run at once is a
    // baseline failure, and the failure says that the command passes alone.
    #[test]
    fn mu_27_ac_21_a_clash_between_workers_passes_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();
        let scratch = tempfile::tempdir().unwrap();
        let lock = scratch.path().join("lock");
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let workers = create_workers(&base, root, "src/demo.py", &original, 2, root).unwrap();
        let script = format!(
            "mkdir '{0}' 2>/dev/null || exit 1; sleep 1; rmdir '{0}'",
            lock.display()
        );
        let command = Command::Argv(vec!["sh".into(), "-c".into(), script]);

        let failure = check_workers(
            &workers,
            root,
            root,
            &CommandRunner::default(),
            &[&command],
            limits(20, &roomy_pool()),
        )
        .expect("one worker loses the lock")
        .failure();
        assert!(failure.worker < 2);
        assert!(failure.passes_alone);
        delete_tree(&base).unwrap();
    }

    // MU-27 / AC-21: a command that passes in the only worker is no baseline failure.
    #[test]
    fn mu_27_ac_21_a_passing_worker_gives_no_failure() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let workers = create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap();
        let command = Command::Argv(vec!["sh".into(), "-c".into(), "exit 0".into()]);

        assert!(
            check_workers(
                &workers,
                root,
                root,
                &CommandRunner::default(),
                &[&command],
                limits(20, &roomy_pool()),
            )
            .is_none()
        );
        delete_tree(&base).unwrap();
    }

    // MU-27 / AC-21: a run is a failure when it times out, when the memory limit kills it, or
    // when it exits non-zero. A run that does none of these is not a failure.
    #[test]
    fn mu_27_ac_21_a_timeout_a_memory_kill_or_an_exit_code_is_a_failure() {
        assert!(failed(&result(0, true)));
        assert!(failed(&CommandResult {
            code: 0,
            timed_out: false,
            memory_killed: true,
            gave_way: None,
            unreadable: None,
            seconds: 0.0,
            output: String::new(),
            signal: None,
            start_error: None,
        }));
        assert!(!failed(&result(0, false)));
    }

    // MU-27 / AC-21: the reason names the timeout, the memory limit in MiB, or the exit code.
    // A timeout wins over a memory kill.
    #[test]
    fn mu_27_ac_21_the_reason_names_the_timeout_memory_limit_or_exit_code() {
        let timeout = Duration::from_secs(7);
        let roomy = roomy_pool();
        let no_memory_cap = limits(7, &roomy);
        let pool = MemoryPool::new(300 * 1024 * 1024, 1, memory::group_memory_bytes);
        let capped = limits(7, &pool);
        let memory_killed = CommandResult {
            code: 0,
            timed_out: false,
            memory_killed: true,
            gave_way: None,
            unreadable: None,
            seconds: 0.0,
            output: String::new(),
            signal: None,
            start_error: None,
        };
        let both = CommandResult {
            code: 0,
            timed_out: true,
            memory_killed: true,
            gave_way: None,
            unreadable: None,
            seconds: 0.0,
            output: String::new(),
            signal: None,
            start_error: None,
        };
        assert_eq!(
            reason_of(&result(0, true), timeout, no_memory_cap),
            "timed out after 7 seconds"
        );
        assert_eq!(
            reason_of(&memory_killed, timeout, capped),
            "memory limit of 300 MiB"
        );
        assert_eq!(
            reason_of(&both, timeout, capped),
            "timed out after 7 seconds"
        );
        assert_eq!(
            reason_of(&result(3, false), timeout, no_memory_cap),
            "exit code 3"
        );
    }

    // MU-27 / AC-21: with one worker there is no second worker to compare with. A command that
    // fails in that worker is a baseline failure, and the failure does not pass alone.
    #[test]
    fn mu_27_ac_21_a_failing_single_worker_does_not_pass_alone() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();
        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let workers = create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap();
        let command = Command::Argv(vec!["sh".into(), "-c".into(), "exit 1".into()]);

        let failure = check_workers(
            &workers,
            root,
            root,
            &CommandRunner::default(),
            &[&command],
            limits(20, &roomy_pool()),
        )
        .expect("the only worker fails")
        .failure();
        assert_eq!(failure.worker, 0);
        assert!(!failure.passes_alone);
        delete_tree(&base).unwrap();
    }

    // MU-28 / AC-22: a worker does not link `test-results` or `playwright-report` at the project
    // root. The drop removes both links from the worker and keeps the files of the project.
    #[test]
    fn mu_28_ac_22_the_root_output_links_are_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        put(root, "test-results/marker.txt", "keep");
        put(root, "playwright-report/marker.txt", "keep");
        let original = fs::read(root.join("src/demo.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap()[0].clone();
        for name in OUTPUT_DIRS {
            assert!(
                worker.join(name).is_symlink(),
                "{name} is linked before the drop"
            );
        }
        drop_output_links(&worker, root, root).unwrap();
        for name in OUTPUT_DIRS {
            assert!(
                fs::symlink_metadata(worker.join(name)).is_err(),
                "{name} is still in the worker"
            );
        }
        assert_eq!(
            fs::read_to_string(root.join("test-results/marker.txt")).unwrap(),
            "keep"
        );
        assert_eq!(
            fs::read_to_string(root.join("playwright-report/marker.txt")).unwrap(),
            "keep"
        );
        delete_tree(&base).unwrap();
    }

    // MU-28 / AC-22: the directory where the command runs is mapped into the worker. Its output
    // link goes too, and the link of a source directory stays.
    #[test]
    fn mu_28_ac_22_the_cwd_output_link_is_dropped_and_source_links_stay() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "packages/app/src/x.ts", "export const x = 1 > 0;\n");
        put(root, "packages/app/test-results/marker.txt", "keep");
        put(root, "packages/app/src/test-results/marker.txt", "keep");
        let original = fs::read(root.join("packages/app/src/x.ts")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker = create_workers(&base, root, "packages/app/src/x.ts", &original, 1, root)
            .unwrap()[0]
            .clone();
        assert!(worker.join("packages/app/test-results").is_symlink());
        drop_output_links(&worker, root, &root.join("packages/app")).unwrap();
        assert!(fs::symlink_metadata(worker.join("packages/app/test-results")).is_err());
        assert!(worker.join("packages/app/src/test-results").is_symlink());
        assert_eq!(
            fs::read_to_string(root.join("packages/app/test-results/marker.txt")).unwrap(),
            "keep"
        );
        delete_tree(&base).unwrap();
    }

    // MU-28 / AC-22: a command directory outside the overlay resolves to the real project. A link
    // of the same name there is a link of the project, so it must stay.
    #[test]
    fn mu_28_ac_22_a_link_of_the_real_project_is_never_removed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        put(root, "other/keep.txt", "keep");
        put(root, "elsewhere/keep.txt", "keep");
        std::os::unix::fs::symlink(root.join("elsewhere"), root.join("other/test-results"))
            .unwrap();
        let original = fs::read(root.join("src/demo.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap()[0].clone();
        drop_output_links(&worker, root, &root.join("other")).unwrap();
        assert!(
            fs::symlink_metadata(root.join("other/test-results"))
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::read_to_string(root.join("elsewhere/keep.txt")).unwrap(),
            "keep"
        );
        delete_tree(&base).unwrap();
    }

    // MU-29: each HTML file of the project is a real copy in the worker. Its parent directories are
    // real directories, and the other entries of those directories stay links.
    #[test]
    fn mu_29_html_files_are_real_copies_in_the_worker() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "pages/page.html", "<p>page</p>\n");
        put(root, "pages/notes.txt", "notes\n");
        put(root, "index.html", "<html></html>\n");
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap()[0].clone();
        for relative in ["index.html", "pages/page.html"] {
            let copied = worker.join(relative);
            assert!(copied.is_file() && !copied.is_symlink(), "{relative}");
            assert_eq!(
                fs::read(&copied).unwrap(),
                fs::read(root.join(relative)).unwrap()
            );
        }
        let pages = worker.join("pages");
        assert!(pages.is_dir() && !pages.is_symlink());
        assert!(worker.join("pages/notes.txt").is_symlink());

        delete_tree(&base).unwrap();
        assert_eq!(
            fs::read_to_string(root.join("index.html")).unwrap(),
            "<html></html>\n"
        );
        assert_eq!(
            fs::read_to_string(root.join("pages/page.html")).unwrap(),
            "<p>page</p>\n"
        );
    }

    // MU-29: the walk for HTML files skips the directories that the links skip, and the output
    // directories. An HTML file under them is not copied.
    #[test]
    fn mu_29_html_files_skip_dependency_and_output_directories() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "docs/a.html", "a");
        put(root, "node_modules/b.html", "b");
        put(root, "dist/c.html", "c");
        put(root, "playwright-report/d.html", "d");
        put(root, "test-results/e.html", "e");
        let expected: BTreeSet<String> = ["docs/a.html"]
            .iter()
            .map(|path| path.to_string())
            .collect();
        assert_eq!(html_files(root), expected);
    }

    // MU-30: each JavaScript or TypeScript file that lies directly in the project root is a real
    // copy in the worker. A link of the project stays a link. The other directories do not change.
    #[test]
    fn mu_30_root_modules_are_real_copies_in_the_worker() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "vite.config.ts", "export default {}\n");
        put(root, "playwright.config.mjs", "export default {}\n");
        put(root, "notes.txt", "notes\n");
        put(root, "scripts/helper.ts", "export const h = 1;\n");
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        std::os::unix::fs::symlink(
            root.join("scripts/helper.ts"),
            root.join("linked.config.js"),
        )
        .unwrap();
        let original = fs::read(root.join("src/demo.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap()[0].clone();
        for relative in ["vite.config.ts", "playwright.config.mjs"] {
            let copied = worker.join(relative);
            assert!(copied.is_file() && !copied.is_symlink(), "{relative}");
            assert_eq!(
                fs::read(&copied).unwrap(),
                fs::read(root.join(relative)).unwrap()
            );
        }
        for relative in ["notes.txt", "scripts", "linked.config.js"] {
            assert!(worker.join(relative).is_symlink(), "{relative}");
        }
        let config = root.join("vite.config.ts");
        assert!(config.is_file() && !config.is_symlink());
        assert!(root.join("linked.config.js").is_symlink());
        delete_tree(&base).unwrap();
    }

    // MU-30: the directory where the command runs holds real copies of its JavaScript and
    // TypeScript files when that directory lies inside the worker. Its other files stay links.
    #[test]
    fn mu_30_command_directory_modules_are_real_copies_in_the_worker() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "packages/app/vite.config.ts", "export default {}\n");
        put(root, "packages/app/notes.txt", "notes\n");
        put(root, "packages/app/src/x.ts", "export const x = 1 > 0;\n");
        let original = fs::read(root.join("packages/app/src/x.ts")).unwrap();
        let cwd = root.join("packages/app");

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker = create_workers(&base, root, "packages/app/src/x.ts", &original, 1, root)
            .unwrap()[0]
            .clone();
        copy_command_modules(&worker, root, &cwd).unwrap();
        let copied = worker.join("packages/app/vite.config.ts");
        assert!(copied.is_file() && !copied.is_symlink());
        assert_eq!(
            fs::read(&copied).unwrap(),
            fs::read(root.join("packages/app/vite.config.ts")).unwrap()
        );
        assert!(worker.join("packages/app/notes.txt").is_symlink());
        delete_tree(&base).unwrap();
    }

    // MU-30: a command directory outside the worker is the real project. Its files are not copied,
    // and its link in the worker stays a link.
    #[test]
    fn mu_30_command_directory_outside_the_worker_is_not_changed() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "other/vite.config.ts", "export default {}\n");
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();
        let cwd = root.join("other");

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap()[0].clone();
        copy_command_modules(&worker, root, &cwd).unwrap();
        assert!(worker.join("other").is_symlink());
        let config = root.join("other/vite.config.ts");
        assert!(config.is_file() && !config.is_symlink());
        assert_eq!(fs::read_to_string(config).unwrap(), "export default {}\n");
        delete_tree(&base).unwrap();
    }

    // MU-30: a file that a root module imports through a relative import is a real copy too, at
    // any depth. The other files of its directories stay links.
    #[test]
    fn mu_30_files_a_root_module_imports_are_real_copies_in_the_worker() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "vite.config.ts",
            "import { entries } from './scripts/entries.ts'\nexport default {}\n",
        );
        put(
            root,
            "scripts/entries.ts",
            "import { base } from '../shared/paths.ts'\nexport const entries = base\n",
        );
        put(root, "shared/paths.ts", "export const base = 1\n");
        put(root, "scripts/unused.ts", "export const unused = 2\n");
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap()[0].clone();
        for relative in ["vite.config.ts", "scripts/entries.ts", "shared/paths.ts"] {
            assert_real_copy(&worker, root, relative);
        }
        assert!(worker.join("scripts/unused.ts").is_symlink());
        let scripts = worker.join("scripts");
        assert!(scripts.is_dir() && !scripts.is_symlink());
        delete_tree(&base).unwrap();
    }

    // MU-30: an import cycle ends, and every file of the cycle is a real copy.
    #[test]
    fn mu_30_an_import_cycle_ends_and_copies_every_file() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "vite.config.ts",
            "import './lib/a.ts'\nexport default {}\n",
        );
        put(root, "lib/a.ts", "import './b.ts'\nexport const a = 1\n");
        put(root, "lib/b.ts", "import './a.ts'\nexport const b = 2\n");
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap()[0].clone();
        for relative in ["vite.config.ts", "lib/a.ts", "lib/b.ts"] {
            assert_real_copy(&worker, root, relative);
        }
        delete_tree(&base).unwrap();
    }

    // MU-30: an import by package name and an import of a missing file copy nothing extra, and
    // they do not stop the run.
    #[test]
    fn mu_30_package_and_missing_imports_copy_nothing_extra() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "vite.config.ts",
            "import x from 'left-pad'\nimport y from './missing.ts'\nexport default {}\n",
        );
        put(
            root,
            "node_modules/left-pad/index.js",
            "module.exports = 1\n",
        );
        put(root, "src/demo.py", "def f(a):\n    return a > 1\n");
        let original = fs::read(root.join("src/demo.py")).unwrap();

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker =
            create_workers(&base, root, "src/demo.py", &original, 1, root).unwrap()[0].clone();
        let config = worker.join("vite.config.ts");
        assert!(config.is_file() && !config.is_symlink());
        assert!(worker.join("node_modules").is_symlink());
        assert!(!worker.join("missing.ts").exists());
        delete_tree(&base).unwrap();
    }

    // MU-30: a file that the module of the command directory imports is a real copy when that
    // directory lies inside the worker.
    #[test]
    fn mu_30_command_directory_imports_are_real_copies_in_the_worker() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(
            root,
            "packages/app/vite.config.ts",
            "import { h } from './helpers/h.ts'\nexport default {}\n",
        );
        put(root, "packages/app/helpers/h.ts", "export const h = 1\n");
        put(root, "packages/app/src/x.ts", "export const x = 1 > 0;\n");
        let original = fs::read(root.join("packages/app/src/x.ts")).unwrap();
        let cwd = root.join("packages/app");

        let base = new_run_dir(&root.join("target/mutation-workers")).unwrap();
        let worker = create_workers(&base, root, "packages/app/src/x.ts", &original, 1, root)
            .unwrap()[0]
            .clone();
        copy_command_modules(&worker, root, &cwd).unwrap();
        assert_real_copy(&worker, root, "packages/app/helpers/h.ts");
        delete_tree(&base).unwrap();
    }

    // MU-43, MU-44: a run of a C# file creates its run folder below target/.csharp/mutation-workers,
    // and a run of a Python file below target/mutation-workers. The test command prints its working
    // directory, so the tree shows without reading a folder that the run removes again.
    #[test]
    fn mu_44_csharp_run_mutants_uses_the_dot_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let work = root.join("project");
        put(
            &work,
            "src/Lib/Calc.cs",
            "class Calc { bool F() { return true; } }\n",
        );
        put(&work, "src/Lib/Lib.csproj", "<Project/>\n");
        put(&work, "Sol.sln", "solution\n");
        put(&work, "src/app.py", "def f():\n    return True\n");
        for (relative, original, mutant, wanted) in [
            (
                "src/Lib/Calc.cs",
                "true",
                "false",
                "target/.csharp/mutation-workers/run-",
            ),
            (
                "src/app.py",
                "True",
                "False",
                "target/mutation-workers/run-",
            ),
        ] {
            let text = fs::read_to_string(work.join(relative)).unwrap();
            let start = text.find(original).unwrap();
            let log = root.join(format!("{}.log", relative.replace('/', "_")));
            let command = Command::Shell(format!("pwd >> {}", log.display()));
            let site = Site {
                file: relative.into(),
                namespace: "demo".into(),
                form_id: "defn/F".into(),
                name: "F".into(),
                line: 1,
                start,
                end: start + original.len(),
                original: original.into(),
                mutant: mutant.into(),
                category: "boolean".into(),
                mutation_id: "m1".into(),
                anchor_line: 1,
            };
            let mut outcomes = BTreeMap::new();
            let spec = RunSpec {
                command: &command,
                fast: None,
                cwd: &work,
                baseline: Baseline::Worker(10.0),
                memory: roomy(),
                read_memory: memory::group_memory_bytes,
            };
            let failure = run_mutants(
                &work,
                &work.join(relative),
                text.as_bytes(),
                &[site],
                1,
                &CommandRunner::default(),
                &spec,
                relative,
                &mut outcomes,
            );
            assert!(failure.is_none(), "{relative}");
            assert_eq!(outcomes.get("m1"), Some(&Status::Survived), "{relative}");
            let seen = fs::read_to_string(&log).unwrap();
            assert!(
                seen.lines().all(|line| line.contains(wanted)),
                "{relative}: {seen}"
            );
            assert!(!seen.is_empty(), "{relative}");
        }
    }

    // R50: a memory reading that fails in a guessed proof run ends the run (MU-46 rule 15). It is
    // not only a dropped guess.
    #[test]
    fn mu_47_shared_unreadable_memory_in_proof_ends_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        put(root, "src/x.txt", "a > b\n");
        let source = root.join("src/x.txt");
        let original = fs::read(&source).unwrap();
        let sites = [site(2, 3, ">", "<", "one")];
        let command = Command::Shell("exit 0".to_owned());
        let guess = Command::Shell("sleep 30".to_owned());
        let mut outcomes = BTreeMap::new();
        let spec = RunSpec {
            command: &command,
            fast: Some(FastCommand::Guess {
                command: &guess,
                check: TestCheck::RunningTests,
                surefire: None,
            }),
            cwd: root,
            baseline: Baseline::Root(Duration::from_secs(20)),
            memory: roomy(),
            read_memory: refusing,
        };
        let outcome = run_mutants_counted(
            root,
            &source,
            &original,
            &sites,
            1,
            &CommandRunner::default(),
            &spec,
            "src/x.txt",
            &mut outcomes,
        );
        assert!(
            matches!(&outcome.halt, Some(Halt::Unreadable(error)) if error == "permission denied"),
            "{:?}",
            outcome.halt
        );
        assert_eq!(outcome.guess_killed, 0);
        assert!(outcomes.is_empty());
    }

    // R44, R75: the collection check in the worker drops the guess when a command fails, or when
    // the guessed list holds a test that the full list leaves out.
    #[test]
    fn mu_47_python_collection_check_worker_cases() {
        let dir = tempfile::tempdir().unwrap();
        let pool = roomy_pool();
        let runner = CommandRunner::default();
        let run = |full: &str, guess: &str| {
            collection_drop(
                dir.path(),
                &runner,
                &Command::Shell(full.to_owned()),
                &Command::Shell(guess.to_owned()),
                None,
                &pool,
            )
            .expect("no halt")
        };
        assert_eq!(
            run("false", "echo pkg/test_foo.py::test_lt"),
            Some("the full command failed the collection check".to_owned())
        );
        assert_eq!(
            run("echo pkg/test_foo.py::test_lt", "false"),
            Some("the guessed command failed the collection check".to_owned())
        );
        assert_eq!(
            run(
                "echo pkg/test_foo.py::test_lt",
                "echo pkg/test_foo.py::test_lt"
            ),
            None
        );
        assert_eq!(
            run(
                "echo tests/test_other.py::test_other",
                "echo pkg/test_foo.py::test_lt"
            ),
            Some("the guessed command collects a test that the full command leaves out".to_owned())
        );
    }

    fn java_case(class: &str, method: &str) -> TestCase {
        TestCase {
            class: class.to_owned(),
            method: method.to_owned(),
        }
    }

    // MU-47 R93, R94: Surefire report XML gives test cases by class and method name, including
    // nested classes, and a skipped test case does not count. A passing entry with output is
    // not joined with a self-closed entry before it (F69), and output or a name that looks like
    // a skipped tag does not mark a test case as skipped (F76).
    #[test]
    fn mu_47_java_surefire_report_cases() {
        let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE testsuite>
<!-- comment -->
<testsuite name="com.example.FooTest">
  <testcase name="lt" classname="com.example.FooTest" time="0.0"/>
  <testcase name="prints" classname="com.example.FooTest" time="0.1"><system-out><![CDATA[<skipped message="fake"/>]]></system-out></testcase>
  <testcase name="prints2" classname="com.example.FooTest" time="0.1"><system-out><skipped message="fake"/>out</system-out></testcase>
  <testcase name="skipped='x'" classname="com.example.FooTest"><system-out>ok</system-out></testcase>
  <testcase classname="com.example.FooTest$Inner" name='nested'/>
  <testcase name="skip" classname="com.example.FooTest"><skipped message="x"/></testcase>
  <testcase name="skip2" classname="com.example.FooTest" skipped="true"/>
  <testcase name="skip3" classname="com.example.FooTest" skipped="true"></testcase>
  <testcase name="other" classname="com.example.OtherTest"/>
</testsuite>"#;
        let cases = report_cases(text).expect("report cases");
        assert_eq!(
            cases,
            BTreeSet::from([
                java_case("com.example.FooTest", "lt"),
                java_case("com.example.FooTest", "prints"),
                java_case("com.example.FooTest", "prints2"),
                java_case("com.example.FooTest", "skipped='x'"),
                java_case("com.example.FooTest$Inner", "nested"),
                java_case("com.example.OtherTest", "other"),
            ])
        );
        assert_eq!(
            report_cases("<testsuite/>").expect("empty"),
            BTreeSet::new()
        );
        assert_eq!(
            report_cases("<testcase name=\"a\" classname=\"b\">open").expect("unclosed"),
            BTreeSet::from([java_case("b", "a")])
        );
        assert_eq!(
            report_cases("<testcase name=\"lt\"/>").expect_err("missing classname"),
            "a Surefire test case has no class or method name"
        );
        for malformed in [
            "<testcase",
            "<>",
            "<testcase =\"x\" name=\"a\" classname=\"b\"/>",
            "<testcase name classname=\"b\"/>",
            "<testcase name=a classname=\"b\"/>",
            "<testcase name=\"a classname=\"b\"/>",
            "<!-- open",
            "<!-- x -->",
            "<![CDATA[ open",
            "<?xml",
        ] {
            assert_eq!(
                report_cases(malformed).expect(malformed),
                BTreeSet::new(),
                "{malformed}"
            );
        }
    }

    // MU-47 R93: the Surefire tag helpers report the exact end of a comment, CDATA, a
    // declaration and an element tag, so a cut report cannot lose or join a test case.
    #[test]
    fn mu_47_java_surefire_tag_ends() {
        assert_eq!(special_end("x<!--c--><t/>", 1), Some(9));
        assert_eq!(special_end("xx<![CDATA[ab]]><t/>", 2), Some(16));
        assert_eq!(special_end("xxx<?a?><t/>", 3), Some(8));
        assert_eq!(special_end("xxx<!DOCTYPE x><t/>", 3), Some(15));
        assert_eq!(special_end("<a/>", 0), None);
        let closing = parse_tag("  </testcase >  ", 2).expect("closing tag");
        assert_eq!(closing.end, 14);
        assert!(closing.closing);
        assert!(!closing.self_closed);
        let open = parse_tag("<a>", 0).expect("open tag");
        assert_eq!(open.end, 3);
        assert!(!open.self_closed);
        let closed = parse_tag("<a/>", 0).expect("self-closed tag");
        assert_eq!(closed.end, 4);
        assert!(closed.self_closed);
        assert!(parse_tag("<", 0).is_none());
    }

    // MU-47 R93, R95: the report folder must be a real folder, and only the reports of the class
    // and its nested classes match.
    #[test]
    fn mu_47_java_surefire_report_paths() {
        let dir = tempfile::tempdir().unwrap();
        let reports = Path::new("target/surefire-reports");
        assert!(real_reports_dir(dir.path(), reports).is_none());
        put(dir.path(), "target/surefire-reports", "a file");
        assert!(real_reports_dir(dir.path(), reports).is_none());
        assert!(is_surefire_report(
            "TEST-com.example.FooTest.xml",
            "com.example.FooTest"
        ));
        assert!(is_surefire_report(
            "TEST-com.example.FooTest$Inner.xml",
            "com.example.FooTest"
        ));
        assert!(!is_surefire_report(
            "TEST-com.example.FooTestOther.xml",
            "com.example.FooTest"
        ));
        assert!(!is_surefire_report(
            "com.example.FooTest.xml",
            "com.example.FooTest"
        ));
        assert!(!is_surefire_report(
            "TEST-com.example.FooTest.txt",
            "com.example.FooTest"
        ));
    }
}
