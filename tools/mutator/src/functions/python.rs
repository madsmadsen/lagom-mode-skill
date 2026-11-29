// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of crapper languages/python.py without complexity. A nested function is its own entry
//! (MU-31). A route call that decorates a nested function gives it a route label (MU-33).

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::{children, claim, dotted, named_ancestors, strip_src};
use crate::model::Function;
use crate::ts::{child_of_type, descendants, end_line, node_text, parse, start_line};

const ROUTE_VERBS: &[&str] = &[
    "get",
    "post",
    "put",
    "patch",
    "delete",
    "head",
    "options",
    "trace",
    "websocket",
];
const ROUTE_RULES: &[&str] = &["route", "api_route"];
const PATH_KEYWORDS: &[&str] = &["path", "rule"];

/// Functions, methods, and nested functions of a Python source file, in source order (MU-9, MU-31).
pub fn functions_in_source(source: &str, path: &str, source_root: Option<&str>) -> Vec<Function> {
    let Some(tree) = parse(source, "python") else {
        return Vec::new();
    };
    let data = source.as_bytes();
    let module = module_namespace(path, source_root);
    let nodes: Vec<Node> = descendants(tree.root_node())
        .into_iter()
        .filter(|node| node.kind() == "function_definition")
        .collect();
    let mut used = HashSet::new();
    let labels = route_labels(data, &nodes, &mut used);
    nodes
        .into_iter()
        .filter_map(|node| function_entry(data, node, &module, &mut used, &labels))
        .collect()
}

/// The name and namespace of a function entry. A nested function lives in the module namespace.
/// Its name is its route label (MU-33), else the names of its enclosing functions and classes,
/// then its own name (MU-31). A route entry keeps the name of its handler as its declared
/// identifier (MU-34).
fn function_entry(
    data: &[u8],
    node: Node,
    module: &str,
    used: &mut HashSet<String>,
    labels: &HashMap<usize, String>,
) -> Option<Function> {
    let own = node_text(data, child_of_type(node, &["identifier"])?);
    let route = is_nested_function(node) && labels.contains_key(&node.id());
    let (name, namespace) = if is_nested_function(node) {
        let name = match labels.get(&node.id()) {
            Some(label) => label.clone(),
            None => {
                let scopes = named_ancestors(
                    data,
                    node,
                    &["class_definition", "function_definition"],
                    &["identifier"],
                );
                claim(used, dotted(&scopes, own))
            }
        };
        (name, module.to_string())
    } else {
        let classes = named_ancestors(data, node, &["class_definition"], &["identifier"]);
        let namespace = std::iter::once(module)
            .chain(classes.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(".");
        (own.to_string(), namespace)
    };
    Some(Function {
        name,
        namespace,
        start_line: start_line(node),
        end_line: end_line(node),
        start_byte: None,
        end_byte: None,
        declared: route.then(|| own.to_string()),
        storage: None,
    })
}

fn ancestors<'t>(node: Node<'t>) -> impl Iterator<Item = Node<'t>> {
    std::iter::successors(node.parent(), |current| current.parent())
}

/// A function inside another function, unless it is a method of a class.
fn is_nested_function(node: Node) -> bool {
    ancestors(node)
        .find(|ancestor| matches!(ancestor.kind(), "class_definition" | "function_definition"))
        .is_some_and(|ancestor| ancestor.kind() == "function_definition")
}

/// Text of a string's children, without the quote marks.
fn string_body(data: &[u8], node: Node) -> String {
    children(node)
        .into_iter()
        .filter(|child| !matches!(child.kind(), "string_start" | "string_end"))
        .map(|child| node_text(data, child))
        .collect()
}

/// Value of the first keyword argument whose name is in `names`.
fn keyword<'t>(data: &[u8], arguments: Node<'t>, names: &[&str]) -> Option<Node<'t>> {
    children(arguments)
        .into_iter()
        .find(|child| {
            child.kind() == "keyword_argument"
                && child
                    .child_by_field_name("name")
                    .is_some_and(|name| names.contains(&node_text(data, name)))
        })
        .and_then(|child| child.child_by_field_name("value"))
}

/// The argument that gives the URL path: the first positional one, else a `path` or `rule` keyword.
fn path_argument<'t>(data: &[u8], arguments: Node<'t>) -> Option<Node<'t>> {
    let first = children(arguments)
        .into_iter()
        .find(|child| child.is_named() && child.kind() != "comment");
    match first {
        Some(first) if first.kind() != "keyword_argument" => Some(first),
        _ => keyword(data, arguments, PATH_KEYWORDS),
    }
}

/// The URL path an argument names, or None when the argument is not a URL path.
fn route_path(data: &[u8], node: Node) -> Option<String> {
    match node.kind() {
        "identifier" | "attribute" => Some(node_text(data, node).to_string()),
        "string" => url_string(data, node),
        _ => None,
    }
}

/// A string is a URL path when it has an interpolation, is empty, or starts with `/`.
fn url_string(data: &[u8], node: Node) -> Option<String> {
    let path = string_body(data, node);
    let is_path = child_of_type(node, &["interpolation"]).is_some()
        || path.is_empty()
        || path.starts_with('/');
    is_path.then_some(path)
}

/// The upper-case HTTP verbs of a `methods` list, joined by `|`.
fn listed_verbs(data: &[u8], listed: Node) -> String {
    children(listed)
        .into_iter()
        .filter(|item| item.kind() == "string")
        .map(|item| string_body(data, item).to_uppercase())
        .collect::<Vec<_>>()
        .join("|")
}

/// The verbs a route call names. A `route` or `api_route` call without `methods` is GET.
fn route_verbs(data: &[u8], method: &str, arguments: Node) -> String {
    if !ROUTE_RULES.contains(&method) {
        return method.to_uppercase();
    }
    let listed = keyword(data, arguments, &["methods"])
        .map(|node| listed_verbs(data, node))
        .unwrap_or_default();
    if listed.is_empty() {
        "GET".to_string()
    } else {
        listed
    }
}

/// The method name and arguments of a decorator `@<object>.<method>(...)` with a route method.
fn route_call<'a, 't>(data: &'a [u8], decorator: Node<'t>) -> Option<(&'a str, Node<'t>)> {
    let call = child_of_type(decorator, &["call"])?;
    let callee = call
        .child_by_field_name("function")
        .filter(|node| node.kind() == "attribute")?;
    let method = node_text(data, callee.child_by_field_name("attribute")?);
    let arguments = call.child_by_field_name("arguments")?;
    (ROUTE_VERBS.contains(&method) || ROUTE_RULES.contains(&method)).then_some((method, arguments))
}

/// `GET /users` for a decorator that is a route call with a URL path, else None.
fn route_label(data: &[u8], decorator: Node) -> Option<String> {
    let (method, arguments) = route_call(data, decorator)?;
    let path = path_argument(data, arguments).and_then(|node| route_path(data, node))?;
    let verbs = route_verbs(data, method, arguments);
    Some(if path.is_empty() {
        verbs
    } else {
        format!("{verbs} {path}")
    })
}

/// `GET /users` for a function that a route decorator marks as a route handler, else None.
fn route(data: &[u8], node: Node) -> Option<String> {
    let parent = node
        .parent()
        .filter(|parent| parent.kind() == "decorated_definition")?;
    children(parent)
        .into_iter()
        .filter(|child| child.kind() == "decorator")
        .find_map(|decorator| route_label(data, decorator))
}

/// Each nested route label, claimed in source order, keyed by node ID. These labels join `used`
/// before any lexical name, so a route handler keeps its label and a colliding lexical name
/// takes the next suffix (MU-33, CR-22).
fn route_labels(data: &[u8], nodes: &[Node], used: &mut HashSet<String>) -> HashMap<usize, String> {
    nodes
        .iter()
        .filter(|node| is_nested_function(**node))
        .filter_map(|node| route(data, *node).map(|label| (node.id(), claim(used, label))))
        .collect()
}

fn module_namespace(path: &str, source_root: Option<&str>) -> String {
    let normalized = path.replace('\\', "/");
    let relative = strip_module_suffix(strip_src(strip_root(&normalized, source_root)));
    if relative.is_empty() {
        "__init__".to_string()
    } else {
        relative.replace('/', ".")
    }
}

fn strip_root<'a>(relative: &'a str, source_root: Option<&str>) -> &'a str {
    let root = source_root.unwrap_or("").replace('\\', "/");
    let root = root.trim_end_matches('/');
    if !root.is_empty()
        && root != "."
        && let Some(rest) = relative
            .strip_prefix(root)
            .and_then(|r| r.strip_prefix('/'))
    {
        return rest;
    }
    relative.strip_prefix("./").unwrap_or(relative)
}

fn strip_module_suffix(relative: &str) -> &str {
    let relative = relative.strip_suffix(".py").unwrap_or(relative);
    if let Some(rest) = relative.strip_suffix("/__init__") {
        return rest;
    }
    if relative == "__init__" { "" } else { relative }
}

#[cfg(test)]
mod tests {
    use super::functions_in_source;

    /// `namespace name` for every function, in order.
    fn listed(source: &str, path: &str, root: Option<&str>) -> Vec<String> {
        functions_in_source(source, path, root)
            .iter()
            .map(|f| format!("{} {}", f.namespace, f.name))
            .collect()
    }

    #[test]
    // MU-9 MU-31: module functions, class methods, async defs, and a nested function as its own entry
    fn mu_9_python_method_namespace_and_nested_function_is_its_own_entry() {
        let source = r#"
def choose(x, ready):
    if x > 0 and x < 10:
        return 1
    elif x == 0 or ready:
        return 0
    for i in xs:
        if i == 2:
            return i
    while ready:
        break
    try:
        return x
    except ValueError:
        return 0
    except KeyError:
        return -1
    match x:
        case 1:
            return 1
        case 2 | 3:
            return 2
        case _:
            return 0
    return x if x > 0 else 0

class Box:
    def open(self, flag=False):
        return 1 if flag else 0

    @staticmethod
    def shut(self):
        xs = [n for n in range(3) if n]
        return xs

def outer():
    def inner(n):
        if n:
            return 1
        return 0
    return inner(1)

async def load():
    if True:
        return 1
"#;
        assert_eq!(
            listed(source, "src/demo/box.py", Some("/proj")),
            [
                "demo.box choose",
                "demo.box.Box open",
                "demo.box.Box shut",
                "demo.box outer",
                "demo.box outer.inner",
                "demo.box load",
            ]
        );
    }

    #[test]
    // MU-9: a class nested in a class gets the full dotted namespace; a class in a function is kept
    fn mu_9_python_nested_class_method_is_its_own_entry() {
        let source = r#"
class Outer:
    class Inner:
        def tick(self, ready, ok):
            if ready and ok:
                return 1
            return 0

def factory():
    class Hidden:
        def secret(self):
            if True:
                return 1
            return 0
    return Hidden()
"#;
        assert_eq!(
            listed(source, "src/demo/sample.py", Some("/proj")),
            [
                "demo.sample.Outer.Inner tick",
                "demo.sample factory",
                "demo.sample.Hidden secret",
            ]
        );
    }

    #[test]
    // MU-9: namespace strips the project root, a leading ./, and src/; __init__ maps to its package
    fn mu_9_python_namespace_strips_roots_src_and_init() {
        let source = "def f():\n    return 1\n";
        assert_eq!(
            listed(source, "/proj/src/demo/app.py", Some("/proj")),
            ["demo.app f"]
        );
        assert_eq!(
            listed(source, "./src/demo/app.py", Some(".")),
            ["demo.app f"]
        );
        assert_eq!(listed(source, "pkg/src/demo/__init__.py", None), ["demo f"]);
        assert_eq!(listed(source, "__init__.py", None), ["__init__ f"]);
    }

    #[test]
    // MU-9: a non-empty project root is stripped from the path when no src/ segment follows it
    fn mu_9_python_project_root_is_stripped_without_src() {
        let source = "def f():\n    return 1\n";
        assert_eq!(
            listed(source, "/proj/demo/app.py", Some("/proj")),
            ["demo.app f"]
        );
    }

    #[test]
    // MU-9: strings and comments are not functions; a package __init__ names its package
    fn mu_9_python_strings_and_comments_add_no_functions() {
        let source = r#"
def literal():
    """if and or for while except"""
    text = "if x and y"
    # if x: return 1
    return text
"#;
        assert_eq!(
            listed(source, "src/demo/__init__.py", Some("/proj")),
            ["demo literal"]
        );
    }

    #[test]
    // MU-9: a class __init__ method is a method entry named __init__ in its class namespace
    fn mu_9_python_init_method_is_a_method_of_its_class() {
        let source = "class Box:\n    def __init__(self, n):\n        self.n = n\n";
        assert_eq!(
            listed(source, "src/demo/box.py", Some("/proj")),
            ["demo.box.Box __init__"]
        );
    }

    #[test]
    // MU-9: start and end lines are 1-based spans; byte offsets are not set for Python
    fn mu_9_python_line_spans_without_byte_offsets() {
        let source = "def a():\n    return 1\n\nclass C:\n    def m(self):\n        return 2\n";
        let found = functions_in_source(source, "src/demo/spans.py", Some("/proj"));
        let spans: Vec<_> = found
            .iter()
            .map(|f| (f.name.as_str(), f.start_line, f.end_line))
            .collect();
        assert_eq!(spans, vec![("a", 1, 2), ("m", 5, 6)]);
        assert!(
            found
                .iter()
                .all(|f| f.start_byte.is_none() && f.end_byte.is_none())
        );
    }

    #[test]
    // MU-31: a nested function is named by its enclosing functions and classes, in the module
    // namespace, with `#N` for a repeated name; its decorators stay with the enclosing function
    fn mu_31_python_nested_names_use_enclosing_scopes_and_suffixes() {
        let source = r#"
class Box:
    def open(self):
        @wrap(debug or verbose)
        async def helper(x):
            if x:
                def leaf():
                    return 1
                return leaf()
        async def helper():
            return 0

def outer():
    def inner():
        return 1

def outer():
    def inner():
        return 2
"#;
        let found = functions_in_source(source, "src/demo/api.py", Some("/proj"));
        let spans: Vec<_> = found
            .iter()
            .map(|f| format!("{} {} {}-{}", f.namespace, f.name, f.start_line, f.end_line))
            .collect();
        assert_eq!(
            spans,
            [
                "demo.api.Box open 3-11",
                "demo.api Box.open.helper 5-9",
                "demo.api Box.open.helper.leaf 7-8",
                "demo.api Box.open.helper#2 10-11",
                "demo.api outer 13-15",
                "demo.api outer.inner 14-15",
                "demo.api outer 17-19",
                "demo.api outer.inner#2 18-19",
            ]
        );
    }

    #[test]
    // MU-33 (CR-22): a route call that decorates a nested function gives it a route label: the
    // verbs in capitals, a space, and the path. Without a path, the label is the verbs.
    fn mu_33_python_route_call_gives_a_nested_function_its_label() {
        let source = r#"
def build(app):
    @app.get("/users/{id}", response_model=User)
    async def user(id):
        return id

    @app.route("/sync", methods=["get", "post"])
    def sync():
        return 1

    @app.api_route(path="/p")
    def keyword():
        return 2

    @app.get(f"{PREFIX}/items")
    def fstring():
        return 3

    @app.delete(PATHS.user)
    def remove():
        return 4

    @app.get("")
    def root():
        return 5

    @app.websocket("/ws")
    def sock():
        return 6

    @app.route(rule="/r", methods=[])
    def rule():
        return 7
"#;
        let found = functions_in_source(source, "src/demo/api.py", Some("/proj"));
        let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "build",
                "GET /users/{id}",
                "GET|POST /sync",
                "GET /p",
                "GET {PREFIX}/items",
                "DELETE PATHS.user",
                "GET",
                "WEBSOCKET /ws",
                "GET /r"
            ]
        );
        assert!(found.iter().all(|f| f.namespace == "demo.api"));
    }

    #[test]
    // MU-33 (CR-22): a call that is no route call with a URL path gives no label. A top-level
    // handler and a method keep their names.
    fn mu_33_python_other_decorators_give_no_label() {
        let source = r#"
@app.get("/health")
def health():
    return 1

class Service:
    @app.get("/m")
    def method(self):
        return 2

def build(app):
    @mock.patch("pkg.mod.attr")
    def patched():
        return 3

    @app.get("relative")
    def rel():
        return 4

    @app.get()
    def none():
        return 5

    @get("/x")
    def bare():
        return 6

    @app.get(prefix + "/x")
    def added():
        return 7

    @app.options(
        # note
        "/o",
    )
    def commented():
        return 8
"#;
        let found = functions_in_source(source, "src/demo/api.py", Some("/proj"));
        let names: Vec<&str> = found.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "health",
                "method",
                "build",
                "build.patched",
                "build.rel",
                "build.none",
                "build.bare",
                "build.added",
                "OPTIONS /o"
            ]
        );
    }

    #[test]
    // MU-33 (CR-22): a route label claims its name before any lexical name, so the route handler
    // keeps the plain label in both declaration orders and the lexical name takes the next suffix.
    // A repeated label gets `#2`.
    fn mu_33_python_route_label_outranks_a_lexical_name() {
        let source = r#"
def OUTER():
    def INNER():
        return 1

def build(app):
    @app.route("", methods=["OUTER.INNER"])
    def register():
        return 2

    @app.route("", methods=["OUTER.INNER"])
    def enroll():
        return 3

def OUTER():
    def INNER():
        return 4
"#;
        let found = functions_in_source(source, "src/demo/api.py", Some("/proj"));
        let names: Vec<(&str, usize)> = found
            .iter()
            .map(|f| (f.name.as_str(), f.start_line))
            .collect();
        assert_eq!(
            names,
            [
                ("OUTER", 2),
                ("OUTER.INNER#3", 3),
                ("build", 6),
                ("OUTER.INNER", 8),
                ("OUTER.INNER#2", 12),
                ("OUTER", 15),
                ("OUTER.INNER#4", 16),
            ]
        );
    }
}
