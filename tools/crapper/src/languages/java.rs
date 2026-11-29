// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/languages/java.py

//! Java methods and cyclomatic complexity, following crap4java.
//!
//! Constructors and abstract methods are ignored. Nested member types become their
//! own namespace (`pkg.Outer.Inner`) so uml-viewer can attach scores to that class.
//! JaCoCo's binary name (`pkg.Outer$Inner`) is kept for coverage lookup. A method of
//! a local class or of an anonymous class in a method body is its own entry (CR-32).
//! Its name lists the enclosing methods and classes, for example `play.Local.tick`
//! or `play.<anon>.run`, and its namespace is the one of the member type around it.
//! A lambda is not an entry.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::Node;

use crate::languages::ts::{
    binary_logic, child_of_type, claim, complexity, descendants, end_line, node_text, parse,
    start_line, Grammar,
};
use crate::model::Function;

const NESTED_TYPES: &[&str] = &[
    "class_declaration",
    "interface_declaration",
    "enum_declaration",
    "record_declaration",
    "annotation_type_declaration",
];
const DECISIONS: &[&str] = &[
    "if_statement",
    "for_statement",
    "enhanced_for_statement",
    "while_statement",
    "do_statement",
    "catch_clause",
    "ternary_expression",
    "switch_label",
];
const EXEC_METHODS: &[&str] = &["method_declaration", "constructor_declaration"];
/// Parents of a member type. A type with another parent is a local type.
const MEMBER_PARENTS: &[&str] = &[
    "program",
    "class_body",
    "interface_body",
    "enum_body_declarations",
    "annotation_type_body",
];

fn is_decision(node: Node) -> bool {
    DECISIONS.contains(&node.kind()) || binary_logic(node)
}

fn skipped(node: Node) -> bool {
    NESTED_TYPES.contains(&node.kind()) || node.kind() == "class_body"
}

fn ancestors(node: Node) -> impl Iterator<Item = Node> {
    std::iter::successors(node.parent(), |ancestor| ancestor.parent())
}

fn inside_lambda(node: Node) -> bool {
    ancestors(node).any(|ancestor| ancestor.kind() == "lambda_expression")
}

fn package_name(source: &str) -> Option<&str> {
    static PACKAGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?m)^\s*package\s+([a-zA-Z_][\w.]*)\s*;").expect("valid package pattern")
    });
    PACKAGE
        .captures(source)
        .and_then(|caps| caps.get(1))
        .map(|name| name.as_str())
}

/// Names of the enclosing member types, outermost first.
fn type_chain<'d>(data: &'d [u8], method: Node) -> Vec<&'d str> {
    let mut names: Vec<&str> = std::iter::successors(method.parent(), |ancestor| ancestor.parent())
        .filter(|ancestor| NESTED_TYPES.contains(&ancestor.kind()))
        .filter_map(|ancestor| child_of_type(ancestor, &["identifier"]))
        .map(|ident| node_text(data, ident))
        .collect();
    names.reverse();
    names
}

/// `package.Outer<nested>Inner`. The package is optional.
fn qualify(package: Option<&str>, names: &[&str], nested: &str) -> String {
    let body = names.join(nested);
    match package {
        Some(pkg) => format!("{pkg}.{body}"),
        None => body,
    }
}

fn method_function(
    data: &[u8],
    method: Node,
    package: Option<&str>,
    path: &str,
) -> Option<Function> {
    child_of_type(method, &["block"])?;
    let ident = child_of_type(method, &["identifier"])?;
    let names = type_chain(data, method);
    if names.is_empty() {
        return None;
    }
    Some(function_of(
        method,
        node_text(data, ident).to_string(),
        qualify(package, &names, "."),
        Some(qualify(package, &names, "$")),
        path,
    ))
}

/// A method that sits in the body of a method or a constructor.
struct Nested<'t> {
    /// The outermost method or constructor around it.
    outermost: Node<'t>,
    /// The ancestors from `outermost` down to the parent of the method, outermost first.
    inside: Vec<Node<'t>>,
}

fn nesting(method: Node) -> Option<Nested> {
    let around: Vec<Node> = ancestors(method).collect();
    let outer = around
        .iter()
        .rposition(|ancestor| EXEC_METHODS.contains(&ancestor.kind()))?;
    let inside = around[..=outer].iter().rev().copied().collect();
    Some(Nested {
        outermost: around[outer],
        inside,
    })
}

fn is_anonymous_body(node: Node) -> bool {
    node.kind() == "class_body"
        && node
            .parent()
            .is_some_and(|parent| parent.kind() == "object_creation_expression")
}

/// The part that one ancestor adds to the lexical name of a nested method.
fn lexical_part<'d>(data: &'d [u8], ancestor: Node) -> Option<&'d str> {
    if is_anonymous_body(ancestor) {
        return Some("<anon>");
    }
    let named = EXEC_METHODS.contains(&ancestor.kind()) || NESTED_TYPES.contains(&ancestor.kind());
    named
        .then(|| child_of_type(ancestor, &["identifier"]))
        .flatten()
        .map(|ident| node_text(data, ident))
}

fn is_member_type(node: Node) -> bool {
    node.parent()
        .is_some_and(|parent| MEMBER_PARENTS.contains(&parent.kind()))
}

/// The numbered class that `node` is the body of or the declaration of, if it is one.
fn numbered_class_of(node: Node) -> Option<Node> {
    let class = if is_anonymous_body(node) {
        node.parent()?
    } else if NESTED_TYPES.contains(&node.kind()) {
        node
    } else {
        return None;
    };
    is_numbered_class(class).then_some(class)
}

/// True for a class that javac names with a number: a local type, or an anonymous class.
fn is_numbered_class(node: Node) -> bool {
    match node.kind() {
        "object_creation_expression" => child_of_type(node, &["class_body"]).is_some(),
        kind => NESTED_TYPES.contains(&kind) && !is_member_type(node),
    }
}

/// The class that directly encloses `node`: a type, or the creation expression of an anonymous class.
fn enclosing_class(node: Node) -> Option<Node> {
    ancestors(node).find_map(|ancestor| {
        if NESTED_TYPES.contains(&ancestor.kind()) {
            Some(ancestor)
        } else {
            is_anonymous_body(ancestor)
                .then(|| ancestor.parent())
                .flatten()
        }
    })
}

/// The name part of a numbered class: the type name, or empty for an anonymous class.
fn class_label<'d>(data: &'d [u8], class: Node) -> &'d str {
    child_of_type(class, &["identifier"]).map_or("", |ident| node_text(data, ident))
}

/// The javac suffix of a numbered class, such as `$1Local` or `$2`. The number counts the classes of
/// the same name in the same enclosing class that come before it in the source.
fn javac_suffix(data: &[u8], class: Node) -> Option<String> {
    let label = class_label(data, class);
    let enclosing = enclosing_class(class)?;
    let before = descendants(enclosing)
        .into_iter()
        .filter(|other| is_numbered_class(*other) && class_label(data, *other) == label)
        .filter(|other| enclosing_class(*other).is_some_and(|e| e.id() == enclosing.id()))
        .filter(|other| other.start_byte() < class.start_byte())
        .count();
    Some(format!("${}{}", before + 1, label))
}

/// True when javac numbers the classes of the file in source order. A lambda, an anonymous class body with a
/// diamond, and an enum constant with a body can break that order.
fn in_source_order(root: Node) -> bool {
    !descendants(root).into_iter().any(|node| match node.kind() {
        "lambda_expression" => true,
        "enum_constant" => child_of_type(node, &["class_body"]).is_some(),
        "object_creation_expression" => {
            child_of_type(node, &["class_body"]).is_some()
                && node
                    .child_by_field_name("type")
                    .and_then(|t| child_of_type(t, &["type_arguments"]))
                    .is_some_and(|arguments| arguments.named_child_count() == 0)
        }
        _ => false,
    })
}

/// True when only member types and plain classes of the file surround `node`.
fn only_member_types_above(node: Node) -> bool {
    ancestors(node).all(|ancestor| {
        !matches!(
            ancestor.kind(),
            "object_creation_expression" | "enum_constant"
        ) && (!NESTED_TYPES.contains(&ancestor.kind()) || is_member_type(ancestor))
    })
}

/// The javac binary name of the class that holds a nested method, or None when it is not certain.
fn nested_jacoco(
    data: &[u8],
    package: Option<&str>,
    types: &[&str],
    nested: &Nested,
    ordered: bool,
) -> Option<String> {
    if !ordered || !only_member_types_above(nested.outermost) {
        return None;
    }
    let mut name = qualify(package, types, "$");
    for node in &nested.inside {
        if let Some(class) = numbered_class_of(*node) {
            name.push_str(&javac_suffix(data, class)?);
        } else if NESTED_TYPES.contains(&node.kind()) {
            name.push('$');
            name.push_str(class_label(data, *node));
        }
    }
    Some(name)
}

fn nested_function(
    data: &[u8],
    method: Node,
    package: Option<&str>,
    path: &str,
    ordered: bool,
    used: &mut HashSet<String>,
) -> Option<Function> {
    let nested = nesting(method)?;
    child_of_type(method, &["block"])?;
    let own = node_text(data, child_of_type(method, &["identifier"])?);
    let types = type_chain(data, nested.outermost);
    if types.is_empty() {
        return None;
    }
    let mut parts: Vec<&str> = nested
        .inside
        .iter()
        .filter_map(|ancestor| lexical_part(data, *ancestor))
        .collect();
    parts.push(own);
    Some(function_of(
        method,
        claim(used, parts.join(".")),
        qualify(package, &types, "."),
        nested_jacoco(data, package, &types, &nested, ordered),
        path,
    ))
}

fn function_of(
    method: Node,
    name: String,
    namespace: String,
    jacoco_class: Option<String>,
    path: &str,
) -> Function {
    Function {
        name,
        namespace,
        complexity: complexity(method, is_decision, skipped),
        start_line: start_line(method),
        end_line: end_line(method),
        path: path.to_string(),
        language: "java".to_string(),
        jacoco_class,
    }
}

pub fn functions_in_source(source: &str, path: &str, _project_root: &str) -> Vec<Function> {
    let (data, tree) = parse(source, Grammar::Java);
    let package = package_name(source);
    let ordered = in_source_order(tree.root_node());
    let mut used = HashSet::new();
    descendants(tree.root_node())
        .into_iter()
        .filter(|node| node.kind() == "method_declaration")
        .filter_map(|method| match nesting(method) {
            Some(_) => nested_function(&data, method, package, path, ordered, &mut used),
            None if inside_lambda(method) => None,
            None => method_function(&data, method, package, path),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::functions_in_source;

    const SCORE: &str = r#"
class Sample {
    int score(boolean a, boolean b, int[] values) {
        for (int i = 0; i < values.length; i++) {
        }
        for (int value : values) {
        }
        while (a) {
            a = false;
        }
        do {
            b = false;
        } while (b);
        if (a && b || values.length > 0) {
        }
        try {
            return a ? 1 : 0;
        } catch (RuntimeException ex) {
            return 2;
        }
    }
}
"#;

    const NESTED: &str = r#"
class Sample {
    int nested(boolean a, boolean b, int[] values) {
        for (int i = 0; i < values.length; i++) {
            if (a) {
            }
        }
        for (int value : values) {
            if (b) {
            }
        }
        while (a) {
            if (b) {
            }
            a = false;
        }
        do {
            if (a) {
            }
            b = false;
        } while (b);
        try {
            return a ? (b ? 1 : 0) : 2;
        } catch (RuntimeException ex) {
            if (values.length > 0) {
                return values[0];
            }
            return 3;
        }
    }

    int switched(int value) {
        switch (value) {
            case 1:
                if (value > 0) {
                    return 1;
                }
                return 0;
            default:
                return 2;
        }
    }
}
"#;

    const ANONYMOUS: &str = r#"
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

    fn name_and_complexity(source: &str) -> Vec<(String, u32)> {
        functions_in_source(source, "Sample.java", "")
            .into_iter()
            .map(|method| (method.name, method.complexity))
            .collect()
    }

    // CR-11
    #[test]
    fn cr_11_counts_the_same_decisions_as_crap4java() {
        assert_eq!(name_and_complexity(SCORE), vec![("score".to_string(), 10)]);
        assert_eq!(
            name_and_complexity(NESTED),
            vec![("nested".to_string(), 13), ("switched".to_string(), 4)]
        );
    }

    // CR-11, CR-32
    #[test]
    fn cr_11_anonymous_class_methods_do_not_raise_the_complexity_of_the_method_around_them() {
        assert_eq!(
            name_and_complexity(ANONYMOUS),
            vec![
                ("outer".to_string(), 1),
                ("outer.<anon>.run".to_string(), 2)
            ]
        );
    }

    // CR-8
    #[test]
    fn cr_8_ignores_constructors_and_names_the_class_for_uml_viewer() {
        let source = r#"
    package demo.pkg;
    public class Board {
        Board() { if (true) {} }
        public void place(int x) { if (x > 0 && ready) return; }
        class Inner { void tick() { return; } }
    }
    "#;
        let methods = functions_in_source(source, "src/demo/pkg/Board.java", "");
        let summary: Vec<(&str, &str, u32)> = methods
            .iter()
            .map(|method| {
                (
                    method.namespace.as_str(),
                    method.name.as_str(),
                    method.complexity,
                )
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("demo.pkg.Board", "place", 3),
                ("demo.pkg.Board.Inner", "tick", 1),
            ]
        );
        assert_eq!(methods[0].jacoco_class.as_deref(), Some("demo.pkg.Board"));
        assert_eq!(
            methods[1].jacoco_class.as_deref(),
            Some("demo.pkg.Board$Inner")
        );
    }

    // CR-11
    #[test]
    fn cr_11_keywords_in_comments_and_strings_are_not_decisions() {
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
        assert_eq!(name_and_complexity(source), vec![("stable".to_string(), 1)]);
    }

    fn nested_rows(source: &str) -> Vec<(String, String, u32, Option<String>)> {
        functions_in_source(source, "src/demo/pkg/Board.java", "")
            .into_iter()
            .map(|f| (f.namespace, f.name, f.complexity, f.jacoco_class))
            .collect()
    }

    fn row(
        namespace: &str,
        name: &str,
        complexity: u32,
        class: Option<&str>,
    ) -> (String, String, u32, Option<String>) {
        (
            namespace.to_string(),
            name.to_string(),
            complexity,
            class.map(str::to_string),
        )
    }

    const LOCAL_AND_ANON: &str = r#"package demo.pkg;
public class Board {
    int play(boolean a) {
        class Local {
            int tick(int x) {
                if (x > 0 && a) { return 1; }
                return 0;
            }
        }
        Runnable r = new Runnable() {
            public void run() {
                if (a) { }
            }
        };
        Runnable lam = () -> { if (a) { } };
        return a ? 1 : 0;
    }
}
"#;

    // CR-32: a method of a local class and of an anonymous class is its own entry in the namespace of the
    // member class. Its decision points leave the method around it. A lambda stays inside. A lambda in the
    // file makes the javac class numbers uncertain, so jacoco_class is None.
    #[test]
    fn cr_32_methods_of_local_and_anonymous_classes_are_their_own_entries() {
        assert_eq!(
            nested_rows(LOCAL_AND_ANON),
            vec![
                row("demo.pkg.Board", "play", 3, Some("demo.pkg.Board")),
                row("demo.pkg.Board", "play.Local.tick", 3, None),
                row("demo.pkg.Board", "play.<anon>.run", 2, None),
            ]
        );
    }

    // CR-32: with no lambda in the file, jacoco_class is the javac binary name. Local classes of one name
    // count up per enclosing class, and so do anonymous classes. A class in a class in a method adds a part.
    #[test]
    fn cr_32_jacoco_class_follows_the_javac_numbering() {
        let source = r#"package demo.pkg;
class Board {
    void a() {
        class L { void m() { class K { void n() { } } } }
        new Object() { void x() { } };
        new Object() { void x() { } };
    }
    Board() { class C { void z() { } } }
    void b() {
        class L { void m() { } }
        new Object() { void y() { } };
    }
}
"#;
        let names: Vec<(String, Option<String>)> = nested_rows(source)
            .into_iter()
            .map(|(_, name, _, class)| (name, class))
            .collect();
        let expect = |name: &str, class: &str| (name.to_string(), Some(class.to_string()));
        assert_eq!(
            names[1..4].to_vec(),
            vec![
                expect("a.L.m", "demo.pkg.Board$1L"),
                expect("a.L.m.K.n", "demo.pkg.Board$1L$1K"),
                expect("a.<anon>.x", "demo.pkg.Board$1"),
            ]
        );
        assert_eq!(
            names[4..].to_vec(),
            vec![
                expect("a.<anon>.x#2", "demo.pkg.Board$2"),
                expect("Board.C.z", "demo.pkg.Board$1C"),
                expect("b", "demo.pkg.Board"),
                expect("b.L.m", "demo.pkg.Board$2L"),
                expect("b.<anon>.y", "demo.pkg.Board$3"),
            ]
        );
    }

    // CR-32: the namespace and the binary name keep the member types around the method.
    #[test]
    fn cr_32_member_types_stay_in_the_namespace() {
        let source = "package demo.pkg;\nclass Outer { class Inner { void f() { class L { void m() { } } } } }\n";
        assert_eq!(
            nested_rows(source),
            vec![
                row("demo.pkg.Outer.Inner", "f", 1, Some("demo.pkg.Outer$Inner")),
                row(
                    "demo.pkg.Outer.Inner",
                    "f.L.m",
                    1,
                    Some("demo.pkg.Outer$Inner$1L")
                ),
            ]
        );
    }

    // CR-32: an anonymous class with a diamond, an enum constant with a body, an anonymous class around the
    // method, and a local class around the method make the binary name uncertain, so jacoco_class is None.
    #[test]
    fn cr_32_uncertain_binary_names_give_no_jacoco_class() {
        let diamond =
            "class Board { void f() { new java.util.ArrayList<>() { void g() { } }; } }\n";
        let constant = "class Board { enum E { A { void h() { } }; void f() { class L { void m() { } } } } }\n";
        let around =
            "class Board { Object o = new Object() { void f() { class L { void m() { } } } }; }\n";
        let local_above =
            "class Board { static { class L { void f() { class K { void m() { } } } } } }\n";
        for source in [diamond, constant, around, local_above] {
            let rows = nested_rows(source);
            let last = rows.last().expect("a nested entry");
            assert!(last.1.contains('.'), "{rows:?}");
            assert_eq!(last.3, None, "{rows:?}");
        }
    }

    // CR-32: a member class inside a local class or an anonymous class adds `$Name` to the binary name, so
    // two methods of one bare name in the two classes get two different keys.
    #[test]
    fn cr_32_a_member_class_in_a_local_class_adds_its_name_to_the_binary_name() {
        let source = "package demo.pkg;\nclass Board { void f() { class L { void hit() { } class M { void hit() { } } } new Object() { class N { void hit() { } } }; } }\n";
        let classes: Vec<(String, Option<String>)> = nested_rows(source)
            .into_iter()
            .skip(1)
            .map(|(_, name, _, class)| (name, class))
            .collect();
        let expect = |name: &str, class: &str| (name.to_string(), Some(class.to_string()));
        assert_eq!(
            classes,
            vec![
                expect("f.L.hit", "demo.pkg.Board$1L"),
                expect("f.L.M.hit", "demo.pkg.Board$1L$M"),
                expect("f.<anon>.N.hit", "demo.pkg.Board$1$N"),
            ]
        );
    }

    // CR-32: only an anonymous class body with a diamond makes the numbers uncertain. A creation with a
    // diamond and no class body does not.
    #[test]
    fn cr_32_a_diamond_with_no_class_body_keeps_the_jacoco_class() {
        let source = "package demo.pkg;\nclass Board { void f() { Object o = new java.util.ArrayList<>(); class L { void m() { } } } }\n";
        let rows = nested_rows(source);
        assert_eq!(rows[1].3.as_deref(), Some("demo.pkg.Board$1L"));
    }

    // CR-32: an anonymous class with explicit type arguments keeps the binary name.
    #[test]
    fn cr_32_explicit_type_arguments_keep_the_jacoco_class() {
        let source = "package demo.pkg;\nclass Board { void f() { new java.util.ArrayList<String>() { void g() { } }; } }\n";
        let rows = nested_rows(source);
        assert_eq!(rows[1].3.as_deref(), Some("demo.pkg.Board$1"));
    }

    // CR-32: a method in an anonymous class in a lambda in a method is an entry. A method in a lambda in a
    // field has no method around it, so it is not an entry.
    #[test]
    fn cr_32_a_lambda_makes_no_name_and_a_lambda_in_a_field_makes_no_entry() {
        let source = "class Board {\n  Object field = (Runnable) () -> new Object() { void v() { } };\n  void f() { Runnable r = () -> new Object() { void g() { if (true) { } } }; }\n}\n";
        let names: Vec<String> = nested_rows(source).into_iter().map(|r| r.1).collect();
        assert_eq!(names, ["f", "f.<anon>.g"]);
    }

    // CR-32: a method that no type encloses has no namespace, so it makes no entry. Constructors and
    // abstract methods are still not entries, and a body of a constructor holds nested entries.
    #[test]
    fn cr_32_a_method_in_a_static_initializer_keeps_its_old_entry() {
        let source = "class Board { static { new Object() { void v() { } }; } }\n";
        let names: Vec<String> = nested_rows(source).into_iter().map(|r| r.1).collect();
        assert_eq!(names, ["v"]);
    }
}
