// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! Blood functions and cyclomatic complexity.
//!
//! An entry is each `fn_item` with a body, at any depth, except inside a `test_item`.
//! A trait method without a body is not an entry. A closure is not an entry. A function
//! name joins its name fields with dots, e.g. `Line.total`. A method of a `layer_item`,
//! `impl_item`, or `trait_item` lists its owner first, e.g. `Greeter.Plain.greet`,
//! `P.show`, `T.d`. The namespace is the latest `namespace a.b` item in file order, or
//! the file path relative to the project root without `src/` and `.blood`.

use std::path::{Component, Path};

use tree_sitter::Node;

use crate::languages::ts::{
    children, complexity, descendants, end_line, node_text, parse, start_line, Grammar,
};
use crate::model::Function;

const DECISIONS: &[&str] = &[
    "if_expr",
    "for_expr",
    "while_expr",
    "loop_expr",
    "match_arm",
    "catch_arm",
    "question_expr",
];

/// Functions of one Blood file, in source order.
pub fn functions_in_source(source: &str, path: &str, project_root: &str) -> Vec<Function> {
    let (data, tree) = parse(source, Grammar::Blood);
    let mut namespace = path_namespace(path, project_root);
    // A preorder walk is document order, so the latest `namespace` item is the one in force.
    descendants(tree.root_node())
        .into_iter()
        .filter_map(|node| {
            if node.kind() == "namespace_item" {
                namespace = dotted_path(&data, node);
            }
            record_function(&data, node, &namespace, path)
        })
        .collect()
}

/// The path below the project root and below `src`, dotted, without `.blood`.
fn path_namespace(path: &str, project_root: &str) -> String {
    let file = Path::new(path);
    let file = file.strip_prefix(project_root).unwrap_or(file);
    let parts: Vec<&str> = file
        .components()
        .filter_map(|part| match part {
            Component::Normal(name) => name.to_str(),
            _ => None,
        })
        .collect();
    let start = parts
        .iter()
        .position(|part| *part == "src")
        .map_or(0, |at| at + 1);
    let dotted = parts[start..].join(".");
    dotted.strip_suffix(".blood").unwrap_or(&dotted).to_string()
}

fn dotted_path(data: &[u8], node: Node) -> String {
    descendants(node)
        .into_iter()
        .filter(|child| is_name(*child))
        .map(|child| node_text(data, child).to_string())
        .collect::<Vec<_>>()
        .join(".")
}

fn is_name(node: Node) -> bool {
    matches!(node.kind(), "identifier" | "raw_identifier")
}

fn field_names(data: &[u8], node: Node, field: &str) -> Vec<String> {
    let mut cursor = node.walk();
    node.children_by_field_name(field, &mut cursor)
        .filter(|child| is_name(*child))
        .map(|child| node_text(data, child).to_string())
        .collect()
}

fn is_naming_item(node: Node) -> bool {
    matches!(
        node.kind(),
        "fn_item" | "layer_item" | "impl_item" | "trait_item"
    )
}

fn first_name(data: &[u8], node: Node) -> Option<String> {
    descendants(node)
        .into_iter()
        .find(|child| is_name(*child))
        .map(|child| node_text(data, child).to_string())
}

/// The segments of a type path without its type arguments, or the text of another type.
fn type_name(data: &[u8], node: Node) -> String {
    let segments: Vec<String> = children(node)
        .into_iter()
        .filter(|child| child.kind() == "type_segment")
        .filter_map(|segment| first_name(data, segment))
        .collect();
    if segments.is_empty() {
        node_text(data, node).to_string()
    } else {
        segments.join(".")
    }
}

fn item_names(data: &[u8], item: Node) -> Vec<String> {
    match item.kind() {
        "layer_item" | "trait_item" | "fn_item" => field_names(data, item, "name"),
        "impl_item" => item
            .child_by_field_name("type")
            .map(|ty| type_name(data, ty))
            .into_iter()
            .collect(),
        _ => Vec::new(),
    }
}

/// The entry name: the names of the enclosing functions, layers, traits, and implemented
/// types, outermost first, then the function's own dotted name fields.
fn entry_name(data: &[u8], node: Node) -> Option<String> {
    let own = field_names(data, node, "name");
    if own.is_empty() {
        return None;
    }
    let mut enclosing: Vec<Node> = std::iter::successors(node.parent(), |parent| parent.parent())
        .filter(|parent| is_naming_item(*parent))
        .collect();
    enclosing.reverse();
    let mut parts: Vec<String> = enclosing
        .iter()
        .flat_map(|item| item_names(data, *item))
        .collect();
    parts.extend(own);
    Some(parts.join("."))
}

fn has_body(node: Node) -> bool {
    node.child_by_field_name("body").is_some()
}

fn inside_test_item(node: Node) -> bool {
    std::iter::successors(node.parent(), |parent| parent.parent())
        .any(|parent| parent.kind() == "test_item")
}

fn logic_operator(node: Node) -> bool {
    node.kind() == "binary_expr"
        && children(node)
            .iter()
            .any(|child| matches!(child.kind(), "&&" | "||" | "??"))
}

fn is_decision(node: Node) -> bool {
    DECISIONS.contains(&node.kind())
        || node.kind() == "comprehension"
        || (node.kind() == "let_statement" && node.child_by_field_name("otherwise").is_some())
        || logic_operator(node)
}

/// Only a comprehension has a `filter` field. The filter is a second decision.
fn has_filter(node: Node) -> bool {
    node.child_by_field_name("filter").is_some()
}

fn skip_nested(node: Node, root: Node) -> bool {
    node.id() != root.id() && node.kind() == "fn_item" && has_body(node)
}

fn function_complexity(node: Node) -> u32 {
    let skip = |current| skip_nested(current, node);
    let filters = complexity(node, has_filter, skip) - 1;
    complexity(node, is_decision, skip) + filters
}

fn record_function(data: &[u8], node: Node, namespace: &str, path: &str) -> Option<Function> {
    if node.kind() != "fn_item" || !has_body(node) || inside_test_item(node) {
        return None;
    }
    let name = entry_name(data, node)?;
    Some(Function {
        name,
        namespace: namespace.to_string(),
        complexity: function_complexity(node),
        start_line: start_line(node),
        end_line: end_line(node),
        path: path.to_string(),
        language: "blood".to_string(),
        jacoco_class: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn summary(functions: &[Function]) -> Vec<(&str, &str, u32)> {
        functions
            .iter()
            .map(|f| (f.namespace.as_str(), f.name.as_str(), f.complexity))
            .collect()
    }

    // CR-51: a Blood fn entry takes the namespace item in force, and the path when none is set.
    #[test]
    fn cr_51_blood_namespaces() {
        let source = "namespace a.b\n\nfn first() {}\n\nnamespace c.d\nfn second() {}\n";
        let functions = functions_in_source(source, "src/demo/app.blood", "/proj");
        assert_eq!(
            summary(&functions),
            [("a.b", "first", 1), ("c.d", "second", 1)]
        );
        let namespace = |path: &str, root: &str| {
            functions_in_source("fn plain() {}\n", path, root)[0]
                .namespace
                .clone()
        };
        assert_eq!(namespace("/proj/src/demo/app.blood", "/proj"), "demo.app");
        assert_eq!(namespace("./src/pkg/app.blood", "."), "pkg.app");
        assert_eq!(namespace("src/pkg/app.blood", ""), "pkg.app");
        assert_eq!(namespace("/proj/tool/app.blood", "/proj"), "tool.app");
    }

    // CR-51: dotted fn names and the owner of a layer, impl, or trait.
    #[test]
    fn cr_51_blood_names_include_dotted_parts_and_owners() {
        let source = r#"pub fn Line.total(l: Line) -> u64 {
    l.qty * 3
}

layer Greeter.Plain: Show {
    fn greet() {}
}

impl Show for P {
    fn show() {}
}

trait T {
    fn d() {}
    fn missing();
}

test "checks" {
    let value = 1
}

fn outer() {}
"#;
        let functions = functions_in_source(source, "src/demo/app.blood", "/proj");
        assert_eq!(
            summary(&functions),
            [
                ("demo.app", "Line.total", 1),
                ("demo.app", "Greeter.Plain.greet", 1),
                ("demo.app", "P.show", 1),
                ("demo.app", "T.d", 1),
                ("demo.app", "outer", 1),
            ]
        );
    }

    // CR-51: a fn inside a test item is not an entry, and a trait method without a body is not one.
    #[test]
    fn cr_51_blood_test_item_and_bodiless_trait_method_make_no_entry() {
        let source = "fn keep() {}\n\ntest \"checks\" {\n    fn inner() {}\n}\n\ntrait T {\n    fn d();\n    fn with_body() {}\n}\n";
        let functions = functions_in_source(source, "src/demo/app.blood", "/proj");
        let names: Vec<&str> = functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["keep", "T.with_body"]);
    }

    // CR-51: each decision kind adds one point, and a filtered comprehension adds two.
    #[test]
    fn cr_51_blood_complexity_counts_each_decision_kind() {
        let source = r#"fn decisions(x: u64) -> u64 {
    if x > 0 { 1 } else if x < 9 { 2 } else { 3 }
    for i in xs { }
    while ok { }
    loop { break }
    match x { 1 => 1, _ => 0 }
    try { 1 } catch { e => 2, f if f > 0 => 3 }
    let y = foo()?
    let z = foo() else { return 0 }
    let a = ok && other || third ?? fallback
    let b = [item for item in xs if item > 0]
}
"#;
        let functions = functions_in_source(source, "src/lib.blood", "/proj");
        assert_eq!(summary(&functions), [("lib", "decisions", 17)]);
    }

    // CR-51: decisions inside a closure belong to the enclosing function.
    #[test]
    fn cr_51_blood_closure_decisions_count_for_the_enclosing_function() {
        let source = "fn outer(x: u64) -> u64 {\n    let f = |y: u64| if y > 0 { 1 } else { 0 }\n    f(x)\n}\n";
        let functions = functions_in_source(source, "src/lib.blood", "/proj");
        assert_eq!(summary(&functions), [("lib", "outer", 2)]);
    }

    // CR-51: entries carry tree-sitter lines, the language name, and the source path.
    #[test]
    fn cr_51_blood_entries_carry_lines_language_and_path() {
        let source = "pub fn a() {\n}\n\nfn b() {}\n";
        let functions = functions_in_source(source, "src/demo/app.blood", "/proj");
        let lines: Vec<(&str, u32, u32)> = functions
            .iter()
            .map(|f| (f.name.as_str(), f.start_line, f.end_line))
            .collect();
        assert_eq!(lines, [("a", 1, 2), ("b", 4, 4)]);
        assert_eq!(functions[0].language, "blood");
        assert_eq!(functions[0].path, "src/demo/app.blood");
    }

    // CR-51: an owner is the segments of its type path, or the text of another type.
    #[test]
    fn cr_51_blood_impl_owners_drop_type_arguments() {
        let source =
            "impl Show for std.Foo<Bar> {\n    fn show() {}\n}\nimpl Show for u64 {\n    fn hide() {}\n}\n";
        let functions = functions_in_source(source, "src/lib.blood", "/proj");
        let names: Vec<&str> = functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["std.Foo.show", "u64.hide"]);
    }
}
