// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Blood functions and namespaces, matching the entry rules of crapper.

use std::path::{Component, Path};

use tree_sitter::Node;

use crate::model::Function;
use crate::ts::{descendants, end_line, node_text, parse, start_line};

/// Functions of one Blood file, in source order.
pub fn functions_in_source(source: &str, path: &str, project_root: Option<&str>) -> Vec<Function> {
    let Some(tree) = parse(source, "blood") else {
        return Vec::new();
    };
    let data = source.as_bytes();
    let mut namespace = path_namespace(path, project_root.unwrap_or(""));
    // A preorder walk is document order, so the latest `namespace` item is the one in force.
    descendants(tree.root_node())
        .into_iter()
        .filter_map(|node| {
            if node.kind() == "namespace_item" {
                namespace = dotted_path(data, node);
            }
            record_function(data, node, &namespace)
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
    let mut cursor = node.walk();
    let segments: Vec<String> = node
        .children(&mut cursor)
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

fn record_function(data: &[u8], node: Node, namespace: &str) -> Option<Function> {
    if node.kind() != "fn_item" || !has_body(node) || inside_test_item(node) {
        return None;
    }
    let name = entry_name(data, node)?;
    Some(Function {
        name,
        namespace: namespace.to_string(),
        start_line: start_line(node),
        end_line: end_line(node),
        start_byte: Some(node.start_byte()),
        end_byte: Some(node.end_byte()),
        declared: None,
        storage: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(source: &str, path: &str, root: &str) -> Vec<String> {
        functions_in_source(source, path, Some(root))
            .iter()
            .map(|f| format!("{} {}", f.namespace, f.name))
            .collect()
    }

    // MU-48: names follow the Blood owner rules, the latest namespace item is in force, and
    // the path gives the namespace without a leading src/ and .blood.
    #[test]
    fn mu_48_blood_names_namespaces_and_owners_match_crapper() {
        let source = r#"namespace a.b

fn first() {}

namespace c.d
layer Greeter.Plain: Show {
    fn greet() {}
}

impl Show for std.Foo<Bar> {
    fn show() {}
}

trait T {
    fn d() {}
    fn missing();
}

test "checks" {
    fn inner() {}
}

pub fn Line.total(l: Line) -> u64 {
    l.qty * 3
}
"#;
        assert_eq!(
            listed(source, "/proj/src/demo/app.blood", "/proj"),
            [
                "a.b first",
                "c.d Greeter.Plain.greet",
                "c.d std.Foo.show",
                "c.d T.d",
                "c.d Line.total",
            ]
        );
        assert_eq!(
            listed("fn plain() {}\n", "/proj/src/demo/app.blood", "/proj"),
            ["demo.app plain"]
        );
        assert_eq!(
            listed("fn plain() {}\n", "src/pkg/app.blood", ""),
            ["pkg.app plain"]
        );
        assert_eq!(
            listed("fn plain() {}\n", "/proj/tool/app.blood", "/proj"),
            ["tool.app plain"]
        );
    }

    // MU-48: entries carry the tree-sitter line span and byte range of the fn item.
    #[test]
    fn mu_48_blood_entries_carry_their_line_and_byte_spans() {
        let source = "pub fn a() {\n}\n\nfn b() {}\n";
        let found = functions_in_source(source, "src/lib.blood", Some("/proj"));
        let spans: Vec<(&str, usize, usize)> = found
            .iter()
            .map(|f| (f.name.as_str(), f.start_line, f.end_line))
            .collect();
        assert_eq!(spans, [("a", 1, 2), ("b", 4, 4)]);
        assert_eq!(
            &source[found[0].start_byte.unwrap()..found[0].end_byte.unwrap()],
            "pub fn a() {\n}"
        );
    }
}
