// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// Ports src/dryer/extract.py: picks the forms each language compares and turns them into entries.

use tree_sitter::Node;

use crate::astnorm;
use crate::clojure;
use crate::model::{Entry, Language};
use crate::shape::{self, Interner};
use crate::treesitter::{self, child_of_type, descendants, end_line, node_text, start_line};

// DR-17: the nodes that bind a function value to a name. The TypeScript grammar calls a class field
// `public_field_definition`, and the JavaScript grammar calls it `field_definition`.
const DEFINITION_PARENTS: &[&str] = &[
    "variable_declarator",
    "public_field_definition",
    "field_definition",
];
// DR-15: the attributes that mark Rust test code, written without white space.
const CFG_TEST: &str = "#[cfg(test)]";
const TEST_ATTRIBUTE: &str = "#[test]";
// DR-17: a Go function literal that a name binds is a form only inside one of these.
const GO_FUNCTIONS: &[&str] = &["function_declaration", "method_declaration"];
// DR-20 (D12): a C# body is a block or an arrow expression clause.
const CSHARP_BODIES: &[&str] = &["block", "arrow_expression_clause"];

// DR-14: JavaScript files (JSX included) are parsed with the JavaScript grammar, which accepts JSX.
fn typescript_grammar(path: &str) -> &'static str {
    if path.ends_with(".tsx") {
        "tsx"
    } else if [".js", ".jsx", ".mjs", ".cjs"]
        .iter()
        .any(|ext| path.ends_with(ext))
    {
        "javascript"
    } else {
        "typescript"
    }
}

fn grammar_for(language: Language, path: &str) -> &'static str {
    match language {
        Language::Java => "java",
        Language::Go => "go",
        Language::Python => "python",
        Language::Rust => "rust",
        Language::TypeScript => typescript_grammar(path),
        Language::CSharp => "csharp",
        Language::Blood => "blood",
        // Clojure is read by clojure::read_source and never reaches the tree-sitter path.
        Language::Clojure => "clojure",
    }
}

fn has(node: Node, types: &[&str]) -> bool {
    child_of_type(node, types).is_some()
}

fn inside(node: Node, types: &[&str]) -> bool {
    let mut current = node.parent();
    while let Some(ancestor) = current {
        if types.contains(&ancestor.kind()) {
            return true;
        }
        current = ancestor.parent();
    }
    false
}

/// DR-15: a comment is not an item, so it does not end the run of attributes of an item.
fn is_comment(node: Node) -> bool {
    matches!(node.kind(), "line_comment" | "block_comment")
}

/// DR-15: true when an `attribute_item` right before `node` reads `wanted`, ignoring white space.
/// Comments between the attribute and the item are skipped.
fn has_attribute(data: &[u8], node: Node, wanted: &str) -> bool {
    let mut sibling = node.prev_sibling();
    while let Some(attribute) = sibling {
        if is_comment(attribute) {
            sibling = attribute.prev_sibling();
            continue;
        }
        if attribute.kind() != "attribute_item" {
            return false;
        }
        if data[attribute.byte_range()]
            .iter()
            .filter(|byte| !byte.is_ascii_whitespace())
            .eq(wanted.as_bytes())
        {
            return true;
        }
        sibling = attribute.prev_sibling();
    }
    false
}

fn is_tests_module(data: &[u8], node: Node) -> bool {
    node.kind() == "mod_item"
        && (child_of_type(node, &["identifier"])
            .is_some_and(|ident| node_text(data, ident) == "tests")
            || has_attribute(data, node, CFG_TEST))
}

fn has_test_attribute(data: &[u8], node: Node) -> bool {
    has_attribute(data, node, TEST_ATTRIBUTE) || has_attribute(data, node, CFG_TEST)
}

/// DR-15, DR-17: a test module, or a function that has a test attribute, makes all code in it test code.
fn is_test_scope(data: &[u8], node: Node) -> bool {
    is_tests_module(data, node)
        || (node.kind() == "function_item" && has_test_attribute(data, node))
}

fn rust_in_tests(data: &[u8], node: Node) -> bool {
    let mut current = node.parent();
    while let Some(ancestor) = current {
        if is_test_scope(data, ancestor) {
            return true;
        }
        current = ancestor.parent();
    }
    false
}

/// DR-17: every method with a body is a form, at any depth. A method of a local or anonymous class
/// is one. A constructor and a lambda are not.
fn java_nodes(root: Node) -> Vec<Node> {
    descendants(root)
        .into_iter()
        .filter(|node| node.kind() == "method_declaration" && has(*node, &["block"]))
        .collect()
}

/// DR-17: the named children of a list node, without comments. A comment between two items does not
/// move an item to another position.
fn go_items(list: Node) -> Vec<Node> {
    let mut cursor = list.walk();
    list.named_children(&mut cursor)
        .filter(|item| item.kind() != "comment")
        .collect()
}

/// DR-17: the names and the values of a Go declaration. A short declaration lists them in `left` and
/// `right`. A `var` spec has one `name` field for each name and lists the values in `value`.
fn go_names_and_values(node: Node) -> Option<(Vec<Node>, Vec<Node>)> {
    match node.kind() {
        "short_var_declaration" => Some((
            go_items(node.child_by_field_name("left")?),
            go_items(node.child_by_field_name("right")?),
        )),
        "var_spec" => {
            let mut cursor = node.walk();
            let names = node.children_by_field_name("name", &mut cursor).collect();
            Some((names, go_items(node.child_by_field_name("value")?)))
        }
        _ => None,
    }
}

/// DR-17 (CR-33): the forms of a Go declaration inside a function or a method. Each function literal
/// that gets a name other than `_` is a form. A declaration of one name is the form itself, so it
/// starts at the name. In a declaration of several names, the form is the literal.
fn go_declaration_forms<'a>(data: &[u8], node: Node<'a>) -> Vec<Node<'a>> {
    let Some((names, values)) = go_names_and_values(node) else {
        return Vec::new();
    };
    if !inside(node, GO_FUNCTIONS) {
        return Vec::new();
    }
    let single = names.len() == 1;
    names
        .iter()
        .zip(&values)
        .filter(|(name, value)| value.kind() == "func_literal" && node_text(data, **name) != "_")
        .map(|(_, value)| if single { node } else { *value })
        .collect()
}

fn go_forms<'a>(data: &[u8], node: Node<'a>) -> Vec<Node<'a>> {
    match node.kind() {
        "function_declaration" | "method_declaration" if has(node, &["block"]) => vec![node],
        _ => go_declaration_forms(data, node),
    }
}

fn go_nodes<'a>(data: &[u8], root: Node<'a>) -> Vec<Node<'a>> {
    descendants(root)
        .into_iter()
        .flat_map(|node| go_forms(data, node))
        .collect()
}

/// DR-17: every function definition is a form, at any depth. A lambda is not a definition.
fn python_nodes(root: Node) -> Vec<Node> {
    descendants(root)
        .into_iter()
        .filter(|node| node.kind() == "function_definition")
        .collect()
}

/// DR-17: a function, generator, or method with a body, or the declaration that binds an arrow
/// function, a function expression, or a generator expression to a name. The form can sit at any
/// depth. A callback or another unnamed function stays inside its function.
fn typescript_form(node: Node) -> Option<Node> {
    match node.kind() {
        "function_declaration" | "generator_function_declaration" | "method_definition" => {
            has(node, &["statement_block"]).then_some(node)
        }
        "arrow_function" | "function_expression" | "generator_function" => node
            .parent()
            .filter(|parent| DEFINITION_PARENTS.contains(&parent.kind())),
        _ => None,
    }
}

fn typescript_nodes(root: Node) -> Vec<Node> {
    forms_where(root, typescript_form)
}

/// DR-20 (D2, D12, DR-17): a C# declaration with a body is a form. The expression-bodied
/// property and indexer are forms too, and the form is the whole declaration, so its range
/// starts at the line of the declaration. A lambda or anonymous method that a
/// `variable_declarator` binds gives that declarator as the form. A callback stays inside.
fn csharp_form(node: Node) -> Option<Node> {
    let body = node.child_by_field_name("body");
    let has_body = body.is_some_and(|child| CSHARP_BODIES.contains(&child.kind()));
    match node.kind() {
        "method_declaration"
        | "constructor_declaration"
        | "destructor_declaration"
        | "operator_declaration"
        | "conversion_operator_declaration"
        | "accessor_declaration"
        | "local_function_statement" => has_body.then_some(node),
        "property_declaration" | "indexer_declaration" => node
            .child_by_field_name("value")
            .is_some_and(|value| value.kind() == "arrow_expression_clause")
            .then_some(node),
        "lambda_expression" | "anonymous_method_expression" => node
            .parent()
            .filter(|parent| parent.kind() == "variable_declarator"),
        _ => None,
    }
}

fn csharp_nodes(root: Node) -> Vec<Node> {
    forms_where(root, csharp_form)
}

/// The forms of `root` that `form` picks, at any depth.
fn forms_where(root: Node, form: fn(Node) -> Option<Node>) -> Vec<Node> {
    descendants(root).into_iter().filter_map(form).collect()
}

/// DR-15, DR-17: a function is test code when it has a test attribute, or sits in a test module or
/// in a function that is test code.
fn rust_is_test_code(data: &[u8], node: Node) -> bool {
    has_test_attribute(data, node) || rust_in_tests(data, node)
}

/// DR-17: every `fn` item with a body is a form, at any depth, unless it is test code.
fn rust_node_kept(data: &[u8], node: Node) -> bool {
    node.kind() == "function_item" && has(node, &["block"]) && !rust_is_test_code(data, node)
}

fn rust_nodes<'a>(data: &[u8], root: Node<'a>) -> Vec<Node<'a>> {
    descendants(root)
        .into_iter()
        .filter(|node| rust_node_kept(data, *node))
        .collect()
}

/// DR-21: every Blood `fn_item` with a body is a form at any depth, except inside a test item.
fn blood_form(node: Node) -> Option<Node> {
    let has_body = node.child_by_field_name("body").is_some();
    (node.kind() == "fn_item" && has_body && !inside(node, &["test_item"])).then_some(node)
}

fn blood_nodes(root: Node) -> Vec<Node> {
    forms_where(root, blood_form)
}

fn pick_nodes<'a>(language: Language, data: &[u8], root: Node<'a>) -> Vec<Node<'a>> {
    match language {
        Language::Java => java_nodes(root),
        Language::Go => go_nodes(data, root),
        Language::Python => python_nodes(root),
        Language::TypeScript => typescript_nodes(root),
        Language::Rust => rust_nodes(data, root),
        Language::CSharp => csharp_nodes(root),
        Language::Blood => blood_nodes(root),
        Language::Clojure => Vec::new(),
    }
}

fn tree_entry(
    language: Language,
    data: &[u8],
    node: Node,
    file: &str,
    interner: &mut Interner,
) -> Option<Entry> {
    let normalized = astnorm::normalize(node, data)?;
    Some(Entry {
        language,
        file: file.to_string(),
        start_line: start_line(node),
        end_line: end_line(node),
        nodes: shape::node_count(&normalized),
        fingerprints: shape::fingerprints(&normalized, interner),
    })
}

fn tree_entries(
    language: Language,
    path: &str,
    source: &str,
    file: &str,
    interner: &mut Interner,
) -> Vec<Entry> {
    let data = source.as_bytes();
    let tree = treesitter::parse(grammar_for(language, path), data);
    let mut entries = Vec::new();
    for node in pick_nodes(language, data, tree.root_node()) {
        entries.extend(tree_entry(language, data, node, file, interner));
    }
    entries
}

fn clojure_entry(form: &clojure::Form, file: &str, interner: &mut Interner) -> Entry {
    let normalized = clojure::normalize(form);
    Entry {
        language: Language::Clojure,
        file: file.to_string(),
        start_line: form.line(),
        end_line: clojure::max_line(form),
        nodes: shape::node_count(&normalized),
        fingerprints: shape::fingerprints(&normalized, interner),
    }
}

fn clojure_entries(
    source: &str,
    file: &str,
    interner: &mut Interner,
) -> (Vec<Entry>, Option<String>) {
    let (forms, warning) = clojure::read_source(source);
    let mut entries = Vec::new();
    for form in forms.iter().filter(|form| clojure::is_candidate_form(form)) {
        entries.push(clojure_entry(form, file, interner));
        for nested in clojure::nested_functions(form) {
            entries.push(clojure_entry(&nested, file, interner));
        }
    }
    (entries, warning)
}

pub fn entries_in_source(
    language: Language,
    source: &str,
    path: &str,
    file: &str,
    interner: &mut Interner,
) -> (Vec<Entry>, Option<String>) {
    match language {
        Language::Clojure => clojure_entries(source, file, interner),
        _ => (tree_entries(language, path, source, file, interner), None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans(language: Language, path: &str, source: &str) -> Vec<(usize, usize)> {
        let mut interner = Interner::new();
        let (entries, warning) = entries_in_source(language, source, path, path, &mut interner);
        assert_eq!(warning, None);
        entries
            .iter()
            .map(|entry| (entry.start_line, entry.end_line))
            .collect()
    }

    // DR-11: Clojure candidates are every top-level form except ns.
    #[test]
    fn dr11_clojure_compares_every_top_level_form_except_ns() {
        let source = r#"(ns demo)
(defn alpha [x]
  #?(:cljs (inc x) :clj (dec x)))
(println "hi")
"#;
        assert_eq!(
            spans(Language::Clojure, "a.clj", source),
            vec![(2, 3), (4, 4)]
        );
    }

    // DR-11: reader-conditional branches other than :clj are dropped from the structure.
    #[test]
    fn dr11_clojure_drops_reader_conditional_branches_other_than_clj() {
        let mut interner = Interner::new();
        let conditional = "(defn alpha [x]\n  #?(:cljs (inc x) :clj (dec x)))\n";
        let plain = "(defn alpha [x]\n  (dec x))\n";
        let (with_conditional, warning) = entries_in_source(
            Language::Clojure,
            conditional,
            "a.cljc",
            "a.cljc",
            &mut interner,
        );
        let (without, _) =
            entries_in_source(Language::Clojure, plain, "a.cljc", "a.cljc", &mut interner);
        assert_eq!(warning, None);
        assert_eq!(with_conditional[0].nodes, without[0].nodes);
        assert_eq!(with_conditional[0].fingerprints, without[0].fingerprints);
    }

    // DR-17: a letfn binding, a named fn, and a nested defn inside a defn are their own candidates.
    #[test]
    fn dr17_clojure_named_functions_inside_a_defn_are_candidates() {
        let source = r#"(defn alpha [xs]
  (letfn [(twice [x] (* 2 x))
          (thrice [x] (* 3 x))]
    (map twice xs)))
(defn beta [xs]
  (let [f (fn helper [x] (inc x))
        g (fn [x] (dec x))
        h #(inc %)]
    (map f xs)))
(defn gamma [xs]
  (defn- inner [y] (inc y))
  (inner xs))
(println "hi")
"#;
        assert_eq!(
            spans(Language::Clojure, "a.clj", source),
            vec![
                (1, 4),
                (2, 2),
                (3, 3),
                (5, 9),
                (6, 6),
                (10, 12),
                (11, 11),
                (13, 13)
            ]
        );
    }

    // DR-17: a named function inside a named function is a candidate too. An anonymous fn,
    // a #() form, and a named fn outside a defn are not.
    #[test]
    fn dr17_clojure_only_named_functions_inside_a_defn_count() {
        let source = r#"(defn outer [xs]
  (letfn [(mid [x]
            (fn low [y] (inc y)))]
    (map #(inc %) (map (fn [z] z) xs))))
(def top (fn named [x] x))
(defn- plain [xs]
  (map inc xs))
"#;
        assert_eq!(
            spans(Language::Clojure, "a.clj", source),
            vec![(1, 4), (2, 3), (3, 3), (5, 5), (6, 7)]
        );
    }

    // DR-17 (CR-34): a hidden form holds no candidate. A quote before a form hides the form, a list, a
    // vector, a map, or a set, with or without white space, a comment, or a discard between them. A
    // `(quote ...)` list, a `(comment ...)` list, and a `#_` form are hidden too.
    #[test]
    fn dr17_clojure_each_hidden_form_holds_no_candidate() {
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
            let found = spans(Language::Clojure, "a.clj", &source);
            assert_eq!(found.len(), 1, "{text}: {found:?}");
        }
    }

    // DR-17 (CR-34): a form next to a hidden form, a quoted atom or string, and a name with a `'` in it
    // do not hide anything. Only the next form after the quote is hidden.
    #[test]
    fn dr17_clojure_only_the_form_after_the_quote_is_hidden() {
        let shown = [
            "(fn inner [] 1)",
            "[(fn inner [] 1)]",
            "'a (fn inner [] 1)",
            "'\"text\" (fn inner [] 1)",
            "'\\a (fn inner [] 1)",
            "(inc' 1) (fn inner [] 1)",
            "(quote a) (fn inner [] 1)",
            "(comment 1) (fn inner [] 1)",
            "(commented (fn inner [] 1))",
            "(quoted (fn inner [] 1))",
            "#_x (fn inner [] 1)",
        ];
        for text in shown {
            let source = format!("(defn outer [] {text})\n");
            let found = spans(Language::Clojure, "a.clj", &source);
            assert_eq!(found.len(), 2, "{text}: {found:?}");
        }
    }

    // DR-17 (CR-34, DR-8): the reader of dryer ends a symbol at a quote, as the original does. A quote
    // inside a symbol, as in `inc'`, therefore counts as a quote and hides the form after it. This is the
    // one place where dryer does not follow CR-34.
    #[test]
    fn dr17_clojure_a_quote_inside_a_symbol_still_hides_the_next_form() {
        let source = "(defn outer [] (inc' (fn inner [] 1)))\n";
        assert_eq!(spans(Language::Clojure, "a.clj", source).len(), 1);
    }

    // DR-11, DR-17: Java candidates are methods with a body, at any depth. Abstract methods,
    // constructors, and lambdas are not candidates. A method of an anonymous class inside a
    // method is its own candidate.
    #[test]
    fn dr11_dr17_java_compares_methods_with_a_body_and_those_of_inner_classes() {
        let source = r#"abstract class Left {
  abstract int declared(int[] xs);
  Left() { }
  int alpha(int[] xs) {
    Runnable r = new Runnable() {
      public void run() { }
    };
    Runnable l = () -> { };
    return xs.length;
  }
  int beta(int[] ys) {
    return ys.length;
  }
}
"#;
        assert_eq!(
            spans(Language::Java, "a.java", source),
            vec![(4, 10), (6, 6), (11, 13)]
        );
    }

    // DR-17: a method of a local class, and a method of a class inside that method, are candidates.
    #[test]
    fn dr17_java_a_method_of_a_local_class_is_its_own_candidate() {
        let source = r#"class Outer {
  int alpha(int[] xs) {
    class Local {
      int count(int[] ys) {
        Object o = new Object() {
          public String toString() { return "x"; }
        };
        return ys.length;
      }
    }
    return new Local().count(xs);
  }
}
"#;
        assert_eq!(
            spans(Language::Java, "a.java", source),
            vec![(2, 12), (4, 9), (6, 6)]
        );
    }

    // DR-11, DR-17: Go candidates are functions and methods with a body. A function literal
    // that a short variable declaration binds to a name is its own candidate.
    #[test]
    fn dr11_dr17_go_compares_functions_methods_and_named_function_literals() {
        let source = r#"package demo

func declared(xs []int)

func alpha(xs []int) int {
    f := func() int { return 1 }
    return f() + len(xs)
}

func (b *Board) beta() int {
    return 2
}
"#;
        assert_eq!(
            spans(Language::Go, "a.go", source),
            vec![(5, 8), (6, 6), (10, 12)]
        );
    }

    // DR-17 (CR-33): a Go function literal is a candidate only when a name binds it inside a function
    // or a method. A var declaration binds it too, and so does each literal of a declaration of several
    // names. A goroutine, a callback, a call, an assignment, a blank name, and a package-level
    // variable are not candidates, and neither is a bound literal inside a package-level literal.
    #[test]
    fn dr17_go_only_a_named_function_literal_inside_a_function_is_a_candidate() {
        let source = r#"package demo

var top = func() int {
    inner := func() int { return 9 }
    return inner()
}

func alpha(xs []int) int {
    var g = func() int { return 2 }
    h := func() int { return 3 }()
    var k func() int
    k = func() int { return 4 }
    a, b := func() int { return 5 }, 1
    go func() { println(1) }()
    each(xs, func(x int) { println(x) })
    nest := func() int {
        deep := func() int { return 6 }
        return deep()
    }
    return g() + h + k() + a + b + nest()
}
"#;
        assert_eq!(
            spans(Language::Go, "a.go", source),
            vec![(8, 21), (9, 9), (13, 13), (16, 19), (17, 17)]
        );
    }

    // DR-17: a declaration of one name is the form itself, so its structure holds the name and the
    // `:=`. In a declaration of several names, each form is the literal alone.
    #[test]
    fn dr17_go_one_name_gives_the_declaration_and_several_names_give_the_literals() {
        let node_counts = |source: &str| -> Vec<usize> {
            let mut interner = Interner::new();
            let (entries, _) =
                entries_in_source(Language::Go, source, "a.go", "a.go", &mut interner);
            entries.iter().map(|entry| entry.nodes).collect()
        };
        let one =
            "package demo\n\nfunc alpha() {\n    f := func() int { return 1 }\n    println(f)\n}\n";
        let several = "package demo\n\nfunc alpha() {\n    f, g := func() int { return 1 }, func() int { return 1 }\n    println(f, g)\n}\n";
        let (one, several) = (node_counts(one), node_counts(several));
        assert_eq!((one.len(), several.len()), (2, 3));
        assert!(one[1] > several[1], "{one:?} {several:?}");
        assert_eq!(several[1], several[2]);
    }

    // DR-17 (CR-33): a blank name binds nothing, and a declaration of several names makes one form
    // for each literal. A comment in a list of names or values does not move a literal to another name.
    #[test]
    fn dr17_go_blank_names_and_lists_with_comments() {
        let source = r#"package demo

func alpha() {
    var _ = func() int { return 1 }
    _, e := func() int { return 2 }, func() int { return 3 }
    a, b := func() int { return 4 }, // first
        // second follows
        func() int { return 5 }
    var c, _ = func() int { return 6 },
        /* note */ func() int { return 7 }
    f, // one
        g := 1, func() int { return 8 }
    println(a, b, c, e, f, g)
}
"#;
        assert_eq!(
            spans(Language::Go, "a.go", source),
            vec![(3, 14), (5, 5), (6, 6), (8, 8), (9, 9), (12, 12)]
        );
    }

    // DR-11, DR-17: TypeScript candidates are functions, methods, and arrow functions that a
    // declaration binds to a name. An arrow function that a name binds inside a function is
    // its own candidate. A callback stays inside its function.
    #[test]
    fn dr11_dr17_typescript_compares_functions_methods_and_named_arrows() {
        let source = r#"export function alpha(xs: number[]): number[] {
  return xs;
}
export class Box {
  run(ys: number[]): number[] {
    return ys;
  }
}
export const beta = (zs: number[]): number[] => {
  return zs;
};
xs.map((item: number) => item + 1);
export function outer(ws: number[]): number[] {
  const cb = (vs: number[]) => vs;
  return ws.map(cb).map((u: number) => u);
}
"#;
        assert_eq!(
            spans(Language::TypeScript, "a.ts", source),
            vec![(1, 3), (5, 7), (9, 11), (13, 16), (14, 14)]
        );
    }

    // DR-5, DR-8: a .tsx path selects the tsx grammar, so JSX parses inside a component arrow.
    #[test]
    fn dr5_dr8_tsx_path_selects_the_tsx_grammar() {
        let source =
            "export const View = (xs: number[]) => {\n  return <div>{xs.length}</div>;\n};\n";
        let mut interner = Interner::new();
        let (entries, warning) = entries_in_source(
            Language::TypeScript,
            source,
            "ui/view.tsx",
            "ui/view.tsx",
            &mut interner,
        );
        assert_eq!(warning, None);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].language, Language::TypeScript);
        assert_eq!(entries[0].file, "ui/view.tsx");
        assert_eq!((entries[0].start_line, entries[0].end_line), (1, 3));
    }

    // DR-14: .js, .jsx, .mjs and .cjs paths select the javascript grammar.
    #[test]
    fn dr14_javascript_paths_select_the_javascript_grammar() {
        let source = "export const View = (xs) => {\n  return <div>{xs.length}</div>;\n};\n";
        for path in ["ui/view.js", "ui/view.jsx", "ui/view.mjs", "ui/view.cjs"] {
            let mut interner = Interner::new();
            let (entries, warning) =
                entries_in_source(Language::TypeScript, source, path, path, &mut interner);
            assert_eq!(warning, None, "{path}");
            assert_eq!(entries.len(), 1, "{path}");
            assert_eq!(entries[0].language, Language::TypeScript, "{path}");
            assert_eq!(entries[0].file, path);
            assert_eq!(
                (entries[0].start_line, entries[0].end_line),
                (1, 3),
                "{path}"
            );
        }
    }

    // DR-14: JavaScript functions and class methods are candidates.
    #[test]
    fn dr14_javascript_class_method_and_function_are_candidates() {
        let source = "export function alpha(xs) {\n  return xs;\n}\nexport class Box {\n  run(ys) {\n    return ys;\n  }\n}\n";
        assert_eq!(
            spans(Language::TypeScript, "a.js", source),
            vec![(1, 3), (5, 7)]
        );
    }

    // DR-17: a generator is a function. A generator declaration, an async generator, and a generator
    // expression that a name binds are candidates, at any depth. A generator callback stays inside.
    #[test]
    fn dr17_javascript_generators_are_candidates() {
        let source = r#"function* gen(xs) {
  yield xs;
}
async function* feed(xs) {
  const each = function* () { yield 1; };
  run(function* () { yield 2; });
  yield xs;
}
"#;
        assert_eq!(
            spans(Language::TypeScript, "a.js", source),
            vec![(1, 3), (4, 8), (5, 5)]
        );
    }

    // DR-17: the JavaScript grammar names a class field `field_definition`. A field that binds an
    // arrow function is a candidate, also in a local class. A field that holds no function is not.
    #[test]
    fn dr17_javascript_class_field_with_an_arrow_function_is_a_candidate() {
        let source = r#"class Box {
  size = 3;
  grow = (n) => {
    return n + 1;
  };
  walk = function* () { yield 1; };
}
function outer() {
  class Local {
    step = (n) => n * 2;
  }
  return Local;
}
"#;
        assert_eq!(
            spans(Language::TypeScript, "a.js", source),
            vec![(3, 5), (6, 6), (8, 13), (10, 10)]
        );
    }

    // DR-11, DR-17: Rust candidates are functions and methods with a body, and fn items nested in
    // them; functions in mod tests and closures are excluded.
    #[test]
    fn dr11_dr17_rust_compares_fns_and_methods_with_a_body() {
        let source = r#"struct Board;
impl Board {
    fn alpha(&self, xs: Vec<i32>) -> usize {
        let f = |x: i32| { x + 1 };
        fn helper() -> usize { 1 }
        xs.len() + f(0) as usize + helper()
    }
}
fn beta(xs: Vec<i32>) -> usize {
    xs.len()
}
mod tests {
    fn gamma(xs: Vec<i32>) -> usize {
        xs.len()
    }
}
"#;
        assert_eq!(
            spans(Language::Rust, "a.rs", source),
            vec![(3, 7), (5, 5), (9, 11)]
        );
    }

    // DR-15: a function in a module with the attribute #[cfg(test)] is test code, whatever the module is named.
    #[test]
    fn dr15_function_in_a_cfg_test_module_is_not_compared() {
        let source = "#[cfg(test)]\nmod unit_tests {\n    fn gamma(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\nfn beta(xs: Vec<i32>) -> usize {\n    xs.len()\n}\n";
        assert_eq!(spans(Language::Rust, "a.rs", source), vec![(7, 9)]);
    }

    // DR-15: a function with the attribute #[test] is test code, even in a module that is not a test module.
    #[test]
    fn dr15_function_with_a_test_attribute_is_not_compared() {
        let source = "mod inner {\n    #[test]\n    fn gamma() {\n        assert_eq!(1, 1);\n    }\n    fn delta(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\n";
        assert_eq!(spans(Language::Rust, "a.rs", source), vec![(6, 8)]);
    }

    // DR-15: a function with the attribute #[cfg(test)] is test code, even in a module that is not a test module.
    #[test]
    fn dr15_function_with_a_cfg_test_attribute_is_not_compared() {
        let source = "mod inner {\n    #[cfg(test)]\n    fn helper(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n    fn delta(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\n";
        assert_eq!(spans(Language::Rust, "a.rs", source), vec![(6, 8)]);
    }

    // DR-15: a comment between a test attribute and its item does not hide the attribute.
    #[test]
    fn dr15_comment_between_a_test_attribute_and_its_item_keeps_the_item_out() {
        let source = "#[cfg(test)]\n// unit tests\nmod unit_tests {\n    fn gamma(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\nmod inner {\n    #[cfg(test)]\n    // why this is test code\n    fn helper(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n    fn delta(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\n";
        assert_eq!(spans(Language::Rust, "a.rs", source), vec![(14, 16)]);
    }

    // DR-15: a block comment between a test attribute and its item does not hide the attribute.
    #[test]
    fn dr15_block_comment_between_a_test_attribute_and_its_item_keeps_the_item_out() {
        let source = "#[cfg(test)]\n/* unit tests */\nmod unit_tests {\n    fn gamma(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\nmod inner {\n    #[cfg(test)]\n    /* why this is test code */\n    fn helper(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n    fn delta(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\n";
        assert_eq!(spans(Language::Rust, "a.rs", source), vec![(14, 16)]);
    }

    // DR-15: code that only looks like test code stays production code: cfg(not(test)),
    // cfg(all(test, ..)), and tokio::test are not matched.
    #[test]
    fn dr15_cfg_not_test_and_other_test_attributes_stay_compared() {
        let source = "#[cfg(not(test))]\nmod real {\n    fn alpha(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\n#[cfg(all(test, unix))]\nmod mixed {\n    fn beta(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\n#[tokio::test]\nasync fn gamma(xs: Vec<i32>) -> usize {\n    xs.len()\n}\n#[cfg(not(test))]\nfn delta(xs: Vec<i32>) -> usize {\n    xs.len()\n}\n";
        assert_eq!(
            spans(Language::Rust, "a.rs", source),
            vec![(3, 5), (9, 11), (14, 16), (18, 20)]
        );
    }

    // DR-15: a module named tests is still test code without an attribute, a test attribute
    // does not reach the next item, and a plain function beside them is compared.
    #[test]
    fn dr15_mod_tests_stays_skipped_and_a_test_attribute_does_not_reach_the_next_item() {
        let source = "mod tests {\n    fn alpha(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\n#[cfg(test)]\nfn helper(xs: Vec<i32>) -> usize {\n    xs.len()\n}\nfn beta(xs: Vec<i32>) -> usize {\n    xs.len()\n}\n";
        assert_eq!(spans(Language::Rust, "a.rs", source), vec![(10, 12)]);
    }

    // DR-11, DR-17: Python candidates are functions and methods. A function inside a function is
    // its own candidate, at any depth. A lambda is not.
    #[test]
    fn dr11_dr17_python_compares_functions_methods_and_nested_functions() {
        let source = r#"def alpha(xs):
    def inner(ys):
        def deepest(zs):
            return zs
        return deepest(ys)
    f = lambda ws: ws
    return inner(xs)
class Board:
    def beta(self, xs):
        return xs
def outer(xs):
    class Panel:
        def gamma(self, ys):
            return ys
    return Panel
"#;
        assert_eq!(
            spans(Language::Python, "a.py", source),
            vec![(1, 7), (2, 5), (3, 4), (9, 10), (11, 15), (13, 14)]
        );
    }

    // DR-11: a method of a class inside a function is kept.
    #[test]
    fn dr11_python_keeps_a_method_of_a_class_inside_a_function() {
        let source = "def outer(xs):\n    class Panel:\n        def gamma(self, ys):\n            return ys\n    return Panel\n";
        assert_eq!(
            spans(Language::Python, "a.py", source),
            vec![(1, 5), (3, 4)]
        );
    }

    // DR-11: a Rust function in a module not named tests is a candidate.
    #[test]
    fn dr11_rust_function_in_a_module_not_named_tests_is_compared() {
        let source =
            "mod inner {\n    fn gamma(xs: Vec<i32>) -> usize {\n        xs.len()\n    }\n}\n";
        assert_eq!(spans(Language::Rust, "a.rs", source), vec![(2, 4)]);
    }

    // DR-17: a TypeScript function declared inside a function is its own candidate.
    #[test]
    fn dr17_typescript_function_declared_inside_a_function_is_compared() {
        let source = "export function outer(xs: number[]): number[] {\n  function inner(ys: number[]): number[] {\n    return ys;\n  }\n  return inner(xs);\n}\n";
        assert_eq!(
            spans(Language::TypeScript, "a.ts", source),
            vec![(1, 6), (2, 4)]
        );
    }

    // DR-17: JavaScript is the same. A function expression that a name binds, a method of a
    // class inside a function, and a function declared two levels deep are candidates. A
    // callback, a function expression that a call takes, and a property value are not.
    #[test]
    fn dr17_javascript_named_functions_inside_a_function_are_candidates() {
        let source = r#"function outer(xs) {
  const named = function (ys) {
    return ys;
  };
  class Panel {
    show(zs) {
      return zs;
    }
  }
  function mid(ws) {
    function low(vs) {
      return vs;
    }
    return low(ws);
  }
  xs.forEach(function (item) {
    return item;
  });
  const wrapped = wrap((us) => us);
  const bag = { run: (ts) => ts };
  return [named, Panel, mid, wrapped, bag];
}
"#;
        assert_eq!(
            spans(Language::TypeScript, "a.js", source),
            vec![(1, 22), (2, 4), (6, 8), (10, 15), (11, 13)]
        );
    }

    // DR-17: a Rust fn item inside a function or a method is its own candidate, at any depth.
    // A closure is not.
    #[test]
    fn dr17_rust_a_fn_item_inside_a_function_is_its_own_candidate() {
        let source = r#"struct Board;
impl Board {
    fn run(&self) -> usize {
        fn helper() -> usize {
            fn deeper() -> usize {
                2
            }
            deeper()
        }
        let f = |x: usize| x + 1;
        helper() + f(0)
    }
}
fn outer() -> usize {
    fn inner() -> usize {
        1
    }
    inner()
}
"#;
        assert_eq!(
            spans(Language::Rust, "a.rs", source),
            vec![(3, 12), (4, 9), (5, 7), (14, 19), (15, 17)]
        );
    }

    // DR-17, DR-15: a fn item inside test code is test code. This holds inside a function that
    // has a test attribute and inside a test module.
    #[test]
    fn dr17_dr15_rust_a_fn_item_inside_test_code_is_not_compared() {
        let source = r#"#[test]
fn checks() {
    fn helper() -> usize {
        1
    }
    helper();
}
#[cfg(test)]
mod unit_tests {
    fn setup() {
        fn inner() {
            ()
        }
        inner();
    }
}
fn plain() {
    fn inner() {
        ()
    }
    inner();
}
"#;
        assert_eq!(
            spans(Language::Rust, "a.rs", source),
            vec![(17, 22), (18, 20)]
        );
    }

    // DR-8: the end line of a function is its last occupied row.
    #[test]
    fn dr8_python_end_line_uses_the_last_occupied_row() {
        assert_eq!(
            spans(Language::Python, "a.py", "def alpha(xs):\n    return xs\n"),
            vec![(1, 2)]
        );
    }

    // DR-20 (D2): a C# method with a block is a form. An abstract method with `;` is not.
    #[test]
    fn dr20_csharp_methods_are_forms() {
        let source = "class Board {\n    int Count() {\n        return 0;\n    }\n    abstract int Missing();\n}\n";
        assert_eq!(spans(Language::CSharp, "a.cs", source), vec![(2, 4)]);
    }

    // DR-20 (D2, D12): an expression-bodied method, property, and indexer are forms. The form
    // of a property or an indexer is the whole declaration, so a body on a later line keeps
    // the start line of the declaration.
    #[test]
    fn dr20_csharp_expression_bodied_method_is_a_form() {
        let source = "class Board {\n    int Twice(int x) => x * 2;\n    int Size =>\n        3;\n    int this[int i] =>\n        i;\n}\n";
        assert_eq!(
            spans(Language::CSharp, "a.cs", source),
            vec![(2, 2), (3, 4), (5, 6)]
        );
    }

    // DR-20 (D2): a constructor and a finalizer with a body are forms.
    #[test]
    fn dr20_csharp_constructor_is_a_form() {
        let source = "class Board {\n    Board(int n) {\n        size = n;\n    }\n    ~Board() {\n        Clean();\n    }\n}\n";
        assert_eq!(
            spans(Language::CSharp, "a.cs", source),
            vec![(2, 4), (5, 7)]
        );
    }

    // DR-20 (D2): each accessor with a block or an arrow expression is a form.
    #[test]
    fn dr20_csharp_accessor_is_a_form() {
        let source = "class Board {\n    int Size {\n        get { return size; }\n        set { size = value; }\n    }\n    int Doubled {\n        get => size * 2;\n    }\n}\n";
        assert_eq!(
            spans(Language::CSharp, "a.cs", source),
            vec![(3, 3), (4, 4), (7, 7)]
        );
    }

    // DR-20 (D2): an operator and a conversion operator with a body are forms.
    #[test]
    fn dr20_csharp_operator_is_a_form() {
        let source = "class Board {\n    public static Board operator +(Board a, Board b) {\n        return a;\n    }\n    public static implicit operator int(Board a) {\n        return 0;\n    }\n}\n";
        assert_eq!(
            spans(Language::CSharp, "a.cs", source),
            vec![(2, 4), (5, 7)]
        );
    }

    // DR-20 (D2, DR-17): a local function with a body is a form at any depth.
    #[test]
    fn dr20_csharp_local_function_is_a_form() {
        let source = "class Board {\n    int Run(int x) {\n        int Outer(int y) {\n            return y + x;\n        }\n        return Outer(x);\n    }\n}\n";
        assert_eq!(
            spans(Language::CSharp, "a.cs", source),
            vec![(2, 7), (3, 5)]
        );
    }

    // DR-20 (D2, DR-17): fix nested-csharp-function-own-form. A lambda or an anonymous method
    // that a declarator binds gives that declarator as the form. A local and a field declarator
    // both bind one.
    #[test]
    fn dr20_csharp_bound_lambda_is_a_form() {
        let local = "class Board {\n    void Run() {\n        Func<int, int> step = (int x) => {\n            return x + 1;\n        };\n        Func<int, int> make = delegate (int y) {\n            return y + 2;\n        };\n    }\n}\n";
        assert_eq!(
            spans(Language::CSharp, "a.cs", local),
            vec![(2, 9), (3, 5), (6, 8)]
        );
        let field = "class Board {\n    Func<int, int> step = (int x) => {\n        return x + 1;\n    };\n}\n";
        assert_eq!(spans(Language::CSharp, "a.cs", field), vec![(2, 4)]);
    }

    // DR-20 (DR-17): a callback stays inside its method, so the method is its only form.
    #[test]
    fn dr20_csharp_callback_stays_inside() {
        let source = "class Board {\n    int Run(int[] xs) {\n        return xs.Select(x => x + 1).Count();\n    }\n}\n";
        assert_eq!(spans(Language::CSharp, "a.cs", source), vec![(2, 4)]);
    }

    // DR-21: every Blood fn item with a body is a form, including a method at any depth.
    #[test]
    fn dr21_blood_functions_and_methods_with_a_body_are_forms() {
        let source = r#"pub fn Line.total(l: Line) -> u64 {
    l.qty * 3
}
fn alpha(xs: List<u64>) -> u64 {
    let f = |x: u64| x + 1
    f(1)
}
fn declared(xs: List<u64>) -> u64;
"#;
        assert_eq!(
            spans(Language::Blood, "a.blood", source),
            vec![(1, 3), (4, 7)]
        );
        let nested = r#"impl Show for Board {
    fn render(b: Board) -> u64 {
        b.qty
    }
}
"#;
        assert_eq!(spans(Language::Blood, "a.blood", nested), vec![(2, 4)]);
    }

    // DR-21: a Blood test block is not a form, and a fn inside one is not a form.
    #[test]
    fn dr21_blood_test_blocks_are_not_forms() {
        let closure = "test \"checks\" {\n    let f = |x: u64| x\n    f(1)\n}\n";
        assert_eq!(spans(Language::Blood, "a.blood", closure), vec![]);
        let nested = "test \"checks\" {\n    fn inner(x: u64) -> u64 { x }\n}\n";
        assert_eq!(spans(Language::Blood, "a.blood", nested), vec![]);
    }

    // DR-20 (D17, EVIDENCE §27, §34): each `#if`, `#elif`, and `#else` branch holds real
    // code, so one local function in each branch gives three forms.
    #[test]
    fn dr20_csharp_preprocessor_branches_all_hold_forms() {
        let source = "class Board {\n    int Run(int x) {\n#if A\n        int Choose(int y) {\n            return y + 1;\n        }\n#elif B\n        int Choose(int y) {\n            return y + 2;\n        }\n#else\n        int Choose(int y) {\n            return y + 3;\n        }\n#endif\n        return Choose(x);\n    }\n}\n";
        assert_eq!(
            spans(Language::CSharp, "a.cs", source),
            vec![(2, 17), (4, 6), (8, 10), (12, 14)]
        );
    }
}
