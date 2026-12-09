// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/languages/golang.py

//! Go functions and cyclomatic complexity, following crap4go.
//!
//! Decision points are `if`, `for`, `range`, each `switch` / type-switch case,
//! each `select` clause, and `&&` / `||`. Coverage later uses Go's statement
//! profile. The namespace is the package import path; methods are namespaced by
//! their receiver type (`import/path.Widget`) and named `Run`, which is the join
//! uml-viewer makes between a class and its operations. A function literal that a
//! declaration binds to a name inside a function (`x := func() {}`) is its own entry
//! (CR-33). Its name lists the enclosing functions, receiver types, and bound
//! literals, then its own name, joined by dots, for example `Widget.Run.step`. Its
//! namespace is the package namespace. A goroutine or callback literal is not an entry.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use tree_sitter::Node;

use crate::languages::ts::{
    absolute_path, binary_logic, child_of_type, claim, complexity, descendants, end_line,
    node_text, parse, start_line, Grammar,
};
use crate::model::Function;

const DECISIONS: &[&str] = &[
    "if_statement",
    "for_statement",
    "expression_case",
    "type_case",
    "communication_case",
    "default_case",
];

fn is_decision(node: Node) -> bool {
    DECISIONS.contains(&node.kind()) || binary_logic(node)
}

fn package_clause<'d>(data: &'d [u8], root: Node) -> &'d str {
    descendants(root)
        .into_iter()
        .find(|node| node.kind() == "package_identifier")
        .map_or("", |node| node_text(data, node))
}

fn named_child_text<'d>(data: &'d [u8], node: Node, kind: &str) -> Option<&'d str> {
    child_of_type(node, &[kind]).map(|ident| node_text(data, ident))
}

/// Receiver type: the first type identifier in the method's first parameter list.
fn receiver_type<'d>(data: &'d [u8], method: Node) -> Option<&'d str> {
    let params = child_of_type(method, &["parameter_list"])?;
    descendants(params)
        .into_iter()
        .find(|node| node.kind() == "type_identifier")
        .map(|node| node_text(data, node))
}

/// The name that a declaration binds to the function literal `literal`, when it binds one.
/// `x := func() {}` and `var x = func() {}` bind `x`. A blank name binds nothing.
fn bound_name<'d>(data: &'d [u8], literal: Node) -> Option<&'d str> {
    let list = literal.parent().filter(|p| p.kind() == "expression_list")?;
    let declaration = list.parent()?;
    let names: Vec<Node> = match declaration.kind() {
        "short_var_declaration" => declaration
            .child_by_field_name("left")
            .map(|left| named_children(left).collect())?,
        "var_spec" => declaration
            .children_by_field_name("name", &mut declaration.walk())
            .collect(),
        _ => return None,
    };
    let position = named_children(list).position(|item| item.id() == literal.id())?;
    names
        .get(position)
        .map(|ident| node_text(data, *ident))
        .filter(|name| *name != "_")
}

/// The named children of `node` that are not comments. A comment between the items of a list
/// must not move the pairing of a name with its value.
fn named_children(node: Node) -> impl Iterator<Item = Node> {
    (0..node.named_child_count() as u32)
        .filter_map(move |index| node.named_child(index))
        .filter(|child| child.kind() != "comment")
}

/// The names that one enclosing function, method, or bound literal gives to a nested name, outermost first.
fn segment<'d>(data: &'d [u8], ancestor: Node) -> Vec<&'d str> {
    match ancestor.kind() {
        "function_declaration" => named_child_text(data, ancestor, "identifier")
            .into_iter()
            .collect(),
        "method_declaration" => receiver_type(data, ancestor)
            .into_iter()
            .chain(named_child_text(data, ancestor, "field_identifier"))
            .collect(),
        "func_literal" => bound_name(data, ancestor).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// The lexical name of a function literal bound inside a function: the enclosing names, then its own.
/// None when the literal is not bound or no function declaration or method encloses it.
fn lexical_name(data: &[u8], literal: Node) -> Option<String> {
    let own = bound_name(data, literal)?;
    let ancestors: Vec<Node> = std::iter::successors(literal.parent(), |n| n.parent()).collect();
    ancestors
        .iter()
        .any(|a| matches!(a.kind(), "function_declaration" | "method_declaration"))
        .then(|| {
            let mut names: Vec<&str> = ancestors
                .iter()
                .rev()
                .flat_map(|ancestor| segment(data, *ancestor))
                .collect();
            names.push(own);
            names.join(".")
        })
}

fn function_complexity(data: &[u8], node: Node) -> u32 {
    complexity(node, is_decision, |current| {
        current.id() != node.id()
            && current.kind() == "func_literal"
            && lexical_name(data, current).is_some()
    })
}

/// The name and the namespace of a function, a method, or a bound function literal.
fn identity(
    data: &[u8],
    node: Node,
    package_ns: &str,
    used: &mut HashSet<String>,
) -> Option<(String, String)> {
    match node.kind() {
        "function_declaration" => Some((
            named_child_text(data, node, "identifier")?.to_string(),
            package_ns.to_string(),
        )),
        "method_declaration" => {
            let receiver = receiver_type(data, node)?;
            Some((
                named_child_text(data, node, "field_identifier")?.to_string(),
                format!("{package_ns}.{receiver}"),
            ))
        }
        "func_literal" => Some((
            claim(used, lexical_name(data, node)?),
            package_ns.to_string(),
        )),
        _ => None,
    }
}

fn function_entry(
    data: &[u8],
    node: Node,
    package_ns: &str,
    path: &str,
    used: &mut HashSet<String>,
) -> Option<Function> {
    let (name, namespace) = identity(data, node, package_ns, used)?;
    child_of_type(node, &["block"])?;
    Some(Function {
        name,
        namespace,
        complexity: function_complexity(data, node),
        start_line: start_line(node),
        end_line: end_line(node),
        path: path.to_string(),
        language: "go".to_string(),
        jacoco_class: None,
    })
}

/// The `module` path of the first go.mod at or above `dir`, with that go.mod's directory.
fn go_module(start: &Path) -> Option<(&Path, String)> {
    let dir = start.ancestors().find(|dir| dir.join("go.mod").is_file())?;
    let module = module_path(&dir.join("go.mod"))?;
    Some((dir, module))
}

fn module_path(gomod: &Path) -> Option<String> {
    fs::read_to_string(gomod)
        .unwrap_or_default()
        .lines()
        .find_map(|line| {
            line.trim()
                .strip_prefix("module ")
                .map(|rest| rest.trim().to_string())
        })
}

/// Import path of the package, or the package clause when no go.mod exists.
pub fn package_namespace(path: &str, package_name: &str) -> String {
    let dir = Path::new(path)
        .parent()
        .expect("an absolute source path has a parent directory");
    match go_module(dir) {
        Some((module_dir, module)) => {
            let relative = dir
                .strip_prefix(module_dir)
                .expect("the go.mod directory is an ancestor of the file");
            if relative.as_os_str().is_empty() {
                module
            } else {
                format!("{module}/{}", relative.display())
            }
        }
        None => package_name.to_string(),
    }
}

pub fn functions_in_source(source: &str, path: &str, project_root: &str) -> Vec<Function> {
    let (data, tree) = parse(source, Grammar::Go);
    let package = package_clause(&data, tree.root_node());
    let located = absolute_path(path, Some(project_root));
    let package_ns = package_namespace(&located, package);
    let mut used = HashSet::new();
    descendants(tree.root_node())
        .into_iter()
        .filter_map(|node| function_entry(&data, node, &package_ns, path, &mut used))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::functions_in_source;

    const BRANCHY: &str = "package sample\n\nfunc Branchy(x int, ch chan int) int {\n\tif x > 0 && x < 10 {\n\t\treturn 1\n\t}\n\tswitch x {\n\tcase 1, 2:\n\t\treturn 2\n\tdefault:\n\t\treturn 3\n\t}\n}\n";

    // CR-11
    #[test]
    fn cr_11_counts_the_same_decisions_as_crap4go() {
        let functions = functions_in_source(BRANCHY, "sample.go", "");
        let summary: Vec<(&str, &str, u32)> = functions
            .iter()
            .map(|fn_| (fn_.name.as_str(), fn_.namespace.as_str(), fn_.complexity))
            .collect();
        assert_eq!(summary, vec![("Branchy", "sample", 5)]);
    }

    // CR-8
    #[test]
    fn cr_8_methods_are_namespaced_by_receiver_type() {
        let source = "package sample\n\ntype Widget struct{}\n\nfunc (w *Widget) Run() {\n\tfor i := 0; i < 10; i++ {\n\t}\n\tfor _, item := range items {\n\t}\n}\n\nfunc Simple() int { return 1 }\n";
        let functions = functions_in_source(source, "widget.go", "");
        let summary: Vec<(&str, &str, u32)> = functions
            .iter()
            .map(|fn_| (fn_.namespace.as_str(), fn_.name.as_str(), fn_.complexity))
            .collect();
        assert_eq!(
            summary,
            vec![("sample.Widget", "Run", 3), ("sample", "Simple", 1)]
        );
    }

    // CR-8
    #[test]
    fn cr_8_import_path_comes_from_go_mod() {
        let root = tempfile::tempdir().unwrap();
        std::fs::write(root.path().join("go.mod"), "module github.com/acme/demo\n").unwrap();
        let dir = root.path().join("internal").join("game");
        std::fs::create_dir_all(&dir).unwrap();
        let source = "package game\n\ntype Board struct{}\n\nfunc (b *Board) Place() {\n\tif ready && ok {\n\t\treturn\n\t}\n}\n";
        std::fs::write(dir.join("board.go"), source).unwrap();

        let functions = functions_in_source(
            source,
            "internal/game/board.go",
            root.path().to_str().unwrap(),
        );
        let summary: Vec<(&str, &str, u32)> = functions
            .iter()
            .map(|fn_| (fn_.namespace.as_str(), fn_.name.as_str(), fn_.complexity))
            .collect();
        assert_eq!(
            summary,
            vec![("github.com/acme/demo/internal/game.Board", "Place", 3)]
        );
    }

    const NESTED_GO: &str = "package sample

func Outer(items []int) int {
	check := func(x int) bool {
		if x > 0 && x < 9 {
			return true
		}
		return false
	}
	var each = func(f func(int)) {
		for _, i := range items {
			f(i)
		}
	}
	go func() {
		if len(items) > 0 {
		}
	}()
	each(func(i int) {
		if i > 0 {
		}
	})
	if check(1) {
		return 1
	}
	return 0
}
";

    fn located(source: &str) -> Vec<(String, String, u32, u32, u32)> {
        functions_in_source(source, "sample.go", "")
            .into_iter()
            .map(|f| (f.namespace, f.name, f.complexity, f.start_line, f.end_line))
            .collect()
    }

    fn named(source: &str) -> Vec<(String, u32)> {
        located(source)
            .into_iter()
            .map(|(_, name, complexity, _, _)| (name, complexity))
            .collect()
    }

    // CR-33: a function literal bound to a name is its own entry in the package namespace.
    // A goroutine literal and a callback literal stay inside the enclosing function.
    #[test]
    fn cr_33_a_bound_function_literal_is_its_own_entry() {
        let expected = |name: &str, complexity, start, end| {
            (
                "sample".to_string(),
                name.to_string(),
                complexity,
                start,
                end,
            )
        };
        assert_eq!(
            located(NESTED_GO),
            vec![
                expected("Outer", 4, 3, 27),
                expected("Outer.check", 3, 4, 9),
                expected("Outer.each", 2, 10, 14),
            ]
        );
    }

    // CR-33: a method gives its receiver type and its name to the nested name.
    // A literal inside a named literal, and a literal inside a goroutine, name the enclosing function.
    #[test]
    fn cr_33_names_list_the_receiver_and_each_enclosing_named_literal() {
        let source = "package sample

type Widget struct{}

func (w *Widget) Run() {
	step := func() {
		inner := func() { if true {} }
		inner()
	}
	go func() {
		late := func() {}
		late()
	}()
	step()
}
";
        assert_eq!(
            named(source),
            vec![
                ("Run".to_string(), 1),
                ("Widget.Run.step".to_string(), 1),
                ("Widget.Run.step.inner".to_string(), 2),
                ("Widget.Run.late".to_string(), 1),
            ]
        );
        assert_eq!(located(source)[1].0, "sample");
    }

    // CR-33: a repeated name takes the lowest free number. A multiple declaration binds each literal.
    #[test]
    fn cr_33_repeated_names_get_numbers_and_multiple_declarations_bind_each_literal() {
        let source = "package sample

func Outer(a bool) {
	if a {
		f := func() {}
		f()
	} else {
		f := func() {}
		f()
	}
	g, h := func() {}, func() { if a {} }
	g()
	h()
}

func Other() {
	f := func() {}
	f()
}
";
        assert_eq!(
            named(source),
            vec![
                ("Outer".to_string(), 2),
                ("Outer.f".to_string(), 1),
                ("Outer.f#2".to_string(), 1),
                ("Outer.g".to_string(), 1),
                ("Outer.h".to_string(), 2),
                ("Other".to_string(), 1),
                ("Other.f".to_string(), 1),
            ]
        );
    }

    // CR-33: an assignment, a package-level literal, a blank name, and the literals in them are not entries.
    #[test]
    fn cr_33_unbound_literals_and_literals_outside_a_function_are_not_entries() {
        let source = "package sample

var top = func() {
	inner := func() { if true {} }
	inner()
}

func Outer() {
	var late func()
	late = func() { if true {} }
	_ = func() { if true {} }
	late()
}
";
        assert_eq!(named(source), vec![("Outer".to_string(), 3)]);
    }

    // CR-33: a comment inside a declaration does not move the pairing of a name with its literal.
    // The comment can stand in the list of names or in the list of values, and a blank name keeps
    // its place.
    #[test]
    fn cr_33_a_comment_in_a_multiline_list_does_not_shift_the_names() {
        let source = "package sample

func Outer() {
	a, b := func() int { if true {} return 1 }, // first
		// second follows
		func() int { return 2 }
	var c, d = func() int { return 3 },
		/* note */ func() int { return 4 }
	_, e := func() {}, func() int { return 5 }
	f, // one
		g := func() int { return 6 }, func() int { return 7 }
	a()
	b()
	c()
	d()
	e()
	f()
	g()
}
";
        assert_eq!(
            named(source),
            vec![
                ("Outer".to_string(), 1),
                ("Outer.a".to_string(), 2),
                ("Outer.b".to_string(), 1),
                ("Outer.c".to_string(), 1),
                ("Outer.d".to_string(), 1),
                ("Outer.e".to_string(), 1),
                ("Outer.f".to_string(), 1),
                ("Outer.g".to_string(), 1),
            ]
        );
    }
}
