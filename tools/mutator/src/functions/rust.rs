// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of crapper languages/rust.py without complexity. A fn item inside a fn body is its own
//! entry (MU-31).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::Node;

use super::{claim, dotted, named_ancestors};
use crate::model::Function;
use crate::ts::{
    absolute_path, child_of_type, descendants, end_line, node_text, parse, start_line,
};

const TYPE_KINDS: &[&str] = &["type_identifier", "generic_type", "scoped_type_identifier"];
static PACKAGE_BLOCK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?ms)^\[package\].*?(?:^\[|\z)").expect("package block pattern is valid")
});
static PACKAGE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^name\s*=\s*"([^"]+)""#).expect("name pattern is valid"));

/// Functions and methods of a Rust source file, in source order (MU-9).
pub fn functions_in_source(source: &str, path: &str, project_root: Option<&str>) -> Vec<Function> {
    let Some(tree) = parse(source, "rust") else {
        return Vec::new();
    };
    let data = source.as_bytes();
    let located = absolute_path(path, project_root);
    let (crate_name, crate_root) = package_root(Path::new(&located));
    let modules = file_modules(Path::new(&located), &crate_name, crate_root.as_deref());
    let mut used = HashSet::new();
    descendants(tree.root_node())
        .into_iter()
        .filter_map(|node| record_function(data, node, &modules, &mut used))
        .collect()
}

fn ancestors(node: Node) -> impl Iterator<Item = Node> {
    std::iter::successors(node.parent(), |ancestor| ancestor.parent())
}

/// A fn item with a body. A fn directly in a block is recorded only when a fn encloses it (MU-31).
fn is_recordable(node: Node) -> bool {
    node.kind() == "function_item" && child_of_type(node, &["block"]).is_some()
}

fn in_block(node: Node) -> bool {
    node.parent().is_some_and(|parent| parent.kind() == "block")
}

/// The names that one enclosing item gives to a nested fn. A fn gives its name, a trait gives its
/// name, and an impl gives its self type and then the implemented trait, if any (MU-33).
fn item_names(data: &[u8], item: Node) -> Vec<String> {
    let named = |kind: &str| child_of_type(item, &[kind]).map(|n| node_text(data, n).to_string());
    match item.kind() {
        "function_item" => named("identifier").into_iter().collect(),
        "impl_item" => impl_type(data, item)
            .into_iter()
            .chain(impl_trait(data, item))
            .collect(),
        "trait_item" => named("type_identifier").into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Names of the fns, impl types, implemented traits, and traits around `node`, outermost first, and
/// whether a fn is among them. The list goes through the modules around `node` too, as crapper does
/// (MU-33).
fn enclosing(data: &[u8], node: Node) -> (Vec<String>, bool) {
    let scopes: Vec<Node> = ancestors(node).collect();
    let mut names: Vec<String> = scopes
        .iter()
        .flat_map(|scope| item_names(data, *scope).into_iter().rev())
        .collect();
    names.reverse();
    let has_function = scopes.iter().any(|scope| scope.kind() == "function_item");
    (names, has_function)
}

/// Test code (MU-26): a fn marked `#[test]` or `#[cfg(test)]`, a fn inside such a fn, or a fn in a module named `tests` or marked `#[cfg(test)]`.
fn is_test_code(data: &[u8], function: Node) -> bool {
    std::iter::once(function)
        .chain(ancestors(function).filter(|ancestor| ancestor.kind() == "function_item"))
        .any(|item| has_attribute(data, item, &["#[test]", "#[cfg(test)]"]))
        || ancestors(function)
            .filter(|ancestor| ancestor.kind() == "mod_item")
            .any(|module| is_test_module(data, module))
}

/// True for a fn item or a mod item that is test code. Site discovery skips its bytes (MU-26).
pub(crate) fn is_test_item(data: &[u8], node: Node) -> bool {
    match node.kind() {
        "function_item" => is_test_code(data, node),
        "mod_item" => is_test_module(data, node),
        _ => false,
    }
}

fn is_test_module(data: &[u8], module: Node) -> bool {
    let named_tests = child_of_type(module, &["identifier"])
        .is_some_and(|ident| node_text(data, ident) == "tests");
    named_tests || has_attribute(data, module, &["#[cfg(test)]"])
}

/// True when an attribute directly before `item` reads one of `wanted`, ignoring white space. A
/// comment between the attributes and `item` does not end the run of attributes (MU-33).
fn has_attribute(data: &[u8], item: Node, wanted: &[&str]) -> bool {
    std::iter::successors(item.prev_sibling(), |sibling| sibling.prev_sibling())
        .take_while(|sibling| {
            matches!(
                sibling.kind(),
                "attribute_item" | "line_comment" | "block_comment"
            )
        })
        .filter(|sibling| sibling.kind() == "attribute_item")
        .any(|attribute| {
            let text: String = node_text(data, attribute).split_whitespace().collect();
            wanted.contains(&text.as_str())
        })
}

fn record_function(
    data: &[u8],
    node: Node,
    modules: &[String],
    used: &mut HashSet<String>,
) -> Option<Function> {
    if !is_recordable(node) || is_test_code(data, node) {
        return None;
    }
    let mods = named_ancestors(data, node, &["mod_item"], &["identifier"]);
    let own = node_text(data, child_of_type(node, &["identifier"])?);
    let (name, owner) = if in_block(node) {
        let (scopes, has_function) = enclosing(data, node);
        if !has_function {
            return None;
        }
        (claim(used, dotted(&scopes, own)), None)
    } else {
        (own.to_string(), impl_owner(data, node))
    };
    Some(Function {
        name,
        namespace: namespace(modules, &mods, owner.as_deref()),
        start_line: start_line(node),
        end_line: end_line(node),
        start_byte: Some(node.start_byte()),
        end_byte: Some(node.end_byte()),
        declared: None,
        storage: None,
    })
}

fn impl_owner(data: &[u8], node: Node) -> Option<String> {
    let block = node
        .parent()
        .filter(|parent| parent.kind() == "declaration_list")?;
    let imp = block.parent().filter(|owner| owner.kind() == "impl_item")?;
    impl_type(data, imp)
}

/// The name of a self type: a type name, a generic type, or a path type, also behind a reference.
fn self_type_name(data: &[u8], node: Node) -> Option<String> {
    match node.kind() {
        "reference_type" => self_type_name(data, node.child_by_field_name("type")?),
        kind if TYPE_KINDS.contains(&kind) => first_type_name(data, node),
        _ => None,
    }
}

/// The self type of an impl: its `type` field, which comes after `for` in a trait impl.
fn impl_type(data: &[u8], imp: Node) -> Option<String> {
    self_type_name(data, imp.child_by_field_name("type")?)
}

/// The name of the trait that an impl implements, without its path and its type arguments.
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

fn first_type_name(data: &[u8], node: Node) -> Option<String> {
    descendants(node)
        .into_iter()
        .find(|item| item.kind() == "type_identifier")
        .map(|item| node_text(data, item).to_string())
}

fn namespace(modules: &[String], extra: &[String], type_name: Option<&str>) -> String {
    modules
        .iter()
        .chain(extra)
        .map(String::as_str)
        .chain(type_name)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("::")
}

/// The crate name and crate root (directory holding the `[package]` manifest) of a file.
fn package_root(file: &Path) -> (String, Option<PathBuf>) {
    resolve(file)
        .ancestors()
        .find_map(|dir| package_name(dir).map(|name| (name, dir.to_path_buf())))
        .map_or_else(
            || (String::from("crate"), None),
            |(name, dir)| (name, Some(dir)),
        )
}

fn package_name(dir: &Path) -> Option<String> {
    let text = fs::read_to_string(dir.join("Cargo.toml")).ok()?;
    let block = PACKAGE_BLOCK.find(&text)?;
    let name = PACKAGE_NAME
        .captures(block.as_str())
        .and_then(|found| found.get(1))
        .map(|name| name.as_str().to_string())
        .or_else(|| {
            dir.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_default();
    Some(name.replace('-', "_"))
}

/// Canonical directory of the file joined with its file name; the path as given otherwise.
fn resolve(path: &Path) -> PathBuf {
    match (path.parent().map(fs::canonicalize), path.file_name()) {
        (Some(Ok(dir)), Some(name)) => dir.join(name),
        _ => path.to_path_buf(),
    }
}

fn file_modules(path: &Path, crate_name: &str, crate_root: Option<&Path>) -> Vec<String> {
    let file = resolve(path);
    let Some(root) = crate_root else {
        return loose_modules(crate_name, &file);
    };
    let Ok(relative) = file.strip_prefix(root) else {
        return vec![crate_name.to_string()];
    };
    let relative = posix(relative);
    let relative = relative.strip_prefix("src/").unwrap_or(relative.as_str());
    match relative {
        "lib.rs" | "main.rs" => vec![crate_name.to_string()],
        _ => with_crate(crate_name, rs_parts(relative)),
    }
}

/// Module path for a file outside any crate root: the crate name, plus the file stem.
fn loose_modules(crate_name: &str, file: &Path) -> Vec<String> {
    let stem = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    if matches!(stem.as_str(), "lib" | "main") {
        vec![crate_name.to_string()]
    } else {
        vec![crate_name.to_string(), stem]
    }
}

fn posix(path: &Path) -> String {
    let parts: Vec<_> = path
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

/// Path segments of a file under `src/`: `mod.rs` names its directory, `x.rs` names `x`.
fn rs_parts(relative: &str) -> Vec<&str> {
    let parts: Vec<&str> = relative.split('/').collect();
    let Some((last, init)) = parts.split_last() else {
        return Vec::new();
    };
    match *last {
        "mod.rs" => init.to_vec(),
        other => init
            .iter()
            .copied()
            .chain([other.strip_suffix(".rs").unwrap_or(other)])
            .collect(),
    }
}

fn with_crate(crate_name: &str, parts: Vec<&str>) -> Vec<String> {
    if parts.first() == Some(&"bin") && parts.len() >= 2 {
        return parts[1..].iter().map(|part| part.to_string()).collect();
    }
    std::iter::once(crate_name)
        .chain(parts)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{file_modules, functions_in_source};
    use std::fs;
    use std::path::Path;
    use tempfile::TempDir;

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

    /// A temporary crate whose `Cargo.toml` names the package `name`.
    fn crate_at(name: &str) -> TempDir {
        let dir = tempfile::tempdir().expect("temp dir");
        let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n");
        fs::write(dir.path().join("Cargo.toml"), manifest).expect("write manifest");
        dir
    }

    /// Absolute path of `relative` inside `dir`, with its parent directories created.
    fn make_parents(dir: &TempDir, relative: &str) -> String {
        let path = dir.path().join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create dirs");
        }
        path.to_string_lossy().into_owned()
    }

    fn root_of(dir: &TempDir) -> &str {
        dir.path().to_str().expect("utf-8 temp path")
    }

    /// `namespace name` for every function, in order.
    fn listed(source: &str, path: &str, root: Option<&str>) -> Vec<String> {
        functions_in_source(source, path, root)
            .iter()
            .map(|f| format!("{} {}", f.namespace, f.name))
            .collect()
    }

    /// `namespace name` of every function of `source` as `src/lib.rs` of crate `demo`.
    fn in_lib(source: &str) -> Vec<String> {
        let dir = crate_at("demo");
        let path = make_parents(&dir, "src/lib.rs");
        listed(source, &path, Some(root_of(&dir)))
    }

    #[test]
    // MU-9: free fns use the crate namespace, methods the self type, trait impls the `for` type;
    // a fn nested in a block is its own entry (MU-31) and fns in `mod tests` are skipped
    fn mu_9_rust_free_fn_method_and_trait_impl_namespaces() {
        let dir = crate_at("demo-game");
        make_parents(&dir, "src/lib.rs");
        assert_eq!(
            listed(SOURCE, "src/lib.rs", Some(root_of(&dir))),
            [
                "demo_game choose",
                "demo_game::Sample run",
                "demo_game::Sample draw",
                "demo_game outer",
                "demo_game outer.inner",
            ]
        );
    }

    #[test]
    // MU-26: a fn in a `#[cfg(test)]` module with any name is test code and is skipped
    fn mu_26_cfg_test_module_with_any_name_is_skipped() {
        let source = "pub fn real() {}\n\n#[cfg(test)]\nmod unit_tests {\n    #[test]\n    fn b() {}\n    fn helper() {}\n}\n";
        assert_eq!(in_lib(source), ["demo real"]);
    }

    #[test]
    // MU-26: a `#[test]` fn in a plain module is test code and is skipped
    fn mu_26_test_attribute_fn_in_a_plain_module_is_skipped() {
        let source = "mod checks {\n    pub fn keep() {}\n\n    #[test]\n    fn check() {}\n\n    #[test]\n    #[ignore]\n    fn slow() {}\n}\n";
        assert_eq!(in_lib(source), ["demo::checks keep"]);
    }

    #[test]
    // MU-33 (CR-25): a comment between the attribute and the fn does not hide the attribute, and
    // another attribute in front of the comment does not make a production fn test code
    fn mu_33_a_comment_between_attribute_and_fn_keeps_the_attribute() {
        let source = "pub fn keep() {}\n#[test]\n// a note\nfn check() {}\n#[cfg(test)]\n/* a block note */\nfn helper() {}\n#[derive(Debug)]\n// note\nfn plain() {}\n";
        assert_eq!(in_lib(source), ["demo keep", "demo plain"]);
    }

    #[test]
    // MU-33 (CR-29): the name of a nested fn lists the fns around it through the modules between
    fn mu_33_nested_fn_name_goes_through_modules_between_the_fns() {
        let source = "fn outer() {\n    mod inner {\n        fn deep() {\n            fn deeper() {}\n        }\n    }\n}\n";
        assert_eq!(
            in_lib(source),
            [
                "demo outer",
                "demo::inner deep",
                "demo::inner outer.deep.deeper"
            ]
        );
    }

    #[test]
    // MU-26: a `#[cfg(test)]` helper fn is test code and is skipped
    fn mu_26_cfg_test_helper_fn_is_skipped() {
        let source =
            "pub fn real() {}\n\n#[cfg(test)]\nfn helper() {}\n\n#[cfg( test )]\nfn spaced() {}\n";
        assert_eq!(in_lib(source), ["demo real"]);
    }

    #[test]
    // MU-26: `cfg(not(test))`, `cfg(all(test, ..))`, and `tokio::test` are not test code
    fn mu_26_other_test_like_attributes_stay_production_code() {
        let source = "#[cfg(not(test))]\nmod prod {\n    pub fn kept() {}\n}\n\n#[cfg(all(test, unix))]\nmod both {\n    pub fn all() {}\n}\n\n#[tokio::test]\nasync fn runtime() {}\n\n#[cfg(not(test))]\nfn only_prod() {}\n";
        assert_eq!(
            in_lib(source),
            [
                "demo::prod kept",
                "demo::both all",
                "demo runtime",
                "demo only_prod"
            ]
        );
    }

    #[test]
    // MU-26: `mod tests` without attributes is still skipped, and a normal fn next to it is listed
    fn mu_26_plain_tests_module_is_skipped_and_neighbors_are_listed() {
        let source =
            "pub fn before() {}\n\nmod tests {\n    fn hidden() {}\n}\n\npub fn after() {}\n";
        assert_eq!(in_lib(source), ["demo before", "demo after"]);
    }

    #[test]
    // MU-9: a trait impl for a generic type takes the first type name after `for`
    fn mu_9_rust_impl_for_nested_generic_type_uses_first_type_name() {
        let dir = crate_at("demo");
        let path = make_parents(&dir, "src/lib.rs");
        let source = "impl Trait for Vec<crate::Sample> {\n    fn draw(&self) {}\n}\n";
        assert_eq!(
            listed(source, &path, Some(root_of(&dir))),
            ["demo::Vec draw"]
        );
    }

    #[test]
    // MU-9: src/bin files drop the bin segment; files outside the crate use the crate name
    fn mu_9_rust_bin_and_outside_files_module_paths() {
        let dir = crate_at("demo");
        let bin = make_parents(&dir, "src/bin/tool.rs");
        let bin_fns = functions_in_source("pub fn main_ok() {}\n", &bin, Some(root_of(&dir)));
        assert_eq!(bin_fns[0].namespace, "tool");
        let outside =
            functions_in_source("pub fn loose() {}\n", "/tmp/loose.rs", Some(root_of(&dir)));
        assert_eq!(outside[0].name, "loose");
        let bare = make_parents(&dir, "notes.rs");
        assert_eq!(
            listed("pub fn bare() {}\n", &bare, None),
            ["demo::notes bare"]
        );
    }

    #[test]
    // MU-9: a file outside the crate root gets only the crate name as its module path
    fn mu_9_rust_file_outside_crate_root_uses_crate_name() {
        assert_eq!(
            file_modules(
                Path::new("/tmp/loose.rs"),
                "demo",
                Some(Path::new("/projects/demo")),
            ),
            vec!["demo"]
        );
    }

    #[test]
    // MU-9: crate::module::file::f is the namespace of a free fn in a nested module
    fn mu_9_rust_nested_module_path_for_free_fn() {
        let dir = crate_at("demo");
        let path = make_parents(&dir, "src/game/board.rs");
        let source = "pub fn place() -> i32 { if ready { 1 } else { 0 } }\n";
        assert_eq!(
            listed(source, &path, Some(root_of(&dir))),
            ["demo::game::board place"]
        );
    }

    #[test]
    // MU-9: crate::module::file::Type is the namespace of a method in a nested module
    fn mu_9_rust_method_namespace_is_module_path_and_self_type() {
        let dir = crate_at("demo");
        let path = make_parents(&dir, "src/game/board.rs");
        let source = "impl Board {\n    pub fn place(&mut self) {}\n}\n";
        assert_eq!(
            listed(source, &path, Some(root_of(&dir))),
            ["demo::game::board::Board place"]
        );
    }

    #[test]
    // MU-9 MU-31: start and end lines are 1-based spans, and byte offsets cover the item
    fn mu_9_rust_line_spans_and_byte_offsets() {
        let dir = crate_at("demo");
        let path = make_parents(&dir, "src/lib.rs");
        let source = "pub fn a() {\n    1\n}\n\nimpl S {\n    fn m(&self) {\n    }\n}\n";
        let found = functions_in_source(source, &path, Some(root_of(&dir)));
        let spans: Vec<_> = found
            .iter()
            .map(|f| (f.name.as_str(), f.start_line, f.end_line))
            .collect();
        assert_eq!(spans, vec![("a", 1, 3), ("m", 6, 7)]);
        let texts: Vec<_> = found
            .iter()
            .map(|f| &source[f.start_byte.unwrap_or(0)..f.end_byte.unwrap_or(0)])
            .collect();
        assert_eq!(texts, ["pub fn a() {\n    1\n}", "fn m(&self) {\n    }"]);
    }

    #[test]
    // MU-31: a nested fn item is named by its impl type, methods, and fns, lives in the module
    // namespace of its file or inline module, and a repeated name gets `#N`; closures are not entries
    fn mu_31_rust_nested_fn_items_are_entries() {
        let source = r#"
pub struct Widget;

impl Widget {
    pub fn run(&self, x: i32) -> bool {
        fn helper(y: i32) -> bool {
            fn deep() -> bool {
                true
            }
            y > 1 && deep()
        }
        let closure = |z: i32| {
            fn in_closure() {}
            z > 2
        };
        helper(x) && closure(x)
    }
}

pub fn outer(flag: bool) {
    if flag {
        fn branch() {}
    }
    let _ = |a: i32| a > 1;
}

mod inline {
    pub fn go() {
        fn helper() {}
    }
}

mod other {
    pub fn go() {
        fn helper() {}
    }
}

#[test]
fn plain_check() {
    fn helper() {}
}

#[cfg(test)]
mod unit_tests {
    fn check() {
        fn helper() {}
    }
}

trait Shape {
    fn area(&self) -> i32 {
        fn unit() -> i32 { 1 }
        unit()
    }
}
"#;
        let found = functions_in_source(source, "src/lib.rs", Some("/nonexistent-mu31"));
        let listed: Vec<_> = found
            .iter()
            .map(|f| format!("{} {} {}-{}", f.namespace, f.name, f.start_line, f.end_line))
            .collect();
        assert_eq!(
            listed,
            [
                "crate::Widget run 5-17",
                "crate Widget.run.helper 6-11",
                "crate Widget.run.helper.deep 7-9",
                "crate Widget.run.in_closure 13-13",
                "crate outer 20-25",
                "crate outer.branch 22-22",
                "crate::inline go 28-30",
                "crate::inline go.helper 29-29",
                "crate::other go 34-36",
                "crate::other go.helper#2 35-35",
                "crate area 52-55",
                "crate Shape.area.unit 53-53",
            ]
        );
    }

    #[test]
    // MU-31: a block that no fn encloses, such as an associated const in an impl, makes no entry
    fn mu_31_rust_fn_in_a_block_outside_any_fn_is_not_an_entry() {
        let source = "struct S;\nimpl S {\n    const C: i32 = {\n        fn helper() -> i32 { 1 }\n        helper()\n    };\n}\n";
        assert!(in_lib(source).is_empty());
    }

    /// MU-32, MU-33: the helper names of a trait impl list the type and then the implemented trait, so
    /// two impls on one type do not depend on the order of the source. A trait declaration adds its
    /// own name, and an impl of the same trait with other type arguments takes `#2`.
    #[test]
    fn mu_33_helper_names_in_a_trait_impl_list_the_trait() {
        let source = "struct Widget;
impl fmt::Display for Widget {
    fn fmt(&self) { fn helper() {} }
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
        let names: Vec<String> = functions_in_source(source, "lib.rs", None)
            .into_iter()
            .map(|f| f.name)
            .collect();
        assert_eq!(
            names,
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
    }

    /// MU-33: the self type of an impl is the `type` field. A reference type keeps its receiver.
    #[test]
    fn mu_33_a_reference_self_type_keeps_the_receiver() {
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
        let dir = crate_at("demo");
        make_parents(&dir, "src/lib.rs");
        assert_eq!(
            listed(source, "src/lib.rs", Some(root_of(&dir))),
            [
                "demo::Widget area",
                "demo::Widget show",
                "demo Widget.Show.show.helper",
                "demo::Gadget hide",
                "demo Gadget.Hide.hide.helper",
                "demo area",
            ]
        );
    }
}
