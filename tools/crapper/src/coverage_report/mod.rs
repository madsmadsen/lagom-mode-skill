// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/coverage.py

mod formats;
mod paths;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::{Basis, CoverageBasis, Function};

use formats::{
    coverage_percent, go_totals, is_incomplete, jacoco_selected, jacoco_totals,
    parse_form_coverage, parse_go_profile, parse_jacoco_index, parse_lcov, span_totals,
    FileCoverage, GoSegment, JacocoMethod, LineHits,
};
use paths::{lookup, matched_keys, resolve, source_parts, Keyed};

/// CR-47, CR-50: the basis, percent, counts, and branch record count of one row's coverage.
#[derive(Debug, Clone, PartialEq)]
pub struct CoverageDetail {
    pub percent: f64,
    pub basis: Basis,
    pub covered: i64,
    pub total: i64,
    pub branch_records: i64,
}

/// Coverage reports loaded from a project tree, scored against functions.
#[derive(Default)]
pub struct CoverageBundle {
    lcov: Keyed<FileCoverage>,
    lcov_conflicts: HashMap<String, (String, String)>,
    lcov_incomplete: Vec<PathBuf>,
    lcov_reports: Vec<(String, usize)>,
    form_html: Keyed<LineHits>,
    form_reports: Vec<String>,
    go_profile: Keyed<Vec<GoSegment>>,
    go_reports: Vec<String>,
    jacoco: Keyed<Vec<JacocoMethod>>,
    jacoco_reports: Vec<String>,
    source_parts: Vec<Vec<String>>,
    pub basis: CoverageBasis,
}

impl CoverageBundle {
    /// Python `bind_sources`: the source paths that report keys are matched against.
    pub fn bind_sources(&mut self, paths: &[String]) {
        self.source_parts = source_parts(paths);
    }

    /// CR-45: the LCOV reports read for this bundle whose last non-empty line is not `end_of_record`.
    pub fn incomplete_reports(&self) -> &[PathBuf] {
        &self.lcov_incomplete
    }

    /// CR-47: each LCOV report read, with its number of `SF:` records.
    pub fn lcov_reports(&self) -> &[(String, usize)] {
        &self.lcov_reports
    }

    /// CR-47: each Go profile report read.
    pub fn go_reports(&self) -> &[String] {
        &self.go_reports
    }

    /// CR-47: each JaCoCo report read.
    pub fn jacoco_reports(&self) -> &[String] {
        &self.jacoco_reports
    }

    /// CR-47: each Cloverage form report read.
    pub fn form_reports(&self) -> &[String] {
        &self.form_reports
    }

    /// CR-47: the LCOV report keys that matched a candidate spelling of `path`.
    pub fn lcov_matched_keys(&self, path: &str) -> Vec<String> {
        matched_keys(&self.lcov, path)
    }

    /// CR-47: the LCOV report key that crapper chose for `path`.
    pub fn lcov_chosen_key(&self, path: &str) -> Option<String> {
        chosen_key(&self.lcov, path, &self.source_parts)
    }

    /// CR-47: the Go profile keys that matched a candidate spelling of `path`.
    pub fn go_matched_keys(&self, path: &str) -> Vec<String> {
        matched_keys(&self.go_profile, path)
    }

    /// CR-47: the Go profile key that crapper chose for `path`.
    pub fn go_chosen_key(&self, path: &str) -> Option<String> {
        chosen_key(&self.go_profile, path, &self.source_parts)
    }

    /// CR-47: the Cloverage form keys that matched a candidate spelling of `path`.
    pub fn form_matched_keys(&self, path: &str) -> Vec<String> {
        matched_keys(&self.form_html, path)
    }

    /// CR-47: the Cloverage form key that crapper chose for `path`.
    pub fn form_chosen_key(&self, path: &str) -> Option<String> {
        chosen_key(&self.form_html, path, &self.source_parts)
    }

    /// CR-47: whether Cloverage form counts score `path`.
    pub fn uses_form_coverage(&self, path: &str) -> bool {
        lookup(&self.form_html, path, &self.source_parts).is_some()
    }

    /// CR-47: the JaCoCo class that matched the function, if any.
    pub fn java_chosen_class(&self, function: &Function) -> Option<String> {
        let names = java_class_names(function);
        let method = java_method_name(&function.name);
        jacoco_selected(&self.jacoco, &names, method, function.start_line).map(|(class, _)| class)
    }

    /// CR-44: the conflict message for a selected source file that is scored from LCOV, if any.
    pub fn conflict_message(&self, source_path: &str, language: &str) -> Option<String> {
        if matches!(language, "go" | "java") {
            return None;
        }
        if lookup(&self.form_html, source_path, &self.source_parts).is_some() {
            return None;
        }
        let key = self.lcov.select_key(source_path, &self.source_parts)?;
        let (first, later) = self.lcov_conflicts.get(key)?;
        Some(format!(
            "Coverage reports conflict for {key}: {first}, {later}"
        ))
    }

    /// Python `percent_for`: the coverage percent for a function, or None when no report covers it.
    pub fn percent_for(&self, function: &Function) -> Option<f64> {
        self.percent_for_excluding(function, &[])
    }

    /// CR-39: the coverage percent for a function, leaving out the lines in the spans of the
    /// functions nested in it, or None when no report covers it.
    pub fn percent_for_excluding(&self, function: &Function, nested: &[(u32, u32)]) -> Option<f64> {
        self.coverage_detail_excluding(function, nested)
            .map(|detail| detail.percent)
    }

    /// CR-47, CR-50: the coverage detail for a function with its basis and counts.
    pub fn coverage_detail(&self, function: &Function) -> Option<CoverageDetail> {
        self.coverage_detail_excluding(function, &[])
    }

    /// CR-39, CR-48, CR-49, CR-50: the coverage detail for a function, leaving out nested spans.
    pub fn coverage_detail_excluding(
        &self,
        function: &Function,
        nested: &[(u32, u32)],
    ) -> Option<CoverageDetail> {
        match function.language.as_str() {
            "java" => self.java_detail(function),
            "go" => self.go_detail(function),
            _ => self.line_detail(function, nested),
        }
    }

    fn java_detail(&self, function: &Function) -> Option<CoverageDetail> {
        let names = java_class_names(function);
        let method = java_method_name(&function.name);
        let (covered, total) = jacoco_totals(&self.jacoco, &names, method, function.start_line)?;
        Some(detail(Basis::Instruction, covered, total, 0))
    }

    fn go_detail(&self, function: &Function) -> Option<CoverageDetail> {
        let (covered, total) = go_totals(
            &self.go_profile,
            &function.path,
            function.start_line,
            function.end_line,
            &self.source_parts,
        )?;
        Some(detail(Basis::Statement, covered, total, 0))
    }

    fn line_detail(&self, function: &Function, nested: &[(u32, u32)]) -> Option<CoverageDetail> {
        let (start, end) = (function.start_line, function.end_line);
        if let Some(hits) = lookup(&self.form_html, &function.path, &self.source_parts) {
            let (covered, total) = span_totals(hits, start, end, nested);
            return Some(detail(Basis::Form, covered, total, 0));
        }
        let record = lookup(&self.lcov, &function.path, &self.source_parts)?;
        let (branch_covered, branch_total) = span_totals(&record.branches, start, end, nested);
        let use_branch = match self.basis {
            CoverageBasis::Line => false,
            CoverageBasis::Branch => branch_total > 0,
            CoverageBasis::Auto => branch_total > 0 && branch_total >= decision_points(function),
        };
        if use_branch {
            return Some(detail(
                Basis::Branch,
                branch_covered,
                branch_total,
                branch_total,
            ));
        }
        let (covered, total) = span_totals(&record.lines, start, end, nested);
        Some(detail(Basis::Line, covered, total, branch_total))
    }
}

/// CR-49: the decision points of a row, complexity minus one.
fn decision_points(function: &Function) -> i64 {
    i64::from(function.complexity.saturating_sub(1))
}

/// CR-47: the report key that crapper chose for `path`.
fn chosen_key<V>(index: &Keyed<V>, path: &str, source_parts: &[Vec<String>]) -> Option<String> {
    index.select_key(path, source_parts).map(str::to_string)
}

fn detail(basis: Basis, covered: i64, total: i64, branch_records: i64) -> CoverageDetail {
    CoverageDetail {
        percent: coverage_percent(covered, total),
        basis,
        covered,
        total,
        branch_records,
    }
}

/// The JaCoCo name of a method. A nested entry (CR-32) is named `outer.Local.method` or `outer.Local.method#2`,
/// and JaCoCo knows it as `method`. The name of any other Java entry has no dot and no `#`.
fn java_method_name(name: &str) -> &str {
    let base = name.split('#').next().unwrap_or(name);
    base.rsplit('.').next().unwrap_or(base)
}

/// Python `_java_class_names`: the function's JaCoCo class, then its namespace if not already present.
/// A nested entry (CR-32) has only its own class. Its namespace class does not hold its method.
fn java_class_names(function: &Function) -> Vec<&str> {
    let mut names: Vec<&str> = Vec::new();
    if let Some(class) = function
        .jacoco_class
        .as_deref()
        .filter(|class| !class.is_empty())
    {
        names.push(class);
    }
    let nested = function.name.contains('.');
    if !nested && !names.contains(&function.namespace.as_str()) {
        names.push(&function.namespace);
    }
    names
}

/// Python `load_coverage`: read every report under `root` and merge them.
/// A malformed report, or one that cannot be read, is an error, as it is fatal in the Python original.
pub fn load_bundle(root: &Path) -> Result<CoverageBundle, String> {
    let (go_profile, go_reports) = merge_go(root)?;
    let (jacoco, jacoco_reports) = merge_jacoco(root)?;
    let lcov = merge_lcov(root)?;
    let (form_html, form_reports) = merge_forms(root)?;
    Ok(CoverageBundle {
        lcov: lcov.records,
        lcov_conflicts: lcov.conflicts,
        lcov_incomplete: lcov.incomplete,
        lcov_reports: lcov.reports,
        form_html,
        form_reports,
        go_profile,
        go_reports,
        jacoco,
        jacoco_reports,
        source_parts: Vec::new(),
        basis: CoverageBasis::default(),
    })
}

/// CR-38: the bundle of the files that `--coverage-report` names, split by file name.
/// The files are read in the order given, and each real file is read once (first wins).
/// A missing or empty file gives no coverage, and there is no form HTML.
pub fn load_named_bundle(files: &[PathBuf]) -> Result<CoverageBundle, String> {
    let mut lcov = Vec::new();
    let mut go = Vec::new();
    let mut jacoco = Vec::new();
    for file in files {
        match file.file_name().and_then(|name| name.to_str()) {
            Some("lcov.info") => lcov.push(file.clone()),
            Some("coverage.out") => go.push(file.clone()),
            Some("jacoco.xml") => jacoco.push(file.clone()),
            Some(_) | None => {}
        }
    }
    let lcov = merge_lcov_files(&lcov)?;
    let (go_profile, go_reports) = merge_go_files(&go)?;
    let (jacoco, jacoco_reports) = merge_jacoco_files(&jacoco)?;
    Ok(CoverageBundle {
        lcov: lcov.records,
        lcov_conflicts: lcov.conflicts,
        lcov_incomplete: lcov.incomplete,
        lcov_reports: lcov.reports,
        form_html: Keyed::default(),
        form_reports: Vec::new(),
        go_profile,
        go_reports,
        jacoco,
        jacoco_reports,
        source_parts: Vec::new(),
        basis: CoverageBasis::default(),
    })
}

/// The LCOV reports to merge: `target/coverage` first, then `coverage`.
fn lcov_paths(root: &Path) -> Vec<PathBuf> {
    let mut lcov_files = find_named(&root.join("target").join("coverage"), &|name| {
        name == "lcov.info"
    });
    lcov_files.extend(find_named(&root.join("coverage"), &|name| {
        name == "lcov.info"
    }));
    lcov_files
}

fn merge_lcov(root: &Path) -> Result<MergedLcov, String> {
    merge_lcov_files(&lcov_paths(root))
}

struct MergedLcov {
    records: Keyed<FileCoverage>,
    conflicts: HashMap<String, (String, String)>,
    incomplete: Vec<PathBuf>,
    reports: Vec<(String, usize)>,
}

/// CR-47: the number of `SF:` records in an LCOV report.
fn sf_record_count(text: &str) -> usize {
    text.lines()
        .filter(|line| line.trim().starts_with("SF:"))
        .count()
}

fn merge_lcov_files(paths: &[PathBuf]) -> Result<MergedLcov, String> {
    let mut records: Keyed<FileCoverage> = Keyed::default();
    let mut first: HashMap<String, (String, FileCoverage)> = HashMap::new();
    let mut conflicts: HashMap<String, (String, String)> = HashMap::new();
    let mut incomplete = Vec::new();
    let mut reports = Vec::new();
    for (path, text) in merge_texts(paths)? {
        if is_incomplete(&text) {
            incomplete.push(path.clone());
        }
        let report = path.display().to_string();
        reports.push((report.clone(), sf_record_count(&text)));
        for (key, record) in parse_lcov(&text) {
            match first.get(&key) {
                Some((first_report, first_record)) => {
                    if *first_record != record && !conflicts.contains_key(&key) {
                        conflicts.insert(key.clone(), (first_report.clone(), report.clone()));
                    }
                }
                None => {
                    first.insert(key.clone(), (report.clone(), record.clone()));
                }
            }
            records.insert(key, record);
        }
    }
    Ok(MergedLcov {
        records,
        conflicts,
        incomplete,
        reports,
    })
}

/// The Cloverage report HTML below `target/coverage` that holds form counts, with its text.
fn form_html_sources(root: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let coverage_dir = root.join("target").join("coverage");
    let mut sources = Vec::new();
    for html_path in find_named(&coverage_dir, &|name| name.ends_with(".html")) {
        if let Some(text) = read_text(&html_path)?.filter(|text| text.contains("forms covered")) {
            sources.push((html_path, text));
        }
    }
    Ok(sources)
}

/// The files that `form_html_sources` selects.
fn form_html_paths(root: &Path) -> Result<Vec<PathBuf>, String> {
    Ok(form_html_sources(root)?
        .into_iter()
        .map(|(path, _)| path)
        .collect())
}

fn merge_forms(root: &Path) -> Result<(Keyed<LineHits>, Vec<String>), String> {
    let coverage_dir = root.join("target").join("coverage");
    let mut found: Keyed<LineHits> = Keyed::default();
    let mut reports = Vec::new();
    for (html_path, text) in form_html_sources(root)? {
        let Ok(relative) = html_path.strip_prefix(&coverage_dir) else {
            continue;
        };
        reports.push(html_path.display().to_string());
        let key = as_posix(relative);
        found.insert(
            key.trim_end_matches(".html").to_string(),
            parse_form_coverage(&text),
        );
    }
    Ok((found, reports))
}

/// The `known` report locations, then one report per project module below `root`.
fn known_and_module_reports(root: &Path, mut known: Vec<PathBuf>, tail: &str) -> Vec<PathBuf> {
    known.extend(project_reports(root, tail));
    known
}

/// The Go profiles to merge: the known locations, then one per project module.
fn go_paths(root: &Path) -> Vec<PathBuf> {
    known_and_module_reports(
        root,
        vec![
            root.join("target/coverage/coverage.out"),
            root.join("target/coverage/go/coverage.out"),
            root.join("coverage.out"),
        ],
        "target/coverage/go/coverage.out",
    )
}

fn merge_go(root: &Path) -> Result<(Keyed<Vec<GoSegment>>, Vec<String>), String> {
    merge_go_files(&go_paths(root))
}

fn merge_go_files(paths: &[PathBuf]) -> Result<(Keyed<Vec<GoSegment>>, Vec<String>), String> {
    merge_report_lists(paths, parse_go_profile)
}

/// Merges reports that each hold keyed lists, and records the path of each report read.
fn merge_report_lists<T, F>(
    paths: &[PathBuf],
    parse: F,
) -> Result<(Keyed<Vec<T>>, Vec<String>), String>
where
    F: Fn(&str) -> Result<Keyed<Vec<T>>, String>,
{
    let mut merged: Keyed<Vec<T>> = Keyed::default();
    let mut reports = Vec::new();
    for (path, text) in merge_texts(paths)? {
        reports.push(path.display().to_string());
        let parsed = parse(&text).map_err(|error| format!("{}: {error}", path.display()))?;
        for (key, items) in parsed {
            merged.get_mut_or_default(key).extend(items);
        }
    }
    Ok((merged, reports))
}

/// The JaCoCo reports to merge: the known location, then one per project module.
fn jacoco_paths(root: &Path) -> Vec<PathBuf> {
    known_and_module_reports(
        root,
        vec![root.join("target/site/jacoco/jacoco.xml")],
        "target/site/jacoco/jacoco.xml",
    )
}

fn merge_jacoco(root: &Path) -> Result<(Keyed<Vec<JacocoMethod>>, Vec<String>), String> {
    merge_jacoco_files(&jacoco_paths(root))
}

fn merge_jacoco_files(
    paths: &[PathBuf],
) -> Result<(Keyed<Vec<JacocoMethod>>, Vec<String>), String> {
    merge_report_lists(paths, parse_jacoco_index)
}

/// Each distinct file, by resolved path, with the first occurrence of a path kept.
fn distinct_files(paths: &[PathBuf]) -> Vec<PathBuf> {
    let mut seen: HashSet<PathBuf> = HashSet::new();
    paths
        .iter()
        .filter(|path| seen.insert(resolve(path)))
        .cloned()
        .collect()
}

/// Python `_merge_texts`: read each distinct file (by resolved path, first wins) that is non-empty.
fn merge_texts(paths: &[PathBuf]) -> Result<Vec<(PathBuf, String)>, String> {
    let mut texts = Vec::new();
    for path in distinct_files(paths) {
        if let Some(text) = read_text(&path)?.filter(|text| !text.is_empty()) {
            texts.push((path, text));
        }
    }
    Ok(texts)
}

/// CR-45: the LCOV reports among `paths` that are incomplete, in the order given.
pub fn incomplete_lcov_reports(paths: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut found = Vec::new();
    for path in paths {
        if path.file_name().and_then(|name| name.to_str()) != Some("lcov.info") {
            continue;
        }
        let Some(text) = read_text(path)? else {
            continue;
        };
        if !text.is_empty() && is_incomplete(&text) {
            found.push(path.clone());
        }
    }
    Ok(found)
}

/// The report files that a coverage run wrote, in merge order: Go, JaCoCo, LCOV, then form HTML.
/// Each real file appears once (first path wins), and an empty file is no report.
pub fn report_paths(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = go_paths(root);
    paths.extend(jacoco_paths(root));
    paths.extend(lcov_paths(root));
    paths.extend(form_html_paths(root)?);
    Ok(distinct_files(&paths)
        .into_iter()
        .filter(|path| is_non_empty_file(path))
        .collect())
}

fn is_non_empty_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.len() > 0)
}

fn read_text(path: &Path) -> Result<Option<String>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// Python `*/<tail>` and `*/*/<tail>`: the tail under every child directory, then every grandchild.
fn project_reports(root: &Path, tail: &str) -> Vec<PathBuf> {
    let children = child_dirs(root);
    let grandchildren: Vec<PathBuf> = children
        .iter()
        .flat_map(|child| child_dirs(child))
        .collect();
    children
        .iter()
        .chain(grandchildren.iter())
        .map(|dir| dir.join(tail))
        .collect()
}

fn child_dirs(dir: &Path) -> Vec<PathBuf> {
    sorted_entries(dir)
        .into_iter()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect()
}

/// Python `**/<name>`: every file under `dir` whose name matches, parent directory first, sorted at each level.
/// Directory symlinks are not followed.
fn find_named(dir: &Path, matches: &dyn Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect_named(dir, matches, &mut found);
    found
}

fn collect_named(dir: &Path, matches: &dyn Fn(&str) -> bool, found: &mut Vec<PathBuf>) {
    let entries = sorted_entries(dir);
    for entry in &entries {
        if matches(&entry.file_name().to_string_lossy()) {
            found.push(entry.path());
        }
    }
    for entry in &entries {
        let is_real_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_real_dir {
            collect_named(&entry.path(), matches, found);
        }
    }
}

fn sorted_entries(dir: &Path) -> Vec<fs::DirEntry> {
    let mut entries: Vec<fs::DirEntry> = fs::read_dir(dir)
        .map(|listing| listing.filter_map(Result::ok).collect())
        .unwrap_or_default();
    entries.sort_by_key(|entry| entry.file_name());
    entries
}

fn as_posix(path: &Path) -> String {
    path.components()
        .map(|part| part.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn function(language: &str, path: &str, start: u32, end: u32) -> Function {
        Function {
            name: "choose".to_string(),
            namespace: "demo.core".to_string(),
            complexity: 2,
            start_line: start,
            end_line: end,
            path: path.to_string(),
            language: language.to_string(),
            jacoco_class: None,
        }
    }

    fn write(root: &Path, relative: &str, text: &str) {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        let mut file = fs::File::create(path).expect("create");
        file.write_all(text.as_bytes()).expect("write");
    }

    // CR-10: form HTML wins over LCOV for Clojure, so the form counts give the value.
    #[test]
    fn cr_10_cloverage_form_counts_and_lcov_lines() {
        let html =
            r#"<span class="pc" title="1 out of 2 forms covered">   4&nbsp;&nbsp;(if x 1)</span>"#;
        let mut bundle = CoverageBundle::default();
        bundle.form_html.insert(
            "src/demo/core.clj".to_string(),
            formats::parse_form_coverage(html),
        );
        bundle.lcov =
            formats::parse_lcov("SF:src/demo/core.clj\nDA:3,1\nDA:4,0\nDA:9,3\nend_of_record\n");
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 3, 5)),
            Some(50.0)
        );
    }

    // CR-10: with no form HTML, LCOV line hits give the value, and a missing path is None.
    #[test]
    fn cr_10_lcov_percentage_when_there_is_no_html() {
        let bundle = CoverageBundle {
            lcov: formats::parse_lcov("SF:src/demo/core.clj\nDA:3,1\nDA:4,0\nend_of_record\n"),
            ..Default::default()
        };
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 3, 4)),
            Some(50.0)
        );
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/missing.clj", 3, 4)),
            None
        );
    }

    // CR-10: LCOV branch records override line hits for a span that has branches.
    #[test]
    fn cr_10_lcov_branch_records_override_line_hits() {
        let bundle = CoverageBundle {
            lcov: formats::parse_lcov(
                "SF:src/demo/app.ts\nDA:2,1\nDA:3,1\nBRDA:3,0,0,1\nBRDA:3,0,1,-\nend_of_record\n",
            ),
            ..Default::default()
        };
        assert_eq!(
            bundle.percent_for(&function("typescript", "src/demo/app.ts", 2, 3)),
            Some(50.0)
        );
    }

    // CR-10: a span with no branch records keeps its line coverage.
    #[test]
    fn cr_10_a_branchless_span_keeps_line_coverage() {
        let bundle = CoverageBundle {
            lcov: formats::parse_lcov(
                "SF:src/demo/app.ts\nDA:2,1\nDA:3,0\nBRDA:8,0,0,1\nBRDA:8,0,1,0\nend_of_record\n",
            ),
            ..Default::default()
        };
        assert_eq!(
            bundle.percent_for(&function("typescript", "src/demo/app.ts", 2, 3)),
            Some(50.0)
        );
    }

    // CR-48, CR-49, CR-50: line and branch settings choose the LCOV rule and report the basis.
    #[test]
    fn cr_48_cr_49_cr_50_lcov_detail_reports_the_basis_and_counts() {
        let mut bundle = CoverageBundle {
            lcov: formats::parse_lcov(
                "SF:src/demo/app.py\nDA:1,1\nDA:2,1\nDA:3,1\nBRDA:2,0,0,1\nBRDA:2,0,1,0\nend_of_record\n",
            ),
            ..Default::default()
        };
        let function = Function {
            complexity: 3,
            ..function("python", "src/demo/app.py", 1, 3)
        };
        let auto = bundle.coverage_detail(&function).expect("detail");
        assert_eq!(auto.basis, Basis::Branch);
        assert_eq!(auto.percent, 50.0);
        assert_eq!((auto.covered, auto.total, auto.branch_records), (1, 2, 2));

        bundle.basis = CoverageBasis::Line;
        let line = bundle.coverage_detail(&function).expect("detail");
        assert_eq!(line.basis, Basis::Line);
        assert_eq!(line.percent, 100.0);
        assert_eq!((line.covered, line.total, line.branch_records), (3, 3, 2));

        bundle.basis = CoverageBasis::Branch;
        let branch = bundle.coverage_detail(&function).expect("detail");
        assert_eq!(branch.basis, Basis::Branch);
        assert_eq!(branch.percent, 50.0);
    }

    // CR-49: fewer branch records than decision points use line coverage under auto.
    #[test]
    fn cr_49_sparse_branch_records_use_line_coverage_under_auto() {
        let bundle = CoverageBundle {
            lcov: formats::parse_lcov(
                "SF:src/demo/app.py\nDA:1,1\nDA:2,1\nDA:3,1\nBRDA:2,0,0,0\nend_of_record\n",
            ),
            ..Default::default()
        };
        let function = Function {
            complexity: 3,
            ..function("python", "src/demo/app.py", 1, 3)
        };
        let detail = bundle.coverage_detail(&function).expect("detail");
        assert_eq!(detail.basis, Basis::Line);
        assert_eq!(detail.percent, 100.0);
        assert_eq!(detail.branch_records, 1);

        let mut strict = bundle;
        strict.basis = CoverageBasis::Branch;
        let branch = strict.coverage_detail(&function).expect("detail");
        assert_eq!(branch.basis, Basis::Branch);
        assert_eq!(branch.percent, 0.0);
    }

    // CR-49: enough branch records, and complexity one, use branch coverage under auto.
    #[test]
    fn cr_49_enough_branch_records_and_complexity_one_use_branch_coverage() {
        let bundle = CoverageBundle {
            lcov: formats::parse_lcov(
                "SF:src/demo/app.py\nDA:1,1\nDA:2,1\nBRDA:2,0,0,1\nBRDA:2,0,1,0\nend_of_record\n",
            ),
            ..Default::default()
        };
        let complexity_three = Function {
            complexity: 3,
            ..function("python", "src/demo/app.py", 1, 2)
        };
        let detail = bundle.coverage_detail(&complexity_three).expect("detail");
        assert_eq!(detail.basis, Basis::Branch);
        assert_eq!(detail.percent, 50.0);

        let complexity_one = Function {
            complexity: 1,
            ..function("python", "src/demo/app.py", 1, 2)
        };
        let detail = bundle.coverage_detail(&complexity_one).expect("detail");
        assert_eq!(detail.basis, Basis::Branch);
        assert_eq!(detail.percent, 50.0);
    }

    // CR-49, CR-39: branch records in a nested span are left out before the count.
    #[test]
    fn cr_49_nested_branch_records_are_left_out_before_the_count() {
        let bundle = CoverageBundle {
            lcov: formats::parse_lcov(
                "SF:src/demo/app.py\nDA:1,1\nDA:2,1\nDA:3,1\nDA:4,1\nDA:5,1\nBRDA:3,0,0,1\nBRDA:4,0,0,0\nend_of_record\n",
            ),
            ..Default::default()
        };
        let outer = Function {
            complexity: 2,
            ..function("python", "src/demo/app.py", 1, 5)
        };
        let excluded = bundle
            .coverage_detail_excluding(&outer, &[(2, 4)])
            .expect("detail");
        assert_eq!(excluded.basis, Basis::Line);
        assert_eq!(excluded.percent, 100.0);
        assert_eq!(excluded.branch_records, 0);

        let included = bundle.coverage_detail(&outer).expect("detail");
        assert_eq!(included.basis, Basis::Branch);
        assert_eq!(included.branch_records, 2);
    }

    // CR-50: each format reports its basis and counted units.
    #[test]
    fn cr_50_each_format_reports_its_basis_and_counts() {
        let mut forms = CoverageBundle::default();
        forms.form_html.insert(
            "src/demo/core.clj".to_string(),
            formats::parse_form_coverage(
                r#"<span class="pc" title="1 out of 2 forms covered">   4&nbsp;&nbsp;(if x 1)</span>"#,
            ),
        );
        let form = forms
            .coverage_detail(&function("clojure", "src/demo/core.clj", 4, 4))
            .expect("form detail");
        assert_eq!(form.basis, Basis::Form);
        assert_eq!((form.covered, form.total, form.branch_records), (1, 2, 0));

        let go = CoverageBundle {
            go_profile: formats::parse_go_profile(
                "mode: set\ndemo/board.go:4.1,6.2 2 1\ndemo/board.go:8.1,9.2 1 0\n",
            )
            .expect("valid profile"),
            ..Default::default()
        };
        let go_detail = go
            .coverage_detail(&function("go", "demo/board.go", 4, 9))
            .expect("go detail");
        assert_eq!(go_detail.basis, Basis::Statement);
        assert_eq!(
            (go_detail.covered, go_detail.total, go_detail.branch_records),
            (2, 3, 0)
        );

        let jacoco = CoverageBundle {
            jacoco: formats::parse_jacoco_index(
                r#"<report><class name="demo/Board"><method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method></class></report>"#,
            )
            .expect("valid jacoco"),
            ..Default::default()
        };
        let java = Function {
            name: "place".to_string(),
            namespace: "demo.Board".to_string(),
            jacoco_class: Some("demo.Board".to_string()),
            ..function("java", "src/demo/Board.java", 4, 4)
        };
        let java_detail = jacoco.coverage_detail(&java).expect("java detail");
        assert_eq!(java_detail.basis, Basis::Instruction);
        assert_eq!(
            (
                java_detail.covered,
                java_detail.total,
                java_detail.branch_records
            ),
            (3, 4, 0)
        );
    }

    // CR-50: a row with no coverage record has no detail.
    #[test]
    fn cr_50_a_row_with_no_record_has_no_detail() {
        let bundle = CoverageBundle {
            lcov: formats::parse_lcov("SF:src/other.py\nDA:1,1\nend_of_record\n"),
            ..Default::default()
        };
        assert!(bundle
            .coverage_detail(&function("python", "src/demo/app.py", 1, 3))
            .is_none());
    }

    // CR-12: Go statement ranges score a function, and an unrelated Go file is None.
    #[test]
    fn cr_12_go_profile_matches_statement_ranges() {
        let bundle = CoverageBundle {
            go_profile: formats::parse_go_profile(
                "mode: set\ngithub.com/acme/demo/board.go:4.1,6.2 2 1\ngithub.com/acme/demo/board.go:8.1,9.2 1 0\n",
            )
            .expect("valid profile"),
            ..Default::default()
        };
        assert_eq!(
            bundle.percent_for(&function("go", "board.go", 4, 6)),
            Some(100.0)
        );
        assert_eq!(
            bundle.percent_for(&function("go", "board.go", 8, 9)),
            Some(0.0)
        );
        assert_eq!(bundle.percent_for(&function("go", "other.go", 1, 3)), None);
    }

    // CR-10: a JaCoCo method joins on its class name, and an inner class joins on its own name.
    #[test]
    fn cr_10_jacoco_instruction_coverage_joins_on_class_and_method() {
        let xml = r#"<?xml version="1.0"?>
    <report>
      <package>
        <class name="demo/pkg/Board">
          <method name="place" line="4">
            <counter type="INSTRUCTION" missed="1" covered="3"/>
          </method>
        </class>
        <class name="demo/pkg/Board$Inner">
          <method name="tick" line="9">
            <counter type="INSTRUCTION" missed="0" covered="2"/>
          </method>
        </class>
      </package>
    </report>
    "#;
        let bundle = CoverageBundle {
            jacoco: formats::parse_jacoco_index(xml).expect("valid jacoco"),
            ..Default::default()
        };
        let outer = Function {
            name: "place".to_string(),
            namespace: "demo.pkg.Board".to_string(),
            jacoco_class: Some("demo.pkg.Board".to_string()),
            ..function("java", "src/demo/pkg/Board.java", 4, 5)
        };
        let inner = Function {
            name: "tick".to_string(),
            namespace: "demo.pkg.Board.Inner".to_string(),
            jacoco_class: Some("demo.pkg.Board$Inner".to_string()),
            ..function("java", "src/demo/pkg/Board.java", 9, 10)
        };
        assert_eq!(bundle.percent_for(&outer), Some(75.0));
        assert_eq!(bundle.percent_for(&inner), Some(100.0));
    }

    // CR-10, CR-32: a nested Java entry joins on the javac class of its method and on the bare method name.
    // With no javac class, it takes no coverage, even from a member method of the same bare name.
    #[test]
    fn cr_10_cr_32_a_nested_java_entry_joins_on_its_javac_class_and_bare_method_name() {
        let xml = r#"<?xml version="1.0"?>
    <report>
      <package>
        <class name="demo/pkg/Board">
          <method name="tick" line="4">
            <counter type="INSTRUCTION" missed="3" covered="1"/>
          </method>
        </class>
        <class name="demo/pkg/Board$1Local">
          <method name="tick" line="9">
            <counter type="INSTRUCTION" missed="0" covered="2"/>
          </method>
        </class>
      </package>
    </report>
    "#;
        let bundle = CoverageBundle {
            jacoco: formats::parse_jacoco_index(xml).expect("valid jacoco"),
            ..Default::default()
        };
        let nested = |name: &str, class: Option<&str>| Function {
            name: name.to_string(),
            namespace: "demo.pkg.Board".to_string(),
            jacoco_class: class.map(str::to_string),
            ..function("java", "src/demo/pkg/Board.java", 9, 10)
        };
        let local = nested("play.Local.tick", Some("demo.pkg.Board$1Local"));
        assert_eq!(bundle.percent_for(&local), Some(100.0));
        let repeated = nested("play.Local.tick#2", Some("demo.pkg.Board$1Local"));
        assert_eq!(bundle.percent_for(&repeated), Some(100.0));
        assert_eq!(bundle.percent_for(&nested("play.Local.tick", None)), None);
    }

    // CR-32: two methods of one bare name in a local class and in its member class each take the coverage of
    // their own javac class, never the nearest line of the other one.
    #[test]
    fn cr_32_a_member_class_in_a_local_class_does_not_take_the_coverage_of_the_local_class() {
        let source = "package demo.pkg;\nclass Board {\n  void f() {\n    class L {\n      void hit() { }\n      class M {\n        void hit() { }\n      }\n    }\n  }\n}\n";
        let xml = r#"<report>
          <class name="demo/pkg/Board$1L"><method name="hit" line="5"><counter type="INSTRUCTION" missed="0" covered="4"/></method></class>
          <class name="demo/pkg/Board$1L$M"><method name="hit" line="7"><counter type="INSTRUCTION" missed="4" covered="0"/></method></class>
        </report>"#;
        let bundle = CoverageBundle {
            jacoco: formats::parse_jacoco_index(xml).expect("valid jacoco"),
            ..Default::default()
        };
        let percent: Vec<(String, Option<f64>)> =
            crate::languages::java::functions_in_source(source, "src/demo/pkg/Board.java", "")
                .into_iter()
                .skip(1)
                .map(|f| (f.name.clone(), bundle.percent_for(&f)))
                .collect();
        assert_eq!(
            percent,
            vec![
                ("f.L.hit".to_string(), Some(100.0)),
                ("f.L.M.hit".to_string(), Some(0.0)),
            ]
        );
    }

    // CR-10: with no Go profile loaded, a Go function scores None.
    #[test]
    fn cr_10_missing_go_profile_is_none() {
        let bundle = CoverageBundle::default();
        assert_eq!(bundle.percent_for(&function("go", "board.go", 1, 3)), None);
    }

    // CR-10: a shorter source path does not take a longer file's report.
    #[test]
    fn cr_10_a_shorter_file_does_not_take_a_longer_files_coverage() {
        let mut bundle = CoverageBundle {
            go_profile: formats::parse_go_profile("mode: set\na/b/main.go:1.1,2.2 1 1\n")
                .expect("valid profile"),
            ..Default::default()
        };
        bundle.bind_sources(&["b/main.go".to_string(), "a/b/main.go".to_string()]);
        assert_eq!(bundle.percent_for(&function("go", "b/main.go", 1, 2)), None);
        assert_eq!(
            bundle.percent_for(&function("go", "a/b/main.go", 1, 2)),
            Some(100.0)
        );
    }

    // CR-10: a short report key matches one longer source, and a tie with another source matches nothing.
    #[test]
    fn cr_10_a_short_report_key_matches_one_longer_source() {
        let mut bundle = CoverageBundle {
            go_profile: formats::parse_go_profile("mode: set\nboard.go:4.1,6.2 2 1\n")
                .expect("valid profile"),
            ..Default::default()
        };
        bundle.bind_sources(&["cmd/board.go".to_string()]);
        assert_eq!(
            bundle.percent_for(&function("go", "cmd/board.go", 4, 6)),
            Some(100.0)
        );
        bundle.bind_sources(&["cmd/board.go".to_string(), "other/board.go".to_string()]);
        assert_eq!(
            bundle.percent_for(&function("go", "cmd/board.go", 4, 6)),
            None
        );
        assert_eq!(
            bundle.percent_for(&function("go", "other/board.go", 4, 6)),
            None
        );
    }

    // CR-10: a suffix lookup finds a report keyed by a longer path.
    #[test]
    fn cr_10_suffix_lookup_finds_a_report_keyed_by_a_longer_path() {
        let bundle = CoverageBundle {
            lcov: formats::parse_lcov("SF:proj/src/demo/core.clj\nDA:3,1\nDA:4,0\nend_of_record\n"),
            ..Default::default()
        };
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 3, 4)),
            Some(50.0)
        );
    }

    // AC-16: a cloverage HTML report, loaded from a tempdir, scores a function by its form counts.
    #[test]
    fn ac_16_cloverage_html_report_loads_and_scores() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/coverage/src/demo/core.clj.html",
            "<span class=\"pc\" title=\"1 out of 2 forms covered\">   4&nbsp;&nbsp;(if x 1)</span>\n\
             <span class=\"pc\" title=\"3 out of 4 forms covered\">   6&nbsp;&nbsp;(if y 2)</span>\n",
        );
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 3, 6)),
            Some(66.66666666666667)
        );
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 3, 5)),
            Some(50.0)
        );
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 7, 9)),
            Some(0.0)
        );
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/other.clj", 3, 6)),
            None
        );
    }

    // AC-16: an LCOV report, loaded from a tempdir, uses branch coverage where a span has branches.
    #[test]
    fn ac_16_lcov_report_loads_and_scores() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/coverage/lcov.info",
            "SF:src/demo/app.ts\nDA:2,1\nDA:3,0\nDA:4,1\nBRDA:2,0,0,1\nBRDA:2,0,1,0\nBRDA:2,0,2,-\nend_of_record\n",
        );
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        assert_eq!(
            bundle.percent_for(&function("typescript", "src/demo/app.ts", 2, 4)),
            Some(33.333333333333336)
        );
        assert_eq!(
            bundle.percent_for(&function("typescript", "src/demo/app.ts", 3, 4)),
            Some(50.0)
        );
        assert_eq!(
            bundle.percent_for(&function("typescript", "src/nope.ts", 3, 4)),
            None
        );
    }

    // AC-16: a JaCoCo XML report, loaded from a tempdir, scores a Java method by class and line.
    #[test]
    fn ac_16_jacoco_xml_report_loads_and_scores() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/site/jacoco/jacoco.xml",
            "<?xml version=\"1.0\"?>\n<!DOCTYPE report PUBLIC \"-//JACOCO//DTD Report 1.1//EN\" \"report.dtd\">\n\
             <report><package>\n\
             <class name=\"demo/pkg/Board\">\n\
             <method name=\"place\" line=\"4\"><counter type=\"INSTRUCTION\" missed=\"1\" covered=\"3\"/></method>\n\
             <method name=\"place\" line=\"20\"><counter type=\"INSTRUCTION\" missed=\"4\" covered=\"0\"/></method>\n\
             </class>\n\
             <class name=\"demo/pkg/Board$Inner\">\n\
             <method name=\"tick\" line=\"9\"><counter type=\"INSTRUCTION\" missed=\"0\" covered=\"2\"/></method>\n\
             </class>\n\
             </package></report>\n",
        );
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        let java = |name: &str, class: &str, line: u32| Function {
            name: name.to_string(),
            namespace: "demo.pkg.Board".to_string(),
            jacoco_class: Some(class.to_string()),
            ..function("java", "src/demo/pkg/Board.java", line, line)
        };
        assert_eq!(
            bundle.percent_for(&java("place", "demo.pkg.Board", 4)),
            Some(75.0)
        );
        assert_eq!(
            bundle.percent_for(&java("place", "demo.pkg.Board", 18)),
            Some(0.0)
        );
        assert_eq!(
            bundle.percent_for(&java("tick", "demo.pkg.Board$Inner", 9)),
            Some(100.0)
        );
        assert_eq!(
            bundle.percent_for(&java("missing", "demo.pkg.Board", 4)),
            None
        );
    }

    // AC-16: a Go coverage profile, loaded from a tempdir, scores a function by its statement ranges.
    #[test]
    fn ac_16_go_profile_report_loads_and_scores() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/coverage/go/coverage.out",
            "mode: set\ndemo/board.go:4.1,6.2 2 1\ndemo/board.go:8.1,9.2 1 0\n",
        );
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        assert_eq!(
            bundle.percent_for(&function("go", "demo/board.go", 4, 9)),
            Some(66.66666666666667)
        );
        assert_eq!(
            bundle.percent_for(&function("go", "demo/board.go", 8, 9)),
            Some(0.0)
        );
        assert_eq!(bundle.percent_for(&function("go", "other.go", 1, 3)), None);
    }

    // CR-10: load_bundle merges every report kind, and an index.html beside the forms is ignored.
    #[test]
    fn cr_10_load_bundle_merges_each_report() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/coverage/lcov.info",
            "SF:src/demo/core.clj\nDA:3,1\nDA:4,0\nend_of_record\n",
        );
        write(
            dir.path(),
            "target/coverage/go/coverage.out",
            "mode: set\nboard.go:1.1,2.2 1 1\n",
        );
        write(
            dir.path(),
            "target/site/jacoco/jacoco.xml",
            "<report><class name=\"demo/Board\"><method name=\"place\" line=\"4\"><counter type=\"INSTRUCTION\" missed=\"0\" covered=\"1\"/></method></class></report>",
        );
        write(
            dir.path(),
            "target/coverage/src/demo/core.clj.html",
            "<span title=\"1 out of 2 forms covered\">   4&nbsp;&nbsp;(if x 1)</span>",
        );
        write(dir.path(), "target/coverage/index.html", "<html></html>");
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 3, 4)),
            Some(50.0)
        );
        assert_eq!(
            bundle.percent_for(&function("go", "board.go", 1, 2)),
            Some(100.0)
        );
        let java = Function {
            name: "place".to_string(),
            namespace: "demo.Board".to_string(),
            jacoco_class: Some("demo.Board".to_string()),
            ..function("java", "src/demo/Board.java", 4, 4)
        };
        assert_eq!(bundle.percent_for(&java), Some(100.0));
    }

    // AC-25: an empty tree loads a bundle that scores every function None.
    #[test]
    fn ac_25_load_bundle_on_an_empty_tree_scores_nothing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 3, 6)),
            None
        );
        assert_eq!(
            bundle.percent_for(&function("java", "src/demo/core.java", 3, 6)),
            None
        );
        assert_eq!(
            bundle.percent_for(&function("go", "demo/board.go", 3, 6)),
            None
        );
    }

    // CR-10: a JaCoCo lookup falls back to the function's namespace class when its JaCoCo class lacks the method.
    #[test]
    fn cr_10_java_lookup_falls_back_to_the_namespace_class() {
        let bundle = CoverageBundle {
            jacoco: formats::parse_jacoco_index(
                r#"<report><class name="demo/pkg/Inner"><method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method></class></report>"#,
            )
            .expect("valid jacoco"),
            ..Default::default()
        };
        let inner = Function {
            name: "place".to_string(),
            namespace: "demo.pkg.Inner".to_string(),
            jacoco_class: Some("demo.pkg.Board".to_string()),
            ..function("java", "src/demo/pkg/Inner.java", 4, 4)
        };
        assert_eq!(bundle.percent_for(&inner), Some(75.0));
    }

    // CR-10: a report directory reached only through a symlink is not walked.
    #[cfg(unix)]
    #[test]
    fn cr_10_symlinked_report_directories_are_not_walked() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/coverage/real/src/demo/core.clj.html",
            "<span class=\"pc\" title=\"1 out of 2 forms covered\">   4&nbsp;&nbsp;(if x 1)</span>",
        );
        std::os::unix::fs::symlink(
            dir.path().join("target/coverage/real"),
            dir.path().join("target/coverage/linked"),
        )
        .expect("symlink");
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        assert!(bundle.form_html.get("real/src/demo/core.clj").is_some());
        assert!(bundle.form_html.get("linked/src/demo/core.clj").is_none());
    }

    // CR-3, AC-26: a malformed Go profile is an error that names the report file.
    #[test]
    fn cr_3_ac_26_a_malformed_go_profile_is_an_error_that_names_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/coverage/go/coverage.out",
            "mode: set\nboard.go:1.1,2.2 1\n",
        );
        let Err(message) = load_bundle(dir.path()) else {
            panic!("a malformed Go profile must fail to load");
        };
        assert!(message.contains("coverage.out"), "{message}");
        assert!(
            message.contains("invalid coverage segment on line 2"),
            "{message}"
        );
        assert!(!message.contains('\n'), "{message}");
    }

    // CR-3, AC-26: a malformed JaCoCo report is an error that names the report file.
    #[test]
    fn cr_3_ac_26_a_malformed_jacoco_report_is_an_error_that_names_the_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/site/jacoco/jacoco.xml",
            "<report><class name=\"a/B\"",
        );
        let Err(message) = load_bundle(dir.path()) else {
            panic!("a malformed JaCoCo report must fail to load");
        };
        assert!(message.contains("jacoco.xml"), "{message}");
    }

    // CR-3, AC-26: a JaCoCo counter that is not a number is an error that names the report file.
    #[test]
    fn cr_3_ac_26_a_jacoco_counter_that_is_not_a_number_is_an_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "target/site/jacoco/jacoco.xml",
            "<report><class name=\"a/B\"><method name=\"m\" line=\"1\"><counter type=\"INSTRUCTION\" missed=\"x\" covered=\"1\"/></method></class></report>",
        );
        let Err(message) = load_bundle(dir.path()) else {
            panic!("a non-numeric JaCoCo counter must fail to load");
        };
        assert!(message.contains("jacoco.xml"), "{message}");
    }

    // CR-3, AC-26: a report that exists but cannot be read is an error that names the file.
    #[cfg(unix)]
    #[test]
    fn cr_3_ac_26_an_unreadable_report_is_an_error_that_names_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let reports = [
            (
                "target/coverage/lcov.info",
                "SF:src/demo/app.ts\nend_of_record\n",
            ),
            (
                "target/coverage/go/coverage.out",
                "mode: set\nboard.go:1.1,2.2 1 1\n",
            ),
            ("target/site/jacoco/jacoco.xml", "<report/>"),
            (
                "target/coverage/app.html",
                "<span title=\"1 out of 2 forms covered\">   4&nbsp;</span>",
            ),
        ];
        for (relative, text) in reports {
            let dir = tempfile::tempdir().expect("tempdir");
            write(dir.path(), relative, text);
            let path = dir.path().join(relative);
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .expect("name");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).expect("chmod");
            // Root reads files whatever their mode, so such a file cannot fail to load.
            if fs::read(&path).is_ok() {
                fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("chmod");
                return;
            }
            let result = load_bundle(dir.path());
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("chmod");
            let Err(message) = result else {
                panic!("unreadable {relative} must fail to load");
            };
            assert!(message.contains(name), "{message}");
            assert!(message.contains("cannot read"), "{message}");
        }
    }

    // CR-12: a directory or a broken symlink named like a report is ignored, not read.
    #[cfg(unix)]
    #[test]
    fn cr_12_a_directory_or_a_broken_symlink_named_like_a_report_is_ignored() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::create_dir_all(dir.path().join("target/coverage/lcov.info")).expect("mkdir");
        fs::create_dir_all(dir.path().join("target/site/jacoco")).expect("mkdir");
        std::os::unix::fs::symlink(
            "/nonexistent/x",
            dir.path().join("target/coverage/coverage.out"),
        )
        .expect("symlink");
        std::os::unix::fs::symlink(
            "/nonexistent/y",
            dir.path().join("target/site/jacoco/jacoco.xml"),
        )
        .expect("symlink");
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        assert_eq!(
            bundle.percent_for(&function("clojure", "src/demo/core.clj", 3, 4)),
            None
        );
        assert_eq!(bundle.percent_for(&function("go", "board.go", 1, 3)), None);
    }

    // CR-12: an empty Go profile and an empty JaCoCo index are skipped, and score nothing.
    #[test]
    fn cr_12_an_empty_report_file_is_skipped() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(dir.path(), "target/coverage/go/coverage.out", "");
        write(dir.path(), "target/site/jacoco/jacoco.xml", "");
        let bundle = load_bundle(dir.path()).expect("bundle loads");
        assert_eq!(bundle.percent_for(&function("go", "board.go", 1, 3)), None);
    }

    // CR-47: a loaded bundle keeps each report read, the LCOV record counts, and the chosen data.
    #[test]
    fn cr_47_a_bundle_keeps_its_reports_and_explain_lookups() {
        let dir = tempfile::tempdir().expect("tempdir");
        write(
            dir.path(),
            "coverage/lcov.info",
            "SF:src/demo/app.py\nDA:1,1\nend_of_record\nSF:src/demo/other.py\nDA:1,1\nend_of_record\n",
        );
        write(
            dir.path(),
            "target/coverage/go/coverage.out",
            "mode: set\ndemo/board.go:1.1,2.2 1 1\n",
        );
        write(
            dir.path(),
            "target/site/jacoco/jacoco.xml",
            r#"<report><class name="demo/Board"><method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method></class></report>"#,
        );
        write(
            dir.path(),
            "target/coverage/demo/core.clj.html",
            "<span title=\"1 out of 2 forms covered\">   4&nbsp;&nbsp;(if x 1)</span>",
        );
        let mut bundle = load_bundle(dir.path()).expect("bundle loads");
        assert_eq!(bundle.lcov_reports().len(), 1);
        assert_eq!(bundle.lcov_reports()[0].1, 2);
        assert_eq!(bundle.go_reports().len(), 1);
        assert_eq!(bundle.jacoco_reports().len(), 1);
        assert_eq!(bundle.form_reports().len(), 1);
        bundle.bind_sources(&[
            "src/demo/app.py".to_string(),
            "src/demo/core.clj".to_string(),
        ]);
        assert_eq!(
            bundle.lcov_chosen_key("src/demo/app.py"),
            Some("src/demo/app.py".to_string())
        );
        assert_eq!(
            bundle.lcov_matched_keys("src/demo/app.py"),
            ["src/demo/app.py".to_string()]
        );
        assert!(bundle.uses_form_coverage("src/demo/core.clj"));
        assert_eq!(
            bundle.form_chosen_key("src/demo/core.clj"),
            Some("demo/core.clj".to_string())
        );
        assert!(!bundle.uses_form_coverage("src/demo/app.py"));
        let java = Function {
            name: "place".to_string(),
            namespace: "demo.Board".to_string(),
            jacoco_class: Some("demo.Board".to_string()),
            ..function("java", "src/demo/Board.java", 4, 5)
        };
        assert_eq!(
            bundle.java_chosen_class(&java),
            Some("demo.Board".to_string())
        );
        assert_eq!(
            bundle.java_chosen_class(&function("java", "src/demo/Board.java", 4, 5)),
            None
        );
    }

    // CR-45: an empty report file is no report and a one-byte report file is one.
    #[test]
    fn cr_45_an_empty_report_is_no_report_and_a_one_byte_report_is_one() {
        let empty_dir = tempfile::tempdir().expect("tempdir");
        write(empty_dir.path(), "coverage/lcov.info", "");
        assert!(report_paths(empty_dir.path()).expect("paths").is_empty());

        let one_dir = tempfile::tempdir().expect("tempdir");
        write(one_dir.path(), "coverage/lcov.info", "x");
        assert_eq!(
            report_paths(one_dir.path()).expect("paths"),
            vec![one_dir.path().join("coverage/lcov.info")]
        );
    }
}
