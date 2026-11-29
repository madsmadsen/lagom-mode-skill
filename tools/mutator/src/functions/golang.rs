// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of crapper languages/golang.py.
//!
//! Functions are namespaced by their package import path. Methods are namespaced by their
//! receiver type (`import/path.Widget`). The import path comes from the nearest `go.mod`.
//! A function literal that a name binds inside a function is its own entry (MU-31).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use tree_sitter::Node;

use super::{claim, dotted};
use crate::model::Function;
use crate::ts::{self, child_of_type, end_line, node_text, start_line};

/// Functions with a body in a Go source file.
pub fn functions_in_source(source: &str, path: &str, project_root: Option<&str>) -> Vec<Function> {
    let Some(tree) = ts::parse(source, "go") else {
        return Vec::new();
    };
    let data = source.as_bytes();
    let root = tree.root_node();
    let absolute = ts::absolute_path(path, project_root);
    let package_ns = package_namespace(&absolute, &package_clause(data, root));
    let mut used = HashSet::new();
    ts::descendants(root)
        .into_iter()
        .filter_map(|node| go_function(data, node, &package_ns, &mut used))
        .collect()
}

fn package_clause(data: &[u8], root: Node<'_>) -> String {
    ts::descendants(root)
        .into_iter()
        .find(|node| node.kind() == "package_identifier")
        .map(|node| node_text(data, node).to_string())
        .unwrap_or_default()
}

fn go_function(
    data: &[u8],
    node: Node<'_>,
    package_ns: &str,
    used: &mut HashSet<String>,
) -> Option<Function> {
    child_of_type(node, &["block"])?;
    let (name, namespace) = entry_identity(data, node, package_ns, used)?;
    Some(Function {
        name,
        namespace,
        start_line: start_line(node),
        end_line: end_line(node),
        start_byte: Some(node.start_byte()),
        end_byte: Some(node.end_byte()),
        declared: None,
        storage: None,
    })
}

fn entry_identity(
    data: &[u8],
    node: Node<'_>,
    package_ns: &str,
    used: &mut HashSet<String>,
) -> Option<(String, String)> {
    match node.kind() {
        "func_literal" => {
            let own = bound_name(data, node)?;
            if !inside_declaration(node) {
                return None;
            }
            let scopes = scope_names(data, node);
            Some((claim(used, dotted(&scopes, &own)), package_ns.to_string()))
        }
        "function_declaration" => {
            let name = non_empty_child_text(data, node, "identifier")?;
            Some((name, package_ns.to_string()))
        }
        "method_declaration" => {
            let name = non_empty_child_text(data, node, "field_identifier")?;
            let receiver = receiver_type(data, node)?;
            Some((name, format!("{package_ns}.{receiver}")))
        }
        _ => None,
    }
}

/// The name that a short variable declaration or a `var` gives to the function literal `literal`.
fn bound_name(data: &[u8], literal: Node<'_>) -> Option<String> {
    let values = literal
        .parent()
        .filter(|parent| parent.kind() == "expression_list")?;
    let declaration = values.parent()?;
    let index = children(values)
        .iter()
        .position(|child| *child == literal)?;
    let names = match declaration.kind() {
        "short_var_declaration" if declaration.child_by_field_name("right") == Some(values) => {
            children(declaration.child_by_field_name("left")?)
        }
        "var_spec" if declaration.child_by_field_name("value") == Some(values) => {
            let mut cursor = declaration.walk();
            declaration
                .children_by_field_name("name", &mut cursor)
                .collect()
        }
        _ => return None,
    };
    let name = names
        .get(index)
        .filter(|node| node.kind() == "identifier")?;
    Some(node_text(data, *name).to_string()).filter(|text| text != "_")
}

/// The named children of `node` that are not comments. A comment between the items of a list
/// must not move the pairing of a name with its value.
fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.named_children(&mut cursor)
        .filter(|child| child.kind() != "comment")
        .collect()
}

/// True when a function declaration or a method encloses `node`. A literal that only a package-level
/// declaration encloses makes no entry (MU-33).
fn inside_declaration(node: Node<'_>) -> bool {
    std::iter::successors(node.parent(), |ancestor| ancestor.parent()).any(|ancestor| {
        matches!(
            ancestor.kind(),
            "function_declaration" | "method_declaration"
        )
    })
}

/// Names of the functions around `node`, outermost first. A method gives `Receiver.name`.
/// A function literal gives its bound name, and an unbound one gives nothing.
fn scope_names(data: &[u8], node: Node<'_>) -> Vec<String> {
    let mut names: Vec<String> = std::iter::successors(node.parent(), |ancestor| ancestor.parent())
        .filter_map(|ancestor| match ancestor.kind() {
            "function_declaration" => non_empty_child_text(data, ancestor, "identifier"),
            "method_declaration" => {
                let name = non_empty_child_text(data, ancestor, "field_identifier")?;
                Some(format!("{}.{name}", receiver_type(data, ancestor)?))
            }
            "func_literal" => bound_name(data, ancestor),
            _ => None,
        })
        .collect();
    names.reverse();
    names
}

fn non_empty_child_text(data: &[u8], node: Node<'_>, kind: &str) -> Option<String> {
    let child = child_of_type(node, &[kind])?;
    owned_nonempty(node_text(data, child))
}

fn receiver_type(data: &[u8], method: Node<'_>) -> Option<String> {
    let params = child_of_type(method, &["parameter_list"])?;
    let ident = ts::descendants(params)
        .into_iter()
        .find(|node| node.kind() == "type_identifier")?;
    owned_nonempty(node_text(data, ident))
}

fn owned_nonempty(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_string())
}

/// Import path of the package containing `path`, or `package_name` when no `go.mod` applies.
fn package_namespace(path: &str, package_name: &str) -> String {
    let dir = source_dir(path);
    let Some((module, module_dir)) = go_module(&dir) else {
        return package_name.to_string();
    };
    match dir.strip_prefix(module_dir) {
        Ok(relative) => import_path(&module, relative),
        Err(_) => package_name.to_string(),
    }
}

fn source_dir(path: &str) -> PathBuf {
    let file = Path::new(path);
    let resolved = fs::canonicalize(file).unwrap_or_else(|_| file.to_path_buf());
    resolved
        .parent()
        .map_or_else(PathBuf::new, Path::to_path_buf)
}

/// Module path and directory of the nearest `go.mod` at or above `dir`.
fn go_module(dir: &Path) -> Option<(String, PathBuf)> {
    let root = dir
        .ancestors()
        .find(|candidate| candidate.join("go.mod").is_file())?;
    let text = fs::read_to_string(root.join("go.mod")).ok()?;
    let module = text
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix("module "))?;
    Some((module.trim().to_string(), root.to_path_buf()))
}

fn import_path(module: &str, relative: &Path) -> String {
    let parts: Vec<&str> = relative
        .components()
        .filter_map(|part| part.as_os_str().to_str())
        .collect();
    if parts.is_empty() {
        module.to_string()
    } else {
        format!("{module}/{}", parts.join("/"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(functions: &[Function]) -> Vec<(&str, &str)> {
        functions
            .iter()
            .map(|f| (f.namespace.as_str(), f.name.as_str()))
            .collect()
    }

    /// MU-9: a package-level function is namespaced by its package and has line bounds.
    #[test]
    fn mu_9_go_function_namespace_and_lines() {
        let source = r#"package sample

func Branchy(x int, ch chan int) int {
	if x > 0 && x < 10 {
		return 1
	}
	switch x {
	case 1, 2:
		return 2
	default:
		return 3
	}
}
"#;
        let found = functions_in_source(source, "sample.go", None);
        assert_eq!(pairs(&found), vec![("sample", "Branchy")]);
        assert_eq!((found[0].start_line, found[0].end_line), (3, 13));
        let text = &source[found[0].start_byte.unwrap_or(0)..found[0].end_byte.unwrap_or(0)];
        assert!(text.starts_with("func Branchy(") && text.ends_with("}\n}"));
    }

    /// MU-9: methods are namespaced by receiver type; functions by package.
    #[test]
    fn mu_9_go_methods_are_namespaced_by_receiver_type() {
        let source = r#"package sample

type Widget struct{}

func (w *Widget) Run() {
	for i := 0; i < 10; i++ {
	}
	for _, item := range items {
	}
}

func Simple() int { return 1 }
"#;
        let found = functions_in_source(source, "widget.go", None);
        assert_eq!(
            pairs(&found),
            vec![("sample.Widget", "Run"), ("sample", "Simple")]
        );
        assert_eq!((found[0].start_line, found[0].end_line), (5, 10));
        assert_eq!((found[1].start_line, found[1].end_line), (12, 12));
    }

    /// MU-9: declarations without a body (interface methods, externs) are not entries.
    #[test]
    fn mu_9_go_skips_declarations_without_body() {
        let source = "package sample\n\ntype Runner interface {\n\tRun()\n}\n\nfunc Extern() int\n";
        let found = functions_in_source(source, "runner.go", None);
        assert_eq!(pairs(&found), Vec::<(&str, &str)>::new());
    }

    /// MU-9: the import path comes from go.mod plus the file's directory.
    #[test]
    fn mu_9_go_import_path_comes_from_go_mod() {
        let tmp = tempfile::tempdir().expect("tempdir");
        fs::write(tmp.path().join("go.mod"), "module github.com/acme/demo\n").expect("go.mod");
        let dir = tmp.path().join("internal").join("game");
        fs::create_dir_all(&dir).expect("dirs");
        let source = r#"package game

type Board struct{}

func (b *Board) Place() {
	if ready && ok {
		return
	}
}
"#;
        fs::write(dir.join("board.go"), source).expect("source");
        let root = tmp.path().to_str().expect("utf-8 tempdir");
        let found = functions_in_source(source, "internal/game/board.go", Some(root));
        assert_eq!(
            pairs(&found),
            vec![("github.com/acme/demo/internal/game.Board", "Place")]
        );
        assert_eq!((found[0].start_line, found[0].end_line), (5, 9));
    }

    /// MU-9: a go.mod at the root maps the root package to the bare module path.
    #[test]
    fn mu_9_go_root_package_uses_bare_module_path() {
        let tmp = tempfile::tempdir().expect("tempdir");
        fs::write(tmp.path().join("go.mod"), "module github.com/acme/demo\n").expect("go.mod");
        let source = "package main\n\nfunc (m *Main) Start() {}\n";
        let root = tmp.path().to_str().expect("utf-8 tempdir");
        let found = functions_in_source(source, "main.go", Some(root));
        assert_eq!(pairs(&found), vec![("github.com/acme/demo.Main", "Start")]);
    }

    /// MU-9: without a go.mod the namespace is the package clause name.
    #[test]
    fn mu_9_go_without_go_mod_uses_package_clause() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let source = "package util\n\nfunc Helper() {}\n";
        let path = tmp.path().join("util.go");
        let found = functions_in_source(source, path.to_str().expect("utf-8 path"), None);
        assert_eq!(pairs(&found), vec![("util", "Helper")]);
    }

    /// MU-31: a function literal that a short variable declaration or a `var` names, inside a
    /// function, is an entry in the package namespace. The name lists the enclosing names, with
    /// the receiver type for a method. Goroutine, deferred, argument, and assigned literals stay
    /// inside. A repeated name gets `#N`. A literal at package level makes no entry, and neither
    /// does a bound literal inside it (MU-33).
    #[test]
    fn mu_31_go_named_function_literals_are_entries() {
        let source = r#"package sample

func Outer() int {
	helper := func(x int) bool {
		return x > 1
	}
	var other = func() {}
	go func() {
		later := func() {}
		_ = later
	}()
	defer func() {}()
	cb(func() int { return 1 })
	_ = func() {}
	if true {
		helper := func() {}
		helper()
	}
	return 1
}

func (w *Widget) Run() {
	step := func() {
		inner := func() {}
		inner()
	}
	step()
}

var pkg = func() {
	inner := func() {}
	inner()
}
"#;
        let found = functions_in_source(source, "sample.go", None);
        let listed: Vec<String> = found
            .iter()
            .map(|f| format!("{} {} {}-{}", f.namespace, f.name, f.start_line, f.end_line))
            .collect();
        assert_eq!(
            listed,
            [
                "sample Outer 3-20",
                "sample Outer.helper 4-6",
                "sample Outer.other 7-7",
                "sample Outer.later 9-9",
                "sample Outer.helper#2 16-16",
                "sample.Widget Run 22-28",
                "sample Widget.Run.step 23-26",
                "sample Widget.Run.step.inner 24-24",
            ]
        );
    }

    /// MU-33: a comment inside a declaration does not move the pairing of a name with its literal.
    #[test]
    fn mu_33_a_comment_in_a_multiline_list_does_not_shift_the_names() {
        let source = "package sample\n\nfunc Outer() {\n\ta, b := func() int { return 1 }, // first\n\t\t// second follows\n\t\tfunc() int { return 2 }\n\tvar c, d = func() int { return 3 },\n\t\t/* note */ func() int { return 4 }\n\t_, e := func() {}, func() int { return 5 }\n\tf, // one\n\t\tg := func() int { return 6 }, func() int { return 7 }\n}\n";
        let functions = functions_in_source(source, "sample.go", None);
        let names: Vec<&str> = functions.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Outer", "Outer.a", "Outer.b", "Outer.c", "Outer.d", "Outer.e", "Outer.f",
                "Outer.g"
            ]
        );
    }
}
