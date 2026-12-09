// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! C# coverage: run `dotnet test` with the coverlet collector for each solution,
//! then merge the LCOV report of each test project into one `lcov.info` (CR-42).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use super::{attempt, clean_dir, coverage_report, exit_warning, run_shell, warn, Cmd};
use crate::discover::{language_of, resolve};

const COLLECTOR: &str = "XPlat Code Coverage";
const LCOV_FORMAT: &str =
    "DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov";
const COVERAGE_INFO: &str = "coverage.info";

pub(crate) fn cover_csharp(root: &Path, files: &[PathBuf]) -> Result<(), String> {
    cover_csharp_with(root, files, &mut run_shell)
}

fn cover_csharp_with(
    root: &Path,
    files: &[PathBuf],
    exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
) -> Result<(), String> {
    let root = resolve(root);
    let units = solution_units(&root, files);
    if units.is_empty() {
        warn("No .sln or .slnx; skipping C# coverage.");
        return Ok(());
    }
    for unit in &units {
        cover_unit_with(&root, unit, exec)?;
    }
    Ok(())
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
) -> Result<(), String> {
    let solutions = solutions_in(unit);
    let [solution] = solutions.as_slice() else {
        warn(&format!(
            "More than one .sln or .slnx in {}. Skipping C# coverage there.",
            unit.display()
        ));
        return Ok(());
    };
    let report = coverage_report(root, unit, "csharp")?;
    let Some(report_dir) = report.parent().map(Path::to_path_buf) else {
        return Ok(());
    };
    clean_dir(&report_dir);
    if let Err(err) = fs::create_dir_all(&report_dir) {
        warn(&format!(
            "Could not prepare {}: {err}",
            report_dir.display()
        ));
        return Ok(());
    }
    let raw = report_dir.join("raw");
    let code = exec(&dotnet_test_command(solution, &raw), unit);
    if let Some(message) = exit_warning("C#", code, Some(unit)) {
        warn(&message);
    }
    let reports = coverage_info_files(&raw);
    if reports.is_empty() {
        warn(&format!(
            "dotnet test wrote no coverage.info for {}. C# coverage will score 0%.",
            unit.display()
        ));
    } else {
        write_merged(&reports, &report);
    }
    clean_dir(&raw);
    Ok(())
}

fn dotnet_test_command(solution: &Path, raw: &Path) -> Cmd {
    Cmd::Argv(vec![
        "dotnet".to_string(),
        "test".to_string(),
        solution.display().to_string(),
        "--collect".to_string(),
        COLLECTOR.to_string(),
        "--results-directory".to_string(),
        raw.display().to_string(),
        "--".to_string(),
        LCOV_FORMAT.to_string(),
    ])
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

    // CR-42: a project with no solution has no unit, so nothing runs. A directory with a
    // solution name is no solution, a file of another language makes no unit, and the search
    // stops at the project root.
    #[test]
    fn cr_42_csharp_warns_and_skips_without_a_solution() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        cover_csharp_with(&root, std::slice::from_ref(&board), &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        })
        .unwrap();
        assert!(calls.is_empty());
        assert_eq!(cover_csharp(&root, &[board]), Ok(()));

        fs::create_dir_all(root.join("Fake.sln")).unwrap();
        let mut calls = Calls::new();
        cover_csharp_with(&root, &[root.join("src/Demo/Board.cs")], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        })
        .unwrap();
        assert!(calls.is_empty());

        let outer = root.join("outer");
        write(&outer, "Outer.sln", "");
        let inner = outer.join("inner");
        let board = write(&inner, "Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        cover_csharp_with(&inner, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        })
        .unwrap();
        assert!(calls.is_empty());

        let other = resolve(&tempdir().unwrap().keep());
        fs::write(other.join("Demo.sln"), "").unwrap();
        let app = write(&other, "src/app.py", "print(1)\n");
        let mut calls = Calls::new();
        cover_csharp_with(&other, &[app], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        })
        .unwrap();
        assert!(calls.is_empty());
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
        let expected = dotnet_test_command(&root.join("Demo.sln"), &raw);
        let mut calls = Calls::new();
        cover_csharp_with(&root, std::slice::from_ref(&board), &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        })
        .unwrap();
        assert_eq!(calls, vec![(expected, root.clone())]);

        let mut calls = Calls::new();
        cover_csharp_with(&root, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            write_report(
                &raw_of(cmd),
                "two",
                "SF:src/Demo/deep/Board.cs\nDA:1,4\nend_of_record\n",
            );
            1
        })
        .unwrap();
        assert_eq!(calls.len(), 1);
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
        cover_csharp_with(&root, &files, &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        })
        .unwrap();
        let cwds: Vec<PathBuf> = calls.iter().map(|(_, cwd)| cwd.clone()).collect();
        assert_eq!(cwds, vec![root.clone(), root.join("svc")]);
    }

    // CR-42: a folder with two solutions, a .sln and a .slnx, is skipped.
    #[test]
    fn cr_42_csharp_warns_and_skips_two_solutions_in_one_folder() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        write(&root, "Demo.slnx", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        let mut calls = Calls::new();
        cover_csharp_with(&root, &[board], &mut |cmd, cwd| {
            calls.push((cmd.clone(), cwd.to_path_buf()));
            0
        })
        .unwrap();
        assert!(calls.is_empty());
    }

    // CR-42: the report of each test project is merged into one lcov.info that keeps each
    // SF path as coverlet wrote it, and the raw folder is deleted.
    #[test]
    fn cr_42_csharp_merges_project_reports() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        cover_csharp_with(&root, &[board], &mut |cmd, _: &Path| {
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
        })
        .unwrap();
        assert_eq!(
            fs::read_to_string(lcov(&root)).unwrap(),
            "SF:src/Demo/Board.cs\nDA:5,1\nDA:6,3\nBRDA:6,0,0,1\nBRDA:6,0,1,0\nend_of_record\n"
        );
        assert!(!root.join("target/coverage/csharp/raw").exists());
    }

    // CR-42: the merged file holds only SF, DA, BRDA, and end_of_record lines, with the hits
    // of each line and each branch added up, and the other LCOV lines left out.
    #[test]
    fn cr_42_csharp_merge_adds_line_and_branch_hits() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        cover_csharp_with(&root, &[board], &mut |cmd, _: &Path| {
            let raw = raw_of(cmd);
            write_report(
                &raw,
                "first",
                "TN:coverlet\nSF:Demo/Board.cs\nFN:6,Add\nFNDA:1,Add\nDA:6,1\nDA:7,2\nBRDA:6,0,0,2\nend_of_record\n",
            );
            write_report(
                &raw,
                "second",
                "SF:Demo/Other.cs\nDA:2,1\nend_of_record\nSF:Demo/Board.cs\nDA:6,3\nDA:8,1\nBRDA:6,0,0,5\nBRDA:6,0,1,-\nBRDA:6,0\nDA:x,1\n",
            );
            0
        })
        .unwrap();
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

    // CR-42: an exit 0 that wrote no coverage.info warns, writes no lcov.info, and leaves
    // every function of the unit at 0%.
    #[test]
    fn cr_42_csharp_missing_report_warns_and_scores_zero() {
        let tmp = tempdir().unwrap();
        let root = resolve(tmp.path());
        write(&root, "Demo.sln", "");
        let board = write(&root, "src/Demo/Board.cs", "class Board {}\n");
        cover_csharp_with(&root, &[board], &mut |cmd, _: &Path| {
            write(&raw_of(cmd), "notes.txt", "no report\n");
            0
        })
        .unwrap();
        assert!(!lcov(&root).exists());
        assert!(root.join("target/coverage/csharp").is_dir());
    }
}
