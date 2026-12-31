// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of crapper languages/__init__.py.

pub mod blood;
pub mod clojure;
pub mod csharp;
pub mod golang;
pub mod java;
pub mod python;
pub mod rust;
pub mod typescript;

use std::collections::HashSet;

use tree_sitter::Node;

use crate::model::{Function, Language};
use crate::ts::{child_of_type, node_text};

/// Functions of `source` for `language`, read with `project_root` for path resolution.
pub fn functions_in_file(
    language: Language,
    source: &str,
    path: &str,
    project_root: &str,
) -> Vec<Function> {
    let root = Some(project_root);
    match language {
        Language::Clojure => clojure::functions_in_source(source, path, root),
        Language::Java => java::functions_in_source(source, path, root),
        Language::Go => golang::functions_in_source(source, path, root),
        Language::TypeScript => typescript::functions_in_source(source, path, root),
        Language::Rust => rust::functions_in_source(source, path, root),
        Language::Python => python::functions_in_source(source, path, root),
        Language::CSharp => csharp::functions_in_source(source, path, root),
        Language::Blood => blood::functions_in_source(source, path, root),
    }
}

/// Path after the first `src/` segment: `src/x/y.rs` and `a/src/x/y.rs` both give `x/y.rs`.
pub(crate) fn strip_src(relative: &str) -> &str {
    if let Some(rest) = relative.strip_prefix("src/") {
        return rest;
    }
    relative
        .split_once("/src/")
        .map_or(relative, |(_, rest)| rest)
}

/// `name`, or `name#N` for the lowest `N` from 2 that `used` does not hold yet. The result joins `used` (MU-31).
pub(crate) fn claim(used: &mut HashSet<String>, name: String) -> String {
    let mut chosen = name.clone();
    let mut number = 2;
    while used.contains(&chosen) {
        chosen = format!("{name}#{number}");
        number += 1;
    }
    used.insert(chosen.clone());
    chosen
}

/// `names` joined by dots, then `own`: the name of a nested entry (MU-31).
pub(crate) fn dotted(names: &[String], own: &str) -> String {
    names
        .iter()
        .map(String::as_str)
        .chain([own])
        .collect::<Vec<_>>()
        .join(".")
}

/// All children of `node`, named or not, in source order.
pub(crate) fn children(node: Node) -> Vec<Node> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
}

/// Names of the ancestors of `node` whose kind is in `kinds`, outermost first.
/// Each name is the text of the first child whose kind is in `name_kinds`.
pub(crate) fn named_ancestors(
    data: &[u8],
    node: Node,
    kinds: &[&str],
    name_kinds: &[&str],
) -> Vec<String> {
    let mut names: Vec<String> = std::iter::successors(node.parent(), |ancestor| ancestor.parent())
        .filter(|ancestor| kinds.contains(&ancestor.kind()))
        .filter_map(|owner| child_of_type(owner, name_kinds))
        .map(|ident| node_text(data, ident).to_string())
        .collect();
    names.reverse();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    // MU-48: the Blood reader is selected for Language::Blood.
    #[test]
    fn mu_48_dispatches_blood_source_to_blood_reader() {
        let source = "pub fn run() {}\n";
        let found = functions_in_file(
            Language::Blood,
            source,
            "src/app.blood",
            "/nonexistent-mu48",
        );
        let pairs: Vec<(&str, &str)> = found
            .iter()
            .map(|f| (f.namespace.as_str(), f.name.as_str()))
            .collect();
        assert_eq!(pairs, vec![("app", "run")]);
    }

    /// MU-9: the Java reader is selected for Language::Java.
    #[test]
    fn mu_9_dispatches_java_source_to_java_reader() {
        let source = "class Sample { int run() { return 1; } }";
        let found = functions_in_file(Language::Java, source, "Sample.java", "/nonexistent-mu9");
        let pairs: Vec<(&str, &str)> = found
            .iter()
            .map(|f| (f.namespace.as_str(), f.name.as_str()))
            .collect();
        assert_eq!(pairs, vec![("Sample", "run")]);
    }

    // MU-41: each language arm of the dispatch reaches its own reader, the C# arm included.
    #[test]
    fn mu_41_csharp_dispatch_reaches_each_language_reader() {
        let cases = [
            (Language::Clojure, "(defn run [] 1)\n", "run.clj", "run"),
            (
                Language::Java,
                "class Sample { int run() { return 1; } }",
                "Sample.java",
                "run",
            ),
            (
                Language::Go,
                "package sample\n\nfunc Run() {}\n",
                "sample.go",
                "Run",
            ),
            (
                Language::TypeScript,
                "export function run(): number { return 1; }\n",
                "app.ts",
                "run",
            ),
            (Language::Rust, "fn run() -> i32 { 1 }\n", "lib.rs", "run"),
            (
                Language::Python,
                "def run():\n    return 1\n",
                "app.py",
                "run",
            ),
            (
                Language::CSharp,
                "class Sample { int Run() { return 1; } }\n",
                "Sample.cs",
                "Run",
            ),
        ];
        for (language, source, path, name) in cases {
            let found = functions_in_file(language, source, path, "/nonexistent-mu41");
            assert!(
                found.iter().any(|function| function.name == name),
                "{language:?} has no entry {name}: {found:?}"
            );
        }
    }

    /// MU-9: the Go reader is selected for Language::Go and resolves the package name.
    #[test]
    fn mu_9_dispatches_go_source_to_go_reader() {
        let source = "package sample\n\nfunc Run() {}\n";
        let found = functions_in_file(Language::Go, source, "sample.go", "/nonexistent-mu9");
        let pairs: Vec<(&str, &str)> = found
            .iter()
            .map(|f| (f.namespace.as_str(), f.name.as_str()))
            .collect();
        assert_eq!(pairs, vec![("sample", "Run")]);
    }

    // MU-31: claim gives the lowest free suffix from 2, skips a taken number, and records each result
    #[test]
    fn mu_31_claim_gives_the_lowest_free_suffix() {
        let mut used = HashSet::from(["a#3".to_string()]);
        let names: Vec<String> = (0..4).map(|_| claim(&mut used, "a".to_string())).collect();
        assert_eq!(names, ["a", "a#2", "a#4", "a#5"]);
    }

    // MU-31: dotted joins the enclosing names and the own name
    #[test]
    fn mu_31_dotted_joins_enclosing_names_and_own_name() {
        assert_eq!(dotted(&[], "inner"), "inner");
        assert_eq!(
            dotted(&["Box".to_string(), "open".to_string()], "helper"),
            "Box.open.helper"
        );
    }

    // MU-10: strip_src keeps the path after the first src segment
    #[test]
    fn mu_10_strip_src_keeps_the_path_after_src() {
        assert_eq!(strip_src("src/demo/app.py"), "demo/app.py");
        assert_eq!(strip_src("pkg/src/demo/app.py"), "demo/app.py");
        assert_eq!(strip_src("demo/app.py"), "demo/app.py");
    }

    // MU-33: children lists the named and the unnamed children of a node in source order
    #[test]
    fn mu_33_children_lists_every_child_in_source_order() {
        let tree = crate::ts::parse("f(a, b)\n", "python").expect("python parses");
        let call = crate::ts::descendants(tree.root_node())
            .into_iter()
            .find(|node| node.kind() == "argument_list")
            .expect("arguments exist");
        let kinds: Vec<&str> = children(call).iter().map(Node::kind).collect();
        assert_eq!(kinds, ["(", "identifier", ",", "identifier", ")"]);
    }

    // MU-10: named_ancestors lists enclosing names outermost first
    #[test]
    fn mu_10_named_ancestors_lists_outermost_first() {
        let source = "class A:\n    class B:\n        def f(self):\n            pass\n";
        let tree = crate::ts::parse(source, "python").expect("python parses");
        let function = crate::ts::descendants(tree.root_node())
            .into_iter()
            .find(|node| node.kind() == "function_definition")
            .expect("function exists");
        assert_eq!(
            named_ancestors(
                source.as_bytes(),
                function,
                &["class_definition"],
                &["identifier"]
            ),
            ["A", "B"]
        );
    }
}
