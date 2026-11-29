// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: src/crapper/languages/rust.py

//! Rust functions and cyclomatic complexity.
//!
//! Decision points are `if` / `if let`, `for`, `while` / `while let`, `loop`,
//! each `match` arm, `?`, and `&&` / `||`. Free functions are namespaced by the
//! module path (`crate::foo::bar`). Methods are namespaced by the self type
//! (`crate::foo::Widget`) so uml-viewer can join them to that type. Test code is not
//! scored (CR-25): a function in `mod tests` or in a `#[cfg(test)]` module, and a
//! function with `#[test]` or `#[cfg(test)]`. An `fn` item in the body of a function
//! is its own entry (CR-29). Its name lists the enclosing functions, `impl` types,
//! implemented traits, and traits, then its own name, joined by dots, for example
//! `Widget.run.helper` or `Widget.Display.fmt.helper`.
//! Its namespace is the module namespace. A closure is not an entry.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::Node;

use crate::languages::ts::{
    absolute_path, ancestor_names, binary_logic, child_of_type, claim, complexity, descendants,
    end_line, node_text, parse, resolve, start_line, Grammar,
};
use crate::model::Function;

const DECISIONS: &[&str] = &[
    "if_expression",
    "for_expression",
    "while_expression",
    "loop_expression",
    "match_arm",
    "try_expression",
];

static PACKAGE_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?ms)^\[package\].*?(?:^\[|\z)").expect("valid regex"));
static PACKAGE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^name\s*=\s*"([^"]+)""#).expect("valid regex"));

pub fn functions_in_source(source: &str, path: &str, project_root: &str) -> Vec<Function> {
    let (data, tree) = parse(source, Grammar::Rust);
    let root = (!project_root.is_empty()).then_some(project_root);
    let located = PathBuf::from(absolute_path(path, root));
    let (crate_name, crate_root) = crate_name(&located);
    let modules = file_modules(&located, &crate_name, crate_root.as_deref());
    let mut used = HashSet::new();
    descendants(tree.root_node())
        .into_iter()
        .filter_map(|node| record_function(&data, node, &modules, path, &mut used))
        .collect()
}

fn is_decision(node: Node) -> bool {
    DECISIONS.contains(&node.kind()) || binary_logic(node)
}

fn has_block(node: Node) -> bool {
    child_of_type(node, &["block"]).is_some()
}

fn lossy(name: Option<&OsStr>) -> String {
    name.map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn first_type_name(data: &[u8], node: Node) -> Option<String> {
    descendants(node)
        .into_iter()
        .find(|item| item.kind() == "type_identifier")
        .map(|item| node_text(data, item).to_string())
}

/// The name of a self type: a type name, a generic type, or a path type, also behind a reference
/// (`&Widget`, `&mut Widget`, `&'a Widget`). Other self types give no name.
fn self_type_name(data: &[u8], node: Node) -> Option<String> {
    match node.kind() {
        "reference_type" => self_type_name(data, node.child_by_field_name("type")?),
        "type_identifier" | "generic_type" | "scoped_type_identifier" => {
            first_type_name(data, node)
        }
        _ => None,
    }
}

/// The self type of an `impl`: the `type` field, which comes after `for` in a trait impl.
fn impl_type(data: &[u8], imp: Node) -> Option<String> {
    self_type_name(data, imp.child_by_field_name("type")?)
}

/// The name of the trait that an `impl` implements, without its path and its type arguments.
fn impl_trait(data: &[u8], imp: Node) -> Option<String> {
    let mut current = imp.child_by_field_name("trait")?;
    while matches!(current.kind(), "generic_type" | "scoped_type_identifier") {
        let field = if current.kind() == "generic_type" {
            "type"
        } else {
            "name"
        };
        current = current.child_by_field_name(field)?;
    }
    Some(node_text(data, current).to_string())
}

fn impl_owner(data: &[u8], node: Node) -> Option<String> {
    let parent = node.parent().filter(|p| p.kind() == "declaration_list")?;
    let owner = parent.parent().filter(|o| o.kind() == "impl_item")?;
    impl_type(data, owner)
}

fn package_name(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let block = PACKAGE_BLOCK.find(&text)?;
    let name = PACKAGE_NAME
        .captures(block.as_str())
        .map_or_else(|| lossy(dir.file_name()), |m| m[1].to_string());
    Some(name.replace('-', "_"))
}

fn crate_name(path: &Path) -> (String, Option<PathBuf>) {
    let mut current = resolve(path)
        .parent()
        .unwrap_or(Path::new("/"))
        .to_path_buf();
    loop {
        if let Some(name) = package_name(&current) {
            return (name, Some(current));
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => return ("crate".to_string(), None),
        }
    }
}

fn rs_parts(relative: &str) -> Vec<String> {
    let mut parts: Vec<String> = relative.split('/').map(String::from).collect();
    if parts.last().is_some_and(|last| last.as_str() == "mod.rs") {
        parts.pop();
    } else if let Some(last) = parts.last_mut() {
        let stem = last.strip_suffix(".rs").map(str::to_string);
        if let Some(stem) = stem {
            *last = stem;
        }
    }
    parts
}

fn with_crate(crate_name: &str, mut parts: Vec<String>) -> Vec<String> {
    if parts.len() >= 2 && parts[0] == "bin" {
        parts.remove(0);
        return parts;
    }
    let mut modules = vec![crate_name.to_string()];
    modules.extend(parts);
    modules
}

fn file_modules(path: &Path, crate_name: &str, crate_root: Option<&Path>) -> Vec<String> {
    let file = resolve(path);
    let Some(root) = crate_root else {
        let stem = lossy(file.file_stem());
        return if stem == "lib" || stem == "main" {
            vec![crate_name.to_string()]
        } else {
            vec![crate_name.to_string(), stem]
        };
    };
    let Ok(relative) = file.strip_prefix(root) else {
        return vec![crate_name.to_string()];
    };
    let text = relative.to_string_lossy();
    let rel = text.strip_prefix("src/").unwrap_or(&text);
    if rel == "lib.rs" || rel == "main.rs" {
        return vec![crate_name.to_string()];
    }
    with_crate(crate_name, rs_parts(rel))
}

fn namespace(modules: &[String], mods: &[String], type_name: Option<&str>) -> String {
    modules
        .iter()
        .map(String::as_str)
        .chain(mods.iter().map(String::as_str))
        .chain(type_name)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("::")
}

/// True when the function is test code (CR-25): it sits in a module named `tests` or in a
/// `#[cfg(test)]` module, or it has the attribute `#[test]` or `#[cfg(test)]` itself.
fn is_test_code(data: &[u8], node: Node, mods: &[String]) -> bool {
    mods.iter().any(|name| name == "tests")
        || has_attribute(data, node, &["#[test]", "#[cfg(test)]"])
        || std::iter::successors(node.parent(), |n| n.parent())
            .filter(|n| n.kind() == "mod_item")
            .any(|module| has_attribute(data, module, &["#[cfg(test)]"]))
}

/// True for a line or block comment node, the two kinds that carry Rust comments.
fn is_comment(node: Node) -> bool {
    matches!(node.kind(), "line_comment" | "block_comment")
}

/// True when an attribute of `item` reads as one of `wanted`. The attributes of an item are
/// the `attribute_item` siblings right before it. Comments between them do not count.
/// Spaces inside the attribute do not matter.
fn has_attribute(data: &[u8], item: Node, wanted: &[&str]) -> bool {
    std::iter::successors(item.prev_sibling(), |n| n.prev_sibling())
        .take_while(|n| n.kind() == "attribute_item" || is_comment(*n))
        .any(|attr| {
            wanted.iter().any(|text| {
                node_text(data, attr)
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .eq(text.chars())
            })
        })
}

/// The kinds of item that name a nested function: functions, `impl` blocks, and traits.
fn is_naming_item(node: Node) -> bool {
    matches!(node.kind(), "function_item" | "impl_item" | "trait_item")
}

/// The names that one enclosing item gives to a nested function. A function gives its name, a
/// trait gives its name, and an `impl` gives its self type and then the implemented trait, if any.
fn item_names(data: &[u8], item: Node) -> Vec<String> {
    let named = |kind: &str| child_of_type(item, &[kind]).map(|n| node_text(data, n).to_string());
    match item.kind() {
        "impl_item" => impl_type(data, item)
            .into_iter()
            .chain(impl_trait(data, item))
            .collect(),
        "trait_item" => named("type_identifier").into_iter().collect(),
        _ => named("identifier").into_iter().collect(),
    }
}

/// True for a function item in a block. Such an item is a nested function when a function encloses the block.
fn is_block_item(node: Node) -> bool {
    node.parent().is_some_and(|p| p.kind() == "block")
}

fn enclosing_functions(node: Node) -> impl Iterator<Item = Node> {
    std::iter::successors(node.parent(), |n| n.parent()).filter(|n| n.kind() == "function_item")
}

/// The lexical name of a nested function: the names of the enclosing functions, `impl` types and
/// the traits that they implement, and traits, outermost first, then its own name.
fn lexical_name(data: &[u8], node: Node, own: &str) -> String {
    let mut names: Vec<String> = std::iter::successors(node.parent(), |n| n.parent())
        .filter(|n| is_naming_item(*n))
        .flat_map(|n| item_names(data, n).into_iter().rev())
        .collect();
    names.reverse();
    names.push(own.to_string());
    names.join(".")
}

/// True when a function that encloses `node` is test code (CR-25). A method of an `impl` in such a function is test code too.
fn in_test_function(data: &[u8], node: Node) -> bool {
    enclosing_functions(node).any(|outer| has_attribute(data, outer, &["#[test]", "#[cfg(test)]"]))
}

/// The name and the self type of a function entry. A nested function takes a lexical name.
fn identity(
    data: &[u8],
    node: Node,
    own: &str,
    used: &mut HashSet<String>,
) -> (String, Option<String>) {
    if is_block_item(node) {
        (claim(used, lexical_name(data, node, own)), None)
    } else {
        (own.to_string(), impl_owner(data, node))
    }
}

/// Complexity of a function, leaving out every function that has its own entry: each `fn` item with
/// a body inside it, whatever item or block holds it (CR-29).
fn function_complexity(node: Node) -> u32 {
    complexity(node, is_decision, |current| {
        current.id() != node.id() && current.kind() == "function_item" && has_block(current)
    })
}

fn record_function(
    data: &[u8],
    node: Node,
    modules: &[String],
    path: &str,
    used: &mut HashSet<String>,
) -> Option<Function> {
    if node.kind() != "function_item" || !has_block(node) {
        return None;
    }
    if (is_block_item(node) && enclosing_functions(node).next().is_none())
        || in_test_function(data, node)
    {
        return None;
    }
    let mods = ancestor_names(data, node, "mod_item");
    if is_test_code(data, node, &mods) {
        return None;
    }
    let ident = child_of_type(node, &["identifier"])?;
    let (name, type_name) = identity(data, node, node_text(data, ident), used);
    Some(Function {
        name,
        namespace: namespace(modules, &mods, type_name.as_deref()),
        complexity: function_complexity(node),
        start_line: start_line(node),
        end_line: end_line(node),
        path: path.to_string(),
        language: "rust".to_string(),
        jacoco_class: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::{tempdir, TempDir};

    const SOURCE: &str = r#"
pub fn choose(x: i32) -> i32 {
    if x > 0 && x < 10 {
        return 1;
    }
    match x {
        1 => 1,
        2 => 2,
        _ => 0,
    }
}

impl Sample {
    pub fn run(&self) -> i32 {
        if self.ok { 1 } else { 0 }
    }
}

impl Trait for Sample {
    fn draw(&mut self) {}
}

mod tests {
    fn hidden() {
        if true {}
    }
}

fn outer() {
    fn inner() {
        if true {}
    }
}
"#;

    fn crate_named(name: &str) -> TempDir {
        let dir = tempdir().expect("tempdir");
        let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
        fs::write(dir.path().join("Cargo.toml"), manifest).expect("write Cargo.toml");
        dir
    }

    fn functions_in(dir: &TempDir, rel: &str, source: &str) -> Vec<Function> {
        functions_in_source(source, rel, dir.path().to_str().expect("utf-8 temp path"))
    }

    fn summary(functions: &[Function]) -> Vec<(&str, &str, u32)> {
        functions
            .iter()
            .map(|f| (f.namespace.as_str(), f.name.as_str(), f.complexity))
            .collect()
    }

    // CR-8 CR-11 CR-29: free functions and methods are namespaced; mod tests is skipped; a nested fn is its own entry.
    #[test]
    fn cr_8_cr_11_functions_methods_and_skipped_tests() {
        let dir = crate_named("demo-game");
        let functions = functions_in(&dir, "src/lib.rs", SOURCE);
        assert_eq!(
            summary(&functions),
            [
                ("demo_game", "choose", 6),
                ("demo_game::Sample", "run", 2),
                ("demo_game::Sample", "draw", 1),
                ("demo_game", "outer", 1),
                ("demo_game", "outer.inner", 2),
            ]
        );
    }

    fn names_in(source: &str) -> Vec<String> {
        let dir = crate_named("demo");
        functions_in(&dir, "src/lib.rs", source)
            .into_iter()
            .map(|f| f.name)
            .collect()
    }

    // CR-25 unit a: functions in a `#[cfg(test)]` module are test code, whatever the module is named.
    #[test]
    fn cr_25_functions_in_a_cfg_test_module_are_skipped() {
        let source = "fn keep() {}
#[cfg(test)]
mod unit_tests {
    #[test]
    fn b() { if true {} }
    fn helper() {}
    mod inner { fn deep() {} }
}
";
        assert_eq!(names_in(source), ["keep"]);
    }

    // CR-25 unit b: a function with `#[test]` is test code, even in a plain module.
    #[test]
    fn cr_25_a_test_function_in_a_plain_module_is_skipped() {
        let source = "mod plain {\n    fn keep() {}\n    #[test]\n    fn check() { if true {} }\n    #[test]\n    #[ignore]\n    fn slow() {}\n}\n";
        assert_eq!(names_in(source), ["keep"]);
    }

    // CR-25 unit c: a function with `#[cfg(test)]` is test code, spaces in the attribute do not matter.
    #[test]
    fn cr_25_a_cfg_test_helper_function_is_skipped() {
        let source = "fn keep() {}\n#[cfg(test)]\nfn helper() {}\n#[cfg( test )]\nfn spaced() {}\n#[allow(dead_code)]\n#[cfg(test)]\nfn second() {}\n";
        assert_eq!(names_in(source), ["keep"]);
    }

    // CR-25 unit d: `#[cfg(not(test))]`, `#[cfg(all(test, unix))]` and `#[tokio::test]` are not `#[cfg(test)]` or `#[test]`.
    #[test]
    fn cr_25_other_test_looking_attributes_stay_production_code() {
        let source = "#[cfg(not(test))]\nmod prod {\n    fn a() {}\n}\n#[cfg(all(test, unix))]\nmod both {\n    fn b() {}\n}\n#[tokio::test]\nfn c() {}\n#[cfg(not(test))]\nfn d() {}\n#[cfg(test)]\nstruct Marker;\nfn e() {}\n";
        assert_eq!(names_in(source), ["a", "b", "c", "d", "e"]);
    }

    // CR-25 unit e: `mod tests` with no attribute is still skipped, and a function next to it is still reported.
    #[test]
    fn cr_25_a_module_named_tests_is_skipped_and_its_neighbor_is_reported() {
        let source = "fn keep() {}\nmod tests {\n    fn hidden() {}\n}\nfn neighbor() {}\n";
        assert_eq!(names_in(source), ["keep", "neighbor"]);
    }

    // CR-25 unit f: a comment between an attribute and the function does not hide the attribute.
    #[test]
    fn cr_25_a_comment_between_the_attribute_and_the_function_is_skipped() {
        let source = "fn keep() {}\n#[test]\n// a note\nfn check() { if true {} }\n#[cfg(test)]\n/* a block note */\nfn helper() {}\n";
        assert_eq!(names_in(source), ["keep"]);
    }

    // CR-25: an `impl` is not a module. A `#[cfg(test)] impl` keeps its functions as
    // production code, while a `#[cfg(test)] mod` still hides its functions.
    #[test]
    fn cr_25_a_cfg_test_impl_block_keeps_its_functions_as_production_code() {
        let source = "#[cfg(test)]\nimpl Board {\n    fn place(&self) {}\n}\n#[cfg(test)]\nmod unit_tests {\n    fn hidden() {}\n}\n";
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", source);
        assert_eq!(summary(&functions), [("demo::Board", "place", 1)]);
    }

    fn nested_source() -> &'static str {
        r#"
impl Widget {
    pub fn run(&self, a: bool) -> i32 {
        fn helper(x: i32) -> i32 {
            if x > 0 && x < 9 { 1 } else { 0 }
        }
        let add = |y: i32| if y > 0 { y } else { 0 };
        if a { helper(1) } else { add(2) }
    }
}

fn outer(a: bool) -> i32 {
    fn inner(x: i32) -> i32 {
        fn leaf() -> i32 {
            for _ in 0..3 {}
            1
        }
        if x > 0 { leaf() } else { 0 }
    }
    if a {
        fn inner(z: i32) -> i32 { z }
        inner(2)
    } else {
        inner(1)
    }
}
"#
    }

    // CR-29: a nested fn has its own entry with a dotted lexical name in the module namespace.
    #[test]
    fn cr_29_a_nested_fn_is_its_own_entry_named_by_its_enclosing_items() {
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", nested_source());
        assert_eq!(
            summary(&functions),
            [
                ("demo::Widget", "run", 3),
                ("demo", "Widget.run.helper", 3),
                ("demo", "outer", 2),
                ("demo", "outer.inner", 2),
                ("demo", "outer.inner.leaf", 2),
                ("demo", "outer.inner#2", 1),
            ]
        );
    }

    // CR-29: the nested fn has its own lines, and the enclosing fn keeps its full range.
    #[test]
    fn cr_29_a_nested_fn_has_its_own_lines_and_the_outer_range_still_holds_them() {
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", nested_source());
        let lines: Vec<_> = functions
            .iter()
            .map(|f| (f.name.as_str(), f.start_line, f.end_line))
            .collect();
        assert_eq!(
            lines,
            [
                ("run", 3, 9),
                ("Widget.run.helper", 4, 6),
                ("outer", 12, 26),
                ("outer.inner", 13, 19),
                ("outer.inner.leaf", 14, 17),
                ("outer.inner#2", 21, 21),
            ]
        );
    }

    // CR-29: a closure is not an entry. A fn inside a closure belongs to the enclosing fn.
    #[test]
    fn cr_29_a_closure_stays_inside_and_a_fn_in_a_closure_names_the_enclosing_fn() {
        let source = "fn outer() {\n    let f = |x: i32| if x > 0 { 1 } else { 0 };\n    let g = || {\n        fn deep() { if true {} }\n        deep()\n    };\n}\n";
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", source);
        assert_eq!(
            summary(&functions),
            [("demo", "outer", 2), ("demo", "outer.deep", 2)]
        );
    }

    // CR-29, CR-25: test code stays out, and so does a fn nested in test code.
    #[test]
    fn cr_29_cr_25_a_fn_nested_in_test_code_is_not_an_entry() {
        let source = "fn keep() { fn kept() { if true {} } }\n#[test]\nfn check() { fn helper() { if true {} } }\n#[cfg(test)]\nmod unit_tests {\n    fn setup() { fn deep() {} }\n}\nmod tests {\n    fn setup() { fn deep() {} }\n}\n";
        assert_eq!(names_in(source), ["keep", "keep.kept"]);
    }

    // CR-29, CR-25: a test fn in the body of a production fn adds no decision point to that fn.
    #[test]
    fn cr_29_cr_25_a_test_fn_in_a_production_fn_adds_no_decision_point() {
        let source = "fn prod(a: bool) -> bool {\n    #[test]\n    fn check() { if true {} }\n    #[cfg(test)]\n    fn helper() { if true {} }\n    if a { true } else { false }\n}\n";
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", source);
        assert_eq!(summary(&functions), [("demo", "prod", 2)]);
    }

    // CR-29, CR-25: a method of an impl block in test code is test code too, and makes no entry.
    #[test]
    fn cr_29_cr_25_a_method_of_an_impl_in_a_test_function_is_not_an_entry() {
        let source = "fn keep() {}\n#[test]\nfn check() {\n    struct S;\n    impl S {\n        fn method() {}\n    }\n}\nfn outer() {\n    struct S;\n    impl S {\n        fn method() {}\n    }\n}\n";
        assert_eq!(names_in(source), ["keep", "outer", "method"]);
    }

    // CR-29: a nested fn in an inline module and in a trait default method uses the module namespace.
    #[test]
    fn cr_29_a_nested_fn_uses_the_module_namespace_of_its_enclosing_item() {
        let source = "mod inner {\n    pub fn f() { fn g() {} }\n}\ntrait T {\n    fn d(&self) { fn e() {} }\n}\n";
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", source);
        assert_eq!(
            summary(&functions),
            [
                ("demo::inner", "f", 1),
                ("demo::inner", "f.g", 1),
                ("demo", "d", 1),
                ("demo", "T.d.e", 1),
            ]
        );
    }

    // CR-29: a block outside any function holds no entry.
    #[test]
    fn cr_29_a_fn_in_a_block_outside_any_function_is_not_an_entry() {
        let source = "const X: i32 = { fn f() -> i32 { 1 } f() };\n";
        assert!(names_in(source).is_empty());
    }

    // CR-8: impl for a generic self type takes the first type name after `for`.
    #[test]
    fn cr_8_impl_for_a_generic_type_uses_its_base_name() {
        let dir = crate_named("demo");
        let source = "impl Trait for Vec<crate::Sample> {\n    fn draw(&self) {}\n}\n";
        let functions = functions_in(&dir, "src/lib.rs", source);
        assert_eq!(summary(&functions), [("demo::Vec", "draw", 1)]);
    }

    // CR-8: mod.rs maps to its directory, src/bin/<name>.rs maps to <name> alone.
    #[test]
    fn cr_8_module_paths_outside_the_usual_layout() {
        let dir = crate_named("demo");
        let open = functions_in(&dir, "src/game/mod.rs", "pub fn open() {}\n");
        assert_eq!(summary(&open), [("demo::game", "open", 1)]);
        let tool = functions_in(&dir, "src/bin/tool.rs", "pub fn main_ok() {}\n");
        assert_eq!(summary(&tool), [("tool", "main_ok", 1)]);
        let bare = functions_in_source("pub fn bare() {}\n", "notes.rs", "");
        assert_eq!(bare[0].name, "bare");
    }

    // CR-8: a file outside the crate root is namespaced by the crate name only.
    #[test]
    fn cr_8_a_file_outside_the_crate_root_uses_the_crate_name() {
        let modules = file_modules(
            Path::new("/tmp/loose.rs"),
            "demo",
            Some(Path::new("/projects/demo")),
        );
        assert_eq!(modules, vec!["demo".to_string()]);
    }

    // CR-8 CR-11: the module path comes from the file location; complexity counts the `if`.
    #[test]
    fn cr_8_cr_11_nested_module_path_from_file_layout() {
        let dir = crate_named("demo");
        let source = "pub fn place() -> i32 { if ready { 1 } else { 0 } }\n";
        let functions = functions_in(&dir, "src/game/board.rs", source);
        assert_eq!(summary(&functions), [("demo::game::board", "place", 2)]);
    }

    // CR-11: for, while, loop, `?`, and `||` each add one decision point.
    #[test]
    fn cr_11_loops_try_and_logic_operators_each_count() {
        let dir = crate_named("demo");
        let source = "pub fn spin(v: &[i32]) -> Result<i32, String> {\n    for _ in v {}\n    while v.is_empty() {}\n    loop { break; }\n    let n = v.first().ok_or(String::new())?;\n    if *n > 0 || *n < -5 { return Ok(1); }\n    Ok(0)\n}\n";
        let functions = functions_in(&dir, "src/lib.rs", source);
        assert_eq!(summary(&functions), [("demo", "spin", 7)]);
    }

    // CR-9: tree-sitter positions are 1-based and cover the whole item; language and path are recorded.
    #[test]
    fn cr_9_items_carry_tree_sitter_line_positions() {
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", "pub fn a() {\n}\n\nfn b() {}\n");
        let lines: Vec<_> = functions
            .iter()
            .map(|f| (f.name.as_str(), f.start_line, f.end_line))
            .collect();
        assert_eq!(lines, [("a", 1, 2), ("b", 4, 4)]);
        assert_eq!(functions[0].language, "rust");
        assert_eq!(functions[0].path, "src/lib.rs");
    }

    // CR-8: without a crate root, lib and main name the crate alone; any other stem adds itself.
    #[test]
    fn cr_8_stem_without_crate_root_names_lib_and_main_as_the_crate() {
        let path = |name: &str| Path::new("/nowhere").join(name);
        assert_eq!(
            file_modules(&path("lib.rs"), "demo", None),
            vec!["demo".to_string()]
        );
        assert_eq!(
            file_modules(&path("main.rs"), "demo", None),
            vec!["demo".to_string()]
        );
        assert_eq!(
            file_modules(&path("tool.rs"), "demo", None),
            vec!["demo".to_string(), "tool".to_string()]
        );
    }

    // CR-8: under a crate root, src/lib.rs and src/main.rs name the crate, src/a.rs and src/a/mod.rs name a, src/bin/main.rs names main.
    #[test]
    fn cr_8_crate_root_files_map_to_their_module_paths() {
        let dir = crate_named("demo");
        let namespace = |rel: &str| {
            functions_in(&dir, rel, "pub fn f() {}\n")[0]
                .namespace
                .clone()
        };
        assert_eq!(namespace("src/lib.rs"), "demo");
        assert_eq!(namespace("src/main.rs"), "demo");
        assert_eq!(namespace("src/a.rs"), "demo::a");
        assert_eq!(namespace("src/a/mod.rs"), "demo::a");
        assert_eq!(namespace("src/bin/main.rs"), "main");
    }

    // CR-29: the helper names of a trait impl list the type and then the implemented trait, so two
    // impls on one type do not depend on the order of the source. A trait declaration adds its own
    // name. An impl of the same trait with other type arguments takes `#2`.
    #[test]
    fn cr_29_helper_names_in_a_trait_impl_list_the_trait() {
        let display_first = "struct Widget;
impl fmt::Display for Widget {
    fn fmt(&self) { fn helper() { if true {} } }
}
impl fmt::Debug for Widget {
    fn fmt(&self) { fn helper() {} }
}
impl Widget {
    fn run(&self) { fn helper() {} }
}
trait Shape {
    fn describe(&self) { fn helper() {} }
}
impl From<A> for Widget {
    fn from(a: A) -> Widget { fn helper() {} Widget }
}
impl From<B> for Widget {
    fn from(b: B) -> Widget { fn helper() {} Widget }
}
";
        assert_eq!(
            names_in(display_first),
            [
                "fmt",
                "Widget.Display.fmt.helper",
                "fmt",
                "Widget.Debug.fmt.helper",
                "run",
                "Widget.run.helper",
                "describe",
                "Shape.describe.helper",
                "from",
                "Widget.From.from.helper",
                "from",
                "Widget.From.from.helper#2",
            ]
        );
        let swapped = "struct Widget;
impl fmt::Debug for Widget {
    fn fmt(&self) { fn helper() {} }
}
impl fmt::Display for Widget {
    fn fmt(&self) { fn helper() {} }
}
";
        assert_eq!(
            names_in(swapped),
            [
                "fmt",
                "Widget.Debug.fmt.helper",
                "fmt",
                "Widget.Display.fmt.helper"
            ]
        );
    }

    // CR-29: the self type of an impl is the `type` field. A reference type keeps its receiver, with
    // or without `mut` or a lifetime, and the methods stay in the namespace of that type.
    #[test]
    fn cr_29_a_reference_self_type_keeps_the_receiver() {
        let source = "impl Shape for &Widget {
    fn area(&self) -> i32 { 7 }
}
impl Show for &mut Widget {
    fn show(&self) { fn helper() {} }
}
impl<'a> Hide for &'a Gadget {
    fn hide(&self) { fn helper() {} }
}
impl Shape for i32 {
    fn area(&self) -> i32 { 1 }
}
";
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", source);
        assert_eq!(
            summary(&functions),
            [
                ("demo::Widget", "area", 1),
                ("demo::Widget", "show", 1),
                ("demo", "Widget.Show.show.helper", 1),
                ("demo::Gadget", "hide", 1),
                ("demo", "Gadget.Hide.hide.helper", 1),
                ("demo", "area", 1),
            ]
        );
    }

    // CR-29: a method of an `impl` in a function, and a default method of a trait in a function, are
    // entries. Their decision points do not count for the enclosing function.
    #[test]
    fn cr_29_a_method_in_a_local_impl_does_not_add_its_branches_to_the_enclosing_function() {
        let source = "fn outer(a: bool) {
    if a {}
    struct Local;
    impl Local {
        fn go(&self, b: bool) { if b {} if b {} }
    }
    trait Tr {
        fn dflt(&self, c: bool) { if c {} }
    }
}
";
        let dir = crate_named("demo");
        let functions = functions_in(&dir, "src/lib.rs", source);
        assert_eq!(
            summary(&functions),
            [
                ("demo", "outer", 2),
                ("demo::Local", "go", 3),
                ("demo", "dflt", 2),
            ]
        );
    }
}
