// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! C# coverage: run `dotnet test` with the coverlet collector for each solution,
//! then merge the LCOV report of each test project into one `lcov.info` (CR-42).
//! A test project without the collector gets it for one short window: the files
//! are copied to a snapshot, restored from a drop guard, and recovered by the
//! next run after a kill (CR-43).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt::Write;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{attempt, clean_dir, coverage_report, exit_warning, run_shell, warn, Cmd};
use crate::discover::{language_of, resolve, SKIP_DIRS};

const COLLECTOR: &str = "XPlat Code Coverage";
const LCOV_FORMAT: &str =
    "DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov";
const COVERAGE_INFO: &str = "coverage.info";
const RESTORE: &str = ".crapper-csharp-restore";
const MUTATOR_RESTORE: &str = ".mutator-csharp-restore";
const PID_FILE: &str = "pid.txt";
const ABSENT_FILE: &str = "absent.txt";
const ROOT: &str = "root";
const ABOVE: &str = "above";

pub(crate) fn cover_csharp(root: &Path, files: &[PathBuf]) -> Result<(), String> {
    cover_csharp_with(root, files, &mut run_shell, &mut warn, &mut live_process)
}

fn cover_csharp_with(
    root: &Path,
    files: &[PathBuf],
    exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(libc::pid_t) -> bool,
) -> Result<(), String> {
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

/// Recover the snapshot folder of a killed crapper run at the start of every run.
pub(crate) fn recover_csharp(root: &Path) {
    recover_with(root, &mut live_process, &mut warn);
}

/// Remove every C# report of an earlier run, so that no unit of this run, and no unit that
/// this run no longer visits, can score its functions with stale hits (CR-42).
fn clean_csharp_reports(root: &Path) {
    clean_dir(&root.join("target").join("coverage").join("csharp"));
}

/// The nearest folder of each selected C# file that holds one or more solution files.
fn solution_units(root: &Path, files: &[PathBuf]) -> Vec<PathBuf> {
    let mut units = BTreeSet::new();
    for file in files {
        if language_of(file) != Some("csharp") {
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
        if current == root {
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

fn is_solution(path: &Path) -> bool {
    matches!(
        path.extension().and_then(OsStr::to_str),
        Some("sln" | "slnx")
    )
}

fn cover_unit_with(
    root: &Path,
    unit: &Path,
    exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(libc::pid_t) -> bool,
) -> Result<(), String> {
    let report = coverage_report(root, unit, "csharp")?;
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
    if let Err(err) = fs::create_dir_all(&report_dir) {
        notify(&format!(
            "Could not prepare {}: {err}",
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
    );
    Ok(())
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
    exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(libc::pid_t) -> bool,
) {
    let raw = run.report_dir.join("raw");
    let installed = match install_collector(run.root, run.unit, run.solution, exec, notify, check) {
        Install::None => false,
        Install::Skipped => return,
        Install::Ready(mut guard) => {
            guard.restore();
            true
        }
    };
    let code = exec(
        &dotnet_test_command(run.solution, &raw, installed),
        run.unit,
    );
    if let Some(message) = exit_warning("C#", code, Some(run.unit)) {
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
}

fn dotnet_test_command(solution: &Path, raw: &Path, no_restore: bool) -> Cmd {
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
    Cmd::Argv(parts)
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
/// Only `SF`, `DA`, `BRDA`, and `end_of_record` lines are written again (CR-42).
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
/// file above the root below `above/` (CR-43).
struct SnapshotFile {
    path: PathBuf,
    mirror: PathBuf,
    before: Option<Vec<u8>>,
}

/// Puts each snapshot file back, deletes each file that was absent, and deletes the
/// snapshot folder. It runs on a normal end, on an early return, and on a panic (CR-43).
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
    exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
    notify: &mut dyn FnMut(&str),
    check: &mut dyn FnMut(libc::pid_t) -> bool,
) -> Install {
    let projects = projects_without_collector(root, unit);
    if projects.is_empty() {
        return Install::None;
    }
    if let Some((project, path)) = linked_change(root, &projects) {
        notify(&linked_warning(&project, &path));
        return Install::Skipped;
    }
    if !claim(root, unit, notify) {
        return Install::Skipped;
    }
    if let Some(pid) = live_pid(&mutator_restore(root), check) {
        notify(&mutator_busy_warning(root, unit, pid));
        delete_snapshot(root);
        return Install::Skipped;
    }
    let mut guard = Guard {
        root: root.to_path_buf(),
        files: Some(snapshot_files(root, &projects)),
    };
    write_before(&guard);
    for project in &projects {
        notify(&install_notice(project));
        let code = exec(&add_command(project), unit);
        if code != 0 {
            write_after(&guard);
            notify(&add_warning(project, code));
            guard.restore();
            return Install::Skipped;
        }
    }
    write_after(&guard);
    let code = exec(&restore_command(solution), unit);
    if code != 0 {
        guard.restore();
        if let Some(message) = exit_warning("C#", code, Some(unit)) {
            notify(&message);
        }
        return Install::Skipped;
    }
    Install::Ready(guard)
}

/// The test projects below the unit that do not name the collector, directly or in
/// a `Directory.Build.props` up to the project root (CR-43).
fn projects_without_collector(root: &Path, unit: &Path) -> Vec<PathBuf> {
    let mut projects = Vec::new();
    collect_projects(unit, &mut projects);
    projects.sort();
    projects.retain(|project| !collector_present(root, project));
    projects
}

/// Reads the test project files below the unit. The search enters no link to a folder and
/// keeps no link to a project file: the add would change the file that the link names,
/// which can sit outside the unit, and recovery refuses a link at the last part (CR-43).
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

fn is_test_project(path: &Path) -> bool {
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
/// the root when the range up to the root holds none (CR-43).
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
/// recovery follows no link, so the unit gets no add (CR-43).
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

fn snapshot_files(root: &Path, projects: &[PathBuf]) -> Vec<SnapshotFile> {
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

fn snapshot_file(root: &Path, path: PathBuf) -> SnapshotFile {
    let mirror = mirror_of(root, &path);
    let before = fs::read(&path).ok();
    SnapshotFile {
        path,
        mirror,
        before,
    }
}

/// The name of a copy below `before/` and `after/`: the path below the root below `root/`,
/// or the absolute path of a file above the root without its leading `/` below `above/`,
/// so that the two name spaces never meet (CR-43).
fn mirror_of(root: &Path, path: &Path) -> PathBuf {
    match path.strip_prefix(root) {
        Ok(relative) => Path::new(ROOT).join(relative),
        Err(_) => Path::new(ABOVE).join(path.strip_prefix("/").unwrap_or(path)),
    }
}

/// The path that a copy name restores: the root and the name below `root/`, or the absolute
/// path of a file below `above/` (CR-43).
fn snapshot_dest(root: &Path, mirror: &Path) -> PathBuf {
    match mirror.strip_prefix(ABOVE) {
        Ok(rest) => Path::new("/").join(rest),
        Err(_) => root.join(mirror.strip_prefix(ROOT).unwrap_or(mirror)),
    }
}

/// Claim the own snapshot folder with one rename, so that no run ever sees it without its
/// `pid.txt`. A folder that already exists belongs to another crapper run (CR-43). A
/// temporary folder that the run cannot make gives its real error, not the warning of
/// another run (CR-43).
fn claim(root: &Path, unit: &Path, notify: &mut dyn FnMut(&str)) -> bool {
    let tmp = tmp_restore(root, own_pid());
    if let Err(err) = make_claim_folder(root, &tmp) {
        let _ = fs::remove_dir_all(&tmp);
        notify(&format!(
            "Could not make the C# snapshot folder {}: {err}",
            restore_dir(root).display()
        ));
        return false;
    }
    if fs::rename(&tmp, restore_dir(root)).is_ok() {
        return true;
    }
    let _ = fs::remove_dir_all(&tmp);
    let holder = read_pid(&restore_dir(root).join(PID_FILE));
    notify(&crapper_busy_warning(root, unit, holder));
    false
}

/// Makes the own `.tmp-<pid>` folder with its `pid.txt`. Only a dead run with this process
/// ID can have left the folders that it deletes (CR-43).
fn make_claim_folder(root: &Path, tmp: &Path) -> std::io::Result<()> {
    let pid = own_pid();
    fs::create_dir_all(root.join("target"))?;
    let _ = fs::remove_dir_all(old_restore(root, pid));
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
    let restore = restore_dir(&guard.root);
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
    let restore = restore_dir(&guard.root);
    write_copies(&restore, "after", &refs, &mut || {});
}

/// Writes the `before/` or `after/` copies. Another run can delete or claim the snapshot
/// folder during the install window. The folder then stays gone, and no copy makes it again
/// without the `pid.txt` of this run (CR-43). `window` runs before the temporary folder is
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
/// and makes its own, so a copy must not write into that one (CR-43).
fn owns(restore: &Path) -> bool {
    restore.is_dir() && read_pid(&restore.join(PID_FILE)) == Some(own_pid())
}

/// Makes the folders of one copy below `tmp`, one component at a time, so that a snapshot
/// folder that another run deleted stays gone. `create_dir_all` would make it again (CR-43).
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

fn add_command(project: &Path) -> Cmd {
    Cmd::Argv(vec![
        "dotnet".to_string(),
        "add".to_string(),
        project.display().to_string(),
        "package".to_string(),
        "coverlet.collector".to_string(),
    ])
}

fn restore_command(solution: &Path) -> Cmd {
    Cmd::Argv(vec![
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

fn add_warning(project: &Path, code: i32) -> String {
    install_warning(project, &format!("dotnet add package exit {code}"))
}

fn linked_warning(project: &Path, path: &Path) -> String {
    install_warning(project, &format!("{} is a symbolic link", path.display()))
}

/// The warning of an install that runs no add, with the reason in the parentheses (CR-43).
fn install_warning(project: &Path, reason: &str) -> String {
    format!(
        "coverlet.collector could not be added to {} ({reason}). C# coverage will score 0%.",
        project.display()
    )
}

fn crapper_busy_warning(root: &Path, unit: &Path, pid: Option<libc::pid_t>) -> String {
    format!(
        "Another crapper run (process {}) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
        process_name(pid),
        root.display(),
        unit.display(),
        restore_dir(root).display()
    )
}

fn mutator_busy_warning(root: &Path, unit: &Path, pid: libc::pid_t) -> String {
    format!(
        "A mutator run (process {}) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
        pid,
        root.display(),
        unit.display(),
        mutator_restore(root).display()
    )
}

fn process_name(pid: Option<libc::pid_t>) -> String {
    pid.map_or_else(|| "unknown".to_string(), |pid| pid.to_string())
}

fn restore_dir(root: &Path) -> PathBuf {
    root.join("target").join(RESTORE)
}

fn mutator_restore(root: &Path) -> PathBuf {
    root.join("target").join(MUTATOR_RESTORE)
}

fn tmp_restore(root: &Path, pid: libc::pid_t) -> PathBuf {
    root.join("target").join(format!("{RESTORE}.tmp-{pid}"))
}

fn old_restore(root: &Path, pid: libc::pid_t) -> PathBuf {
    root.join("target").join(format!("{RESTORE}.old-{pid}"))
}

fn kept_restore(root: &Path) -> PathBuf {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|span| span.as_secs())
        .unwrap_or_default();
    root.join("target")
        .join(format!("{RESTORE}-kept-{seconds}"))
}

fn own_pid() -> libc::pid_t {
    std::process::id() as libc::pid_t
}

/// The null signal 0 written without a literal: a `0` written here would give the
/// mutation gate a `1` mutant, and `1` is SIGHUP (CR-43, EVIDENCE §45).
fn live_process(pid: libc::pid_t) -> bool {
    let result = unsafe { libc::kill(pid, libc::c_int::default()) };
    result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

fn read_pid(path: &Path) -> Option<libc::pid_t> {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| parse_pid(&text))
}

/// A whole number above 0 that fits `libc::pid_t`; anything else counts as dead.
fn parse_pid(text: &str) -> Option<libc::pid_t> {
    let pid = text.trim().parse::<libc::pid_t>().ok()?;
    (pid > 0).then_some(pid)
}

fn live_pid(folder: &Path, check: &mut dyn FnMut(libc::pid_t) -> bool) -> Option<libc::pid_t> {
    let pid = read_pid(&folder.join(PID_FILE))?;
    check(pid).then_some(pid)
}

fn recover_with(
    root: &Path,
    check: &mut dyn FnMut(libc::pid_t) -> bool,
    notify: &mut dyn FnMut(&str),
) {
    let root = resolve(root);
    let restore = restore_dir(&root);
    if live_pid(&restore, check).is_some() {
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
        // run, and the message names it (CR-43, R122).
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
/// recovery neither makes nor deletes a file there (CR-43). `None` means that a copy that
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
    if relative.starts_with(ABOVE) {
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
/// folder, so recovery goes on with the next file (CR-43).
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
/// file that the install does not copy (CR-43).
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
    match mirror.strip_prefix(ABOVE) {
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
/// the root, so recovery writes only that file, and makes and deletes none there (CR-43).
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
                // no file (CR-43).
                .filter(|name| !name.starts_with(ABOVE) && snapshot_copy_name(root, name))
                .collect()
        })
        .unwrap_or_default()
}

/// Restores one left file, and returns whether it wrote or deleted it. A destination whose
/// last part is a link, or whose folder below the root is one, stays as it is: another file
/// answers to the name, and recovery must not change it through the link (CR-43).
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
/// folder outside it (CR-43).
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
        None => remove_if_present(path),
    }
    true
}

/// Makes each folder below the root on the way to `rest`, one component at a time, so a
/// name cannot make a folder outside the root. A link is no folder: the write would leave
/// the root (CR-43).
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

fn remove_if_present(path: &Path) {
    if path.is_file() {
        attempt(
            &format!("Could not remove {}", path.display()),
            fs::remove_file(path),
        );
    }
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
        Err(err) if err.kind() == ErrorKind::NotFound => return,
        Err(err) => {
            notify(&format!("Could not keep {}: {err}", folder.display()));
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
/// names a half-deleted folder (CR-43).
fn delete_snapshot(root: &Path) {
    delete_snapshot_with(root, own_pid());
}

fn delete_snapshot_with(root: &Path, pid: libc::pid_t) {
    let restore = restore_dir(root);
    if restore.exists() {
        let old = old_restore(root, pid);
        delete_dir(&old);
        if fs::rename(&restore, &old).is_ok() {
            delete_dir(&old);
        }
    }
}

fn delete_dir(path: &Path) {
    let _ = fs::remove_dir_all(path);
}

/// The `.tmp-<n>` and `.old-<n>` folders of runs that are gone (CR-43).
fn delete_leftovers(root: &Path, check: &mut dyn FnMut(libc::pid_t) -> bool) {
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
    Pid(libc::pid_t),
}

fn leftover_pid(name: &str) -> Leftover {
    let rest = name
        .strip_prefix(&format!("{RESTORE}.tmp-"))
        .or_else(|| name.strip_prefix(&format!("{RESTORE}.old-")));
    match rest {
        Some(text) => parse_pid(text).map_or(Leftover::Dead, Leftover::Pid),
        None => Leftover::None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    type Calls = Vec<(Cmd, PathBuf)>;

    fn write(root: &Path, relative: &str, text: &str) -> PathBuf {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    /// The reports folder of a `dotnet test` argument vector.
    fn raw_of(cmd: &Cmd) -> PathBuf {
        let Cmd::Argv(parts) = cmd else {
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

    /// Run the runner with a fake `exec` and collect every warning it prints.
    fn cover_with(
        root: &Path,
        files: &[PathBuf],
        exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
    ) -> (Result<(), String>, Vec<String>) {
        cover_with_check(root, files, exec, &mut |_pid| false)
    }

    fn cover_with_check(
        root: &Path,
        files: &[PathBuf],
        exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
        check: &mut dyn FnMut(libc::pid_t) -> bool,
    ) -> (Result<(), String>, Vec<String>) {
        let mut warnings = Vec::new();
        let result = cover_csharp_with(
            root,
            files,
            exec,
            &mut |message| {
                warnings.push(message.to_string());
            },
            check,
        );
        (result, warnings)
    }

    fn recover_messages(root: &Path, check: &mut dyn FnMut(libc::pid_t) -> bool) -> Vec<String> {
        let mut messages = Vec::new();
        recover_with(root, check, &mut |message| {
            messages.push(message.to_string())
        });
        messages
    }

    fn argv_of(cmd: &Cmd) -> Vec<String> {
        match cmd {
            Cmd::Argv(parts) => parts.clone(),
            Cmd::Shell(text) => vec![text.clone()],
        }
    }

    fn is_add(cmd: &Cmd) -> bool {
        argv_of(cmd).get(1).map(String::as_str) == Some("add")
    }

    fn is_restore(cmd: &Cmd) -> bool {
        argv_of(cmd).get(1).map(String::as_str) == Some("restore")
    }

    fn is_test(cmd: &Cmd) -> bool {
        argv_of(cmd).get(1).map(String::as_str) == Some("test")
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

    fn dead(_pid: libc::pid_t) -> bool {
        false
    }

    /// The single `-kept-` folder of `target/`, which a recovery of a left file leaves.
    fn kept_folder(root: &Path) -> PathBuf {
        let kept: Vec<String> = fs::read_dir(root.join("target"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(&format!("{RESTORE}-kept-")))
            .collect();
        assert_eq!(kept.len(), 1, "{kept:?}");
        root.join("target").join(&kept[0])
    }

    /// A left snapshot folder, with `before/`, as a killed run leaves it.
    fn left_snapshot(root: &Path, pid: Option<&str>) -> PathBuf {
        let folder = restore_dir(root);
        fs::create_dir_all(folder.join("before")).unwrap();
        if let Some(pid) = pid {
            fs::write(folder.join(PID_FILE), pid).unwrap();
        }
        folder
    }

    // CR-42: a project with no solution has no unit, so nothing runs and the warning names
    // the missing solution. A directory with a solution name is no solution, a file of
    // another language makes no unit, and the search stops at the project root.
    #[test]
    fn cr_42_csharp_warns_and_skips_without_a_solution() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&root, std::slice::from_ref(&board), &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        });
        assert_eq!(done, Ok(()));
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);
        assert_eq!(cover_csharp(&root, &[board]), Ok(()));

        fs::create_dir_all(root.join("Fake.sln")).unwrap();
        let mut calls = Calls::new();
        let (done, warnings) =
            cover_with(&root, &[root.join("src/Demo/Board.cs")], &mut |cmd, cwd| {
                calls.push((cmd.clone(), cwd.to_path_buf()));
                0
            });
        assert_eq!(done, Ok(()));
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);

        let outer = root.join("outer");
        write(&outer, "Outer.sln", "");
        let inner = outer.join("inner");
        let board = write(&inner, "Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&inner, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        });
        assert_eq!(done, Ok(()));
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);

        let other = resolve(&tempdir().unwrap().keep());
        fs::write(other.join("Demo.sln"), "").unwrap();
        let app = write(&other, "src/app.py", "print(1)\n");
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&other, &[app], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        });
        assert_eq!(done, Ok(()));
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);
    }

    // CR-42: a skipped run leaves no stale report, so its functions cannot score with the
    // hits of an earlier run.
    #[test]
    fn cr_42_csharp_clears_a_stale_report_without_a_solution() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        });
        assert_eq!(done, Ok(()));
        assert!(calls.is_empty());
        assert_eq!(warnings, vec!["No .sln or .slnx; skipping C# coverage."]);
        assert!(!root.join("target/coverage/csharp").exists());
    }

    // CR-42: a unit that this run no longer visits loses its report, so its functions cannot
    // score with the hits of an earlier run while another unit runs.
    #[test]
    fn cr_42_csharp_clears_a_stale_report_of_a_skipped_unit() {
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
        let (done, warnings) = cover_with(&root, &files, &mut |cmd, _: &Path| {
            write_report(
                &raw_of(cmd),
                "one",
                "SF:a/src/One.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert!(warnings.is_empty());
        assert_eq!(
            fs::read_to_string(root.join("target/coverage/csharp/a/lcov.info")).unwrap(),
            "SF:a/src/One.cs\nDA:1,1\nend_of_record\n"
        );
        assert!(!root.join("target/coverage/csharp/b").exists());
        assert!(!lcov(&root).exists());
    }

    // CR-42: the run goes to the nearest solution, in the unit, with the collector and the
    // LCOV format; a non-zero exit warns and still reads the coverage of the run.
    #[test]
    fn cr_42_csharp_runs_dotnet_test_at_the_nearest_solution() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/deep/Board.cs", "class Board {}\n");
        let raw = root.join("target/coverage/csharp/raw");
        let expected = Cmd::Argv(vec![
            "dotnet".to_string(),
            "test".to_string(),
            root.join("Demo.sln").display().to_string(),
            "--collect".to_string(),
            "XPlat Code Coverage".to_string(),
            "--results-directory".to_string(),
            raw.display().to_string(),
            "--".to_string(),
            "DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov"
                .to_string(),
        ]);
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&root, std::slice::from_ref(&board), &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/deep/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert!(warnings.is_empty());
        assert_eq!(calls, vec![(expected, root.clone())]);

        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(cmd),
                "two",
                "SF:src/Demo/deep/Board.cs\nDA:1,4\nend_of_record\n",
            );
            1
        });
        assert_eq!(done, Ok(()));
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

    // CR-42: each solution runs one time, in its own folder, for all files that it holds.
    #[test]
    fn cr_42_csharp_runs_each_solution_once() {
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
        let (done, warnings) = cover_with(&root, &files, &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/One.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert!(warnings.is_empty());
        let cwds: Vec<PathBuf> = calls.iter().map(|(_, cwd)| cwd.clone()).collect();
        assert_eq!(cwds, vec![root.clone(), root.join("svc")]);
    }

    // CR-42: a folder with two solutions, a .sln and a .slnx, is skipped with a warning
    // that names the folder, and its stale report is gone.
    #[test]
    fn cr_42_csharp_warns_and_skips_two_solutions_in_one_folder() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        });
        assert_eq!(done, Ok(()));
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

    // CR-42: the report of each test project is merged into one lcov.info that keeps each
    // SF path as coverlet wrote it, and the raw folder is deleted.
    #[test]
    fn cr_42_csharp_merges_project_reports() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            let raw = raw_of(cmd);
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
        assert_eq!(done, Ok(()));
        assert!(warnings.is_empty());
        assert_eq!(
            fs::read_to_string(lcov(&root)).unwrap(),
            "SF:src/Demo/Board.cs\nDA:5,1\nDA:6,3\nBRDA:6,0,0,1\nBRDA:6,0,1,0\nend_of_record\n"
        );
        assert!(!root.join("target/coverage/csharp/raw").exists());
    }

    // CR-42: the merged file holds only SF, DA, BRDA, and end_of_record lines, with the hits
    // of each line and each branch added up, and the other LCOV lines left out. Coverlet
    // writes integer hits only (EVIDENCE §31), so the test feeds integer hits only.
    #[test]
    fn cr_42_csharp_merge_adds_line_and_branch_hits() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            let raw = raw_of(cmd);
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
        assert_eq!(done, Ok(()));
        assert!(warnings.is_empty());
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

    // CR-42: an exit 0 that wrote no coverage.info warns with the unit name, writes no
    // lcov.info, and leaves every function of the unit at 0%.
    #[test]
    fn cr_42_csharp_missing_report_warns_and_scores_zero() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            write(&raw_of(cmd), "notes.txt", "no report\n");
            0
        });
        assert_eq!(done, Ok(()));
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

    // CR-43: a project that names the collector in its file or in a
    // Directory.Build.props gets no install, and the test run does not say --no-restore.
    #[test]
    fn cr_43_csharp_no_install_when_the_collector_is_present() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert!(warnings.is_empty());
        assert_eq!(calls.len(), 1);
        assert!(is_test(&calls[0].0));
        let argv = argv_of(&calls[0].0);
        assert_eq!(argv[3], "--collect");
        assert!(!argv.contains(&"--no-restore".to_string()));
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a collector in a Directory.Build.props above the project counts as present, so
    // the unit gets no install.
    #[test]
    fn cr_43_csharp_collector_in_directory_build_props_is_present() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(cmd),
                "two",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert!(warnings.is_empty());
        assert_eq!(calls.len(), 1);
        assert!(is_test(&calls[0].0));
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: an MSTest.Sdk project is a test project with and without a version, so both
    // get the add; a class library without a test marker, a link, and a file that is not
    // text get none.
    #[test]
    fn cr_43_csharp_mstest_sdk_project_is_a_test_project() {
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
        // A project file that the port cannot read as text is no test project, so it gets no
        // add either.
        fs::write(root.join("broken/NotUtf8.csproj"), [0xff, 0xfe]).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            calls.push((cmd.clone(), root.clone()));
            if is_add(cmd) {
                append(&PathBuf::from(&argv_of(cmd)[2]), "<!-- added -->\n");
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings.len(), 2);
        let added: Vec<Vec<String>> = calls
            .iter()
            .filter(|(cmd, _)| is_add(cmd))
            .map(|(cmd, _)| argv_of(cmd))
            .collect();
        assert_eq!(added, vec![add_argv(&versioned), add_argv(&plain)]);
    }

    // CR-43: the add is announced, it takes no version, the project file is back before
    // the test run, and the test run says --no-restore.
    #[test]
    fn cr_43_csharp_installs_the_collector_and_announces_it() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let raw = root.join("target/coverage/csharp/raw");
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            calls.push((cmd.clone(), root.clone()));
            if is_add(cmd) {
                append(&project, "<!-- coverlet.collector -->\n");
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            assert_eq!(fs::read(&project).unwrap(), original);
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            1
        });
        assert_eq!(done, Ok(()));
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
                "DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov"
                    .to_string(),
            ]
        );
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(!restore_dir(&root).exists());
        assert!(root.join("target").is_dir());
    }

    // CR-43: the add, the restore, and the test run go in that order, and the file holds
    // its first bytes when the test run starts.
    #[test]
    fn cr_43_csharp_runs_add_restore_put_back_then_test_without_restore() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut seen = Vec::new();
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            let argv = argv_of(cmd);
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
                        &raw_of(cmd),
                        "one",
                        "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
                    );
                    0
                }
            }
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(seen, vec!["add", "restore", "test"]);
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a test run after an install that writes no coverage.info warns and writes no report.
    #[test]
    fn cr_43_csharp_install_without_a_report_warns() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                append(&project, "<!-- coverlet.collector -->\n");
            }
            0
        });
        assert_eq!(done, Ok(()));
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

    // CR-43: two test projects of one solution share one snapshot, which is written once
    // before the first add and once after the second, and both files are back at the test.
    #[test]
    fn cr_43_csharp_two_test_projects_share_one_snapshot() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                adds += 1;
                let before = restore_dir(&root).join("before");
                assert!(before.is_dir());
                assert!(!restore_dir(&root).join("after").is_dir());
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
            if is_restore(cmd) {
                return 0;
            }
            assert_eq!(fs::read(&first).unwrap(), first_original);
            assert_eq!(fs::read(&second).unwrap(), second_original);
            assert_eq!(fs::read(&props).unwrap(), props_original);
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings.len(), 2);
        assert_eq!(adds, 2);
        assert_eq!(fs::read(&first).unwrap(), first_original);
        assert_eq!(fs::read(&second).unwrap(), second_original);
        assert_eq!(fs::read(&props).unwrap(), props_original);
    }

    // CR-43: the snapshot reaches each Directory.Packages.props from the project folder up
    // to the project root, and each one comes back.
    #[test]
    fn cr_43_csharp_snapshot_reaches_the_project_root() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                append(&project, "<!-- coverlet.collector -->\n");
                append(
                    &upper,
                    "<PackageVersion Include=\"coverlet.collector\" />\n",
                );
                append(&top, "<PackageVersion Include=\"coverlet.collector\" />\n");
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            assert_eq!(fs::read(&upper).unwrap(), upper_original);
            assert_eq!(fs::read(&top).unwrap(), top_original);
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&upper).unwrap(), upper_original);
        assert_eq!(fs::read(&top).unwrap(), top_original);
    }

    // CR-43: the add walks above the project root for a central package file, so the
    // snapshot holds the nearest Directory.Packages.props above the root under `above/`,
    // and the guard puts its bytes back.
    #[test]
    fn cr_43_csharp_snapshot_holds_the_props_above_the_root() {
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
        let mirror = restore_dir(&root)
            .join("before/above")
            .join(above.strip_prefix("/").unwrap());
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                assert_eq!(fs::read(&mirror).unwrap(), original);
                append(&project, "<!-- coverlet.collector -->\n");
                drop_final_newline(&above);
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            assert_eq!(fs::read(&above).unwrap(), original);
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&above).unwrap(), original);
    }

    // CR-43: a central package file up to the root is the nearest one that the add takes, so
    // no file above the root joins the snapshot.
    #[test]
    fn cr_43_csharp_snapshot_stops_at_a_props_below_the_root() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                assert!(!restore_dir(&root).join("before/above").exists());
                append(&props, "<!-- coverlet.collector -->\n");
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            assert_eq!(fs::read(&props).unwrap(), original);
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&props).unwrap(), original);
        assert_eq!(fs::read_to_string(&above).unwrap(), "above");
    }

    // CR-43: recovery restores a file above the root from the `above/` mirror of its
    // absolute path, and the message names that absolute path.
    #[test]
    fn cr_43_csharp_next_run_restores_a_props_above_the_root() {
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
        assert!(!restore_dir(&root).exists());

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
            .filter(|name| name.starts_with(&format!("{RESTORE}-kept-")))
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

    // CR-43: the lock file beside the project file joins the snapshot, because the add
    // rewrites it (EVIDENCE §14), and it comes back.
    #[test]
    fn cr_43_csharp_snapshot_holds_the_lock_file() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                append(&project, "<!-- coverlet.collector -->\n");
                fs::write(&lock, "{\"version\": 1, \"coverlet.collector\": {}}\n").unwrap();
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            assert_eq!(fs::read(&lock).unwrap(), original);
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&lock).unwrap(), original);
    }

    // CR-43: the restore writes bytes, not XML, so it puts back the final newline that the
    // add strips from Directory.Packages.props (EVIDENCE §4).
    #[test]
    fn cr_43_csharp_restore_keeps_the_final_newline() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                append(&project, "<!-- coverlet.collector -->\n");
                drop_final_newline(&props);
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            assert!(fs::read_to_string(&props)
                .unwrap()
                .ends_with("</Project>\n"));
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert!(fs::read_to_string(&props)
            .unwrap()
            .ends_with("</Project>\n"));
    }

    // CR-43: a failed add warns with the project and the exit code, restores the files, and
    // runs no dotnet restore and no dotnet test.
    #[test]
    fn cr_43_csharp_failed_add_warns_and_skips() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            calls.push((cmd.clone(), root.clone()));
            if is_add(cmd) {
                append(&project, "<!-- coverlet.collector -->\n");
                return 1;
            }
            0
        });
        assert_eq!(done, Ok(()));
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
        assert!(calls
            .iter()
            .all(|(cmd, _)| !is_restore(cmd) && !is_test(cmd)));
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a failed dotnet restore puts the files back, gives the shared exit warning, and
    // runs no dotnet test.
    #[test]
    fn cr_43_csharp_failed_restore_puts_back_and_warns() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            calls.push((cmd.clone(), root.clone()));
            if is_add(cmd) {
                append(&project, "<!-- coverlet.collector -->\n");
                return 0;
            }
            4
        });
        assert_eq!(done, Ok(()));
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
        assert!(calls.iter().all(|(cmd, _)| !is_test(cmd)));
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a panic in the injected exec still runs the drop guard and puts the files back.
    #[test]
    fn cr_43_csharp_restores_on_a_panic() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            cover_with(&root, &[board], &mut |cmd, _: &Path| {
                if is_add(cmd) {
                    append(&project, "<!-- coverlet.collector -->\n");
                    panic!("the add died");
                }
                0
            })
        }));
        assert!(outcome.is_err());
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: the project search does not go into a link to a folder, so a link back to the
    // unit ends, and a test project behind a link gets no add while the real one gets one.
    #[test]
    fn cr_43_csharp_project_search_does_not_follow_a_link() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                added.push(argv_of(cmd)[2].clone());
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(added, vec![project.display().to_string()]);
        assert_eq!(warnings, vec![install_notice(&project)]);
    }

    // CR-43: the project search keeps no project file that is a link, so the add never
    // changes the file that the link names, one project gets one add, and a killed run
    // leaves no name that recovery refuses and blames on the user (F32).
    #[test]
    fn cr_43_csharp_project_search_skips_a_linked_project_file() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                added.push(argv_of(cmd)[2].clone());
                return 0;
            }
            if is_restore(cmd) {
                return 0;
            }
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(added, vec![project.display().to_string()]);
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read(&target).unwrap(), original);
    }

    // CR-43: a lock file that is a link stops the install, because the add would change the
    // file that the link names and recovery follows no link. No add runs, the warning names
    // the file, and the file that the link names keeps its bytes (F34).
    #[test]
    fn cr_43_csharp_install_skips_a_linked_lock_file() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            calls.push((cmd.clone(), root.clone()));
            0
        });
        assert_eq!(done, Ok(()));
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a central package file above the root that is a link stops the install too, so
    // the add writes through no link and the file that the link names keeps its bytes (F34).
    #[test]
    fn cr_43_csharp_install_skips_a_linked_props_above_the_root() {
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
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            calls.push((cmd.clone(), root.clone()));
            0
        });
        assert_eq!(done, Ok(()));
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: another crapper run holds the own snapshot folder, so the claim fails, the temp
    // folder goes, and the warning names the process and the folder.
    #[test]
    fn cr_43_csharp_install_skips_while_another_run_holds_the_snapshot() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let holder = restore_dir(&root);
        fs::create_dir_all(&holder).unwrap();
        fs::write(holder.join(PID_FILE), "1").unwrap();
        let mut calls = Calls::new();
        let mut checked = false;
        let (done, warnings) = cover_with_check(
            &root,
            &[board],
            &mut |cmd, _: &Path| {
                calls.push((cmd.clone(), root.clone()));
                0
            },
            &mut |_pid| {
                checked = true;
                true
            },
        );
        assert_eq!(done, Ok(()));
        assert!(calls.is_empty());
        assert!(!checked);
        assert_eq!(
            warnings,
            vec![format!(
                "Another crapper run (process 1) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
                root.display(),
                root.display(),
                restore_dir(&root).display()
            )]
        );
        assert_eq!(fs::read_to_string(holder.join(PID_FILE)).unwrap(), "1");
        assert!(!tmp_restore(&root, own_pid()).exists());
    }

    // CR-43: a holder folder without a readable pid.txt counts as another run, names
    // `unknown`, and skips the unit with no add.
    #[test]
    fn cr_43_csharp_install_warns_unknown_for_a_folder_without_a_pid() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let holder = restore_dir(&root);
        fs::create_dir_all(&holder).unwrap();
        fs::write(holder.join(PID_FILE), "").unwrap();
        let mut calls = Calls::new();
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            calls.push((cmd.clone(), root.clone()));
            0
        });
        assert_eq!(done, Ok(()));
        assert!(calls.is_empty());
        assert_eq!(
            warnings,
            vec![format!(
                "Another crapper run (process unknown) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
                root.display(),
                root.display(),
                restore_dir(&root).display()
            )]
        );
    }

    // CR-43: a claim that cannot make its temporary folder reports the real error, not the
    // warning of another crapper run, and the unit is skipped.
    #[test]
    fn cr_43_csharp_claim_failure_names_the_real_error() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        fs::create_dir_all(root.join("target")).unwrap();
        fs::write(tmp_restore(&root, own_pid()), "stuck").unwrap();
        let mut warnings = Vec::new();
        let claimed = claim(&root, &root, &mut |message| {
            warnings.push(message.to_string())
        });
        assert!(!claimed);
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert!(
            warnings[0].starts_with(&format!(
                "Could not make the C# snapshot folder {}: ",
                restore_dir(&root).display()
            )),
            "{warnings:?}"
        );
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a live mutator run holds its snapshot folder, so the own folder goes in the
    // delete order, no add runs, and the warning names the mutator folder and its process.
    // The check sees the own pid.txt first, which pins the order that keeps both tools safe.
    #[test]
    fn cr_43_csharp_install_backs_off_from_a_live_mutator_run() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mutator = mutator_restore(&root);
        fs::create_dir_all(&mutator).unwrap();
        fs::write(mutator.join(PID_FILE), "777").unwrap();
        let own = own_pid();
        let own_pid_text = own.to_string();
        let mut calls = Calls::new();
        let (done, warnings) = cover_with_check(
            &root,
            &[board],
            &mut |cmd, _: &Path| {
                calls.push((cmd.clone(), root.clone()));
                0
            },
            &mut |pid| {
                assert_eq!(
                    fs::read_to_string(restore_dir(&root).join(PID_FILE)).unwrap(),
                    own_pid_text
                );
                pid == 777
            },
        );
        assert_eq!(done, Ok(()));
        assert!(calls.is_empty());
        assert_eq!(
            warnings,
            vec![format!(
                "A mutator run (process 777) is changing the C# project files under {}. C# coverage of {} will score 0%. Its snapshot folder is {}/.",
                root.display(),
                root.display(),
                mutator_restore(&root).display()
            )]
        );
        assert!(!restore_dir(&root).exists());
        let leftovers: Vec<String> = fs::read_dir(root.join("target"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(RESTORE))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    // CR-43: a dead mutator folder, or one with an empty pid.txt, does not stop the install,
    // and no byte of it changes.
    #[test]
    fn cr_43_csharp_install_ignores_a_dead_mutator_folder() {
        for pid in ["777", ""] {
            let tmp = tempdir().unwrap();
            let root = resolve(tmp.path());
            write(&root, "Demo.sln", "");
            let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
            let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
            let mutator = mutator_restore(&root);
            fs::create_dir_all(mutator.join("before")).unwrap();
            fs::write(mutator.join(PID_FILE), pid).unwrap();
            fs::write(mutator.join("before/keep.txt"), "keep\n").unwrap();
            let mutator_bytes = fs::read(mutator.join(PID_FILE)).unwrap();
            let mut adds = 0;
            let mut seen_pid = None;
            let (done, warnings) = cover_with_check(
                &root,
                &[board],
                &mut |cmd, _: &Path| {
                    if is_add(cmd) {
                        adds += 1;
                        append(&project, "<!-- coverlet.collector -->\n");
                        return 0;
                    }
                    if is_restore(cmd) {
                        return 0;
                    }
                    write_report(
                        &raw_of(cmd),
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
            assert_eq!(done, Ok(()));
            assert_eq!(warnings, vec![install_notice(&project)]);
            assert_eq!(adds, 1);
            assert_eq!(seen_pid, if pid.is_empty() { None } else { Some(777) });
            assert_eq!(fs::read(mutator.join(PID_FILE)).unwrap(), mutator_bytes);
            assert_eq!(
                fs::read_to_string(mutator.join("before/keep.txt")).unwrap(),
                "keep\n"
            );
        }
    }

    // CR-43: the next run restores a folder that a killed run left: both copies, a half
    // written after/, the dead tmp and old folders, and its own pid folders are kept.
    #[test]
    fn cr_43_csharp_next_run_restores_a_left_snapshot() {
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
        assert!(!restore_dir(&root).exists());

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
        assert!(!restore_dir(&root).exists());

        let dead_tmp = tmp_restore(&root, 424242);
        let dead_old = old_restore(&root, 424242);
        let bad = root.join("target").join(format!("{RESTORE}.tmp-abc"));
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
        let own_tmp = tmp_restore(&root, own);
        let own_old = old_restore(&root, own);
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
        let (done, warnings) = cover_with_check(
            &root,
            &[board],
            &mut |cmd, _: &Path| {
                if is_add(cmd) {
                    append(&test, "<!-- coverlet.collector -->\n");
                    return 0;
                }
                if is_restore(cmd) {
                    return 0;
                }
                write_report(
                    &raw_of(cmd),
                    "one",
                    "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
                );
                0
            },
            &mut |pid| pid == own,
        );
        assert_eq!(done, Ok(()));
        assert_eq!(warnings, vec![install_notice(&test)]);
        let leftovers: Vec<String> = fs::read_dir(root.join("target"))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(RESTORE))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
    }

    // CR-43: a file that the user changed after the killed run keeps its bytes, and the
    // folder gets the -kept- name that the warning names.
    #[test]
    fn cr_43_csharp_left_snapshot_keeps_a_file_the_user_changed() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let project = write(&root, "tests/T/T.csproj", "user");
        let folder = left_snapshot(&root, Some("999"));
        write(&folder, "before/root/tests/T/T.csproj", "original");
        write(&folder, "after/root/tests/T/T.csproj", "edited");
        let messages = recover_messages(&root, &mut dead);
        assert_eq!(fs::read_to_string(&project).unwrap(), "user");
        assert!(!restore_dir(&root).exists());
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

    // CR-43: a half restored folder counts a file that equals its before copy as restored,
    // with no message, and restores the file that equals its after copy.
    #[test]
    fn cr_43_csharp_half_restored_files_count_as_restored() {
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: an empty pid.txt, a bad one, 0, -1, and none at all count as dead with no call
    // to the live check, and recovery restores the files and deletes the folder.
    #[test]
    fn cr_43_csharp_empty_pid_file_counts_as_dead() {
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
            assert!(!restore_dir(&root).exists());
        }
    }

    // CR-43: a live run keeps its files and its folder, and recovery prints nothing.
    #[test]
    fn cr_43_csharp_recovery_skips_a_live_run() {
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
        assert!(restore_dir(&root).exists());
    }

    // CR-43: recovery never reads, restores, renames, or deletes the mutator folder or its
    // tmp and old folders.
    #[test]
    fn cr_43_csharp_recovery_never_touches_the_mutator_folder() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "tests/T/T.csproj", "original");
        let mutator = mutator_restore(&root);
        write(&mutator, "pid.txt", "999");
        write(&mutator, "before/tests/T/T.csproj", "original");
        write(&mutator, "after/tests/T/T.csproj", "edited");
        let mutator_tmp = root
            .join("target")
            .join(format!("{MUTATOR_RESTORE}.tmp-999"));
        let mutator_old = root
            .join("target")
            .join(format!("{MUTATOR_RESTORE}.old-999"));
        for dir in [&mutator_tmp, &mutator_old] {
            fs::create_dir_all(dir).unwrap();
            fs::write(dir.join("note.txt"), "keep\n").unwrap();
        }
        let messages = recover_messages(&root, &mut dead);
        assert!(messages.is_empty());
        for (path, expected) in [
            (mutator.join(PID_FILE), "999"),
            (mutator.join("before/tests/T/T.csproj"), "original"),
            (mutator.join("after/tests/T/T.csproj"), "edited"),
            (mutator_tmp.join("note.txt"), "keep\n"),
            (mutator_old.join("note.txt"), "keep\n"),
        ] {
            assert_eq!(fs::read_to_string(path).unwrap(), expected);
        }
    }

    // CR-43: the real check calls this process alive.
    #[test]
    fn cr_43_csharp_live_check_finds_this_process() {
        assert!(live_process(own_pid()));
    }

    // CR-43: an ended child that its parent has waited for is dead (EVIDENCE §44).
    #[test]
    fn cr_43_csharp_live_check_calls_an_ended_child_dead() {
        let mut child = std::process::Command::new("sh")
            .arg("-c")
            .arg("exit 0")
            .spawn()
            .unwrap();
        let pid = child.id() as libc::pid_t;
        child.wait().unwrap();
        assert!(!live_process(pid));
    }

    // CR-43: EPERM means that the process exists (EVIDENCE §44).
    #[test]
    fn cr_43_csharp_live_check_counts_eperm_as_alive() {
        let result = unsafe { libc::kill(1, libc::c_int::default()) };
        let error = std::io::Error::last_os_error().raw_os_error();
        if result != -1 || error != Some(libc::EPERM) {
            eprintln!("skipping: PID 1 does not give EPERM here");
            return;
        }
        assert!(live_process(1));
    }

    // CR-43: every run recovers a left folder at its start, also a run with no coverage.
    #[test]
    fn cr_43_csharp_runs_recovery_at_the_start_of_every_run() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "app.py", "def run():\n    return 1\n");
        let props = write(&root, "Directory.Packages.props", "edited");
        let folder = left_snapshot(&root, Some(""));
        write(&folder, "before/root/Directory.Packages.props", "original");
        write(&folder, "after/root/Directory.Packages.props", "edited");
        let code = crate::cli::run(&[
            "--no-coverage".to_string(),
            "--root".to_string(),
            root.display().to_string(),
        ]);
        assert_eq!(code, 0);
        assert_eq!(fs::read_to_string(&props).unwrap(), "original");
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: recovery restores only the three file names that the install copies, so a
    // project that ships a snapshot folder cannot make a run write or delete another file.
    #[test]
    fn cr_43_csharp_recovery_restores_only_the_snapshot_names() {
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a name that is absolute, holds a parent step, or names a file outside the
    // snapshot names restores no file and deletes no file.
    #[test]
    fn cr_43_csharp_recovery_refuses_a_name_outside_the_root() {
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a name below `above/` is accepted only for a central package file in a folder
    // above the root, so a snapshot folder that a project ships writes and deletes no file
    // in another folder, and makes no folder on the way.
    #[test]
    fn cr_43_csharp_recovery_refuses_a_props_above_a_foreign_folder() {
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
        assert!(!restore_dir(&root).exists());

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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: the install snapshots above the root only a file that exists, so an `above/` name
    // is restored only from an `after/` copy that the adds left. A folder with no `after/`
    // keeps the bytes of the file that the adds wrote and gets the kept name (CR-43, F25).
    #[test]
    fn cr_43_csharp_recovery_keeps_an_above_props_without_after() {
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
        assert!(!restore_dir(&root).exists());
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

    // CR-43: the install records no absent file above the root, so a dead folder that names a
    // central package file in an ancestor folder where it does not exist leaves it absent
    // (CR-43, F25).
    #[test]
    fn cr_43_csharp_recovery_creates_no_props_above_the_root() {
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: a line of the absent list changes no file above the root, because the install
    // never snapshots an absent file there and makes no folder on the way (CR-43, F25).
    #[test]
    fn cr_43_csharp_recovery_keeps_an_above_props_named_absent() {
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: an `above/` name counts only for the nearest central package file above the root,
    // so a dead folder that names a farther ancestor folder writes no file there (CR-43, F25).
    #[test]
    fn cr_43_csharp_recovery_ignores_a_props_above_a_far_folder() {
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: recovery refuses a destination below the root whose last part is a link, so a
    // project that ships a linked project file cannot make it write outside the root. The
    // refused file counts as left: the folder gets the kept name, and the message names the
    // file and the folder that holds its bytes from before the run.
    #[test]
    fn cr_43_csharp_recovery_refuses_a_symlinked_project_file() {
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
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(!restore_dir(&root).exists());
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

    // CR-43: recovery refuses a destination below the root whose folder on the way is a
    // link, so a name like `root/<link>/Directory.Packages.props` writes no file outside
    // the root. The refused file counts as left, with its before copy in the kept folder.
    #[test]
    fn cr_43_csharp_recovery_refuses_a_props_below_a_linked_folder() {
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
        assert!(fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink());
        assert!(!restore_dir(&root).exists());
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

    // CR-43: recovery makes the folders below the root that are gone, so a project file
    // whose folder a user deleted comes back.
    #[test]
    fn cr_43_csharp_recovery_makes_the_folders_below_the_root() {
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: recovery does not follow a symbolic link in `before/`, so a hostile folder
    // cannot make it read or write through the link.
    #[test]
    fn cr_43_csharp_recovery_does_not_follow_a_symlink() {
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
        assert!(!restore_dir(&root).exists());
    }

    // CR-43: another run recovers the same dead folder and deletes it in the middle of this
    // recovery. A copy that is gone is not a file that did not exist: the run leaves the
    // file, goes on with the next one, and names no kept folder that is gone.
    #[test]
    fn cr_43_csharp_recovery_goes_on_when_the_folder_is_deleted() {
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
            .filter(|name| name.starts_with(&format!("{RESTORE}-kept-")))
            .collect();
        assert!(kept.is_empty(), "{kept:?}");

        // The same deletion after recovery kept a file: no kept folder exists, and the run
        // leaves that file and prints nothing about it.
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

    // CR-43: a copy of after/ that is gone is not a file that the run changed: recovery
    // leaves the file and goes on with the next one.
    #[test]
    fn cr_43_csharp_recovery_skips_a_file_whose_after_copy_is_gone() {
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

    // CR-43: the install copies the project files only after it owns the snapshot folder and
    // has read the mutator folder, so a run that restores during that time is not kept.
    #[test]
    fn cr_43_csharp_install_takes_the_before_copy_after_the_live_check() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read_to_string(&project).unwrap();
        fs::write(&project, format!("{original}<!-- other run -->\n")).unwrap();
        write(&root, "target/.mutator-csharp-restore/pid.txt", "424242");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut checked = Vec::new();
        let (done, warnings) = cover_with_check(
            &root,
            &[board],
            &mut |cmd, _: &Path| {
                if is_add(cmd) {
                    append(&project, "<!-- coverlet.collector -->\n");
                    return 0;
                }
                if is_restore(cmd) {
                    return 0;
                }
                write_report(
                    &raw_of(cmd),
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
        assert_eq!(done, Ok(()));
        assert_eq!(checked, vec![424242]);
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(fs::read_to_string(&project).unwrap(), original);
    }

    // CR-43: a run that recovers the folder during the install window deletes it, and the
    // install does not make it again without the pid.txt of its run.
    #[test]
    fn cr_43_csharp_install_does_not_recreate_a_deleted_snapshot_folder() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let project = test_project(&root, "tests/Demo.Tests/Demo.Tests.csproj");
        let original = fs::read(&project).unwrap();
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let folder = restore_dir(&root);
        let mut seen = Vec::new();
        let (done, warnings) = cover_with(&root, &[board], &mut |cmd, _: &Path| {
            if is_add(cmd) {
                append(&project, "<!-- coverlet.collector -->\n");
                fs::remove_dir_all(&folder).unwrap();
                return 0;
            }
            if is_restore(cmd) {
                seen.push(folder.exists());
                return 0;
            }
            write_report(
                &raw_of(cmd),
                "one",
                "SF:src/Demo/Board.cs\nDA:1,1\nend_of_record\n",
            );
            0
        });
        assert_eq!(done, Ok(()));
        assert_eq!(warnings, vec![install_notice(&project)]);
        assert_eq!(seen, vec![false]);
        assert_eq!(fs::read(&project).unwrap(), original);
        assert!(!folder.exists());
    }

    // CR-43: a copy never makes the snapshot folder again when another run deletes it during
    // the copy writes, so no run can take the new folder for a dead run's folder. It writes
    // nothing into the folder of another run either.
    #[test]
    fn cr_43_csharp_snapshot_copy_does_not_make_the_folder_again() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let restore = restore_dir(&root);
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
                .filter(|name| name.starts_with(RESTORE))
                .collect()
        };

        // The folder goes before its temporary folder is made.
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

        // The folder goes after the first copy, so no later copy makes it again.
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

        // The folder belongs to another run, so no copy writes into it.
        fs::create_dir_all(&restore).unwrap();
        fs::write(restore.join(PID_FILE), "999").unwrap();
        let mut windows = 0;
        write_copies(&restore, "before", &entries, &mut || windows += 1);
        assert_eq!(windows, 0);
        assert!(restore.join(PID_FILE).is_file());
        assert!(!restore.join("before").exists());
        assert!(!restore.join("before.tmp").exists());
    }

    // CR-43: a project in a folder named `above` below the root comes back at its own path,
    // and a central package file above the root comes back at its absolute path, because the
    // copies of the two name spaces sit below `root/` and `above/`.
    #[test]
    fn cr_43_csharp_recovery_restores_a_file_in_a_folder_named_above() {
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
        assert!(!restore_dir(&root).exists());
    }
}
