// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/analyze.py

//! Turn source files and coverage into CRAP entries.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::coverage_report::{CoverageBundle, CoverageDetail};
use crate::crap::{make_entry, sort_entries_with};
use crate::discover::{language_of, resolve};
use crate::languages::functions_in_file;
use crate::model::{Basis, Entry, Function};

/// `None` means coverage was not requested (`--no-coverage`). A function the report
/// does not mention scores 0%, so it sorts with the scored functions.
fn coverage_of(
    bundle: Option<&CoverageBundle>,
    function: &Function,
    nested: &[(u32, u32)],
) -> (Option<f64>, Basis, Option<CoverageDetail>) {
    match bundle {
        None => (None, Basis::None, None),
        Some(bundle) => match bundle.coverage_detail_excluding(function, nested) {
            Some(detail) => (Some(detail.percent), detail.basis, Some(detail)),
            None => (Some(0.0), Basis::None, None),
        },
    }
}

/// CR-39: the `(start_line, end_line)` span of each function of `all` nested in `function`.
/// A function's own span is not nested in itself; every other span must lie inside it.
fn nested_spans(function: &Function, all: &[Function]) -> Vec<(u32, u32)> {
    all.iter()
        .filter(|other| {
            (other.start_line, other.end_line) != (function.start_line, function.end_line)
                && other.start_line >= function.start_line
                && other.end_line <= function.end_line
        })
        .map(|other| (other.start_line, other.end_line))
        .collect()
}

/// The file relative to the project root as a `/`-joined path, else the file path.
fn source_path(file: &Path, root: &Path) -> String {
    let relative = file.strip_prefix(root).unwrap_or(file);
    relative.to_string_lossy().into_owned()
}

/// Python reads in text mode: `\r\n` and a lone `\r` both become `\n`.
fn read_source(file: &Path) -> Result<String, String> {
    let bytes = fs::read(file).map_err(|err| format!("cannot read {}: {err}", file.display()))?;
    Ok(String::from_utf8_lossy(&bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n"))
}

/// Whether the function holds one of `lines`, first and last line included.
/// `None` means every function counts (no `--lines`).
fn holds_a_line(function: &Function, lines: Option<&BTreeSet<u32>>) -> bool {
    lines.is_none_or(|lines| {
        lines
            .range(function.start_line..=function.end_line)
            .next()
            .is_some()
    })
}

/// A line of `--lines` that the notes of CR-46 name.
#[derive(Debug, PartialEq)]
pub struct LineNote {
    pub path: String,
    pub line: u32,
    pub past_end: bool,
}

/// CR-47: one function that the parser found in a selected file, before `--lines` removes any.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundFunction {
    pub path: String,
    pub name: String,
    pub start_line: u32,
    pub end_line: u32,
    pub file_lines: usize,
}

/// CR-47: the function and coverage detail behind one row of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct RowFacts {
    pub function: Function,
    pub nested: Vec<(u32, u32)>,
    pub detail: Option<CoverageDetail>,
}

/// What a run found: the entries, the functions of the selected files before `--lines`
/// removes any, and the lines of `--lines` that name no function.
#[derive(Debug)]
pub struct Analysis {
    pub entries: Vec<Entry>,
    pub rows: Vec<RowFacts>,
    pub functions: usize,
    pub line_notes: Vec<LineNote>,
    pub found: Vec<FoundFunction>,
}

/// Binds the selected sources to the bundle and stops on the first conflicting record.
fn check_conflicts(
    active: &mut CoverageBundle,
    resolved: &[PathBuf],
    root: &Path,
) -> Result<(), AnalyzeError> {
    let paths: Vec<String> = resolved
        .iter()
        .map(|file| source_path(file, root))
        .collect();
    active.bind_sources(&paths);
    for (file, path) in resolved.iter().zip(&paths) {
        if let Some(language) = language_of(file) {
            if let Some(message) = active.conflict_message(path, language) {
                return Err(AnalyzeError::Conflict(message));
            }
        }
    }
    Ok(())
}

/// CR-44: a coverage conflict stops the run with exit 5, any other analysis error with exit 1.
#[derive(Debug, PartialEq)]
pub enum AnalyzeError {
    Conflict(String),
    Other(String),
}

impl From<String> for AnalyzeError {
    fn from(message: String) -> Self {
        Self::Other(message)
    }
}

pub fn analyze_files(
    files: &[PathBuf],
    project_root: &Path,
    bundle: Option<&mut CoverageBundle>,
    lines: Option<&BTreeSet<u32>>,
) -> Result<Analysis, AnalyzeError> {
    let root = resolve(project_root);
    let resolved: Vec<PathBuf> = files.iter().map(|file| resolve(file)).collect();
    let mut bundle = bundle;
    if let Some(active) = bundle.as_deref_mut() {
        check_conflicts(active, &resolved, &root)?;
    }
    let coverage = bundle.as_deref();
    let root_text = root.to_string_lossy();
    let mut rows = Vec::new();
    let mut function_count = 0;
    let mut line_notes = Vec::new();
    let mut found = Vec::new();
    for file in &resolved {
        let Some(language) = language_of(file) else {
            continue;
        };
        let source = read_source(file)?;
        let relative = source_path(file, &root);
        let file_lines = source.lines().count();
        let functions = functions_in_file(language, &source, &relative, &root_text);
        function_count += functions.len();
        found.extend(functions.iter().map(|function| FoundFunction {
            path: relative.clone(),
            name: function.name.clone(),
            start_line: function.start_line,
            end_line: function.end_line,
            file_lines,
        }));
        if let Some(lines) = lines {
            line_notes.extend(notes_for_lines(lines, &functions, &source, &relative));
        }
        for function in &functions {
            if !holds_a_line(function, lines) {
                continue;
            }
            let nested = nested_spans(function, &functions);
            let (percent, basis, detail) = coverage_of(coverage, function, &nested);
            let entry = make_entry(function, percent, basis);
            let facts = RowFacts {
                function: function.clone(),
                nested,
                detail,
            };
            rows.push((entry, facts));
        }
    }
    let rows = sort_entries_with(rows);
    let (entries, rows): (Vec<Entry>, Vec<RowFacts>) = rows.into_iter().unzip();
    Ok(Analysis {
        entries,
        rows,
        functions: function_count,
        line_notes,
        found,
    })
}

fn notes_for_lines(
    lines: &BTreeSet<u32>,
    functions: &[Function],
    source: &str,
    path: &str,
) -> Vec<LineNote> {
    let line_count = source.lines().count() as u32;
    lines
        .iter()
        .filter_map(|&line| {
            let past_end = line > line_count;
            if past_end {
                return Some(LineNote {
                    path: path.to_string(),
                    line,
                    past_end,
                });
            }
            let held = functions
                .iter()
                .any(|function| function.start_line <= line && line <= function.end_line);
            (!held).then(|| LineNote {
                path: path.to_string(),
                line,
                past_end,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    // CR-12: path normalization finishes on a path with ordinary characters. This test sorts
    // first among the unit tests, so a runaway loop fails the test binary instead of hanging it.
    #[test]
    fn cr_12_path_normalization_terminates_on_ordinary_characters() {
        use crate::coverage_report::CoverageBundle;
        use std::sync::mpsc;
        use std::time::Duration;

        let (done, waiting) = mpsc::channel();
        std::thread::spawn(move || {
            let mut bundle = CoverageBundle::default();
            bundle.bind_sources(&["./app.py".to_string()]);
            let _ = done.send(());
        });
        if waiting.recv_timeout(Duration::from_secs(1)).is_err() {
            eprintln!("path normalization did not finish within one second");
            std::process::exit(1);
        }
    }

    // CR-4, CR-10
    #[test]
    fn cr_4_cr_10_without_a_bundle_entries_have_no_coverage_and_no_crap() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/app.py"), "def run():\n    return 1\n").unwrap();
        let entries = analyze_files(&[root.join("src/app.py")], root, None, None)
            .expect("analysis succeeds")
            .entries;
        assert_eq!(
            entries,
            vec![Entry {
                name: "run".into(),
                namespace: "app".into(),
                complexity: 1,
                coverage: None,
                crap: None,
                path: "src/app.py".into(),
                language: "python".into(),
                basis: Basis::None,
            }]
        );
    }

    // CR-26
    #[test]
    fn cr_26_a_function_holds_a_line_from_its_first_to_its_last_line() {
        let function = Function {
            name: "f".into(),
            namespace: "m".into(),
            complexity: 1,
            start_line: 5,
            end_line: 8,
            path: "m.py".into(),
            language: "python".into(),
            jacoco_class: None,
        };
        let lines = |items: &[u32]| items.iter().copied().collect::<BTreeSet<u32>>();
        assert!(holds_a_line(&function, None));
        assert!(!holds_a_line(&function, Some(&lines(&[4, 9]))));
        assert!(holds_a_line(&function, Some(&lines(&[5]))));
        assert!(holds_a_line(&function, Some(&lines(&[8]))));
        assert!(holds_a_line(&function, Some(&lines(&[1, 6, 20]))));
    }

    // CR-39
    #[test]
    fn cr_39_nested_spans_keep_a_nested_function_that_shares_a_boundary_line_with_the_outer_one() {
        let at = |start_line: u32, end_line: u32| Function {
            name: "f".into(),
            namespace: "m".into(),
            complexity: 1,
            start_line,
            end_line,
            path: "m.py".into(),
            language: "python".into(),
            jacoco_class: None,
        };
        let outer = at(5, 10);
        let nested = nested_spans(
            &outer,
            &[
                outer.clone(),
                at(5, 7),
                at(8, 10),
                at(6, 9),
                at(4, 8),
                at(7, 11),
                at(5, 10),
            ],
        );
        assert_eq!(nested, vec![(5, 7), (8, 10), (6, 9)]);
    }

    // CR-50: a row with a coverage record takes its basis from the coverage detail.
    #[test]
    fn cr_50_a_row_with_a_record_takes_its_basis_from_the_coverage_detail() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/app.py"), "def run():\n    return 1\n").unwrap();
        fs::create_dir_all(root.join("coverage")).unwrap();
        fs::write(
            root.join("coverage/lcov.info"),
            "SF:src/app.py\nDA:1,1\nDA:2,1\nend_of_record\n",
        )
        .unwrap();
        let mut bundle = crate::coverage_report::load_bundle(root).unwrap();
        let entries = analyze_files(&[root.join("src/app.py")], root, Some(&mut bundle), None)
            .expect("analysis succeeds")
            .entries;
        assert_eq!(entries[0].coverage, Some(100.0));
        assert_eq!(entries[0].basis, Basis::Line);

        bundle.basis = crate::model::CoverageBasis::Branch;
        let entries = analyze_files(&[root.join("src/app.py")], root, Some(&mut bundle), None)
            .expect("analysis succeeds")
            .entries;
        assert_eq!(entries[0].basis, Basis::Line);
    }

    // CR-50: a row with no coverage record has the basis none and 0% coverage.
    #[test]
    fn cr_50_a_row_without_a_record_has_the_basis_none() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/app.py"), "def run():\n    return 1\n").unwrap();
        fs::create_dir_all(root.join("coverage")).unwrap();
        fs::write(
            root.join("coverage/lcov.info"),
            "SF:src/other.py\nDA:1,1\nend_of_record\n",
        )
        .unwrap();
        let mut bundle = crate::coverage_report::load_bundle(root).unwrap();
        let entries = analyze_files(&[root.join("src/app.py")], root, Some(&mut bundle), None)
            .expect("analysis succeeds")
            .entries;
        assert_eq!(entries[0].coverage, Some(0.0));
        assert_eq!(entries[0].basis, Basis::None);
    }

    // CR-5
    #[test]
    fn cr_5_a_file_with_an_unknown_extension_is_skipped() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("notes.md"), "# notes\n").unwrap();
        let entries = analyze_files(&[dir.path().join("notes.md")], dir.path(), None, None)
            .expect("analysis succeeds")
            .entries;
        assert!(entries.is_empty());
    }

    // CR-5, CR-3
    #[test]
    fn cr_5_a_broken_symlink_with_an_unknown_extension_is_not_read() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        std::os::unix::fs::symlink("/nonexistent/notes.md", root.join("notes.md")).unwrap();
        let entries = analyze_files(&[root.join("notes.md")], root, None, None)
            .map(|analysis| analysis.entries);
        assert_eq!(entries, Ok::<_, AnalyzeError>(vec![]));
    }

    // CR-3, AC-26
    #[test]
    fn cr_3_ac_26_a_symlink_loop_source_is_an_error() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        std::os::unix::fs::symlink("loop.py", root.join("src/loop.py")).unwrap();
        let message = analyze_files(&[root.join("src/loop.py")], root, None, None)
            .expect_err("symlink loop is an error");
        let AnalyzeError::Other(message) = message else {
            panic!("expected another error, got {message:?}");
        };
        assert!(message.contains("loop.py"), "{message}");
    }

    // CR-3, AC-26
    #[test]
    fn cr_3_ac_26_a_broken_symlink_source_is_an_error_that_names_the_file() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/app.py"), "def run():\n    return 1\n").unwrap();
        std::os::unix::fs::symlink("/nonexistent/missing.py", root.join("src/broken.py")).unwrap();
        let files = [root.join("src/app.py"), root.join("src/broken.py")];
        let AnalyzeError::Other(message) =
            analyze_files(&files, root, None, None).expect_err("broken symlink is an error")
        else {
            panic!("expected another error");
        };
        assert!(message.starts_with("cannot read "), "{message}");
        assert!(message.contains("broken.py"), "{message}");
        assert!(!message.contains('\n'), "{message}");
    }

    // CR-39, AC-51
    #[test]
    fn cr_39_an_unhit_branch_in_a_nested_closure_does_not_lower_the_outer_function() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("coverage")).unwrap();
        fs::write(
            root.join("src/main.ts"),
            r#"export function outer(flag: boolean, cb: () => void): number {
  let total = 0;
  if (flag) {
    total += 1;
  }
  total += 2;
  total += 3;
  const inner = (x: number | undefined): number => {
    if (!x) {
      throw new Error('no x');
    }
    return x;
  };
  cb();
  return total + (flag ? inner(1) : 0);
}
"#,
        )
        .unwrap();
        fs::write(
            root.join("coverage/lcov.info"),
            "TN:\nSF:src/main.ts\nDA:2,1\nDA:3,1\nDA:4,1\nDA:6,1\nDA:7,1\nDA:8,1\nDA:9,1\nDA:10,0\nDA:12,1\nDA:14,1\nDA:15,1\nBRDA:9,1,0,0\nend_of_record\n",
        )
        .unwrap();
        let mut bundle = crate::coverage_report::load_bundle(root).unwrap();
        let entries = analyze_files(&[root.join("src/main.ts")], root, Some(&mut bundle), None)
            .expect("analysis succeeds")
            .entries;
        let coverage = |name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("no entry {name}"))
                .coverage
        };
        assert_eq!(coverage("outer"), Some(100.0));
        assert_eq!(coverage("outer.inner"), Some(0.0));
    }

    // CR-39, AC-51
    #[test]
    fn cr_39_a_function_with_no_nested_function_keeps_its_branch_coverage() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("coverage")).unwrap();
        fs::write(
            root.join("src/main.ts"),
            r#"export function pick(flag: boolean): number {
  if (flag) {
    return 1;
  }
  return 2;
}
"#,
        )
        .unwrap();
        fs::write(
            root.join("coverage/lcov.info"),
            "SF:src/main.ts\nDA:2,1\nDA:3,1\nDA:5,0\nBRDA:2,0,0,1\nBRDA:2,0,1,0\nend_of_record\n",
        )
        .unwrap();
        let mut bundle = crate::coverage_report::load_bundle(root).unwrap();
        let entries = analyze_files(&[root.join("src/main.ts")], root, Some(&mut bundle), None)
            .expect("analysis succeeds")
            .entries;
        let coverage = |name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("no entry {name}"))
                .coverage
        };
        assert_eq!(coverage("pick"), Some(50.0));
    }

    // CR-39, AC-51
    #[test]
    fn cr_39_branch_records_only_in_the_closure_make_the_outer_function_use_line_coverage() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("coverage")).unwrap();
        fs::write(
            root.join("src/main.ts"),
            r#"export function outer(flag: boolean, cb: () => void): number {
  let total = 0;
  if (flag) {
    total += 1;
  }
  total += 2;
  total += 3;
  const inner = (x: number | undefined): number => {
    if (!x) {
      throw new Error('no x');
    }
    return x;
  };
  cb();
  return total + (flag ? inner(1) : 0);
}
"#,
        )
        .unwrap();
        fs::write(
            root.join("coverage/lcov.info"),
            "TN:\nSF:src/main.ts\nDA:2,1\nDA:3,0\nDA:4,1\nDA:6,1\nDA:7,1\nDA:8,1\nDA:9,1\nDA:10,0\nDA:12,1\nDA:14,1\nDA:15,1\nBRDA:9,1,0,0\nend_of_record\n",
        )
        .unwrap();
        let mut bundle = crate::coverage_report::load_bundle(root).unwrap();
        let entries = analyze_files(&[root.join("src/main.ts")], root, Some(&mut bundle), None)
            .expect("analysis succeeds")
            .entries;
        let coverage = |name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("no entry {name}"))
                .coverage
        };
        let outer = coverage("outer").expect("outer has coverage");
        assert!((outer - 6.0 / 7.0 * 100.0).abs() < 0.05, "{outer}");
        assert_eq!(coverage("outer.inner"), Some(0.0));
    }

    // CR-41, AC-53
    #[test]
    fn cr_41_csharp_nested_coverage_leaves_the_outer() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("src")).unwrap();
        fs::create_dir_all(root.join("coverage")).unwrap();
        fs::write(
            root.join("src/main.cs"),
            r#"class Board
{
    int Outer(int flag)
    {
        var total = 0;
        if (flag > 0)
        {
            total += 1;
        }
        total += 2;
        total += 3;
        int inner(int x)
        {
            if (x < 0)
            {
                return 0;
            }
            return x;
        }
        return total + inner(flag);
    }
}
"#,
        )
        .unwrap();
        fs::write(
            root.join("coverage/lcov.info"),
            "TN:\nSF:src/main.cs\nDA:5,1\nDA:6,1\nDA:7,1\nDA:8,1\nDA:9,1\nDA:10,1\nDA:11,1\nDA:12,0\nDA:13,0\nDA:14,0\nDA:15,0\nDA:16,0\nDA:17,0\nDA:18,0\nDA:19,0\nDA:20,1\nBRDA:14,0,0,0\nend_of_record\n",
        )
        .unwrap();
        let mut bundle = crate::coverage_report::load_bundle(root).unwrap();
        let entries = analyze_files(&[root.join("src/main.cs")], root, Some(&mut bundle), None)
            .expect("analysis succeeds")
            .entries;
        let coverage = |name: &str| {
            entries
                .iter()
                .find(|entry| entry.name == name)
                .unwrap_or_else(|| panic!("no entry {name}"))
                .coverage
        };
        assert_eq!(coverage("Outer"), Some(100.0));
        assert_eq!(coverage("Board.Outer.inner"), Some(0.0));
    }

    // CR-46
    #[test]
    fn cr_46_notes_for_lines_names_only_lines_outside_every_function_and_past_the_end() {
        let at = |name: &str, start_line: u32, end_line: u32| Function {
            name: name.into(),
            namespace: "app".into(),
            complexity: 1,
            start_line,
            end_line,
            path: "app.py".into(),
            language: "python".into(),
            jacoco_class: None,
        };
        let functions = vec![at("a", 1, 2), at("b", 4, 5)];
        let source = "def a():\n    return 1\n\ndef b():\n    return 2\n\nX = 2\n";
        let lines: BTreeSet<u32> = [1, 2, 3, 4, 5, 6, 7, 8].into_iter().collect();
        assert_eq!(
            notes_for_lines(&lines, &functions, source, "app.py"),
            vec![
                LineNote {
                    path: "app.py".into(),
                    line: 3,
                    past_end: false,
                },
                LineNote {
                    path: "app.py".into(),
                    line: 6,
                    past_end: false,
                },
                LineNote {
                    path: "app.py".into(),
                    line: 7,
                    past_end: false,
                },
                LineNote {
                    path: "app.py".into(),
                    line: 8,
                    past_end: true,
                },
            ]
        );
    }

    // CR-46
    #[test]
    fn cr_46_analyze_files_counts_functions_before_lines_remove_them() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("app.py"), "def a():\n    return 1\n").unwrap();
        let lines: BTreeSet<u32> = [99].into_iter().collect();
        let analysis = analyze_files(&[root.join("app.py")], root, None, Some(&lines)).unwrap();
        assert!(analysis.entries.is_empty());
        assert_eq!(analysis.functions, 1);
        assert_eq!(
            analysis.line_notes,
            vec![LineNote {
                path: "app.py".into(),
                line: 99,
                past_end: true,
            }]
        );
        fs::write(root.join("empty.py"), "x = 1\n").unwrap();
        let analysis = analyze_files(&[root.join("empty.py")], root, None, None).unwrap();
        assert_eq!(analysis.functions, 0);
        assert!(analysis.entries.is_empty());
    }
}
