// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-42 (AC-40): the C# row of the TypeScript mutation rules. The tests fail on the port before
//! the C# rules exist, because a C# file then gives the sites of the common row only.

mod common;

use common::{project, run, write};
use mutator::engine::scan_file;
use mutator::model::{Language, LineSet, RawSite};
use mutator::sites::{apply_site, discover_raw};
use mutator::ts;

const PATH: &str = "src/Demo/Board.cs";

fn sites(source: &str) -> Vec<RawSite> {
    discover_raw(source, Language::CSharp, PATH)
}

fn has(found: &[RawSite], original: &str, mutant: &str) -> bool {
    found
        .iter()
        .any(|site| site.original == original && site.mutant == mutant)
}

fn pairs(found: &[RawSite]) -> Vec<(String, String)> {
    found
        .iter()
        .map(|site| (site.original.clone(), site.mutant.clone()))
        .collect()
}

fn apply_one(source: &str, original: &str, mutant: &str) -> String {
    sites(source)
        .iter()
        .find(|site| site.original == original && site.mutant == mutant)
        .map_or_else(
            || source.to_owned(),
            |site| apply_site(source, site.start, site.end, &site.mutant),
        )
}

/// Every node of a C# source, as its kind and its text, in pre-order.
fn shapes(source: &str) -> Vec<(String, String)> {
    let tree = ts::parse(source, "csharp").expect("C# parse");
    ts::descendants(tree.root_node())
        .iter()
        .map(|node| {
            (
                node.kind().to_string(),
                node.utf8_text(source.as_bytes()).unwrap_or("").to_string(),
            )
        })
        .collect()
}

fn has_shape(found: &[(String, String)], kind: &str, text: &str) -> bool {
    found
        .iter()
        .any(|(node_kind, node_text)| node_kind == kind && node_text == text)
}

fn first_shape<'a>(found: &'a [(String, String)], kind: &str, text: &str) -> &'a str {
    found
        .iter()
        .find(|(node_kind, node_text)| node_kind == kind && node_text == text)
        .map_or_else(
            || panic!("no {kind} with text {text:?}: {found:?}"),
            |(_, node_text)| node_text.as_str(),
        )
}

// AC-40 (MU-42, EVIDENCE §9, §10, §33): the grammar gives the shapes that the rules read. A
// grammar change that moves a shape breaks a rule, and this test names the shape.
#[test]
fn mu_42_csharp_node_kinds_match_the_rules() {
    let source = concat!(
        "class C\n{\n",
        "    object Field(object o, string a, int[] i, bool x, int? n, bool c)\n    {\n",
        "        var b = a?.Length;\n",
        "        var d = a?[0];\n",
        "        var e = a ?? \"x\";\n",
        "        a ??= \"y\";\n",
        "        x = o is null;\n",
        "        x = o is not null;\n",
        "        x = x is > 0 and < 9;\n",
        "        x = x is 1 or 2;\n",
        "        x = o is string or int;\n",
        "        x = o is string s and { Length: > 0 };\n",
        "        x = o is string _ or int;\n",
        "        x = !x;\n",
        "        var q = x!;\n",
        "        var r = c ? 1 : 0;\n",
        "        return true;\n",
        "    }\n\n",
        "    const int K = 1;\n",
        "    void F(int m = 1) { }\n}\n\n",
        "enum E { A = 0 }\n\n",
        "[Tag(0, 1)]\nclass Tagged { }\n",
    );
    let found = shapes(source);
    for (kind, text) in [
        ("conditional_access_expression", "a?.Length"),
        ("conditional_access_expression", "a?[0]"),
        ("binary_expression", "a ?? \"x\""),
        ("assignment_expression", "a ??= \"y\""),
        ("and_pattern", "> 0 and < 9"),
        ("or_pattern", "1 or 2"),
        ("or_pattern", "string or int"),
        ("recursive_pattern", "{ Length: > 0 }"),
        ("prefix_unary_expression", "!x"),
        ("postfix_unary_expression", "x!"),
        ("nullable_type", "int?"),
        ("conditional_expression", "c ? 1 : 0"),
        ("boolean_literal", "true"),
        ("field_declaration", "const int K = 1;"),
        ("parameter", "int m = 1"),
        ("enum_member_declaration", "A = 0"),
    ] {
        first_shape(&found, kind, text);
    }
    assert!(has_shape(&found, "attribute_list", "[Tag(0, 1)]"));
    assert!(has_shape(&found, "modifier", "const"));

    // `o is null` is an `is_pattern_expression` whose `pattern` is a `constant_pattern` over
    // `null_literal`; `o is not null` puts a `negated_pattern` above that `constant_pattern`.
    let tree = ts::parse(source, "csharp").expect("C# parse");
    let nodes = ts::descendants(tree.root_node());
    let is_null = nodes
        .iter()
        .find(|node| {
            node.kind() == "is_pattern_expression"
                && node.utf8_text(source.as_bytes()).unwrap_or("") == "o is null"
        })
        .expect("o is null");
    let pattern = is_null
        .child_by_field_name("pattern")
        .expect("pattern field");
    assert_eq!(pattern.kind(), "constant_pattern");
    assert!(
        (0..pattern.child_count())
            .filter_map(|index| pattern.child(index))
            .any(|child| child.kind() == "null_literal"),
        "the constant pattern holds no null_literal"
    );
    let not_null = nodes
        .iter()
        .find(|node| {
            node.kind() == "is_pattern_expression"
                && node.utf8_text(source.as_bytes()).unwrap_or("") == "o is not null"
        })
        .expect("o is not null");
    assert_eq!(
        not_null
            .child_by_field_name("pattern")
            .expect("pattern field")
            .kind(),
        "negated_pattern"
    );

    // `s` is the `name` field of a `declaration_pattern`; `_` is a `discard` child.
    let named = nodes
        .iter()
        .find(|node| {
            node.kind() == "declaration_pattern"
                && node.utf8_text(source.as_bytes()).unwrap_or("") == "string s"
        })
        .expect("string s");
    assert_eq!(
        named
            .child_by_field_name("name")
            .expect("name field")
            .kind(),
        "identifier"
    );
    let discarded = nodes
        .iter()
        .find(|node| {
            node.kind() == "declaration_pattern"
                && node.utf8_text(source.as_bytes()).unwrap_or("") == "string _"
        })
        .expect("string _");
    assert!(
        (0..discarded.child_count())
            .filter_map(|index| discarded.child(index))
            .any(|child| child.kind() == "discard"),
        "the discard is not a discard node"
    );
}

// AC-40 (MU-42, R99): C# applies the common row of TypeScript: true/false, ==/!=, the
// comparisons, +/-, */, &&/||, delete a prefix ! and a prefix -, and 0/1.
#[test]
fn mu_42_csharp_common_row_is_applied() {
    let source = concat!(
        "class Board\n{\n",
        "    int Place(int a, int b, bool ok)\n    {\n",
        "        if (a > 0 && ok == true || a < 1 && a != 3 && b >= 2 && b <= 4)\n",
        "            return -a;\n",
        "        int y = a + b - 1 * 2 / 3;\n",
        "        ok = false;\n",
        "        return !ok ? 0 : 1;\n",
        "    }\n}\n",
    );
    let found = sites(source);
    for (original, mutant) in [
        ("true", "false"),
        ("false", "true"),
        ("==", "!="),
        ("!=", "=="),
        (">", ">="),
        (">=", ">"),
        ("<", "<="),
        ("<=", "<"),
        ("+", "-"),
        ("-", "+"),
        ("*", "/"),
        ("/", "*"),
        ("&&", "||"),
        ("||", "&&"),
        ("!", ""),
        ("-", ""),
        ("0", "1"),
        ("1", "0"),
    ] {
        assert!(
            has(&found, original, mutant),
            "missing {original} -> {mutant}: {:?}",
            pairs(&found)
        );
    }
    assert_eq!(
        apply_one(source, ">", ">="),
        source.replace("a > 0", "a >= 0")
    );
}

// AC-40 (MU-42, R100): the null-forgiving `x!` is a `postfix_unary_expression`, so it gives no
// site. Only a prefix `!` is deleted.
#[test]
fn mu_42_csharp_null_forgiving_has_no_site() {
    let found = sites("class C { object F(object o) { return o!; } }\n");
    assert!(pairs(&found).is_empty(), "{:?}", pairs(&found));
}

// AC-40 (MU-42, R103, D7): `a ?? b` becomes `b`. The site runs from the start of `a` to the end
// of `??`, its original is that text, and its mutant is empty. The category is `logical`.
#[test]
fn mu_42_csharp_null_coalescing_drops_the_left_side() {
    let source = "class C { string F(string a, string b) { return a ?? b; } }\n";
    let found = sites(source);
    let site = found
        .iter()
        .find(|site| site.original.ends_with("??"))
        .expect("a null-coalescing site");
    assert_eq!(site.original, "a ??");
    assert_eq!(site.mutant, "");
    assert_eq!(site.category, "logical");
    assert_eq!(apply_one(source, "a ??", ""), source.replace("a ??", ""));
}

// AC-40 (MU-42, R103, owner decision 16, EVIDENCE §29): no `a ?? b` site when `b` is a throw
// expression, in a declaration, a return, an argument, an assignment, an expression body, and a
// lambda body. It compiles as a body, and the rule drops it there too.
#[test]
fn mu_42_csharp_no_site_before_a_throw_expression() {
    let cases = [
        concat!(
            "class C { void F(string a) { ",
            "string b = a ?? throw new System.Exception(); } }\n"
        ),
        concat!(
            "class C { string F(string a) { ",
            "return a ?? throw new System.Exception(); } }\n"
        ),
        concat!(
            "class C { void G(string x) { } void F(string a) { ",
            "G(a ?? throw new System.Exception()); } }\n"
        ),
        concat!(
            "class C { void F(string a) { string b; ",
            "b = a ?? throw new System.Exception(); } }\n"
        ),
        concat!(
            "class C { string F(string a) => ",
            "a ?? throw new System.Exception(); }\n"
        ),
        concat!(
            "class C { void F(string a) { System.Func<string> f = () => ",
            "a ?? throw new System.Exception(); } }\n"
        ),
    ];
    for source in cases {
        assert!(
            pairs(&sites(source)).is_empty(),
            "a site before a throw expression: {:?}",
            pairs(&sites(source))
        );
    }
    assert!(has(
        &sites("class C { string F(string a, string b) { return a ?? b; } }\n"),
        "a ??",
        ""
    ));
}

// AC-40 (MU-42, R104, EVIDENCE §9): `a?.b` becomes `a.b` and `a?[i]` becomes `a[i]` by deleting
// the `?` token of the `conditional_access_expression`. The category is `optional`.
#[test]
fn mu_42_csharp_conditional_access_drops_the_question_mark() {
    let member = "class C { int F(string a) { return a?.Length; } }\n";
    let site = sites(member)
        .into_iter()
        .find(|site| site.original == "?")
        .expect("the ? site");
    assert_eq!(site.mutant, "");
    assert_eq!(site.category, "optional");
    assert_eq!(
        apply_one(member, "?", ""),
        member.replace("a?.Length", "a.Length")
    );
    let index = "class C { int F(int[] a) { return a?[0]; } }\n";
    assert_eq!(apply_one(index, "?", ""), index.replace("a?[0]", "a[0]"));
}

// AC-40 (MU-42, R104): the `?` of a `nullable_type` and of a `conditional_expression` gives no
// optional site.
#[test]
fn mu_42_csharp_nullable_type_and_ternary_have_no_optional_site() {
    let found = sites("class C { int F(int? n, bool c) { return c ? 1 : 0; } }\n");
    assert!(
        found.iter().all(|site| site.category != "optional"),
        "{:?}",
        pairs(&found)
    );
}

// AC-40 (MU-42, R105): `??=` and the other compound assignments give no site, because an
// `assignment_expression` is not a binary parent.
#[test]
fn mu_42_csharp_compound_assignments_have_no_site() {
    let source = concat!(
        "class C { void F(string a, string b, int i, int j) { ",
        "a ??= b; i += j; i -= j; i *= j; i /= j; ",
        "i &= j; i |= j; i ^= j; i <<= j; i >>= j; } }\n",
    );
    assert!(
        pairs(&sites(source)).is_empty(),
        "{:?}",
        pairs(&sites(source))
    );
}

// AC-40 (MU-42, R106, EVIDENCE §33): `x is null` becomes `x is not null`, category equality.
#[test]
fn mu_42_csharp_is_null_gains_not() {
    let source = "class C { bool F(object o) { return o is null; } }\n";
    let found = sites(source);
    let site = found
        .iter()
        .find(|site| site.original == "is null")
        .expect("the is null site");
    assert_eq!(site.mutant, "is not null");
    assert_eq!(site.category, "equality");
    assert_eq!(
        apply_one(source, "is null", "is not null"),
        source.replace("o is null", "o is not null")
    );
}

// AC-40 (MU-42, R106): the `not` of a `negated_pattern` is deleted, category unary. `is not
// null` is a negated pattern, so it gives no `is null` site.
#[test]
fn mu_42_csharp_negated_pattern_loses_not() {
    let source = "class C { bool F(object o) { return o is not null; } }\n";
    let found = sites(source);
    assert!(has(&found, "not", ""));
    assert!(!has(&found, "is null", "is not null"));
    let site = found
        .iter()
        .find(|site| site.original == "not")
        .expect("the not site");
    assert_eq!(site.category, "unary");
    assert_eq!(apply_one(source, "not", ""), source.replace("not", ""));
}

// AC-40 (MU-42, R106, EVIDENCE §17, d6): a designation under a top-level `not` compiles, so the
// delete-`not` site stays.
#[test]
fn mu_42_csharp_negated_pattern_with_a_designation_loses_not() {
    let found = sites("class C { bool F(object o) { return o is not string s; } }\n");
    assert!(has(&found, "not", ""), "{:?}", pairs(&found));
}

// AC-40 (MU-42, R107, D8): `and` becomes `or` in an `and_pattern`, category logical.
#[test]
fn mu_42_csharp_pattern_and_or_swap() {
    let source = "class C { bool F(int x) { return x is > 0 and < 9; } }\n";
    let found = sites(source);
    let site = found
        .iter()
        .find(|site| site.original == "and")
        .expect("the and site");
    assert_eq!(site.mutant, "or");
    assert_eq!(site.category, "logical");
    assert_eq!(
        apply_one(source, "and", "or"),
        source.replace("> 0 and < 9", "> 0 or < 9")
    );
}

// AC-40 (MU-42, R107, EVIDENCE §17): no `and` to `or` site when the subtree of either side holds
// a designation. A recursive pattern with a nested `var n` is one such side.
#[test]
fn mu_42_csharp_and_with_a_designation_has_no_or_site() {
    let found =
        sites("class C { bool F(object o) { return o is string s and { Length: > 0 }; } }\n");
    assert!(!has(&found, "and", "or"), "{:?}", pairs(&found));
    assert!(has(&found, ">", ">="), "the other sites stay");
}

// AC-40 (MU-42, R107, EVIDENCE §17, d5, d7, d9, d11): a designation sits at any depth of a
// side, so all three shapes keep no `and` site.
#[test]
fn mu_42_csharp_designation_in_a_nested_side_is_left_out() {
    for source in [
        "class C { bool F(object o) { return o is string { Length: var n } and int; } }\n",
        "class C { bool F(object o) { return o is (string s) and (string t); } }\n",
        "class C { bool F(int x) { return x is int i and > 0 and < 9; } }\n",
    ] {
        let found = sites(source);
        assert!(!has(&found, "and", "or"), "{source}: {:?}", pairs(&found));
    }
}

// AC-40 (MU-42, R107, EVIDENCE §17, d8): a discard `_` is not a designation, so a declaration
// pattern with a discard keeps the `or` to `and` site of its parent.
#[test]
fn mu_42_csharp_discard_is_not_a_designation() {
    let found = sites("class C { bool F(object o) { return o is string _ or int; } }\n");
    assert!(has(&found, "or", "and"), "{:?}", pairs(&found));
    let with_and = sites("class C { bool F(object o) { return o is string _ and int; } }\n");
    assert!(has(&with_and, "and", "or"), "{:?}", pairs(&with_and));
}

// AC-40 (MU-42, R108, D8, EVIDENCE §3): no `or` to `and` site when each side is a constant or
// relational pattern. The mutant would fail with CS8518.
#[test]
fn mu_42_csharp_or_of_constants_and_relations_has_no_and_site() {
    for source in [
        "class C { bool F(int x) { return x is 1 or 2; } }\n",
        "class C { bool F(int x) { return x is 1 or > 5; } }\n",
        "class C { bool F(int x) { return x is < 0 or > 10; } }\n",
    ] {
        let found = sites(source);
        assert!(!has(&found, "or", "and"), "{source}: {:?}", pairs(&found));
    }
}

// AC-40 (MU-42, R108, D8, owner decision 10): two type patterns keep their `or` to `and` site,
// because whether the mutant compiles depends on type facts.
#[test]
fn mu_42_csharp_or_of_types_keeps_its_and_site() {
    let source = "class C { bool F(object o) { return o is string or int; } }\n";
    let found = sites(source);
    let site = found
        .iter()
        .find(|site| site.original == "or")
        .expect("the or site");
    assert_eq!(site.mutant, "and");
    assert_eq!(site.category, "logical");
    assert_eq!(
        apply_one(source, "or", "and"),
        source.replace("string or int", "string and int")
    );
}

// AC-40 (MU-42, R108): a comparison flips in a `relational_pattern`, category comparison.
#[test]
fn mu_42_csharp_relational_pattern_flips() {
    let source = "class C { bool F(int x) { return x is > 0 and < 9; } }\n";
    let found = sites(source);
    for (original, mutant) in [(">", ">="), ("<", "<=")] {
        let site = found
            .iter()
            .find(|site| site.original == original && site.mutant == mutant)
            .expect("the relational site");
        assert_eq!(site.category, "comparison");
    }
    assert_eq!(
        apply_one(source, ">", ">="),
        source.replace("> 0 and", ">= 0 and")
    );
}

// AC-40 (MU-42, R101, D15, EVIDENCE §1): a literal in a `const` field or local gives no site,
// and a normal local initializer keeps its site.
#[test]
fn mu_42_csharp_constants_have_no_site() {
    let source = concat!(
        "class Calc\n{\n",
        "    public const int Limit = 1;\n",
        "    public const bool Enabled = true;\n",
        "    int F()\n    {\n",
        "        const int Offset = 0;\n",
        "        const bool Flag = true;\n",
        "        int start = 1;\n",
        "        return start;\n",
        "    }\n}\n",
    );
    assert_eq!(
        pairs(&sites(source)),
        vec![("1".to_string(), "0".to_string())]
    );
}

// AC-40 (MU-42, R101, D15): an enum member value gives no site.
#[test]
fn mu_42_csharp_enum_values_have_no_site() {
    assert!(pairs(&sites("enum E { A = 0, B = 1 }\n")).is_empty());
}

// AC-40 (MU-42, R101, D15): an attribute argument gives no site, and the body of the member
// keeps its own.
#[test]
fn mu_42_csharp_attribute_arguments_have_no_site() {
    let source = "[Tag(0, 1)]\nclass Calc { int F() { return 1; } }\n";
    assert_eq!(
        pairs(&sites(source)),
        vec![("1".to_string(), "0".to_string())]
    );
}

// AC-40 (MU-42, R101, D15): a parameter default gives no site.
#[test]
fn mu_42_csharp_parameter_defaults_have_no_site() {
    let source = "class C { void F(int n = 1, bool twice = false) { } }\n";
    assert!(
        pairs(&sites(source)).is_empty(),
        "{:?}",
        pairs(&sites(source))
    );
}

// AC-40 (MU-42, R102, EVIDENCE §1, DA:23): a static readonly initializer runs in `.cctor`, so it
// keeps its site.
#[test]
fn mu_42_csharp_readonly_field_keeps_its_site() {
    let source = "class Calc { public static readonly int ReadOnlyOne = 1; }\n";
    assert_eq!(
        pairs(&sites(source)),
        vec![("1".to_string(), "0".to_string())]
    );
}

// AC-40 (MU-42, R102, EVIDENCE §1, DA:24): an instance field initializer runs in `.ctor`, so it
// keeps its site.
#[test]
fn mu_42_csharp_instance_field_initializer_keeps_its_site() {
    let source = "class Calc { private int counter = 0; }\n";
    assert_eq!(
        pairs(&sites(source)),
        vec![("0".to_string(), "1".to_string())]
    );
}

// AC-40 (MU-42, R113, AC-26): a scan of a nested C# function binds each site to its own form.
#[test]
fn mu_42_csharp_scan_binds_nested_sites_to_the_nested_entry() {
    let source = concat!(
        "class C\n{\n",
        "    bool Outer(int a)\n    {\n",
        "        bool inner(int b)\n        {\n",
        "            return b > 1;\n",
        "        }\n",
        "        return a > 2;\n",
        "    }\n}\n",
    );
    let dir = project();
    let root = dir.path();
    write(root, "src/C.cs", source);
    let out = run(root, &["--scan", "--no-coverage", "src/C.cs"]);
    assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
    assert!(
        out.stdout.contains("[defn/C.Outer.inner]"),
        "stdout:\n{}",
        out.stdout
    );
    assert!(
        out.stdout.contains("[defn/Outer]"),
        "stdout:\n{}",
        out.stdout
    );
    for (line, form) in [
        ("src/C.cs:7 > -> >=", "[defn/C.Outer.inner]"),
        ("src/C.cs:7 1 -> 0", "[defn/C.Outer.inner]"),
        ("src/C.cs:9 > -> >=", "[defn/Outer]"),
    ] {
        let printed = out
            .stdout
            .lines()
            .find(|printed| printed.contains(line))
            .unwrap_or_else(|| panic!("no line {:?}: {}", line, out.stdout));
        assert!(printed.ends_with(form), "{printed}");
    }
}

// AC-40 (MU-42, R109, D17, EVIDENCE §27, §34, owner decision 14): a method with `#if`, `#elif`,
// and `#else` branches gives sites in every branch, and a branch with no `DA` line has
// uncovered sites.
#[test]
fn mu_42_csharp_preprocessor_branch_sites_are_uncovered_without_a_da_line() {
    let source = concat!(
        "class P\n{\n",
        "    int F(int x)\n    {\n",
        "#if DEBUG\n",
        "        return x > 0 ? 1 : 0;\n",
        "#elif TRACE\n",
        "        return x > 1 ? 1 : 0;\n",
        "#else\n",
        "        return x > 2 ? 1 : 0;\n",
        "#endif\n",
        "        return 0;\n",
        "    }\n}\n",
    );
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/P.cs", source);
    let lines: LineSet = [6, 12].into_iter().collect();
    let out = scan_file(&root.join("src/P.cs"), root, Some(&lines), false, None);
    let branches = |line: usize| -> Vec<&str> {
        out.lines()
            .filter(|printed| printed.contains(&format!("src/P.cs:{line} ")))
            .collect()
    };
    let if_branch = branches(6);
    assert!(!if_branch.is_empty(), "no #if site:\n{out}");
    assert!(
        if_branch
            .iter()
            .all(|printed| !printed.contains("uncovered")),
        "the #if branch is not covered:\n{out}"
    );
    for line in [8, 10] {
        let branch = branches(line);
        assert!(!branch.is_empty(), "no site on line {line}:\n{out}");
        assert!(
            branch.iter().all(|printed| printed.contains("uncovered")),
            "line {line} is not uncovered:\n{out}"
        );
    }
}
