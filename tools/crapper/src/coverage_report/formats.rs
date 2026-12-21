// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/coverage.py

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;

use crate::pynum::python_int;

use super::paths::{lookup, Keyed};

/// Line number to `(covered, total)`.
pub type LineHits = HashMap<i64, (i64, i64)>;

/// One source file's LCOV record: line hits and branch hits.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct FileCoverage {
    pub lines: LineHits,
    pub branches: LineHits,
}

/// One Go profile block: a source range with its statement count and hit count.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoSegment {
    pub start: i64,
    pub end: i64,
    pub statements: i64,
    pub hits: i64,
}

/// One JaCoCo method with its instruction counts and declaration line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct JacocoMethod {
    pub missed: i64,
    pub covered: i64,
    pub line: i64,
}

/// Python `_coverage_percent`: percent covered, or 0.0 when there is nothing to count.
pub fn coverage_percent(covered: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    100.0 * covered as f64 / total as f64
}

/// Whether `line` lies in a `(start, end)` span, ends included.
fn in_any_span(line: i64, nested: &[(u32, u32)]) -> bool {
    nested
        .iter()
        .any(|(start, end)| i64::from(*start) <= line && line <= i64::from(*end))
}

/// CR-39: lines that lie in the span of a nested function are left out.
pub(super) fn span_totals(
    hits: &LineHits,
    start: u32,
    end: u32,
    nested: &[(u32, u32)],
) -> (i64, i64) {
    (i64::from(start)..=i64::from(end))
        .filter(|line| !in_any_span(*line, nested))
        .filter_map(|line| hits.get(&line))
        .fold((0_i64, 0_i64), |(covered, total), (hit, count)| {
            (covered.saturating_add(*hit), total.saturating_add(*count))
        })
}

/// Python `_percent_for_range`: line coverage across a function's span.
/// CR-39: lines in the span of a nested function are left out.
#[cfg(test)]
pub fn percent_for_range(lines: &LineHits, start: u32, end: u32, nested: &[(u32, u32)]) -> f64 {
    let (covered, total) = span_totals(lines, start, end, nested);
    coverage_percent(covered, total)
}

/// Python `_branch_percent`: branch coverage across a span, or None when the span has no branches.
/// CR-39: lines in the span of a nested function are left out.
#[cfg(test)]
pub fn branch_percent(
    record: &FileCoverage,
    start: u32,
    end: u32,
    nested: &[(u32, u32)],
) -> Option<f64> {
    let (covered, total) = span_totals(&record.branches, start, end, nested);
    (total != 0).then(|| coverage_percent(covered, total))
}

static SPAN_FORMS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"<span[^>]*title="([0-9]+) out of ([0-9]+) forms covered"[^>]*>\s*([0-9]+)&nbsp;"#)
        .expect("valid form regex")
});

/// Python `_parse_form_coverage`: cloverage per-line form counts, keyed by line number.
pub fn parse_form_coverage(html: &str) -> LineHits {
    let mut found = HashMap::new();
    for caps in SPAN_FORMS.captures_iter(html) {
        let total = digits(&caps[2]);
        if total > 0 {
            found.insert(digits(&caps[3]), (digits(&caps[1]), total));
        }
    }
    found
}

fn digits(text: &str) -> i64 {
    text.bytes().fold(0_i64, |acc, byte| {
        acc.saturating_mul(10)
            .saturating_add(i64::from(byte - b'0'))
    })
}

static DA_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^DA:([0-9]+),([0-9]+)").expect("valid DA regex"));
static BRDA_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^BRDA:([0-9]+),([^,]*),([^,]*),(-|[0-9]+)").expect("valid BRDA regex")
});

/// Python `_parse_lcov`: LCOV records keyed by the `SF:` source path.
pub fn parse_lcov(text: &str) -> Keyed<FileCoverage> {
    let mut out = Keyed::default();
    let mut current_file: Option<String> = None;
    let mut current = FileCoverage::default();
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(path) = line.strip_prefix("SF:") {
            store_lcov(
                &mut out,
                current_file.replace(path.to_string()),
                std::mem::take(&mut current),
            );
        } else if line == "end_of_record" {
            store_lcov(&mut out, current_file.take(), std::mem::take(&mut current));
        } else if current_file.is_some() {
            read_lcov_line(&mut current, line);
        }
    }
    store_lcov(&mut out, current_file, current);
    out
}

/// CR-45: an LCOV report is incomplete when its last non-empty line is not `end_of_record`.
/// A report with only white space is complete, as it holds no record.
pub fn is_incomplete(text: &str) -> bool {
    text.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .is_some_and(|line| line.trim() != "end_of_record")
}

fn store_lcov(out: &mut Keyed<FileCoverage>, file: Option<String>, record: FileCoverage) {
    if let Some(name) = file {
        out.insert(name, record);
    }
}

fn read_lcov_line(record: &mut FileCoverage, line: &str) {
    if let Some(caps) = DA_LINE.captures(line) {
        let hit = is_hit(&caps[2]);
        record.lines.insert(digits(&caps[1]), (i64::from(hit), 1));
    } else if let Some(caps) = BRDA_LINE.captures(line) {
        let entry = record.branches.entry(digits(&caps[1])).or_insert((0, 0));
        entry.0 += i64::from(branch_hit(&caps[4]));
        entry.1 += 1;
    }
}

fn is_hit(count: &str) -> bool {
    count.bytes().any(|byte| byte != b'0')
}

fn branch_hit(taken: &str) -> bool {
    taken != "-" && is_hit(taken)
}

/// Python `_parse_go_profile`: Go coverage blocks keyed by file path. Errors name the bad line.
pub fn parse_go_profile(text: &str) -> Result<Keyed<Vec<GoSegment>>, String> {
    let mut out: Keyed<Vec<GoSegment>> = Keyed::default();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("mode:") {
            continue;
        }
        let (file, segment) = parse_go_segment(line)
            .ok_or_else(|| format!("invalid coverage segment on line {}: {raw:?}", index + 1))?;
        out.get_mut_or_default(file.to_string()).push(segment);
    }
    Ok(out)
}

fn parse_go_segment(line: &str) -> Option<(&str, GoSegment)> {
    let fields: Vec<&str> = line.split_whitespace().collect();
    let &[location, statements, hits] = fields.as_slice() else {
        return None;
    };
    let (file, range) = location.split_once(':')?;
    let (start, end) = range.split_once(',')?;
    let segment = GoSegment {
        start: leading_int(start)?,
        end: leading_int(end)?,
        statements: python_int(statements)?,
        hits: python_int(hits)?,
    };
    Some((file, segment))
}

fn leading_int(text: &str) -> Option<i64> {
    python_int(text.split('.').next()?)
}

/// Go statement totals for the blocks that overlap the function's lines.
pub(super) fn go_totals(
    profile: &Keyed<Vec<GoSegment>>,
    path: &str,
    start: u32,
    end: u32,
    source_parts: &[Vec<String>],
) -> Option<(i64, i64)> {
    let segments = lookup(profile, path, source_parts)?;
    Some(
        segments
            .iter()
            .filter(|segment| segment.end >= i64::from(start) && segment.start <= i64::from(end))
            .fold((0_i64, 0_i64), |(covered, total), segment| {
                let hit = if segment.hits > 0 {
                    segment.statements
                } else {
                    0
                };
                (
                    covered.saturating_add(hit),
                    total.saturating_add(segment.statements),
                )
            }),
    )
}

/// Python `_go_percent`: statement coverage over the Go blocks that overlap the function's lines.
#[cfg(test)]
pub fn go_percent(
    profile: &Keyed<Vec<GoSegment>>,
    path: &str,
    start: u32,
    end: u32,
    source_parts: &[Vec<String>],
) -> Option<f64> {
    go_totals(profile, path, start, end, source_parts)
        .map(|(covered, total)| coverage_percent(covered, total))
}

static DOCTYPE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)<!DOCTYPE\b(?:[^>\[]|\[[^\]]*\])*>").expect("valid DOCTYPE regex")
});
static XML_TARGET: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\x{feff}?<\?xml\s").expect("valid XML target regex"));
static XML_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"^\x{feff}?<\?xml\s+version\s*=\s*(?:"[A-Za-z0-9_.:-]+"|'[A-Za-z0-9_.:-]+')(?:\s+encoding\s*=\s*(?:"[A-Za-z][A-Za-z0-9._-]*"|'[A-Za-z][A-Za-z0-9._-]*'))?(?:\s+standalone\s*=\s*(?:"(?:yes|no)"|'(?:yes|no)'))?\s*\?>"#)
        .expect("valid XML declaration regex")
});

/// True when the text starts with an XML declaration that is not well-formed.
fn bad_declaration(text: &str) -> bool {
    XML_TARGET.is_match(text) && !XML_DECL.is_match(text)
}

/// Python `_parse_jacoco_index`: JaCoCo methods keyed by `class#method`.
/// The DOCTYPE is deleted with the CR-24 rule, including an internal subset,
/// before the XML parser runs, and a malformed XML declaration is rejected.
pub fn parse_jacoco_index(text: &str) -> Result<Keyed<Vec<JacocoMethod>>, String> {
    let cleaned = DOCTYPE.replace_all(text, "");
    if bad_declaration(&cleaned) {
        return Err("XML declaration not well-formed".to_string());
    }
    let document = roxmltree::Document::parse(&cleaned).map_err(|error| error.to_string())?;
    let mut found: Keyed<Vec<JacocoMethod>> = Keyed::default();
    for class in document
        .descendants()
        .filter(|node| is_element(*node, "class"))
    {
        let class_name = class.attribute("name").unwrap_or("").replace('/', ".");
        for method in class.children().filter(|node| is_element(*node, "method")) {
            record_method(&mut found, &class_name, method)?;
        }
    }
    Ok(found)
}

fn is_element(node: roxmltree::Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name && node.tag_name().namespace().is_none()
}

fn record_method(
    found: &mut Keyed<Vec<JacocoMethod>>,
    class_name: &str,
    method: roxmltree::Node,
) -> Result<(), String> {
    let instruction = method
        .children()
        .find(|node| is_element(*node, "counter") && node.attribute("type") == Some("INSTRUCTION"));
    let Some(counter) = instruction else {
        return Ok(());
    };
    let key = format!("{class_name}#{}", method.attribute("name").unwrap_or(""));
    let entry = JacocoMethod {
        missed: count_attr(counter, "missed")?,
        covered: count_attr(counter, "covered")?,
        line: python_int(attr_or_zero(method, "line")).unwrap_or(0),
    };
    found.get_mut_or_default(key).push(entry);
    Ok(())
}

fn count_attr(counter: roxmltree::Node, name: &str) -> Result<i64, String> {
    let text = attr_or_zero(counter, name).trim();
    python_int(text).ok_or_else(|| format!("invalid JaCoCo {name} count: {text:?}"))
}

fn attr_or_zero<'a, 'i>(node: roxmltree::Node<'a, 'i>, name: &'a str) -> &'a str {
    node.attribute(name)
        .filter(|value| !value.is_empty())
        .unwrap_or("0")
}

/// CR-47: the JaCoCo class and method that `jacoco_totals` selects.
pub(super) fn jacoco_selected(
    index: &Keyed<Vec<JacocoMethod>>,
    class_names: &[&str],
    method_name: &str,
    line: u32,
) -> Option<(String, JacocoMethod)> {
    let pool: Vec<(String, JacocoMethod)> = class_names
        .iter()
        .filter_map(|class| {
            index
                .get(&format!("{class}#{method_name}"))
                .map(|methods| (*class, methods))
        })
        .flat_map(|(class, methods)| {
            methods
                .iter()
                .map(move |method| (class.to_string(), *method))
        })
        .collect();
    let line = i64::from(line);
    if let Some(selected) = pool.iter().find(|(_, method)| method.line == line) {
        return Some(selected.clone());
    }
    pool.iter()
        .min_by_key(|(_, method)| method.line.abs_diff(line))
        .cloned()
}

/// JaCoCo instruction totals of the method at the function's line, else the nearest method by line.
pub(super) fn jacoco_totals(
    index: &Keyed<Vec<JacocoMethod>>,
    class_names: &[&str],
    method_name: &str,
    line: u32,
) -> Option<(i64, i64)> {
    jacoco_selected(index, class_names, method_name, line).map(|(_, method)| method_totals(&method))
}

/// Python `_jacoco_percent`: the method at the function's line, else the nearest method by line.
#[cfg(test)]
pub fn jacoco_percent(
    index: &Keyed<Vec<JacocoMethod>>,
    class_names: &[&str],
    method_name: &str,
    line: u32,
) -> Option<f64> {
    jacoco_totals(index, class_names, method_name, line)
        .map(|(covered, total)| coverage_percent(covered, total))
}

fn method_totals(method: &JacocoMethod) -> (i64, i64) {
    (method.covered, method.missed.saturating_add(method.covered))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coverage_report::paths::source_parts;

    fn profile(text: &str) -> Keyed<Vec<GoSegment>> {
        parse_go_profile(text).expect("valid profile")
    }

    // CR-12: cloverage form counts are read per line from the span title and the line number.
    #[test]
    fn cr_12_cloverage_form_counts_are_read_per_line() {
        let html =
            r#"<span class="pc" title="1 out of 2 forms covered">   4&nbsp;&nbsp;(if x 1)</span>"#;
        assert_eq!(parse_form_coverage(html), HashMap::from([(4, (1, 2))]));
    }

    // CR-12: a span with no forms (total 0) contributes nothing.
    #[test]
    fn cr_12_form_coverage_ignores_a_span_with_no_forms() {
        let html =
            r#"<span class="pc" title="0 out of 0 forms covered">   4&nbsp;&nbsp;(if x 1)</span>"#;
        assert!(parse_form_coverage(html).is_empty());
    }

    // CR-12: LCOV DA records give line hits, and a record without end_of_record is still stored.
    #[test]
    fn cr_12_lcov_keeps_a_file_that_has_no_end_record() {
        let parsed = parse_lcov("SF:src/demo/app.ts\nDA:2,1\nDA:3,0\n");
        let record = parsed.get("src/demo/app.ts").expect("record stored");
        assert_eq!(record.lines[&2], (1, 1));
        assert_eq!(record.lines[&3], (0, 1));
    }

    // CR-10: LCOV branch records give branch hits, and a '-' taken count is not a hit.
    #[test]
    fn cr_10_lcov_branch_records_are_counted_and_dash_is_not_a_hit() {
        let parsed = parse_lcov(
            "SF:src/demo/app.ts\nBRDA:3,0,0,1\nBRDA:3,0,1,0\nBRDA:3,0,2,-\nend_of_record\n",
        );
        let record = parsed.get("src/demo/app.ts").expect("record stored");
        assert_eq!(record.branches[&3], (1, 3));
    }

    // CR-10: a zero-total span has no branch percentage, and a span with no lines is 0.0.
    #[test]
    fn cr_10_coverage_percent_is_zero_when_there_is_nothing_to_count() {
        assert_eq!(coverage_percent(0, 0), 0.0);
        assert_eq!(percent_for_range(&LineHits::new(), 1, 3, &[]), 0.0);
        assert_eq!(branch_percent(&FileCoverage::default(), 1, 3, &[]), None);
    }

    // CR-12: Go profile blocks score statement ranges: the first block is covered, the second is not.
    #[test]
    fn cr_12_go_profile_matches_statement_ranges() {
        let parsed = profile(
            "mode: set\ngithub.com/acme/demo/board.go:4.1,6.2 2 1\ngithub.com/acme/demo/board.go:8.1,9.2 1 0\n",
        );
        assert_eq!(
            go_percent(&parsed, "board.go", 4, 6, &source_parts(&[])),
            Some(100.0)
        );
        assert_eq!(
            go_percent(&parsed, "board.go", 8, 9, &source_parts(&[])),
            Some(0.0)
        );
        assert_eq!(
            go_percent(&parsed, "other.go", 1, 3, &source_parts(&[])),
            None
        );
    }

    // CR-12: a Go function whose lines overlap no block is 0.0, not None.
    #[test]
    fn cr_12_go_percent_is_zero_when_no_segment_overlaps() {
        let parsed = profile("mode: set\ndemo/board.go:4.1,6.2 2 1\n");
        assert_eq!(
            go_percent(&parsed, "demo/board.go", 20, 22, &source_parts(&[])),
            Some(0.0)
        );
    }

    // CR-12: a malformed Go profile line is an error that names the segment.
    #[test]
    fn cr_12_go_profile_rejects_a_broken_line() {
        let error = parse_go_profile("mode: set\nnot a segment\n").expect_err("broken line");
        assert!(error.contains("invalid coverage segment"), "{error}");
    }

    // CR-12: the most specific Go profile key wins, a tie matches nothing, and "/" matches nothing.
    #[test]
    fn cr_12_the_most_specific_prefix_wins_and_a_tie_matches_nothing() {
        let specific =
            profile("mode: set\nother/proj/src/a.go:1.1,2.2 1 0\nproj/src/a.go:1.1,2.2 1 1\n");
        assert_eq!(
            go_percent(&specific, "src/a.go", 1, 2, &source_parts(&[])),
            Some(100.0)
        );
        let tied = profile("mode: set\nproj/a.go:1.1,2.2 1 1\nother/a.go:1.1,2.2 1 0\n");
        assert_eq!(go_percent(&tied, "a.go", 1, 2, &source_parts(&[])), None);
        assert_eq!(go_percent(&specific, "/", 1, 2, &source_parts(&[])), None);
    }

    // CR-12: an exact Go profile key wins over a suffix-matching key.
    #[test]
    fn cr_12_exact_profile_key_wins_over_a_suffix() {
        let parsed = profile("mode: set\na/b/main.go:1.1,2.2 1 1\nb/main.go:1.1,2.2 1 0\n");
        assert_eq!(
            go_percent(&parsed, "b/main.go", 1, 2, &source_parts(&[])),
            Some(0.0)
        );
        assert_eq!(
            go_percent(&parsed, "a/b/main.go", 1, 2, &source_parts(&[])),
            Some(100.0)
        );
    }

    // CR-12: a JaCoCo method counts by its class and method name, and a counter with no fields is 0.
    #[test]
    fn cr_12_jacoco_index_reads_class_and_method_counters() {
        let xml = r#"<report><package><class name="demo/pkg/Board">
            <method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method>
            <method name="empty" line="6"><counter type="INSTRUCTION"/></method>
            <method name="skip" line="7"><counter type="LINE" missed="9" covered="9"/></method>
        </class></package></report>"#;
        let index = parse_jacoco_index(xml).expect("valid jacoco");
        assert_eq!(
            index.get("demo.pkg.Board#place"),
            Some(&vec![JacocoMethod {
                missed: 1,
                covered: 3,
                line: 4
            }])
        );
        assert_eq!(
            index.get("demo.pkg.Board#empty"),
            Some(&vec![JacocoMethod {
                missed: 0,
                covered: 0,
                line: 6
            }])
        );
        assert!(index.get("demo.pkg.Board#skip").is_none());
    }

    // CR-12: a JaCoCo method without an instruction counter is skipped, and a non-numeric line becomes 0.
    #[test]
    fn cr_12_jacoco_skips_methods_without_an_instruction_counter() {
        let xml = r#"<report>
          <class name="demo/pkg/Board">
            <method name="skip" line="2"><counter type="LINE" missed="1" covered="0"/></method>
            <method name="bad" line="nope"><counter type="INSTRUCTION" missed="1" covered="1"/></method>
            <counter type="INSTRUCTION" missed="0" covered="1"/>
          </class>
        </report>"#;
        let found = parse_jacoco_index(xml).expect("valid jacoco");
        assert_eq!(
            found
                .get("demo.pkg.Board#bad")
                .map(|methods| methods[0].line),
            Some(0)
        );
        assert!(found.get("demo.pkg.Board#skip").is_none());
    }

    // CR-12: a JaCoCo DOCTYPE is accepted by the parser, and a report with no methods has none.
    #[test]
    fn cr_12_jacoco_doctype_is_accepted_by_the_parser() {
        let xml = r#"<?xml version="1.0"?><!DOCTYPE report PUBLIC "x" "report.dtd"><report/>"#;
        assert_eq!(
            parse_jacoco_index(xml)
                .expect("valid jacoco")
                .into_iter()
                .count(),
            0
        );
    }

    // CR-12: when no method sits on the function's line, the nearest method by line supplies the value.
    #[test]
    fn cr_12_jacoco_uses_the_nearest_method() {
        let index = parse_jacoco_index(
            r#"<report><class name="demo/Board"><method name="place" line="20"><counter type="INSTRUCTION" missed="4" covered="0"/></method></class></report>"#,
        )
        .expect("valid jacoco");
        assert_eq!(
            jacoco_percent(&index, &["demo.Board"], "place", 18),
            Some(0.0)
        );
    }

    // CR-12: a JaCoCo lookup with no matching method is None.
    #[test]
    fn cr_12_jacoco_is_none_when_no_method_matches() {
        let index = parse_jacoco_index("<report/>").expect("valid jacoco");
        assert_eq!(jacoco_percent(&index, &["demo.Board"], "place", 4), None);
    }

    // CR-47: the selected JaCoCo method keeps its class, preferring an exact line, else the nearest line.
    #[test]
    fn cr_47_jacoco_selected_keeps_the_matched_class() {
        let index = parse_jacoco_index(
            r#"<report>
              <class name="a/Board"><method name="place" line="20"><counter type="INSTRUCTION" missed="4" covered="0"/></method></class>
              <class name="b/Board"><method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method></class>
            </report>"#,
        )
        .expect("valid jacoco");
        let classes = ["a.Board", "b.Board"];
        assert_eq!(
            jacoco_selected(&index, &classes, "place", 4),
            Some((
                "b.Board".to_string(),
                JacocoMethod {
                    missed: 1,
                    covered: 3,
                    line: 4
                }
            ))
        );
        assert_eq!(
            jacoco_selected(&index, &["a.Board"], "place", 18),
            Some((
                "a.Board".to_string(),
                JacocoMethod {
                    missed: 4,
                    covered: 0,
                    line: 20
                }
            ))
        );
        assert_eq!(jacoco_selected(&index, &classes, "other", 4), None);
    }

    // CR-12: a span with one form (1 out of 1) is kept, so its line is recorded.
    #[test]
    fn cr_12_form_coverage_keeps_a_span_with_one_form() {
        let html =
            r#"<span class="pc" title="1 out of 1 forms covered">   5&nbsp;&nbsp;(if x 1)</span>"#;
        assert_eq!(parse_form_coverage(html), HashMap::from([(5, (1, 1))]));
    }

    // CR-12: a broken Go profile line is reported by its 1-based line number.
    #[test]
    fn cr_12_go_profile_error_names_the_one_based_line() {
        let error = parse_go_profile("mode: set\ndemo/board.go:4.1,6.2 2 1\nnot a segment\n")
            .expect_err("broken line");
        assert!(error.contains("on line 3:"), "{error}");
    }

    // CR-12: a Go block ending on a function's first line, or starting on its last line, overlaps it.
    #[test]
    fn cr_12_go_blocks_touching_the_function_edges_overlap_it() {
        let parsed = profile("mode: set\ndemo/board.go:4.1,6.2 2 1\ndemo/board.go:8.1,9.2 1 0\n");
        assert_eq!(
            go_percent(&parsed, "demo/board.go", 6, 8, &source_parts(&[])),
            Some(66.66666666666667)
        );
    }

    // CR-12: only a plain <class> element supplies JaCoCo methods; other and namespaced elements do not.
    #[test]
    fn cr_12_jacoco_only_a_plain_class_element_supplies_methods() {
        let xml = r#"<report>
            <other name="demo/pkg/Board"><method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method></other>
            <x:class xmlns:x="urn:x" name="demo/pkg/Board"><method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method></x:class>
            <class name="demo/pkg/Board"><method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method></class>
        </report>"#;
        let index = parse_jacoco_index(xml).expect("valid jacoco");
        assert_eq!(index.get("demo.pkg.Board#place").map(Vec::len), Some(1));
    }

    // CR-12: a JaCoCo report with a DOCTYPE line parses, and its method scores.
    #[test]
    fn cr_12_jacoco_report_with_a_doctype_parses_and_scores() {
        let xml = r#"<?xml version="1.0"?>
<!DOCTYPE report PUBLIC "-//JACOCO//DTD Report 1.1//EN" "report.dtd">
<report name="x"><class name="demo/Board"><method name="place" line="4"><counter type="INSTRUCTION" missed="1" covered="3"/></method></class></report>"#;
        let index = parse_jacoco_index(xml).expect("valid jacoco");
        assert_eq!(
            jacoco_percent(&index, &["demo.Board"], "place", 4),
            Some(75.0)
        );
    }

    // CR-3
    #[test]
    fn cr_3_go_profile_numbers_follow_python_int() {
        let parsed = profile("mode: set\nf.go:1_0.1,+2.2 1_0 +1\n");
        assert_eq!(
            parsed.get("f.go"),
            Some(&vec![GoSegment {
                start: 10,
                end: 2,
                statements: 10,
                hits: 1
            }])
        );
    }

    // CR-3
    #[test]
    fn cr_3_go_profile_numbers_beyond_64_bits_are_clamped() {
        let parsed =
            profile("mode: set\nf.go:1.1,2.2 99999999999999999999999 99999999999999999999999\n");
        assert_eq!(
            parsed.get("f.go"),
            Some(&vec![GoSegment {
                start: 1,
                end: 2,
                statements: i64::MAX,
                hits: i64::MAX
            }])
        );
    }

    // CR-3
    #[test]
    fn cr_3_go_profile_misplaced_underscore_is_an_error() {
        assert!(parse_go_profile("mode: set\nf.go:1.1,2.2 1_ 1\n").is_err());
    }

    // CR-3
    #[test]
    fn cr_3_jacoco_counts_follow_python_int() {
        let index = parse_jacoco_index(
            r#"<report><class name="f/C"><method name="m" line="+0_1"><counter type="INSTRUCTION" missed="1_0" covered="+0_4"/></method></class></report>"#,
        )
        .expect("valid jacoco");
        assert_eq!(
            index.get("f.C#m"),
            Some(&vec![JacocoMethod {
                missed: 10,
                covered: 4,
                line: 1
            }])
        );
    }

    // CR-3
    #[test]
    fn cr_3_jacoco_count_that_is_not_python_int_is_an_error() {
        let result = parse_jacoco_index(
            r#"<report><class name="f/C"><method name="m" line="1"><counter type="INSTRUCTION" missed="1__0" covered="1"/></method></class></report>"#,
        );
        assert!(result.is_err());
    }

    // CR-3
    #[test]
    fn cr_3_clamped_go_statements_do_not_overflow() {
        let parsed = profile(
            "mode: set\nf.go:1.1,2.2 99999999999999999999 1\nf.go:1.1,2.2 99999999999999999999 0\n",
        );
        assert_eq!(
            go_percent(&parsed, "f.go", 1, 2, &source_parts(&[])),
            Some(100.0)
        );
    }

    // CR-3
    #[test]
    fn cr_3_clamped_form_counts_do_not_overflow() {
        let html = r#"<span class="pc" title="99999999999999999999 out of 99999999999999999999 forms covered">   1&nbsp;&nbsp;(if x 1)</span><span class="pc" title="99999999999999999999 out of 99999999999999999999 forms covered">   2&nbsp;&nbsp;(if x 1)</span>"#;
        assert_eq!(
            percent_for_range(&parse_form_coverage(html), 1, 2, &[]),
            100.0
        );
    }

    // CR-3
    #[test]
    fn cr_3_a_jacoco_method_line_at_the_extreme_does_not_overflow() {
        let index = parse_jacoco_index(
            r#"<report><class name="demo/Board"><method name="place" line="-99999999999999999999"><counter type="INSTRUCTION" missed="1" covered="0"/></method><method name="place" line="+5"><counter type="INSTRUCTION" missed="0" covered="2"/></method></class></report>"#,
        )
        .expect("valid jacoco");
        assert_eq!(
            jacoco_percent(&index, &["demo.Board"], "place", 1),
            Some(100.0)
        );
    }

    const JACOCO_BODY: &str = r#"<report><class name="a/B"><method name="f" line="1"><counter type="INSTRUCTION" missed="1" covered="1"/></method></class></report>"#;

    // CR-3: DOCTYPE text is removed by regex before parsing, so junk in it is ignored.
    #[test]
    fn cr_3_jacoco_doctype_text_is_removed_like_the_original() {
        let xml = format!("<!DOCTYPE r\"&\\=2eport PUBLIC \"x\">\n{}", JACOCO_BODY);
        let index = parse_jacoco_index(&xml).expect("valid jacoco");
        assert_eq!(index.get("a.B#f").map(Vec::len), Some(1));
    }

    // CR-3: the DOCTYPE match ignores case, as the original's IGNORECASE regex does.
    #[test]
    fn cr_3_jacoco_doctype_is_matched_without_regard_to_case() {
        let xml = format!("<!doctype x>\n{}", JACOCO_BODY);
        let index = parse_jacoco_index(&xml).expect("valid jacoco");
        assert_eq!(index.get("a.B#f").map(Vec::len), Some(1));
    }

    // CR-24: a DOCTYPE with an internal subset is deleted whole, so its entity declarations never reach the XML parser.
    #[test]
    fn cr_24_jacoco_doctype_with_an_internal_subset_is_deleted() {
        let xml = format!("<!DOCTYPE a [<!ENTITY x \"y\">]>\n{}", JACOCO_BODY);
        let index = parse_jacoco_index(&xml).expect("valid jacoco");
        assert_eq!(index.get("a.B#f").map(Vec::len), Some(1));
    }

    // CR-24: an opening bracket with no closing bracket is not a DOCTYPE the rule can delete, so the parse fails.
    #[test]
    fn cr_24_jacoco_doctype_with_an_unclosed_internal_subset_is_an_error() {
        let xml = format!("<!DOCTYPE a [\n{}", JACOCO_BODY);
        assert!(parse_jacoco_index(&xml).is_err());
    }

    // CR-24, AC-33: the DOCTYPE of PR 27 over several lines gives 75.0 for demo.pkg.Board#place.
    #[test]
    fn cr_24_ac_33_jacoco_doctype_over_several_lines_gives_75_percent() {
        let xml = r#"<?xml version="1.0"?>
<!DOCTYPE report PUBLIC "-//JACOCO//DTD Report 1.1//EN" "report.dtd" [
  <!ELEMENT report (class*)>
]>
<report>
  <class name="demo/pkg/Board">
    <method name="place" line="4">
      <counter type="INSTRUCTION" missed="1" covered="3"/>
    </method>
  </class>
</report>
"#;
        let index = parse_jacoco_index(xml).expect("valid jacoco");
        assert_eq!(
            jacoco_percent(&index, &["demo.pkg.Board"], "place", 4),
            Some(75.0)
        );
    }

    // CR-3: a declaration standalone value other than yes or no is an error that names the value.
    #[test]
    fn cr_3_jacoco_standalone_must_be_yes_or_no() {
        let bad = format!(
            "<?xml version=\"1.0\" standalone=\"yeses\"?>\n{}",
            JACOCO_BODY
        );
        let Err(message) = parse_jacoco_index(&bad) else {
            panic!("expected an error")
        };
        assert_eq!(message, "XML declaration not well-formed");
        let maybe = format!(
            "<?xml version=\"1.0\" standalone=\"maybe\"?>\n{}",
            JACOCO_BODY
        );
        assert!(parse_jacoco_index(&maybe).is_err());
        let bom = format!(
            "\u{feff}<?xml version=\"1.0\" standalone=\"yeses\"?>\n{}",
            JACOCO_BODY
        );
        assert!(parse_jacoco_index(&bom).is_err());
    }

    // CR-3: standalone yes or no in either quote style, or no standalone at all, is accepted.
    #[test]
    fn cr_3_jacoco_standalone_yes_or_no_is_accepted() {
        for declaration in [
            "<?xml version=\"1.0\" standalone='no'?>",
            "<?xml version=\"1.0\" standalone = \"yes\"?>",
            "<?xml version=\"1.0\"?>",
        ] {
            let xml = format!("{}\n{}", declaration, JACOCO_BODY);
            let index = parse_jacoco_index(&xml).expect("valid jacoco");
            assert_eq!(index.get("a.B#f").map(Vec::len), Some(1));
        }
    }

    // CR-3: the standalone check reads only the declaration, so an attribute that mentions it is ignored.
    #[test]
    fn cr_3_jacoco_standalone_text_in_an_attribute_is_ignored() {
        let xml = r#"<report note="standalone='x'"><class name="a/B"><method name="f" line="1"><counter type="INSTRUCTION" missed="1" covered="1"/></method></class></report>"#;
        let index = parse_jacoco_index(xml).expect("valid jacoco");
        assert_eq!(index.get("a.B#f").map(Vec::len), Some(1));
    }

    // CR-3: a malformed XML declaration is an error; any version, any encoding name, a BOM, and xml-stylesheet are fine.
    #[test]
    fn cr_3_jacoco_declaration_must_be_well_formed() {
        for declaration in [
            "<?xml version=\"1.0\" encoding=\"é&.UTF-8\"?>",
            "<?xml encoding=\"UTF-8\"?>",
            "<?xml version=\"1.0\" standalone=\"no\" encoding=\"UTF-8\"?>",
            "<?xml version=\"1.0\" foo=\"x\"?>",
            "<?xml version=\"1.0\" standalone=\"maybe\"?>",
        ] {
            let xml = format!("{}\n{}", declaration, JACOCO_BODY);
            let Err(message) = parse_jacoco_index(&xml) else {
                panic!("expected an error for {declaration}")
            };
            assert_eq!(message, "XML declaration not well-formed");
        }
        for declaration in [
            "<?xml version=\"2.0\"?>",
            "<?xml version='1.0' encoding='bogus-1.2' standalone = 'no' ?>",
            "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\"?>",
        ] {
            let xml = format!("{}\n{}", declaration, JACOCO_BODY);
            let index = parse_jacoco_index(&xml).expect("valid jacoco");
            assert_eq!(index.get("a.B#f").map(Vec::len), Some(1));
        }
        let stylesheet = format!("<?xml-stylesheet href=\"a\"?>\n{}", JACOCO_BODY);
        let index = parse_jacoco_index(&stylesheet).expect("valid jacoco");
        assert_eq!(index.get("a.B#f").map(Vec::len), Some(1));
    }
}
