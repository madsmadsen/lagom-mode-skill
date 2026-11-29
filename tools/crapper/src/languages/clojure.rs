// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/languages/clojure.py

//! Clojure cyclomatic complexity, ported from crap4clj.
//!
//! Decision points are the same forms crap4clj counts: `if` / `when` and their
//! variants, `and`, `or`, `loop`, `catch`, and each clause of `cond`, `condp`,
//! `case`, `cond->`, `cond->>`, `some->`, and `some->>`. Clojure has no
//! tree-sitter grammar here, so this module reads the forms itself.
//!
//! A function in the body of a `defn` is its own entry (CR-31): a `letfn` binding,
//! a named `(fn name [...])`, and an inner `(defn name ...)`. Its name lists the
//! enclosing functions, then its own name, joined by dots, for example
//! `outer.helper`. Its decision points do not count for the enclosing function.
//! An anonymous `(fn [...])` and `#(...)` stay inside. A hidden form holds no entry (CR-34): the form
//! after a quote or a syntax quote, a `(quote ...)` list, a `(comment ...)` list, and a form that
//! `#_` discards. A hidden form is still text of the function around it for its complexity.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::languages::ts::claim;
use crate::model::Function;

macro_rules! static_regex {
    ($name:ident, $pattern:expr) => {
        static $name: LazyLock<Regex> =
            LazyLock::new(|| Regex::new($pattern).expect("static pattern is valid"));
    };
}

static_regex!(
    DECISION,
    r"\((if-not|if-let|if-some|when-not|when-let|when-some|when-first|if|when|and|or|loop|catch)[\s\)]"
);
static_regex!(
    COND,
    r"\((some->>|some->|cond->>|cond->|cond|condp|case)[\s\)]"
);
static_regex!(NS, r"\(\s*ns\s+([A-Za-z0-9*+!_?.\-/]+)");
static_regex!(IN_NS, r"\(\s*in-ns\s+'([A-Za-z0-9*+!_?.\-/]+)\s*\)");
static_regex!(
    IN_NS_QUOTE,
    r"\(\s*in-ns\s+\(quote\s+([A-Za-z0-9*+!_?.\-/]+)\)\s*\)"
);

/// Characters that end a string, character literal, or atom.
const FORM_DELIMITERS: &[char] = &['(', ')', '[', ']', '{', '}', '"', ';'];
/// Characters that end a character literal: the delimiters plus `,`.
const CHAR_DELIMITERS: &[char] = &['(', ')', '[', ']', '{', '}', '"', ';', ','];
/// Characters that end a name read after `defn`.
const NAME_STOPS: &[char] = &[' ', '\t', '\n', '\r', '(', ')', '[', ']', '{', '}', '"'];
/// Source file suffixes removed when a namespace is taken from a path.
const SOURCE_SUFFIXES: &[&str] = &[".clj", ".cljs", ".cljc", ".bb"];

/// A top-level `defn`-style form and its complexity, or a function nested in one (CR-31).
/// A nested function has a dotted name that lists the enclosing functions.
#[derive(Debug, PartialEq)]
struct Found {
    name: String,
    start_line: u32,
    end_line: u32,
    complexity: u32,
    nested: bool,
}

fn chars_of(text: &str) -> Vec<char> {
    text.chars().collect()
}

/// First index at or after `index` whose character fails `keep`, or the end of `source`.
fn skip_while(source: &[char], index: usize, keep: impl Fn(char) -> bool) -> usize {
    let start = index.min(source.len());
    source[start..]
        .iter()
        .position(|&ch| !keep(ch))
        .map_or(source.len(), |offset| start + offset)
}

fn starts_with_at(source: &[char], index: usize, prefix: &str) -> bool {
    prefix
        .chars()
        .enumerate()
        .all(|(offset, ch)| source.get(index + offset) == Some(&ch))
}

fn newlines(chars: &[char]) -> u32 {
    chars.iter().filter(|&&ch| ch == '\n').count() as u32
}

fn line_end(source: &[char], index: usize) -> usize {
    skip_while(source, index, |ch| ch != '\n')
}

fn skip_space(source: &[char], index: usize) -> usize {
    skip_while(source, index, char::is_whitespace)
}

fn skip_to_name_stop(source: &[char], index: usize) -> usize {
    skip_while(source, index, |ch| !NAME_STOPS.contains(&ch))
}

/// Index just after a string whose opening quote is at `start`.
fn string_end(source: &[char], start: usize) -> usize {
    let mut escaped = false;
    for (offset, &ch) in source[start + 1..].iter().enumerate() {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return start + 2 + offset;
        }
    }
    source.len()
}

fn char_literal_end(source: &[char], index: usize) -> usize {
    skip_while(source, index + 2, |ch| {
        !(ch.is_whitespace() || CHAR_DELIMITERS.contains(&ch))
    })
}

/// Index after a string, character literal, or comment that starts at `index`.
fn skip_reader_token(source: &[char], index: usize) -> Option<usize> {
    match source[index] {
        '"' => Some(string_end(source, index)),
        '\\' => Some(char_literal_end(source, index)),
        ';' => Some(line_end(source, index)),
        _ => None,
    }
}

fn closer_of(opener: char) -> char {
    match opener {
        '(' => ')',
        '[' => ']',
        _ => '}',
    }
}

/// Index just after the bracket that closes the one at `start`.
fn balanced_end(source: &[char], start: usize) -> usize {
    let opener = source[start];
    let closer = closer_of(opener);
    let mut depth = 0u32;
    let mut resume = start;
    for (index, &ch) in source.iter().enumerate().skip(start) {
        if index < resume {
            continue;
        }
        if let Some(next) = skip_reader_token(source, index) {
            resume = next;
            continue;
        }
        if ch == opener {
            depth += 1;
        } else if ch == closer {
            depth -= 1;
            if depth == 0 {
                return index + 1;
            }
        }
    }
    source.len()
}

fn skip_ignorable(source: &[char], index: usize) -> usize {
    let mut resume = index;
    for (i, &ch) in source.iter().enumerate().skip(index) {
        if i < resume {
            continue;
        }
        if ch == ';' {
            resume = line_end(source, i);
        } else if !ch.is_whitespace() {
            return i;
        }
    }
    source.len()
}

fn end_of_one_form(source: &[char], index: usize) -> usize {
    match source[index] {
        '(' | '[' | '{' => balanced_end(source, index),
        '"' => string_end(source, index),
        '\\' => char_literal_end(source, index),
        '#' if starts_with_at(source, index, "#_") => form_end(source, index + 2),
        _ => skip_while(source, index, |ch| {
            !ch.is_whitespace() && !FORM_DELIMITERS.contains(&ch)
        }),
    }
}

/// Index just after the next form. `index` may sit on whitespace before it.
fn form_end(source: &[char], index: usize) -> usize {
    let start = skip_ignorable(source, index);
    if start >= source.len() {
        start
    } else {
        end_of_one_form(source, start)
    }
}

fn fill_span(start: usize, end: usize, fill: char, out: &mut String) {
    out.extend(std::iter::repeat_n(fill, end - start));
}

/// Masks the string, character literal, comment, or `#_` form at `index` into `out` and returns the
/// index after it. A comment and a `#_` form become spaces. A string and a character literal become
/// `text_fill`. A plain character is copied to `out` and returns `None`.
fn mask_or_copy(source: &[char], index: usize, text_fill: char, out: &mut String) -> Option<usize> {
    if starts_with_at(source, index, "#_") {
        let end = form_end(source, index + 2);
        fill_span(index, end, ' ', out);
        return Some(end);
    }
    let (end, fill) = match source[index] {
        '"' => (string_end(source, index), text_fill),
        '\\' => (char_literal_end(source, index), text_fill),
        ';' => (line_end(source, index), ' '),
        ch => {
            out.push(ch);
            return None;
        }
    };
    fill_span(index, end, fill, out);
    Some(end)
}

/// Blanks strings, comments, character literals, and `#_` discarded forms.
///
/// Character literals are blanked before `"` or `;` can be read, so `\"` does
/// not open a string and `\;` does not open a comment.
fn without_strings_and_comments(source: &[char]) -> String {
    masked(source, ' ')
}

/// The source with comments and `#_` forms as spaces, and strings and character literals as runs of
/// `text_fill`. The text has the same number of characters as `source`.
fn masked(source: &[char], text_fill: char) -> String {
    let mut out = String::with_capacity(source.len());
    let mut resume = 0;
    for index in 0..source.len() {
        if index < resume {
            continue;
        }
        if let Some(end) = mask_or_copy(source, index, text_fill, &mut out) {
            resume = end;
        }
    }
    out
}

/// Tracks the bracket depth of a form body while counting its top-level forms.
#[derive(Default)]
struct FormCounter {
    depth: u32,
    in_form: bool,
    forms: i64,
}

impl FormCounter {
    fn new() -> Self {
        Self {
            depth: 1,
            ..Self::default()
        }
    }

    /// A form starts at this character unless a form is already in progress at top level.
    fn begin_form(&mut self) {
        if self.depth == 1 && !self.in_form {
            self.forms += 1;
        }
        self.in_form = true;
    }

    fn open(&mut self) {
        self.begin_form();
        self.depth += 1;
    }

    fn close(&mut self) {
        self.depth -= 1;
    }

    fn atom(&mut self) {
        self.begin_form();
    }

    fn space(&mut self) {
        self.in_form = self.depth != 1;
    }
}

fn count_top_level_forms(text: &[char], start: usize) -> i64 {
    let mut counter = FormCounter::new();
    for &ch in &text[start..] {
        if counter.depth == 0 {
            break;
        }
        match ch {
            '(' | '[' | '{' => counter.open(),
            ')' | ']' | '}' => counter.close(),
            _ if ch.is_whitespace() => counter.space(),
            _ => counter.atom(),
        }
    }
    counter.forms
}

/// Forms that come before the clauses of a `form_type` (the test and the expression).
fn form_skip(form_type: &str) -> i64 {
    match form_type {
        "condp" => 2,
        "case" | "cond->" | "cond->>" | "some->" | "some->>" => 1,
        _ => 0,
    }
}

/// Clauses in `remaining` forms. `case` also counts a trailing default form.
fn pairwise_clause_count(form_type: &str, remaining: i64) -> i64 {
    let base = remaining.div_euclid(2);
    if form_type == "case" && remaining.rem_euclid(2) == 1 {
        base + 1
    } else {
        base
    }
}

/// Decisions added by one `cond`-style form whose name starts at `match_start`.
fn count_clauses(text: &[char], form_type: &str, match_start: usize) -> i64 {
    let body_start = skip_while(text, match_start, |ch| !ch.is_whitespace() && ch != ')');
    let remaining = count_top_level_forms(text, body_start) - form_skip(form_type);
    match form_type {
        "some->" | "some->>" => remaining,
        _ => pairwise_clause_count(form_type, remaining),
    }
}

fn count_cond_decisions(clean: &str) -> i64 {
    let chars = chars_of(clean);
    COND.captures_iter(clean)
        .map(|caps| {
            let start = clean[..caps.get_match().start()].chars().count();
            count_clauses(&chars, &caps[1], start)
        })
        .sum()
}

/// Cyclomatic complexity of one form. Can be negative for a `condp` or `case`
/// with no clauses, as in the original.
fn cyclomatic_complexity(fn_text: &str) -> i64 {
    let clean = without_strings_and_comments(&chars_of(fn_text));
    let simple = DECISION.find_iter(&clean).count() as i64;
    1 + simple + count_cond_decisions(&clean)
}

/// The model stores complexity as `u32`, so a negative count becomes 0.
fn to_u32(complexity: i64) -> u32 {
    u32::try_from(complexity.max(0)).unwrap_or(u32::MAX)
}

/// Index just after the `(` / `"` / `\` / `#_` reader token at `index`, with the line count after it.
fn skip_reader(source: &[char], index: usize, line: u32) -> Option<(usize, u32)> {
    let end = match source[index] {
        '\\' => return Some((char_literal_end(source, index), line)),
        ';' => line_end(source, index),
        '"' => string_end(source, index),
        '#' if starts_with_at(source, index, "#_") => form_end(source, index + 2),
        _ => return None,
    };
    Some((end, line + newlines(&source[index..end])))
}

fn skip_metadata(form: &[char], caret: usize) -> usize {
    let index = caret + 1;
    if form.get(index) == Some(&'{') {
        return balanced_end(form, index);
    }
    skip_to_name_stop(form, index)
}

fn skip_leading_metadata(form: &[char], index: usize) -> usize {
    let mut index = skip_space(form, index);
    for _ in form {
        if form.get(index) != Some(&'^') {
            break;
        }
        index = skip_space(form, skip_metadata(form, index));
    }
    index
}

fn keyword_ends(form: &[char], after: usize) -> bool {
    form.get(after).is_none_or(|ch| NAME_STOPS.contains(ch))
}

fn defn_keyword_end(form: &[char], index: usize) -> Option<usize> {
    ["defn-", "defn"].into_iter().find_map(|candidate| {
        let after = index + candidate.len();
        (starts_with_at(form, index, candidate) && keyword_ends(form, after)).then_some(after)
    })
}

fn read_name(form: &[char], index: usize) -> Option<String> {
    match form.get(index) {
        None => None,
        Some(ch) if FORM_DELIMITERS.contains(ch) => None,
        Some(_) => Some(form[index..skip_to_name_stop(form, index)].iter().collect()),
    }
}

/// The name of a form such as `(defn name ...)`, `(defn- name ...)`, or `(defn ^meta name ...)`.
fn defn_name(form: &[char]) -> Option<String> {
    if form.first() != Some(&'(') {
        return None;
    }
    let keyword_at = defn_keyword_end(form, skip_space(form, 1))?;
    read_name(form, skip_leading_metadata(form, keyword_at))
}

/// A function nested in a form: a `defn`, a named `fn`, or a `letfn` binding. `start` and `end` are
/// character positions in the form, and `end` is just after the closing bracket.
struct Span {
    start: usize,
    end: usize,
    name: String,
}

/// The name that follows the head of the form at `open`, after its metadata.
fn name_after_head(clean: &[char], head_end: usize) -> Option<String> {
    read_name(clean, skip_leading_metadata(clean, head_end))
}

/// The `letfn` binding forms of the form at `open`. Each is a list that starts with its name.
fn letfn_spans(clean: &[char], head_end: usize) -> Vec<Span> {
    let vector = skip_space(clean, head_end);
    if clean.get(vector) != Some(&'[') {
        return Vec::new();
    }
    let mut spans = Vec::new();
    let mut at = skip_space(clean, vector + 1);
    while clean.get(at) == Some(&'(') {
        let end = balanced_end(clean, at);
        if let Some(name) = read_name(clean, skip_space(clean, at + 1)) {
            spans.push(Span {
                start: at,
                end,
                name,
            });
        }
        at = skip_space(clean, end);
    }
    spans
}

/// The nested functions that start at the bracket `open`, from its head symbol.
fn spans_at(clean: &[char], open: usize) -> Vec<Span> {
    let head_start = skip_space(clean, open + 1);
    let head_end = skip_to_name_stop(clean, head_start);
    let head: String = clean[head_start..head_end].iter().collect();
    let named = match head.as_str() {
        "defn" | "defn-" | "fn" => name_after_head(clean, head_end),
        "letfn" => return letfn_spans(clean, head_end),
        _ => None,
    };
    named
        .map(|name| Span {
            start: open,
            end: balanced_end(clean, open),
            name,
        })
        .into_iter()
        .collect()
}

/// Characters that start a reader prefix of a form: a quote, a syntax quote, an unquote, a deref, and a
/// dispatch such as `#{` or `#(`.
const PREFIXES: &[char] = &['\'', '`', '~', '@', '#'];

/// Characters, besides letters and digits, that a symbol can hold.
const SYMBOL_PUNCTUATION: &str = "*+!-_?<>=.:/&%$";

/// True when the character at `index` starts a token: nothing before it, or a character that is not
/// part of a symbol. A quote in the middle of a symbol, as in `inc'`, is not a reader quote.
fn starts_token(clean: &[char], index: usize) -> bool {
    clean[..index]
        .last()
        .is_none_or(|ch| !(ch.is_alphanumeric() || SYMBOL_PUNCTUATION.contains(*ch)))
}

/// Index just after the form that starts at or after `at` in masked text. A reader prefix, such as the
/// quote at `at`, and the metadata of a form belong to it.
fn masked_form_end(clean: &[char], at: usize) -> usize {
    let mut at = skip_space(clean, at);
    loop {
        match clean.get(at) {
            Some(ch) if PREFIXES.contains(ch) => at = skip_space(clean, at + 1),
            Some('^') => {
                let meta = skip_space(clean, at + 1);
                at = skip_space(clean, masked_atom_or_map_end(clean, meta));
            }
            Some('(' | '[' | '{') => return balanced_end(clean, at),
            _ => return masked_atom_or_map_end(clean, at),
        }
    }
}

/// Index just after the map or the atom at `at`.
fn masked_atom_or_map_end(clean: &[char], at: usize) -> usize {
    if clean.get(at) == Some(&'{') {
        return balanced_end(clean, at);
    }
    skip_while(clean, at, |ch| {
        !ch.is_whitespace() && !FORM_DELIMITERS.contains(&ch)
    })
}

/// True for a list that starts with the symbol `quote` or `comment` (CR-34).
fn is_hidden_list(clean: &[char], open: usize) -> bool {
    let head_start = skip_space(clean, open + 1);
    let head_end = skip_to_name_stop(clean, head_start);
    let head: String = clean[head_start..head_end].iter().collect();
    matches!(head.as_str(), "quote" | "comment")
}

/// The functions of a form, in source order: the form itself, then each function nested in it. A hidden
/// form holds none (CR-34): the form after a quote or a syntax quote, a `quote` list, and a `comment`
/// list. `clean` has no comment, no `#_` form, and no string text.
fn nested_spans(clean: &[char]) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut index = 0;
    while index < clean.len() {
        let ch = clean[index];
        if matches!(ch, '\'' | '`') && starts_token(clean, index) {
            index = masked_form_end(clean, index);
        } else if ch == '(' && is_hidden_list(clean, index) {
            index = balanced_end(clean, index);
        } else {
            if ch == '(' {
                spans.extend(spans_at(clean, index));
            }
            index += 1;
        }
    }
    spans.sort_by_key(|span| span.start);
    spans
}

/// The spans that start inside `holder` and in no other span inside it.
fn direct_spans<'s>(spans: &'s [Span], holder: &Span) -> Vec<&'s Span> {
    let mut direct: Vec<&Span> = Vec::new();
    for span in spans
        .iter()
        .filter(|s| s.start > holder.start && s.start < holder.end)
    {
        if direct.last().is_none_or(|last| span.start >= last.end) {
            direct.push(span);
        }
    }
    direct
}

/// Complexity of the form of `holder` with each direct nested function replaced by one atom. A nested
/// function is one form for the clauses of the `cond` around it, and its decisions are not decisions of
/// the form around it.
fn score(form: &[char], spans: &[Span], holder: &Span) -> u32 {
    let mut text = String::new();
    let mut at = holder.start;
    for span in direct_spans(spans, holder) {
        text.extend(&form[at..span.start]);
        text.push_str("0 ");
        at = span.end;
    }
    text.extend(&form[at..holder.end]);
    to_u32(cyclomatic_complexity(&text))
}

/// The dotted name of each span: the names of the spans around it, outermost first, then its own.
fn dotted_names(spans: &[Span]) -> Vec<String> {
    let mut around: Vec<&Span> = Vec::new();
    spans
        .iter()
        .map(|span| {
            while around.last().is_some_and(|last| last.end <= span.start) {
                around.pop();
            }
            around.push(span);
            let names: Vec<&str> = around.iter().map(|a| a.name.as_str()).collect();
            names.join(".")
        })
        .collect()
}

fn line_of(form: &[char], at: usize, first_line: u32) -> u32 {
    first_line + newlines(&form[..at])
}

/// The form of a top-level `defn`, then each function nested in it, in source order.
fn entries_of(form: &[char], start_line: u32) -> Vec<Found> {
    let spans = nested_spans(&chars_of(&masked(form, '0')));
    dotted_names(&spans)
        .into_iter()
        .zip(&spans)
        .enumerate()
        .map(|(index, (name, span))| Found {
            complexity: score(form, &spans, span),
            name,
            start_line: line_of(form, span.start, start_line),
            end_line: line_of(form, span.end, start_line),
            nested: index > 0,
        })
        .collect()
}

/// Scans the source for top-level forms, tracking parenthesis depth.
#[derive(Default)]
struct TopLevelScan {
    depth: u32,
    open: Option<(usize, u32)>,
    found: Vec<Found>,
}

impl TopLevelScan {
    fn open_paren(&mut self, index: usize, line: u32) {
        if self.depth == 0 {
            self.open = Some((index, line));
        }
        self.depth += 1;
    }

    fn close_paren(&mut self, source: &[char], index: usize) {
        if self.depth == 1 {
            if let Some((start, start_line)) = self.open.take() {
                self.remember(&source[start..=index], start_line);
            }
        }
        self.depth = self.depth.saturating_sub(1);
    }

    fn remember(&mut self, form: &[char], start_line: u32) {
        if defn_name(form).is_some() {
            self.found.extend(entries_of(form, start_line));
        }
    }
}

fn extract_top_level_defns(source: &[char]) -> Vec<Found> {
    let mut scan = TopLevelScan::default();
    let mut resume = 0;
    let mut line = 1;
    for index in 0..source.len() {
        if index < resume {
            continue;
        }
        if let Some((next, next_line)) = skip_reader(source, index, line) {
            resume = next;
            line = next_line;
            continue;
        }
        match source[index] {
            '(' => scan.open_paren(index, line),
            ')' => scan.close_paren(source, index),
            '\n' => line += 1,
            _ => {}
        }
    }
    scan.found
}

fn extract_functions(source: &str) -> Vec<Found> {
    extract_top_level_defns(&chars_of(source))
}

fn declared_namespace(source: &str) -> Option<String> {
    let clean = without_strings_and_comments(&chars_of(source));
    [&NS, &IN_NS, &IN_NS_QUOTE]
        .into_iter()
        .find_map(|re| re.captures(&clean).map(|caps| caps[1].to_string()))
}

/// Removes `source_root` from the start of `relative`. A root of `""` or `"."` is no root.
fn strip_source_root<'a>(relative: &'a str, source_root: &str) -> &'a str {
    let root = source_root.trim_end_matches('/');
    if root.is_empty() || root == "." {
        return relative;
    }
    relative
        .strip_prefix(root)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(relative)
}

fn strip_src_dir(relative: &str) -> &str {
    if let Some(rest) = relative.strip_prefix("src/") {
        rest
    } else if let Some((_, rest)) = relative.split_once("/src/") {
        rest
    } else {
        relative
    }
}

fn strip_clojure_suffix(relative: &str) -> &str {
    SOURCE_SUFFIXES
        .iter()
        .copied()
        .find_map(|suffix| relative.strip_suffix(suffix))
        .unwrap_or(relative)
}

fn namespace_from_path(path: &str, source_root: &str) -> String {
    let relative = path.replace('\\', "/");
    let root = source_root.replace('\\', "/");
    let relative = strip_source_root(&relative, &root);
    let relative = strip_clojure_suffix(strip_src_dir(relative));
    relative.replace('/', ".").replace('_', "-")
}

/// Functions in one Clojure source file. The namespace is the declared `ns`, or else the path.
pub fn functions_in_source(source: &str, path: &str, project_root: &str) -> Vec<Function> {
    let namespace =
        declared_namespace(source).unwrap_or_else(|| namespace_from_path(path, project_root));
    let found = extract_functions(source);
    let mut used: HashSet<String> = found
        .iter()
        .filter(|item| !item.nested)
        .map(|item| item.name.clone())
        .collect();
    found
        .into_iter()
        .map(|found| Function {
            name: if found.nested {
                claim(&mut used, found.name)
            } else {
                found.name
            },
            namespace: namespace.clone(),
            complexity: found.complexity,
            start_line: found.start_line,
            end_line: found.end_line,
            path: path.to_string(),
            language: "clojure".to_string(),
            jacoco_class: None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(found: &[Found]) -> Vec<&str> {
        found.iter().map(|item| item.name.as_str()).collect()
    }

    // CR-11
    #[test]
    fn cr_11_base_and_branch_forms() {
        assert_eq!(cyclomatic_complexity("(defn foo [])"), 1);
        assert_eq!(cyclomatic_complexity("(defn foo [x]\n  (+ x 1))"), 1);
        assert_eq!(cyclomatic_complexity("(defn foo [x]\n  (if x 1 0))"), 2);
        assert_eq!(cyclomatic_complexity("(defn foo [x]\n  (if-not x 1 0))"), 2);
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (if-let [y x] y 0))"),
            2
        );
        assert_eq!(cyclomatic_complexity("(defn foo [x]\n  (when x 1))"), 2);
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (when-first [y x] y))"),
            2
        );
        assert_eq!(cyclomatic_complexity("(defn foo [x y]\n  (and x y))"), 2);
        assert_eq!(cyclomatic_complexity("(defn foo [x y]\n  (or x y))"), 2);
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (loop [i 0] (recur (inc i))))"),
            2
        );
    }

    // CR-11
    #[test]
    fn cr_11_cond_case_and_threading() {
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (cond\n    (= x 1) :one\n    :else :other))"),
            3
        );
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (condp = x\n    1 :one\n    2 :two))"),
            3
        );
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (case x\n    1 :one\n    :other))"),
            3
        );
        assert_eq!(
            cyclomatic_complexity(
                "(defn foo [x]\n  (cond-> x\n    (pos? x) inc\n    (even? x) (* 2)))"
            ),
            3
        );
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (some-> x inc dec))"),
            3
        );
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (some->> x (map inc) (filter pos?)))"),
            3
        );
    }

    // CR-11: an odd number of `case` forms leaves a default, which counts as a clause.
    #[test]
    fn cr_11_case_with_default_counts_the_default() {
        assert_eq!(
            cyclomatic_complexity("(defn f [x] (case x 1 :a 2 :b :default))"),
            4
        );
    }

    // CR-11
    #[test]
    fn cr_11_ignores_decisions_in_strings_and_comments() {
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  \"if when cond and or\"\n  x)"),
            1
        );
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  \"(if true 1 0)\"\n  x)"),
            1
        );
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  ;; if when cond\n  x)"),
            1
        );
        assert_eq!(
            cyclomatic_complexity("(defn foo [x]\n  (if x :yes :no) ; and or when cond)"),
            2
        );
    }

    // CR-11
    #[test]
    fn cr_11_map_literals_inside_cond_are_not_extra_clauses() {
        let source = r#"(defn foo [cell]
  (let [contents (:contents cell)]
    (cond
      (pred-a? contents)
      {:type :army :mode :awake :owner (:owner contents) :aboard true}

      (pred-b? contents)
      {:type :fighter :mode :awake :owner (:owner contents) :fuel 20 :from-carrier true}

      (pred-c? contents) contents

      (pred-d? cell)
      {:type :fighter :mode :awake :owner :player :fuel 20 :from-airport true}

      :else nil)))"#;
        assert_eq!(cyclomatic_complexity(source), 6);
    }

    // CR-11: keyword calls such as `(:if-let m)` are not decision forms.
    #[test]
    fn cr_11_keyword_calls_are_not_decisions() {
        assert_eq!(cyclomatic_complexity("(defn f [m]\n  (:if-let m))"), 1);
        assert_eq!(cyclomatic_complexity("(defn f [m] (:cond m))"), 1);
        assert_eq!(cyclomatic_complexity("(defn f [m] (if (:and m) 1 0))"), 2);
    }

    // CR-11: a reader conditional keeps every branch, so both branches count.
    #[test]
    fn cr_11_reader_conditional_counts_both_branches() {
        assert_eq!(
            cyclomatic_complexity("(defn f [x]\n  #?(:clj (if x 1 0) :cljs (when x 1)))"),
            3
        );
        assert_eq!(
            cyclomatic_complexity("(defn f [x]\n  #?@(:clj [(and x 1)] :cljs []))"),
            2
        );
    }

    // CR-11: a syntax-quoted decision is still a decision.
    #[test]
    fn cr_11_syntax_quote_keeps_decisions() {
        assert_eq!(cyclomatic_complexity("(defn f [x]\n  `(if ~x 1 0))"), 2);
        assert_eq!(cyclomatic_complexity("(defn f [x]\n  `(when x# 1))"), 2);
    }

    // CR-8, CR-9
    #[test]
    fn cr_8_extracts_defn_names_lines_and_namespace() {
        let source =
            "(ns demo.core)\n\n(defn choose [x]\n  (if x 1 0))\n\n(defn- hidden [y]\n  y)\n";
        let found = functions_in_source(source, "src/demo/core.clj", "/proj");
        let summary: Vec<(&str, u32, u32)> = found
            .iter()
            .map(|item| (item.name.as_str(), item.complexity, item.start_line))
            .collect();
        assert_eq!(summary, vec![("choose", 2, 3), ("hidden", 1, 6)]);
        assert!(found.iter().all(|item| item.namespace == "demo.core"));
    }

    // CR-9
    #[test]
    fn cr_9_top_level_def_does_not_attach_to_the_previous_function() {
        let source = concat!(
            "(defn alpha [x]\n",
            "  (if x 1 0))\n\n",
            "(def rules\n",
            "  [{:pred (fn [v]\n",
            "            (if v (when (pos? v) true) false))}])\n\n",
            "(defn omega [y]\n",
            "  y)"
        );
        let functions = extract_functions(source);
        let found: Vec<(&str, u32)> = functions
            .iter()
            .map(|item| (item.name.as_str(), item.complexity))
            .collect();
        assert_eq!(found, vec![("alpha", 2), ("omega", 1)]);
    }

    // CR-8
    #[test]
    fn cr_8_namespace_falls_back_to_the_path() {
        assert_eq!(
            namespace_from_path("src/demo/core_extra.clj", ""),
            "demo.core-extra"
        );
        assert_eq!(
            namespace_from_path("/proj/src/demo/core.cljc", "/proj"),
            "demo.core"
        );
        assert_eq!(namespace_from_path("pkg/src/demo/core.bb", ""), "demo.core");
        let found = functions_in_source("(defn foo [] 1)\n", "src/demo/core_extra.clj", "/proj");
        assert_eq!(found[0].namespace, "demo.core-extra");
    }

    // CR-9
    #[test]
    fn cr_9_strings_comments_and_character_literals_stay_inside_one_form() {
        let source = "(defn foo [x]\n  \"say \\\"hi\\\"\n  (if x 1)\"\n  \\space\n  ;; (defn hidden [])\n  x)\n";
        assert_eq!(names(&extract_functions(source)), vec!["foo"]);
    }

    // CR-9
    #[test]
    fn cr_9_discards_and_metadata_cover_each_reader_form() {
        let source = r#"
#_
; gone
(defn ghost [] (if x 1 0))
#_ "string"
#_ \x
#_ symbol
#_ #_(defn inner [] (if x 1 0))
#_(defn boxed []
  "str"
  \;
  ; comment
  (if x 1 0))
(defn ^{:doc "hi" :private true} kept [] 1)
(defn ^{:flag \; :private true} also [] 1)
(defn ^{:private true ; note
  } third [] 1)
( defn spaced [] 1)
(defn)
(defn ^)
"#;
        assert_eq!(
            names(&extract_functions(source)),
            vec!["kept", "also", "third", "spaced"]
        );
        assert!(extract_functions("(defn ^{:private kept [] 1)").is_empty());
    }

    // CR-9
    #[test]
    fn cr_9_character_literals_do_not_swallow_the_next_defn() {
        let source = "(def x #{\\\"})\n(defn foo [] 1)";
        assert_eq!(names(&extract_functions(source)), vec!["foo"]);
    }

    // CR-8, CR-9, CR-11
    #[test]
    fn cr_8_reader_keeps_the_real_namespace_name_and_decisions() {
        let source = r#";; (ns demo.wrong)
(ns demo.core)
#_(defn dropped [x]
  (if x 1 0))
(defn ^:private kept [x]
  #_(if x 1 0)
  1)
(defn ^{:private true} also [] 1)
(defn quoted []
  \"
  (if x 1 0))
(defn semi []
  \;
  (if true 1 2))
"#;
        let found = functions_in_source(source, "src/demo/core.clj", "/proj");
        let summary: Vec<(&str, u32)> = found
            .iter()
            .map(|item| (item.name.as_str(), item.complexity))
            .collect();
        assert_eq!(
            summary,
            vec![("kept", 1), ("also", 1), ("quoted", 2), ("semi", 2)]
        );
        assert!(found.iter().all(|item| item.namespace == "demo.core"));
        assert_eq!(cyclomatic_complexity(r"(defn semi [] \; (if true 1 2))"), 2);
        assert_eq!(
            cyclomatic_complexity(r#"(defn quoted [] \" (if x 1 0))"#),
            2
        );
        assert_eq!(
            extract_functions("#_(defn dropped [] (if x 1 0))\n(defn kept [] 1)\n"),
            vec![Found {
                name: "kept".to_string(),
                start_line: 2,
                end_line: 2,
                complexity: 1,
                nested: false,
            }]
        );
    }

    // CR-9: a `defn` inside a reader-conditional branch is not a top-level form (upstream behavior).
    #[test]
    fn cr_9_reader_conditional_branch_defn_is_not_extracted() {
        let source = "#?(:clj (defn a [] (if 1 2 3)) :cljs (defn a [] 1))\n";
        assert!(extract_functions(source).is_empty());
    }

    // CR-9: a syntax-quoted `defn` is still a top-level form (upstream behavior).
    #[test]
    fn cr_9_syntax_quoted_defn_is_extracted() {
        let source = "`(defn g [] 1)\n(defn f [] 1)";
        let functions = extract_functions(source);
        let found: Vec<(&str, u32, u32)> = functions
            .iter()
            .map(|item| (item.name.as_str(), item.start_line, item.complexity))
            .collect();
        assert_eq!(found, vec![("g", 1, 1), ("f", 2, 1)]);
    }

    // CR-9: a keyword call at top level is not a `defn` name.
    #[test]
    fn cr_9_keyword_call_at_top_level_is_not_a_defn() {
        assert!(extract_functions("(:defn m)\n").is_empty());
    }

    // CR-9: an empty string closes at its second quote, so the following `if` is seen.
    #[test]
    fn cr_9_empty_string_closes_at_its_second_quote() {
        assert_eq!(cyclomatic_complexity("(defn f [] \"\" (if x 1 0))"), 2);
    }

    // CR-9: a string closes at its own closing quote, not at its opening quote or first character.
    #[test]
    fn cr_9_string_closes_at_its_closing_quote() {
        assert_eq!(cyclomatic_complexity("(defn f [] \"abc\" (if x 1 0))"), 2);
    }

    // CR-9: escaped quotes and parentheses inside a string neither end it nor add decisions.
    #[test]
    fn cr_9_escaped_quote_and_parens_inside_string_are_blanked() {
        let source = "(defn f [x]\n  \"(if x 1 0) \\\" (when\"\n  (if x 1 0))";
        assert_eq!(cyclomatic_complexity(source), 2);
    }

    // CR-9: a string with no closing quote runs to the end of the text.
    #[test]
    fn cr_9_unterminated_string_blanks_to_end_of_text() {
        assert_eq!(cyclomatic_complexity("(defn f [] \"(if x 1 0)"), 1);
    }

    // CR-9: a `#_` discard directly followed by another `#_` leaves the next defn extracted.
    #[test]
    fn cr_9_adjacent_nested_discards_keep_the_next_defn() {
        assert_eq!(
            extract_functions("#_#_(a) (defn f [] 1)"),
            vec![Found {
                name: "f".to_string(),
                start_line: 1,
                end_line: 1,
                complexity: 1,
                nested: false,
            }]
        );
    }

    // CR-9: a discarded atom ends at a delimiter, so a `#_` inside it is not read as a discard.
    #[test]
    fn cr_9_discarded_atom_stops_at_delimiter() {
        assert_eq!(
            extract_functions("#_ a#_(defn gone [] 1)\n(defn kept [] 1)\n"),
            vec![
                Found {
                    name: "gone".to_string(),
                    start_line: 1,
                    end_line: 1,
                    complexity: 1,
                    nested: false,
                },
                Found {
                    name: "kept".to_string(),
                    start_line: 2,
                    end_line: 2,
                    complexity: 1,
                    nested: false,
                },
            ]
        );
    }

    // CR-9: a `#_` at the very end of the text discards nothing and does not panic.
    #[test]
    fn cr_9_discard_at_end_of_text_is_empty() {
        assert_eq!(
            extract_functions("(defn f [] 1)\n#_"),
            vec![Found {
                name: "f".to_string(),
                start_line: 1,
                end_line: 1,
                complexity: 1,
                nested: false,
            }]
        );
    }

    // CR-9: a multi-line discard advances the line count of the defn after it.
    #[test]
    fn cr_9_multiline_discard_keeps_later_line_numbers() {
        assert_eq!(
            extract_functions("(defn a [] 1)\n#_ (x\n y)\n(defn b [] 1)\n"),
            vec![
                Found {
                    name: "a".to_string(),
                    start_line: 1,
                    end_line: 1,
                    complexity: 1,
                    nested: false,
                },
                Found {
                    name: "b".to_string(),
                    start_line: 4,
                    end_line: 4,
                    complexity: 1,
                    nested: false,
                },
            ]
        );
    }

    // CR-9: a multi-line string before a defn keeps that defn's line numbers.
    #[test]
    fn cr_9_multiline_string_keeps_later_line_numbers() {
        assert_eq!(
            extract_functions("(defn a [] \"x\n\ny\")\n(defn b [] 1)\n"),
            vec![
                Found {
                    name: "a".to_string(),
                    start_line: 1,
                    end_line: 3,
                    complexity: 1,
                    nested: false,
                },
                Found {
                    name: "b".to_string(),
                    start_line: 4,
                    end_line: 4,
                    complexity: 1,
                    nested: false,
                },
            ]
        );
    }

    // CR-11: a top-level `(if ...)` at the start of the text is counted.
    #[test]
    fn cr_11_decision_at_start_of_text_is_counted() {
        assert_eq!(cyclomatic_complexity("(if x 1 0)"), 2);
    }

    // CR-11: a nested form that closes does not end the top-level clause it sits in.
    #[test]
    fn cr_11_nested_form_does_not_start_a_new_clause() {
        assert_eq!(cyclomatic_complexity("(cond (a)b)"), 1);
    }

    // CR-11: a `cond` with an odd number of forms has one clause per complete pair.
    #[test]
    fn cr_11_odd_cond_counts_only_complete_pairs() {
        assert_eq!(
            cyclomatic_complexity("(defn f [x] (cond (a x) 1 (b x)))"),
            2
        );
    }

    // CR-11: a `case` with an even number of clauses has no trailing default.
    #[test]
    fn cr_11_even_case_has_no_default_clause() {
        assert_eq!(cyclomatic_complexity("(defn f [x] (case x 1 :a 2 :b))"), 3);
    }

    // CR-11: a `condp` with no clauses has negative clauses, clamped to complexity 0.
    #[test]
    fn cr_11_negative_clause_count_clamps_to_zero() {
        assert_eq!(
            extract_functions("(defn f [x] (condp =))"),
            vec![Found {
                name: "f".to_string(),
                start_line: 1,
                end_line: 1,
                complexity: 0,
                nested: false,
            }]
        );
    }

    // CR-8: an empty source root keeps a leading slash in the path.
    #[test]
    fn cr_8_empty_source_root_does_not_strip_path() {
        assert_eq!(
            namespace_from_path("/proj/demo/core.clj", ""),
            ".proj.demo.core"
        );
    }

    // CR-8: a `.` source root keeps the leading `./` in the path.
    #[test]
    fn cr_8_dot_source_root_does_not_strip_path() {
        assert_eq!(
            namespace_from_path("./proj/demo/core.clj", "."),
            "..proj.demo.core"
        );
    }

    // CR-8: a non-empty source root is stripped from the path.
    #[test]
    fn cr_8_named_source_root_is_stripped() {
        assert_eq!(
            namespace_from_path("/proj/demo/core.clj", "/proj"),
            "demo.core"
        );
    }

    // CR-11: a string ends just after its closing quote, skipping escaped quotes.
    #[test]
    fn cr_11_string_end_returns_index_after_closing_quote() {
        assert_eq!(string_end(&chars_of("\"ab\" x"), 0), 4);
        assert_eq!(string_end(&chars_of("xx \"ab\" y"), 3), 7);
        assert_eq!(string_end(&chars_of("\"a\\\"b\" z"), 0), 6);
        assert_eq!(string_end(&chars_of("\"abc"), 0), 4);
    }

    // CR-11: blanking keeps every character position and newline.
    #[test]
    fn cr_11_blanks_strings_and_comments_in_place() {
        let input = "a \"bc\" d ; note\nz";
        let out = without_strings_and_comments(&chars_of(input));
        assert_eq!(out, "a      d       \nz");
        assert_eq!(out.chars().count(), input.chars().count());
    }

    // CR-11: a string that does not start at index 0 is blanked to its exact width.
    #[test]
    fn cr_11_blanks_a_string_that_starts_mid_text() {
        assert_eq!(
            without_strings_and_comments(&chars_of("x \"ab\" y")),
            "x      y"
        );
    }

    // CR-11: a `#_` discard is blanked along with the form it discards.
    #[test]
    fn cr_11_blanks_discarded_form() {
        assert_eq!(
            without_strings_and_comments(&chars_of("#_(foo) bar")),
            "        bar"
        );
    }

    // CR-11: an escaped quote in a character literal does not open a string.
    #[test]
    fn cr_11_char_literal_quote_does_not_open_a_string() {
        assert_eq!(without_strings_and_comments(&chars_of("\\\" z")), "   z");
    }

    // CR-11: brackets inside strings and comments do not close a form.
    #[test]
    fn cr_11_balanced_end_skips_brackets_in_strings_and_comments() {
        assert_eq!(balanced_end(&chars_of("(a \"b)\" (c)) z"), 0), 12);
        assert_eq!(balanced_end(&chars_of("[a ; )\n b] z"), 0), 10);
        assert_eq!(balanced_end(&chars_of("(a b"), 0), 4);
    }

    // CR-11: whitespace and `;` comments are skipped up to the next form character.
    #[test]
    fn cr_11_skip_ignorable_passes_comments_and_space() {
        assert_eq!(skip_ignorable(&chars_of("  ; c1\n ; c2\n  x"), 0), 15);
        assert_eq!(skip_ignorable(&chars_of("  \n\t"), 0), 4);
    }

    // CR-11: metadata before a defn name, including `^{...}` maps, is skipped.
    #[test]
    fn cr_11_defn_name_skips_metadata_chains() {
        assert_eq!(
            defn_name(&chars_of("(defn ^:private ^{:a 1} name [] 1)")),
            Some("name".to_string())
        );
        assert_eq!(
            defn_name(&chars_of("(defn name [] 1)")),
            Some("name".to_string())
        );
    }

    // CR-11: strings, comments, and discards hide their brackets from the top-level scan.
    #[test]
    fn cr_11_top_level_scan_keeps_exact_lines_past_hidden_brackets() {
        let source = "(defn real-a [] \"(\" 1)\n; )\n#_(defn hidden [])\n(defn real-b [] 1)\n";
        let expected = vec![
            Found {
                name: "real-a".to_string(),
                start_line: 1,
                end_line: 1,
                complexity: 1,
                nested: false,
            },
            Found {
                name: "real-b".to_string(),
                start_line: 4,
                end_line: 4,
                complexity: 1,
                nested: false,
            },
        ];
        assert_eq!(extract_functions(source), expected);
    }

    fn rows(source: &str) -> Vec<(String, u32, u32, u32)> {
        functions_in_source(source, "src/demo/core.clj", "/proj")
            .into_iter()
            .map(|f| (f.name, f.complexity, f.start_line, f.end_line))
            .collect()
    }

    fn names_of(source: &str) -> Vec<String> {
        rows(source).into_iter().map(|row| row.0).collect()
    }

    fn row(name: &str, complexity: u32, start: u32, end: u32) -> (String, u32, u32, u32) {
        (name.to_string(), complexity, start, end)
    }

    const NESTED_CLJ: &str = r#"(ns demo.core)

(defn outer [x]
  (letfn [(helper [y]
            (if (pos? y) 1 0))
          (other [z] z)]
    (let [f (fn named [v] (when v 1))
          g (fn [w] (if w 1 0))
          h #(if % 1 0)]
      (if x (helper x) (other 1)))))
"#;

    // CR-31: a letfn binding and a named `fn` are their own entries in the namespace of the file. An
    // anonymous `fn` and `#(...)` stay inside. The enclosing function keeps its full lines.
    #[test]
    fn cr_31_letfn_bindings_and_named_fn_forms_are_their_own_entries() {
        assert_eq!(
            rows(NESTED_CLJ),
            vec![
                row("outer", 4, 3, 10),
                row("outer.helper", 2, 4, 5),
                row("outer.other", 1, 6, 6),
                row("outer.named", 2, 7, 7),
            ]
        );
        let found = functions_in_source(NESTED_CLJ, "src/demo/core.clj", "/proj");
        assert!(found.iter().all(|f| f.namespace == "demo.core"));
    }

    // CR-31: an inner `defn` is an entry. An entry in an entry lists both names. A repeated name takes the
    // lowest free number, and a name in another function does not count as a repeat.
    #[test]
    fn cr_31_inner_defn_nested_names_and_repeats() {
        let source = r#"(defn outer []
  (defn inner [x] (if x 1 0))
  (letfn [(deep [] (fn leaf [] (and 1 2)))]
    (fn go [] 1)
    (fn go [] 2)
    (deep)))

(defn other []
  (fn go [] 3))
"#;
        assert_eq!(
            rows(source),
            vec![
                row("outer", 1, 1, 6),
                row("outer.inner", 2, 2, 2),
                row("outer.deep", 1, 3, 3),
                row("outer.deep.leaf", 2, 3, 3),
                row("outer.go", 1, 4, 4),
                row("outer.go#2", 1, 5, 5),
                row("other", 1, 8, 9),
                row("other.go", 1, 9, 9),
            ]
        );
    }

    // CR-31: a nested form takes the place of one form in the clauses of a `cond`, so the clause count of
    // the enclosing function does not change.
    #[test]
    fn cr_31_a_nested_entry_counts_as_one_form_in_a_cond() {
        let source = "(defn outer [a]\n  (cond a (fn f [] 1) :else 2))\n";
        assert_eq!(
            rows(source),
            vec![row("outer", 3, 1, 2), row("outer.f", 1, 2, 2)]
        );
    }

    // CR-31: functions that touch each other are separate: the second is no child of the first, and its
    // decisions leave the function around them. Two top-level forms with one name keep the name.
    #[test]
    fn cr_31_adjacent_nested_functions_are_siblings() {
        let source = "(defn outer []\n  [(fn a [] 1)(fn b [] (if x 1 0))])\n(defn outer [] 2)\n";
        assert_eq!(
            rows(source),
            vec![
                row("outer", 1, 1, 2),
                row("outer.a", 1, 2, 2),
                row("outer.b", 2, 2, 2),
                row("outer", 1, 3, 3),
            ]
        );
    }

    // CR-31: letfn bindings come in source order with the functions inside them, and a quoted list holds no
    // function at any depth.
    #[test]
    fn cr_31_letfn_bindings_keep_source_order_and_quotes_hide_inner_functions() {
        let source = "(defn outer []\n  (letfn [(a [] (fn x [] 1))\n          (b [] 2)]\n    '(list (fn q [] 1))\n    (a)))\n";
        assert_eq!(
            rows(source),
            vec![
                row("outer", 1, 1, 5),
                row("outer.a", 1, 2, 2),
                row("outer.a.x", 1, 2, 2),
                row("outer.b", 1, 3, 3),
            ]
        );
    }

    // CR-31: the first nested function of a form takes the number too when its name repeats.
    #[test]
    fn cr_31_the_first_nested_function_can_repeat_a_name() {
        let source = "(defn a [] (fn go [] 1) (fn go [] 2))\n";
        assert_eq!(
            rows(source),
            vec![
                row("a", 1, 1, 1),
                row("a.go", 1, 1, 1),
                row("a.go#2", 1, 1, 1)
            ]
        );
    }

    // CR-31: quoted forms, strings, comments, discarded forms, and a form that is no function body make no entry.
    #[test]
    fn cr_31_quoted_text_and_top_level_forms_make_no_nested_entry() {
        let source = r#"(defn outer []
  '(fn q [] (if x 1 0))
  `(defn m [] (when x 1))
  "(fn s [] 1)"
  ;; (fn c [] 1)
  #_(fn d [] 1)
  (fn [] 1)
  #(+ % 1))

(def top (fn g [] (if x 1 0)))
(letfn [(h [] 1)] (h))
(comment (defn c [] 1))
"#;
        assert_eq!(rows(source), vec![row("outer", 3, 1, 8)]);
    }

    // CR-31: a top-level name keeps its name. A nested function that would take the same dotted name gets
    // `#2`, whichever of the two comes first in the file.
    #[test]
    fn cr_31_a_top_level_name_is_never_taken_by_a_nested_function() {
        let after = "(defn outer.inner [] 1)\n(defn outer [] (fn inner [] 2))\n";
        assert_eq!(
            rows(after),
            vec![
                row("outer.inner", 1, 1, 1),
                row("outer", 1, 2, 2),
                row("outer.inner#2", 1, 2, 2),
            ]
        );
        let before = "(defn outer [] (fn inner [] 2))\n(defn outer.inner [] 1)\n";
        assert_eq!(
            rows(before),
            vec![
                row("outer", 1, 1, 1),
                row("outer.inner#2", 1, 1, 1),
                row("outer.inner", 1, 2, 2),
            ]
        );
    }

    // CR-34: a hidden form holds no entry. Each case puts `(fn inner [] 1)` in one kind of hidden form
    // inside a `defn`. A quote before a form hides the form with or without white space, a comment, or a
    // discard between them. A `(quote ...)` list, a `(comment ...)` list, and a `#_` form are hidden too.
    #[test]
    fn cr_34_each_hidden_form_holds_no_entry() {
        let hidden = [
            "'(fn inner [] 1)",
            "' (fn inner [] 1)",
            "'\n  (fn inner [] 1)",
            "' ;; note\n (fn inner [] 1)",
            "' #_x (fn inner [] 1)",
            "(quote (fn inner [] 1))",
            "( quote (fn inner [] 1))",
            "`(fn inner [] 1)",
            "` (fn inner [] 1)",
            "`(a ~(fn inner [] 1))",
            "'[(fn inner [] 1)]",
            "' [(fn inner [] 1)]",
            "'{:a (fn inner [] 1)}",
            "'#{(fn inner [] 1)}",
            "'#(fn inner [] 1)",
            "''(fn inner [] 1)",
            "['(fn inner [] 1)]",
            "(f '(fn inner [] 1))",
            "(f,'(fn inner [] 1))",
            "~'(fn inner [] 1)",
            "'^:k (fn inner [] 1)",
            "'^{:a 1} (fn inner [] 1)",
            "(comment (fn inner [] 1))",
            "(comment\n  (defn inner [] 1))",
            "#_(fn inner [] 1)",
            "#_ (fn inner [] 1)",
        ];
        for text in hidden {
            let source = format!("(defn outer [] {text})\n");
            assert_eq!(names_of(&source), ["outer"], "{text}");
        }
    }

    // CR-34: a form next to a hidden form, a quoted atom or string, and a name with a `'` in it do not hide
    // anything. Only the next form after the quote is hidden.
    #[test]
    fn cr_34_only_the_form_after_the_quote_is_hidden() {
        let shown = [
            "(fn inner [] 1)",
            "[(fn inner [] 1)]",
            "'a (fn inner [] 1)",
            "'\"text\" (fn inner [] 1)",
            "'\\a (fn inner [] 1)",
            "(inc' 1) (fn inner [] 1)",
            "(inc' (fn inner [] 1))",
            "(+' 1 (fn inner [] 1))",
            "(quote a) (fn inner [] 1)",
            "(comment 1) (fn inner [] 1)",
            "(commented (fn inner [] 1))",
            "(quoted (fn inner [] 1))",
            "#_x (fn inner [] 1)",
        ];
        for text in shown {
            let source = format!("(defn outer [] {text})\n");
            assert_eq!(names_of(&source), ["outer", "outer.inner"], "{text}");
        }
    }

    // CR-34: a hidden form is still text of the function around it, so its decision points count for that
    // function, as in the original. The hidden function has no row.
    #[test]
    fn cr_34_a_hidden_form_keeps_its_decision_points_in_the_function_around_it() {
        let source = "(defn outer [x]\n  (comment (fn dead [] (if x 1 0)))\n  '(when x 1))\n";
        assert_eq!(rows(source), vec![row("outer", 3, 1, 3)]);
    }

    // CR-31: a `letfn` with no bracket, a `fn` with metadata before the name, and a binding with no name give
    // no extra entry or the right one.
    #[test]
    fn cr_31_odd_shapes_of_fn_and_letfn() {
        let source = "(defn outer []\n  (letfn)\n  (fn ^:once once [] 1)\n  (letfn [() (x [] 1)]\n    1)\n  (fn))\n";
        assert_eq!(
            rows(source),
            vec![
                row("outer", 1, 1, 6),
                row("outer.once", 1, 3, 3),
                row("outer.x", 1, 4, 4)
            ]
        );
    }
}
