// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of crapper languages/java.py.
//!
//! Constructors and abstract methods are ignored. A method of a local or anonymous class inside a
//! method or constructor is its own entry (MU-31). A method of a class inside a lambda that no
//! method or constructor encloses is ignored.
//! Nested member types become their own namespace (`pkg.Outer.Inner`).

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::Node;

use super::{claim, dotted};
use crate::model::Function;
use crate::ts::{self, child_of_type, end_line, node_text, start_line};

static PACKAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*package\s+([a-zA-Z_][\w.]*)\s*;").expect("valid package pattern")
});

const NESTED_TYPES: &[&str] = &[
    "class_declaration",
    "interface_declaration",
    "enum_declaration",
    "record_declaration",
    "annotation_type_declaration",
];

/// Java methods with a body, and the methods of local and anonymous classes inside a method or constructor.
pub fn functions_in_source(
    source: &str,
    _path: &str,
    _project_root: Option<&str>,
) -> Vec<Function> {
    let Some(tree) = ts::parse(source, "java") else {
        return Vec::new();
    };
    let data = source.as_bytes();
    let package = package_name(source);
    let mut used = HashSet::new();
    ts::descendants(tree.root_node())
        .into_iter()
        .filter(|node| node.kind() == "method_declaration")
        .filter_map(|method| method_function(data, method, package.as_deref(), &mut used))
        .collect()
}

fn package_name(source: &str) -> Option<String> {
    PACKAGE
        .captures(source)
        .and_then(|found| found.get(1))
        .map(|name| name.as_str().to_string())
}

fn ancestors(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    std::iter::successors(node.parent(), |ancestor| ancestor.parent())
}

fn is_member(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "method_declaration" | "constructor_declaration"
    )
}

fn method_function(
    data: &[u8],
    node: Node<'_>,
    package: Option<&str>,
    used: &mut HashSet<String>,
) -> Option<Function> {
    child_of_type(node, &["block"])?;
    let own = node_text(data, child_of_type(node, &["identifier"])?);
    let (name, root) = match ancestors(node)
        .filter(|ancestor| is_member(*ancestor))
        .last()
    {
        Some(root) => (
            claim(used, dotted(&scope_names(data, node, root), own)),
            root,
        ),
        None if ancestors(node).any(|ancestor| ancestor.kind() == "lambda_expression") => {
            return None;
        }
        None => (own.to_string(), node),
    };
    let names = type_chain(data, root);
    if names.is_empty() {
        return None;
    }
    Some(Function {
        name,
        namespace: qualify(package, &names),
        start_line: start_line(node),
        end_line: end_line(node),
        start_byte: Some(node.start_byte()),
        end_byte: Some(node.end_byte()),
        declared: None,
        storage: None,
    })
}

/// Names between `root` (the outermost enclosing method or constructor) and `node`, outermost
/// first: methods, constructors, local and member classes, and `<anon>` for an anonymous class.
fn scope_names(data: &[u8], node: Node<'_>, root: Node<'_>) -> Vec<String> {
    let mut scopes: Vec<Node<'_>> = ancestors(node)
        .take_while(|ancestor| *ancestor != root)
        .collect();
    scopes.push(root);
    let mut names: Vec<String> = scopes
        .into_iter()
        .filter_map(|scope| match scope.kind() {
            "class_body" if scope.parent()?.kind() == "object_creation_expression" => {
                Some("<anon>".to_string())
            }
            kind if is_member(scope) || NESTED_TYPES.contains(&kind) => {
                child_of_type(scope, &["identifier"])
                    .map(|ident| node_text(data, ident).to_string())
            }
            _ => None,
        })
        .collect();
    names.reverse();
    names
}

/// Names of the enclosing member types, outermost first.
fn type_chain(data: &[u8], node: Node<'_>) -> Vec<String> {
    let mut names: Vec<String> = std::iter::successors(node.parent(), |ancestor| ancestor.parent())
        .filter(|ancestor| NESTED_TYPES.contains(&ancestor.kind()))
        .filter_map(|ancestor| child_of_type(ancestor, &["identifier"]))
        .map(|ident| node_text(data, ident).to_string())
        .collect();
    names.reverse();
    names
}

fn qualify(package: Option<&str>, names: &[String]) -> String {
    let body = names.join(".");
    match package {
        Some(package) if body.is_empty() => package.to_string(),
        Some(package) => format!("{package}.{body}"),
        None => body,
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

    /// MU-9: a single method is named and namespaced by its class.
    #[test]
    fn mu_9_java_names_method_by_class() {
        let source = r#"
class Sample {
    int score(boolean a, boolean b, int[] values) {
        for (int i = 0; i < values.length; i++) {
        }
        return 1;
    }
}
"#;
        let found = functions_in_source(source, "Sample.java", None);
        assert_eq!(pairs(&found), vec![("Sample", "score")]);
        assert_eq!((found[0].start_line, found[0].end_line), (3, 7));
        let text = &source[found[0].start_byte.unwrap_or(0)..found[0].end_byte.unwrap_or(0)];
        assert!(text.starts_with("int score(") && text.ends_with("return 1;\n    }"));
    }

    /// MU-9: methods in nested classes are listed in document order.
    #[test]
    fn mu_9_java_lists_nested_class_methods_in_order() {
        let source = r#"
class Sample {
    int nested(boolean a) {
        if (a) {
        }
        return 3;
    }

    int switched(int value) {
        switch (value) {
            case 1:
                return 0;
            default:
                return 2;
        }
    }
}
"#;
        let found = functions_in_source(source, "Sample.java", None);
        assert_eq!(
            pairs(&found),
            vec![("Sample", "nested"), ("Sample", "switched")]
        );
    }

    /// MU-9 MU-31: a method of an anonymous class inside a method is its own entry.
    #[test]
    fn mu_9_java_anonymous_class_method_is_its_own_entry() {
        let source = r#"
class Sample {
    int outer() {
        Runnable runnable = new Runnable() {
            @Override
            public void run() {
                if (true) {
                }
            }
        };
        return 1;
    }
}
"#;
        let found = functions_in_source(source, "Sample.java", None);
        assert_eq!(
            pairs(&found),
            vec![("Sample", "outer"), ("Sample", "outer.<anon>.run")]
        );
        assert_eq!((found[0].start_line, found[0].end_line), (3, 12));
        assert_eq!((found[1].start_line, found[1].end_line), (5, 9));
    }

    /// MU-9: constructors are ignored and nested classes get `pkg.Outer.Inner` namespaces.
    #[test]
    fn mu_9_java_ignores_constructors_and_names_nested_class() {
        let source = r#"
    package demo.pkg;
    public class Board {
        Board() { if (true) {} }
        public void place(int x) { if (x > 0 && ready) return; }
        class Inner { void tick() { return; } }
    }
    "#;
        let found = functions_in_source(source, "src/demo/pkg/Board.java", None);
        assert_eq!(
            pairs(&found),
            vec![
                ("demo.pkg.Board", "place"),
                ("demo.pkg.Board.Inner", "tick"),
            ]
        );
        assert_eq!((found[0].start_line, found[0].end_line), (5, 5));
        assert_eq!((found[1].start_line, found[1].end_line), (6, 6));
    }

    /// MU-9: abstract methods have no body and are ignored; interface defaults are kept.
    #[test]
    fn mu_9_java_ignores_abstract_methods_keeps_interface_defaults() {
        let source = r#"
abstract class Base { abstract void run(); }
interface Shape { double area(); default String label() { return "x"; } }
"#;
        let found = functions_in_source(source, "Shape.java", None);
        assert_eq!(pairs(&found), vec![("Shape", "label")]);
    }

    /// MU-9: keywords inside strings and comments are not counted as entries or names.
    #[test]
    fn mu_9_java_keywords_in_comments_and_strings_are_not_entries() {
        let source = r#"
class Sample {
    int stable() {
        String text = "if && || ? case default catch";
        // if && || ? case default catch
        /* if && || ? case default catch */
        return 1;
    }
}
"#;
        let found = functions_in_source(source, "Sample.java", None);
        assert_eq!(pairs(&found), vec![("Sample", "stable")]);
    }

    /// MU-9: a package declaration prefixes the class namespace.
    #[test]
    fn mu_9_java_uses_package_prefix() {
        let source = "package a.b;\nclass C { void m() {} }\n";
        let found = functions_in_source(source, "C.java", None);
        assert_eq!(pairs(&found), vec![("a.b.C", "m")]);
    }

    /// MU-31: a method of a local class or of an anonymous class inside a method or constructor is
    /// an entry in the namespace of the outermost enclosing method. The name lists the enclosing
    /// methods, constructors, classes, and `<anon>`, and a repeated name gets `#N`. A lambda
    /// adds no name and its body stays inside.
    #[test]
    fn mu_31_java_local_and_anonymous_class_methods_are_entries() {
        let source = r#"package demo;
class Outer {
    int run() {
        class Local {
            int go() { return 1; }
            int go(int x) { return x; }
        }
        Runnable r = new Runnable() {
            public void run() {
                Runnable q = new Runnable() { public void run() {} };
            }
        };
        Runnable s = new Runnable() { public void run() {} };
        Runnable l = () -> { Object o = new Object() { int f() { return 1; } }; };
        return new Local().go();
    }
    Outer() { Object c = new Object() { int g() { return 2; } }; }
    Runnable field = new Runnable() { public void run() {} };
    void lambdaOnly() { Runnable f = () -> 1; }
}
"#;
        let found = functions_in_source(source, "Outer.java", None);
        let listed: Vec<String> = found
            .iter()
            .map(|f| format!("{} {} {}-{}", f.namespace, f.name, f.start_line, f.end_line))
            .collect();
        assert_eq!(
            listed,
            [
                "demo.Outer run 3-16",
                "demo.Outer run.Local.go 5-5",
                "demo.Outer run.Local.go#2 6-6",
                "demo.Outer run.<anon>.run 9-11",
                "demo.Outer run.<anon>.run.<anon>.run 10-10",
                "demo.Outer run.<anon>.run#2 13-13",
                "demo.Outer run.<anon>.f 14-14",
                "demo.Outer Outer.<anon>.g 17-17",
                "demo.Outer run 18-18",
                "demo.Outer lambdaOnly 19-19",
            ]
        );
    }

    /// MU-31: a method of a class in a lambda that no method or constructor encloses stays
    /// outside the entries, as before.
    #[test]
    fn mu_31_java_class_in_a_field_lambda_has_no_entry() {
        let source = "class C {\n  Object f = ((java.util.function.Supplier<Object>) () -> new Object() { int g() { return 1; } });\n}\n";
        assert_eq!(functions_in_source(source, "C.java", None), []);
    }
}
