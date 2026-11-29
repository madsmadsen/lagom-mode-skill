// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of crapper languages/clojure.py without complexity. A `letfn` binding, a named `fn`, and
//! an inner `defn` inside a top-level `defn` are their own entries (MU-31).

use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;

use super::{claim, dotted};
use crate::clojure_reader::{CNode, read};
use crate::model::Function;

/// Characters that end a metadata or defn name (Python `_NAME_STOP`).
const NAME_STOP: &[char] = &[' ', '\t', '\n', '\r', '(', ')', '[', ']', '{', '}', '"'];
/// Characters that end an atom or cannot start a name.
const DELIMITERS: &[char] = &['(', ')', '[', ']', '{', '}', '"', ';'];
/// Characters that end a character literal.
const CHAR_DELIMITERS: &[char] = &['(', ')', '[', ']', '{', '}', '"', ';', ','];
/// Suffixes removed from a path to get a namespace; longest first.
const SOURCE_EXTENSIONS: &[&str] = &[".cljc", ".cljs", ".clj", ".bb"];

/// One top-level `defn` or `defn-` form: its name, 1-based line span, and byte span.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormSpan {
    pub name: String,
    pub start_line: usize,
    pub end_line: usize,
    pub start_byte: usize,
    pub end_byte: usize,
}

/// Functions declared in a Clojure source file, in source order.
pub fn functions_in_source(source: &str, path: &str, project_root: Option<&str>) -> Vec<Function> {
    let namespace =
        declared_namespace(source).unwrap_or_else(|| namespace_from_path(path, project_root));
    let forms = extract_functions(source);
    let tops = read(source);
    let newlines: Vec<usize> = source.match_indices('\n').map(|(index, _)| index).collect();
    let mut used: HashSet<String> = forms.iter().map(|form| form.name.clone()).collect();
    let mut found = Vec::new();
    for form in forms {
        let top = tops
            .iter()
            .find(|node| node.kind == "list_lit" && node.start == form.start_byte);
        let nested = top.map(|node| nested_entries(source, node, &form.name, &mut used));
        found.push(Function {
            name: form.name,
            namespace: namespace.clone(),
            start_line: form.start_line,
            end_line: form.end_line,
            start_byte: Some(form.start_byte),
            end_byte: Some(form.end_byte),
            declared: None,
            storage: None,
        });
        found.extend(nested.into_iter().flatten().map(|entry| Function {
            namespace: namespace.clone(),
            start_line: line_at(&newlines, entry.start),
            end_line: line_at(&newlines, entry.end),
            start_byte: Some(entry.start),
            end_byte: Some(entry.end),
            declared: None,
            storage: None,
            name: entry.name,
        }));
    }
    found
}

/// A nested named function: its claimed name and byte span.
struct Nested {
    name: String,
    start: usize,
    end: usize,
}

/// How the reader reaches a form: as itself, as the binding vector of a `letfn`, or as one binding of it.
#[derive(Clone, Copy, PartialEq)]
enum Role {
    Plain,
    Bindings,
    Binding,
}

/// A form on the walk stack, with the number of scope names that hold for it.
struct Visit<'a> {
    node: &'a CNode,
    depth: usize,
    role: Role,
}

/// Node kinds whose content is data, text, or commented out: they hold no function.
const DATA_KINDS: &[&str] = &["comment", "dis_expr", "str_lit", "char_lit", "regex_lit"];

/// 1-based line of a byte offset, given the byte offsets of every newline.
fn line_at(newlines: &[usize], offset: usize) -> usize {
    newlines.partition_point(|&newline| newline < offset) + 1
}

/// The named functions inside the top-level `defn` `top`, in source order (MU-31). The walk keeps
/// the scope names in `scopes`: the `defn` name first, then each named function around the form.
fn nested_entries(
    source: &str,
    top: &CNode,
    root_name: &str,
    used: &mut HashSet<String>,
) -> Vec<Nested> {
    let mut found = Vec::new();
    let mut scopes = vec![root_name.to_string()];
    let mut stack: Vec<Visit> = Vec::new();
    push_forms(
        &mut stack,
        unquoted_children(top).into_iter(),
        1,
        Role::Plain,
    );
    while let Some(visit) = stack.pop() {
        scopes.truncate(visit.depth);
        if is_data(visit.node, visit.role, source) {
            continue;
        }
        let own = local_name(visit.node, visit.role, source);
        let depth = match &own {
            Some(own) => {
                let name = claim(used, dotted(&scopes, own));
                found.push(Nested {
                    name,
                    start: visit.node.start,
                    end: visit.node.end,
                });
                scopes.push(own.clone());
                visit.depth + 1
            }
            None => visit.depth,
        };
        let roles = child_roles(visit.node, visit.role, source);
        let hidden = after_dangling_quote(visit.node);
        let mut items: Vec<Visit> = visit
            .node
            .children
            .iter()
            .zip(roles)
            .zip(hidden)
            .filter(|(_, after_quote)| !after_quote)
            .map(|((node, role), _)| Visit { node, depth, role })
            .collect();
        items.reverse();
        stack.extend(items);
    }
    found
}

fn push_forms<'a>(
    stack: &mut Vec<Visit<'a>>,
    nodes: impl DoubleEndedIterator<Item = &'a CNode>,
    depth: usize,
    role: Role,
) {
    stack.extend(nodes.rev().map(|node| Visit { node, depth, role }));
}

fn text_of<'s>(node: &CNode, source: &'s str) -> &'s str {
    source.get(node.start..node.end).unwrap_or("")
}

/// A form of the list kinds: a list, and an anonymous function literal, whose body reads as a list
/// (`#(fn name [y] y)` holds a named `fn`).
fn is_listlike(node: &CNode) -> bool {
    matches!(node.kind, "list_lit" | "anon_fn_lit")
}

/// A discarded form or a comment between the parts of a form. The reader drops it.
fn is_ignored(node: &CNode) -> bool {
    matches!(node.kind, "dis_expr" | "comment")
}

/// The parts of `node` that the reader keeps, in order.
fn parts(node: &CNode) -> impl Iterator<Item = &CNode> {
    node.children.iter().filter(|child| !is_ignored(child))
}

/// The head symbol of a list form.
fn head<'s>(node: &CNode, source: &'s str) -> Option<&'s str> {
    let first = parts(node).next().filter(|child| child.kind == "sym_lit")?;
    Some(text_of(first, source))
}

/// For each child of `node`: true when it is the form that a quote before it takes, and the reader
/// has put it next to that quote because a comment or a discarded form came between them (CR-34). A
/// quote that holds a comment or a discard only takes the next form that the reader keeps.
fn after_dangling_quote(node: &CNode) -> Vec<bool> {
    let mut pending = false;
    node.children
        .iter()
        .map(|child| {
            let taken = pending;
            if !is_ignored(child) {
                pending = matches!(child.kind, "quoting_lit" | "syn_quoting_lit")
                    && parts(child).next().is_none();
            }
            taken
        })
        .collect()
}

/// The children of `node` that no quote hides by standing before them with a comment between.
fn unquoted_children(node: &CNode) -> Vec<&CNode> {
    node.children
        .iter()
        .zip(after_dangling_quote(node))
        .filter(|(_, after_quote)| !after_quote)
        .map(|(child, _)| child)
        .collect()
}

/// True for a form that holds no function (CR-34): data, text, a comment, a discarded form, any form
/// after a quote or a syntax quote, and a list that starts with `quote` or `comment`. A letfn binding
/// is never one, whatever its name.
fn is_data(node: &CNode, role: Role, source: &str) -> bool {
    DATA_KINDS.contains(&node.kind)
        || matches!(node.kind, "quoting_lit" | "syn_quoting_lit")
        || (role != Role::Binding
            && is_listlike(node)
            && matches!(head(node, source), Some("quote" | "comment")))
}

/// The symbol text without its leading metadata, or None for an empty name.
fn symbol_name(text: &str) -> Option<String> {
    let bare = if text.starts_with('^') {
        text.rsplit(|ch: char| ch.is_whitespace() || ch == ',')
            .next()?
    } else {
        text
    };
    (!bare.is_empty()).then(|| bare.to_string())
}

/// The name of the function that `node` declares: a `letfn` binding, `(fn name ...)`, `(defn name ...)`,
/// or `(defn- name ...)`.
fn local_name(node: &CNode, role: Role, source: &str) -> Option<String> {
    if !is_listlike(node) {
        return None;
    }
    let symbol = |index: usize| {
        let child = parts(node).nth(index).filter(|c| c.kind == "sym_lit")?;
        symbol_name(text_of(child, source))
    };
    match (role, head(node, source)) {
        (Role::Binding, _) => symbol(0),
        (_, Some("fn" | "defn" | "defn-")) => symbol(1),
        _ => None,
    }
}

/// The role of each child of `node`: the binding vector of a `letfn`, then its bindings.
fn child_roles(node: &CNode, role: Role, source: &str) -> Vec<Role> {
    let letfn = is_listlike(node) && head(node, source) == Some("letfn");
    let mut kept = 0;
    node.children
        .iter()
        .map(|child| {
            if is_ignored(child) {
                return Role::Plain;
            }
            kept += 1;
            match (role, letfn, node.kind) {
                (Role::Bindings, _, "vec_lit") => Role::Binding,
                (_, true, _) if kept == 2 => Role::Bindings,
                _ => Role::Plain,
            }
        })
        .collect()
}

/// Top-level `defn` and `defn-` forms, found by a reader-aware depth scan.
pub fn extract_functions(source: &str) -> Vec<FormSpan> {
    let src: Vec<char> = source.chars().collect();
    let mut scan = FormScan {
        offsets: byte_offsets(&src),
        ..FormScan::default()
    };
    let mut index = 0;
    let mut line = 1;
    while index < src.len() {
        if let Some((end, added)) = skip_reader(&src, index) {
            index = end;
            line += added;
            continue;
        }
        match src[index] {
            '(' => scan.open(index, line),
            ')' => scan.close(&src, index, line),
            '\n' => line += 1,
            _ => {}
        }
        index += 1;
    }
    scan.forms
}

/// The byte offset of each char index, and the byte length of the text after the last char.
fn byte_offsets(src: &[char]) -> Vec<usize> {
    std::iter::once(0)
        .chain(src.iter().scan(0, |total, ch| {
            *total += ch.len_utf8();
            Some(*total)
        }))
        .collect()
}

/// Namespace from the first `ns`, `in-ns`, or `in-ns (quote ...)` form on blanked text.
pub fn declared_namespace(source: &str) -> Option<String> {
    let chars: Vec<char> = source.chars().collect();
    let clean = without_strings_and_comments(&chars);
    namespace_patterns()
        .iter()
        .find_map(|pattern| pattern.captures(&clean)?.get(1))
        .map(|name| name.as_str().to_owned())
}

/// Namespace derived from a source path relative to an optional project root.
pub fn namespace_from_path(path: &str, source_root: Option<&str>) -> String {
    let relative = path.replace('\\', "/");
    let body = strip_src(strip_root(&relative, source_root));
    strip_extension(body).replace('/', ".").replace('_', "-")
}

/// Python `str.isspace`, which also counts U+001C..U+001F.
fn is_space(ch: char) -> bool {
    ch.is_whitespace() || matches!(ch, '\u{1c}'..='\u{1f}')
}

/// Whether `src` contains `pattern` starting at `index`.
fn at(src: &[char], index: usize, pattern: &str) -> bool {
    pattern
        .chars()
        .enumerate()
        .all(|(offset, ch)| src.get(index + offset) == Some(&ch))
}

/// Index of the first char at or after `index` that fails `keep`, or the length.
fn run_while(src: &[char], index: usize, keep: impl Fn(char) -> bool) -> usize {
    let rest = src.get(index..).unwrap_or(&[]);
    index + rest.iter().take_while(|&&ch| keep(ch)).count()
}

fn skip_space(src: &[char], index: usize) -> usize {
    run_while(src, index, is_space)
}

/// Index of the newline that ends the comment starting at `index`, or the length.
fn comment_stop(src: &[char], index: usize) -> usize {
    run_while(src, index, |ch| ch != '\n')
}

fn closer_of(opener: char) -> char {
    match opener {
        '(' => ')',
        '[' => ']',
        _ => '}',
    }
}

/// Index just after the string opened by the `"` at `open`, or the length.
fn string_end(src: &[char], open: usize) -> usize {
    let mut escaped = false;
    for (offset, &ch) in src.iter().enumerate().skip(open + 1) {
        if escaped {
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return offset + 1;
        }
    }
    src.len()
}

/// Index just after the character literal whose backslash is at `backslash`.
fn char_end(src: &[char], backslash: usize) -> usize {
    let first = backslash + 1;
    if first >= src.len() {
        return src.len();
    }
    run_while(src, first + 1, |ch| {
        !is_space(ch) && !CHAR_DELIMITERS.contains(&ch)
    })
}

/// End of the string, character literal, or comment at `index`; None for code.
fn literal_end(src: &[char], index: usize) -> Option<usize> {
    match src[index] {
        '"' => Some(string_end(src, index)),
        '\\' => Some(char_end(src, index)),
        ';' => Some(comment_stop(src, index)),
        _ => None,
    }
}

/// Depth change of one step in a balanced scan, and the index after it.
fn balance_step(src: &[char], index: usize, opener: char, closer: char) -> (usize, isize) {
    if let Some(next) = literal_end(src, index) {
        return (next, 0);
    }
    let ch = src[index];
    let delta = if ch == opener {
        1
    } else if ch == closer {
        -1
    } else {
        0
    };
    (index + 1, delta)
}

/// Index just after the bracket that closes the one opened at `open`.
fn balanced_end(src: &[char], open: usize) -> usize {
    let opener = src[open];
    let closer = closer_of(opener);
    let mut depth: isize = 0;
    let mut index = open;
    while index < src.len() {
        let (next, delta) = balance_step(src, index, opener, closer);
        index = next;
        depth += delta;
        if depth == 0 {
            break;
        }
    }
    index
}

/// Index of the first char at or after `index` that is not whitespace or a comment.
fn skip_ignorable(src: &[char], mut index: usize) -> usize {
    loop {
        let next = skip_space_and_comment(src, index);
        if next == index {
            return index;
        }
        index = next;
    }
}

fn skip_space_and_comment(src: &[char], index: usize) -> usize {
    let after = skip_space(src, index);
    if src.get(after) == Some(&';') {
        comment_stop(src, after)
    } else {
        after
    }
}

/// Index just after the form at or after `index`, skipping leading whitespace and comments.
fn form_end(src: &[char], index: usize) -> usize {
    let start = skip_ignorable(src, index);
    if start >= src.len() {
        return start;
    }
    one_form_end(src, start)
}

fn one_form_end(src: &[char], index: usize) -> usize {
    match src[index] {
        '(' | '[' | '{' => balanced_end(src, index),
        '"' => string_end(src, index),
        '\\' => char_end(src, index),
        _ if at(src, index, "#_") => form_end(src, index + 2),
        _ => run_while(src, index, |ch| !is_space(ch) && !DELIMITERS.contains(&ch)),
    }
}

/// End of a string, comment, character literal, or `#_` form at `index`, with its newline count.
fn skip_reader(src: &[char], index: usize) -> Option<(usize, usize)> {
    match src[index] {
        ';' => Some(span_with_lines(
            src,
            index,
            (comment_stop(src, index) + 1).min(src.len()),
        )),
        '"' => Some(span_with_lines(src, index, string_end(src, index))),
        '\\' => Some((char_end(src, index), 0)),
        '#' if at(src, index, "#_") => Some(span_with_lines(src, index, form_end(src, index + 2))),
        _ => None,
    }
}

fn span_with_lines(src: &[char], start: usize, end: usize) -> (usize, usize) {
    let lines = src[start..end].iter().filter(|&&ch| ch == '\n').count();
    (end, lines)
}

/// Index of the masked end for a string, comment, character literal, or `#_` form.
fn masked_end(src: &[char], index: usize) -> Option<usize> {
    if at(src, index, "#_") {
        Some(form_end(src, index + 2))
    } else {
        literal_end(src, index)
    }
}

fn blank(ch: char) -> char {
    if ch == '\n' { '\n' } else { ' ' }
}

/// Source with strings, comments, character literals, and `#_` forms blanked to spaces.
fn without_strings_and_comments(src: &[char]) -> String {
    let mut out = String::with_capacity(src.len());
    let mut index = 0;
    while index < src.len() {
        match masked_end(src, index) {
            Some(end) => {
                out.extend(src[index..end].iter().map(|&ch| blank(ch)));
                index = end;
            }
            None => {
                out.push(src[index]);
                index += 1;
            }
        }
    }
    out
}

fn namespace_patterns() -> &'static [Regex; 3] {
    static PATTERNS: OnceLock<[Regex; 3]> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r"\(\s*ns\s+([A-Za-z0-9*+!_?.\-/]+)",
            r"\(\s*in-ns\s+'([A-Za-z0-9*+!_?.\-/]+)\s*\)",
            r"\(\s*in-ns\s+\(quote\s+([A-Za-z0-9*+!_?.\-/]+)\)\s*\)",
        ]
        .map(|pattern| Regex::new(pattern).expect("static namespace pattern is valid"))
    })
}

fn strip_root<'a>(relative: &'a str, source_root: Option<&str>) -> &'a str {
    let root = source_root.unwrap_or("").replace('\\', "/");
    let root = root.trim_end_matches('/');
    if root.is_empty() || root == "." {
        return relative;
    }
    relative
        .strip_prefix(root)
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or(relative)
}

fn strip_src(relative: &str) -> &str {
    if let Some(rest) = relative.strip_prefix("src/") {
        rest
    } else if let Some((_, rest)) = relative.split_once("/src/") {
        rest
    } else {
        relative
    }
}

fn strip_extension(relative: &str) -> &str {
    SOURCE_EXTENSIONS
        .iter()
        .find_map(|ext| relative.strip_suffix(ext))
        .unwrap_or(relative)
}

/// Whether `index` in `form` starts the `defn` or `defn-` keyword; returns the index after it.
fn defn_keyword_end(form: &[char], index: usize) -> Option<usize> {
    ["defn-", "defn"].into_iter().find_map(|keyword| {
        let after = index + keyword.len();
        (at(form, index, keyword) && keyword_ends(form, after)).then_some(after)
    })
}

fn keyword_ends(form: &[char], after: usize) -> bool {
    after >= form.len() || NAME_STOP.contains(&form[after])
}

fn skip_metadata(form: &[char], caret: usize) -> usize {
    let index = caret + 1;
    if form.get(index) == Some(&'{') {
        return balanced_end(form, index);
    }
    run_while(form, index, |ch| !NAME_STOP.contains(&ch))
}

fn skip_leading_metadata(form: &[char], mut index: usize) -> usize {
    loop {
        index = skip_space(form, index);
        if form.get(index) != Some(&'^') {
            return index;
        }
        index = skip_metadata(form, index);
    }
}

fn read_name(form: &[char], index: usize) -> Option<String> {
    if index >= form.len() || DELIMITERS.contains(&form[index]) {
        return None;
    }
    let end = run_while(form, index, |ch| !NAME_STOP.contains(&ch));
    Some(form[index..end].iter().collect())
}

/// Name of a `(defn name ...)` or `(defn- name ...)` form, after leading metadata.
fn defn_name(form: &[char]) -> Option<String> {
    if form.first() != Some(&'(') {
        return None;
    }
    let keyword = defn_keyword_end(form, skip_space(form, 1))?;
    read_name(form, skip_leading_metadata(form, keyword))
}

fn defn_form(text: &[char], lines: (usize, usize), bytes: (usize, usize)) -> Option<FormSpan> {
    defn_name(text).map(|name| FormSpan {
        name,
        start_line: lines.0,
        end_line: lines.1,
        start_byte: bytes.0,
        end_byte: bytes.1,
    })
}

#[derive(Default)]
struct FormScan {
    /// Byte offset of each char index of the source, with one more entry for the end.
    offsets: Vec<usize>,
    depth: usize,
    /// Start index and start line of the open top-level form.
    form: Option<(usize, usize)>,
    forms: Vec<FormSpan>,
}

impl FormScan {
    fn open(&mut self, index: usize, line: usize) {
        if self.depth == 0 {
            self.form = Some((index, line));
        }
        self.depth += 1;
    }

    fn close(&mut self, src: &[char], index: usize, line: usize) {
        if self.depth == 1
            && let Some((start, start_line)) = self.form.take()
            && let Some(form) = defn_form(
                &src[start..=index],
                (start_line, line),
                (self.offsets[start], self.offsets[index + 1]),
            )
        {
            self.forms.push(form);
        }
        self.depth = self.depth.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(source: &str) -> Vec<String> {
        extract_functions(source)
            .into_iter()
            .map(|form| form.name)
            .collect()
    }

    fn spans(source: &str) -> Vec<String> {
        extract_functions(source)
            .into_iter()
            .map(|form| format!("{}:{}-{}", form.name, form.start_line, form.end_line))
            .collect()
    }

    // MU-9: defn and defn- names, start/end lines, and the `(ns ...)` namespace.
    #[test]
    fn mu_9_extracts_defn_names_lines_and_namespace() {
        let source =
            "(ns demo.core)\n\n(defn choose [x]\n  (if x 1 0))\n\n(defn- hidden [y]\n  y)\n";
        let found = functions_in_source(source, "src/demo/core.clj", Some("/proj"));
        assert_eq!(
            found
                .iter()
                .map(|f| format!("{}:{}-{}", f.name, f.start_line, f.end_line))
                .collect::<Vec<_>>(),
            ["choose:3-4", "hidden:6-7"]
        );
        assert!(found.iter().all(|f| f.namespace == "demo.core"));
        let texts: Vec<&str> = found
            .iter()
            .map(|f| &source[f.start_byte.unwrap_or(0)..f.end_byte.unwrap_or(0)])
            .collect();
        assert_eq!(
            texts,
            ["(defn choose [x]\n  (if x 1 0))", "(defn- hidden [y]\n  y)"]
        );
    }

    // MU-9: a top-level def is not a function and closes the previous defn span.
    #[test]
    fn mu_9_top_level_def_does_not_attach_to_previous_function() {
        let source = "(defn alpha [x]\n  (if x 1 0))\n\n(def rules\n  [{:pred (fn [v]\n            (if v (when (pos? v) true) false))}])\n\n(defn omega [y]\n  y)";
        assert_eq!(names(source), ["alpha", "omega"]);
    }

    // MU-9: namespace falls back to the path when no ns form is declared.
    #[test]
    fn mu_9_namespace_falls_back_to_path() {
        assert_eq!(
            namespace_from_path("src/demo/core_util.clj", None),
            "demo.core-util"
        );
        assert_eq!(
            namespace_from_path("/proj/src/demo/core.cljc", Some("/proj")),
            "demo.core"
        );
        assert_eq!(
            namespace_from_path("/proj/src/demo/core.clj", Some("/proj/")),
            "demo.core"
        );
        assert_eq!(
            namespace_from_path("pkg/src/demo/core.bb", None),
            "demo.core"
        );
        assert_eq!(
            namespace_from_path("src\\demo\\core.cljs", None),
            "demo.core"
        );
        let found = functions_in_source(
            "(defn foo [] 1)\n",
            "src/demo/core_extra.clj",
            Some("/proj"),
        );
        assert_eq!(found[0].namespace, "demo.core-extra");
    }

    // MU-9: `(ns ...)` text inside a comment or string is not a namespace declaration.
    #[test]
    fn mu_9_ns_in_comment_or_string_is_ignored() {
        let source = ";(ns demo.wrong)\n\"(ns also.wrong)\"\n(ns demo.core)\n";
        assert_eq!(declared_namespace(source), Some("demo.core".to_string()));
        assert_eq!(declared_namespace("(defn x [] 1)"), None);
    }

    // MU-9: `in-ns` with a quoted name or a `(quote ...)` form declares the namespace.
    #[test]
    fn mu_9_in_ns_declares_namespace() {
        assert_eq!(
            declared_namespace("(in-ns 'demo.tools)\n(defn x [] 1)"),
            Some("demo.tools".to_string())
        );
        assert_eq!(
            declared_namespace("(in-ns (quote demo.q))"),
            Some("demo.q".to_string())
        );
        let found = functions_in_source("(in-ns 'demo.tools)\n(defn x [] 1)", "src/a.clj", None);
        assert_eq!(found[0].namespace, "demo.tools");
    }

    // MU-9: `defn-` declares a private name and `^:private` metadata is skipped before the name.
    #[test]
    fn mu_9_private_defn_and_metadata_names() {
        assert_eq!(
            spans("(defn- hidden [y] y)\n(defn ^:private hidden-one [] 1)\n"),
            ["hidden:1-1", "hidden-one:2-2"]
        );
        assert_eq!(spans("(defn ^{:private true} kept [] 1)"), ["kept:1-1"]);
    }

    // MU-9: parentheses inside strings do not change the form's extent.
    #[test]
    fn mu_9_strings_with_parens_stay_inside_form() {
        assert_eq!(
            spans("(defn parens [] \"(((\")\n(defn after [] 1)\n"),
            ["parens:1-1", "after:2-2"]
        );
    }

    // MU-9: a `;` comment hides parentheses and extends to the end of its line only.
    #[test]
    fn mu_9_semicolon_comments_hide_parens() {
        assert_eq!(
            spans("(defn commented [] ; ) not closed\n  1)\n(defn after [] 1)\n"),
            ["commented:1-2", "after:3-3"]
        );
    }

    // MU-9: strings with escaped quotes and a `\space` literal keep the form whole.
    #[test]
    fn mu_9_strings_comments_and_character_literals_stay_inside_one_form() {
        let source = "(defn foo [x]\n  \"say \\\"hi\\\"\n  (if x 1)\"\n  \\space\n  ;; (defn hidden [])\n  x)\n";
        assert_eq!(names(source), ["foo"]);
    }

    // MU-9: the character literal `\(` does not open a nested form.
    #[test]
    fn mu_9_character_literal_paren_does_not_open_form() {
        let source = "(defn open-paren [] \\()\n(defn after [] 1)\n";
        assert_eq!(spans(source), ["open-paren:1-1", "after:2-2"]);
    }

    // MU-9: the character literal `\;` is not a comment, and `\"` is not a string.
    #[test]
    fn mu_9_character_literals_do_not_start_comments_or_strings() {
        assert_eq!(spans("(def x #{\\\"})\n(defn foo [] 1)"), ["foo:2-2"]);
        assert_eq!(
            spans("(defn semi [] \\; 1)\n(defn b [] 2)"),
            ["semi:1-1", "b:2-2"]
        );
    }

    // MU-9: `#_` discarded forms, including nested and multi-line ones, produce no functions.
    #[test]
    fn mu_9_discards_and_metadata_cover_each_reader_form() {
        let source = r##"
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
"##;
        assert_eq!(names(source), ["kept", "also", "third", "spaced"]);
        assert!(extract_functions("(defn ^{:private kept [] 1)").is_empty());
    }

    // MU-9: a discarded form keeps line counting right for the next defn.
    #[test]
    fn mu_9_discarded_multiline_form_counts_its_lines() {
        assert_eq!(spans("#_(a\n b)\n(defn k [] 1)\n"), ["k:3-3"]);
        assert_eq!(
            spans("#_(defn dropped [] 1)\n(defn kept [] 1)\n"),
            ["kept:2-2"]
        );
    }

    // MU-9: a `#_` before a defn does not swallow the defn after it.
    #[test]
    fn mu_9_reader_keeps_real_namespace_and_functions() {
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
        assert_eq!(
            spans(source),
            ["kept:5-7", "also:8-8", "quoted:9-11", "semi:12-14"]
        );
        let found = functions_in_source(source, "src/demo/core.clj", Some("/proj"));
        assert!(found.iter().all(|f| f.namespace == "demo.core"));
    }

    fn chars(s: &str) -> Vec<char> {
        s.chars().collect()
    }

    // MU-9: an escaped backslash does not escape the closing quote of a string.
    #[test]
    fn mu_9_string_end_after_escaped_backslash() {
        assert_eq!(names("(defn a [] \"x\\\\\")\n(defn b [] 1)\n"), ["a", "b"]);
        assert_eq!(string_end(&chars(r#""x\\" y"#), 0), 5);
    }

    // MU-9: a character literal at the end of the source ends at the source length.
    #[test]
    fn mu_9_char_end_at_source_end() {
        assert_eq!(char_end(&chars("\\"), 0), 1);
        assert_eq!(char_end(&chars("\\a b"), 0), 2);
        assert_eq!(char_end(&chars("\\a(b"), 0), 2);
    }

    // MU-9: whitespace-only or empty source has no form, so the end is the source length.
    #[test]
    fn mu_9_form_end_without_form_returns_length() {
        assert_eq!(form_end(&chars("  "), 0), 2);
        assert_eq!(form_end(&chars(""), 0), 0);
    }

    // MU-9: `#_` skips one following form; bare atoms end at space, delimiter, or `;`.
    #[test]
    fn mu_9_one_form_end_reads_each_form_kind() {
        assert_eq!(form_end(&chars("#_ foo bar"), 0), 6);
        assert_eq!(form_end(&chars("foo bar"), 0), 3);
        assert_eq!(form_end(&chars("foo(bar)"), 0), 3);
        assert_eq!(form_end(&chars("foo\"bar\""), 0), 3);
        assert_eq!(form_end(&chars("foo;c"), 0), 3);
        assert_eq!(form_end(&chars("  ;c\n  [a b] z"), 0), 12);
        assert_eq!(form_end(&chars("x #_ foo bar"), 2), 8);
    }

    // MU-9: a `;` comment is skipped through its newline, and that newline is counted.
    #[test]
    fn mu_9_skip_reader_comment_counts_newline() {
        assert_eq!(skip_reader(&chars("; hi\nx"), 0), Some((5, 1)));
        assert_eq!(skip_reader(&chars("; hi"), 0), Some((4, 0)));
        assert_eq!(skip_reader(&chars("x"), 0), None);
        assert_eq!(skip_reader(&chars("\"a\nb\""), 0), Some((5, 1)));
    }

    // MU-9: masked characters become spaces, while newlines survive so line numbers hold.
    #[test]
    fn mu_9_blank_keeps_only_newlines() {
        assert_eq!(blank('\n'), '\n');
        assert_eq!(blank('x'), ' ');
        assert_eq!(blank(' '), ' ');
        assert_eq!(
            without_strings_and_comments(&chars("a \"b\nc\" d")),
            "a   \n   d"
        );
    }

    // MU-9: the source root is removed only as a whole leading path segment.
    #[test]
    fn mu_9_strip_root_removes_only_whole_root_prefix() {
        assert_eq!(strip_root("./src/a.clj", Some(".")), "./src/a.clj");
        assert_eq!(strip_root("src/a.clj", Some("src")), "a.clj");
        assert_eq!(strip_root("src/a.clj", None), "src/a.clj");
        assert_eq!(strip_root("src/a.clj", Some("")), "src/a.clj");
        assert_eq!(strip_root("src/a.clj", Some("src/")), "a.clj");
        assert_eq!(strip_root("srcx/a.clj", Some("src")), "srcx/a.clj");
    }

    // MU-9: a `defn` or `defn-` keyword at the end of the form has no name.
    #[test]
    fn mu_9_defn_keyword_at_end_has_no_name() {
        assert_eq!(defn_name(&chars("(defn")), None);
        assert_eq!(defn_name(&chars("(defn-")), None);
        assert_eq!(defn_name(&chars("(defn f)")), Some("f".to_string()));
    }

    // MU-9: an empty string closes at its second quote, so the next defn is still found.
    #[test]
    fn mu_9_string_end_of_empty_string() {
        assert_eq!(string_end(&chars("\"\" x"), 0), 2);
        assert_eq!(string_end(&chars("\"a\" x"), 0), 3);
        assert_eq!(names("(defn a [] \"\")\n(defn b [] 1)\n"), ["a", "b"]);
    }

    // MU-31: a letfn binding, a named fn, and an inner defn inside a defn are entries named by the
    // enclosing names. Anonymous fn forms, quoted forms, and top-level non-defn forms are not.
    // A repeated name gets #N.
    #[test]
    fn mu_31_nested_named_functions_are_entries() {
        let source = "\
(ns demo.core)

(defn outer [xs]
  (letfn [(twice [x] (* 2 x))
          (thrice [x] (* 3 x))]
    (map #(twice %) xs))
  (let [f (fn [y] (inc y))
        g (fn named [z]
            (letfn [(deep [q] q)] (deep z)))]
    (g 1))
  (defn- local-helper [a] (inc a))
  '(fn quoted [x] x))

(defn top-level [x] x)
(defn other [] (letfn [(twice [x] x)] (twice 1)))
(defn one-line [x] (letfn [(h [y] (inc y))] (h x)))
(defn dup [] (letfn [(h [] 1)] (h)) (letfn [(h [] 2)] (h)))
(defn host [] (defn ^:private hid [x] x))
(def rules [(fn named-top [v] v)])
";
        let found = functions_in_source(source, "src/demo/core.clj", Some("/proj"));
        let listed: Vec<String> = found
            .iter()
            .map(|f| format!("{} {} {}-{}", f.namespace, f.name, f.start_line, f.end_line))
            .collect();
        assert_eq!(
            listed,
            [
                "demo.core outer 3-12",
                "demo.core outer.twice 4-4",
                "demo.core outer.thrice 5-5",
                "demo.core outer.named 8-9",
                "demo.core outer.named.deep 9-9",
                "demo.core outer.local-helper 11-11",
                "demo.core top-level 14-14",
                "demo.core other 15-15",
                "demo.core other.twice 15-15",
                "demo.core one-line 16-16",
                "demo.core one-line.h 16-16",
                "demo.core dup 17-17",
                "demo.core dup.h 17-17",
                "demo.core dup.h#2 17-17",
                "demo.core host 18-18",
                "demo.core host.hid 18-18",
            ]
        );
        let texts: Vec<&str> = found
            .iter()
            .filter(|f| f.name == "outer.named" || f.name == "one-line.h")
            .map(|f| &source[f.start_byte.unwrap_or(0)..f.end_byte.unwrap_or(0)])
            .collect();
        assert_eq!(
            texts,
            [
                "(fn named [z]\n            (letfn [(deep [q] q)] (deep z)))",
                "(h [y] (inc y))"
            ]
        );
    }

    fn names_of(source: &str) -> Vec<String> {
        functions_in_source(source, "src/demo/core.clj", None)
            .into_iter()
            .map(|f| f.name)
            .collect()
    }

    // MU-33 (CR-34): a hidden form holds no entry. A quote before a form hides the form, a list, a vector,
    // a map, or a set, with or without white space, a comment, or a discard between them. A `(quote ...)`
    // list, a `(comment ...)` list, and a `#_` form are hidden too.
    #[test]
    fn mu_33_cr_34_each_hidden_form_holds_no_entry() {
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

    // MU-33 (CR-34): a form next to a hidden form, a quoted atom or string, and a name with a `'` in it do
    // not hide anything. Only the next form after the quote is hidden.
    #[test]
    fn mu_33_cr_34_only_the_form_after_the_quote_is_hidden() {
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

    // MU-33 (CR-34): a `letfn` binding that is named `comment` or `quote` is a binding, not a hidden list.
    #[test]
    fn mu_33_cr_34_a_letfn_binding_named_comment_is_an_entry() {
        let source = "(defn outer [] (letfn [(comment [] 1) (quote [] 2)] 3))\n";
        assert_eq!(names_of(source), ["outer", "outer.comment", "outer.quote"]);
    }

    // MU-33 (CR-31): a top-level name keeps its name. A nested function that would take the same dotted
    // name gets `#2`, whichever of the two comes first in the file.
    #[test]
    fn mu_33_a_top_level_name_is_never_taken_by_a_nested_function() {
        let after = "(defn outer.inner [] 1)\n(defn outer [] (fn inner [] 2))\n";
        assert_eq!(names_of(after), ["outer.inner", "outer", "outer.inner#2"]);
        let before = "(defn outer [] (fn inner [] 2))\n(defn outer.inner [] 1)\n";
        assert_eq!(names_of(before), ["outer", "outer.inner#2", "outer.inner"]);
    }

    // MU-33 (CR-31): a discarded form or a comment between the parts of a form does not move the
    // name, and the body of an anonymous function literal can hold a named `fn`.
    #[test]
    fn mu_33_discards_and_comments_between_parts_keep_the_name() {
        let source = "(defn g []\n  (fn #_old named [x] x)\n  (fn ; note\n    other [y] y)\n  (letfn #_[(skip [z] z)] [(kept [z] z)] 1)\n  #(fn inside [q] q))\n";
        let found = functions_in_source(source, "src/demo/core.clj", None);
        let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["g", "g.named", "g.other", "g.kept", "g.inside"]);
    }
}
