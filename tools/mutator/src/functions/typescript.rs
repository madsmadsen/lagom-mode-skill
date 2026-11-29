// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of crapper languages/typescript.py.

use std::collections::HashSet;

use tree_sitter::Node;

use super::{children, claim, dotted, named_ancestors, strip_src};
use crate::model::Function;
use crate::ts::{child_of_type, descendants, end_line, node_text, parse, start_line};

type Found = Vec<(usize, Function)>;

const FUNCTION_TYPES: &[&str] = &[
    "function_declaration",
    "generator_function_declaration",
    "method_definition",
    "arrow_function",
    "function_expression",
    "generator_function",
];
const ROUTE_METHODS: &[&str] = &[
    "get", "post", "put", "patch", "delete", "head", "options", "all", "use",
];
/// A route callback is only an arrow function or a function expression.
const CALLBACKS: &[&str] = &["arrow_function", "function_expression"];
/// The function values that a declarator or a class field can bind.
const VALUE_FUNCTIONS: &[&str] = &[
    "arrow_function",
    "function_expression",
    "generator_function",
];
const DEFAULT_FUNCTIONS: &[&str] = &[
    "function_declaration",
    "function_expression",
    "generator_function",
    "generator_function_declaration",
];
const JS_SUFFIXES: &[&str] = &[".jsx", ".mjs", ".cjs", ".js"];
const SCRIPT_SUFFIXES: &[&str] = &[".tsx", ".mts", ".cts", ".jsx", ".mjs", ".cjs", ".ts", ".js"];

/// A route callback waiting for its label, which is claimed in start-byte order.
struct Route<'t> {
    callback: Node<'t>,
    method: &'static str,
    path: Option<String>,
}

/// Functions, class methods, arrow declarators, class fields, object methods, `export default`
/// functions, Express route callbacks, and named functions inside functions, by start byte
/// (MU-33 gives the rules of crapper for each of these).
pub fn functions_in_source(source: &str, path: &str, project_root: Option<&str>) -> Vec<Function> {
    let Some(tree) = parse(source, grammar(path)) else {
        return Vec::new();
    };
    let data = source.as_bytes();
    let module = module_namespace(path, project_root);
    let mut found = Vec::new();
    let mut routes = Vec::new();
    let mut used = HashSet::new();
    for node in descendants(tree.root_node()) {
        visit(&mut found, &mut routes, &mut used, data, &module, node);
    }
    append_routes(&mut found, routes, &module);
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, function)| function).collect()
}

fn visit<'t>(
    found: &mut Found,
    routes: &mut Vec<Route<'t>>,
    used: &mut HashSet<String>,
    data: &[u8],
    module: &str,
    node: Node<'t>,
) {
    match node.kind() {
        "function_declaration" | "generator_function_declaration" => {
            append_function(found, data, node, module);
            append_nested(found, used, data, node, module);
        }
        "arrow_function" | "function_expression" | "generator_function" => {
            append_nested(found, used, data, node, module);
        }
        "method_definition" => append_method(found, data, node, module),
        "lexical_declaration" | "variable_declaration" => {
            append_arrows(found, data, node, module);
        }
        "public_field_definition" | "field_definition" => {
            append_field(found, data, node, module);
        }
        "export_statement" => append_default_export(found, node, module),
        "call_expression" => collect_routes(routes, data, node),
        _ => {}
    }
}

fn grammar(path: &str) -> &'static str {
    if path.ends_with(".tsx") {
        "tsx"
    } else if JS_SUFFIXES.iter().any(|suffix| path.ends_with(*suffix)) {
        "javascript"
    } else {
        "typescript"
    }
}

fn module_namespace(path: &str, project_root: Option<&str>) -> String {
    let relative = path.replace('\\', "/");
    let relative = strip_src(strip_root_prefix(&relative, project_root));
    strip_script_suffix(relative).replace('/', ".")
}

fn strip_root_prefix<'a>(relative: &'a str, project_root: Option<&str>) -> &'a str {
    let root = project_root.unwrap_or("").replace('\\', "/");
    let root = root.trim_end_matches('/');
    let under_root = match root {
        "" | "." => None,
        _ => relative.strip_prefix(&format!("{root}/")),
    };
    under_root.unwrap_or_else(|| relative.strip_prefix("./").unwrap_or(relative))
}

fn strip_script_suffix(relative: &str) -> &str {
    SCRIPT_SUFFIXES
        .iter()
        .find_map(|suffix| relative.strip_suffix(*suffix))
        .unwrap_or(relative)
}

fn inside_function(node: Node) -> bool {
    std::iter::successors(node.parent(), |ancestor| ancestor.parent())
        .any(|ancestor| FUNCTION_TYPES.contains(&ancestor.kind()))
}

fn has_body(node: Node) -> bool {
    child_of_type(node, &["statement_block"]).is_some()
}

fn push(found: &mut Found, node: Node, name: &str, namespace: &str) {
    found.push((
        node.start_byte(),
        Function {
            name: name.to_owned(),
            namespace: namespace.to_owned(),
            start_line: start_line(node),
            end_line: end_line(node),
            start_byte: Some(node.start_byte()),
            end_byte: Some(node.end_byte()),
            declared: None,
            storage: None,
        },
    ));
}

/// A route callback has no name of its own, so its declared identifier is empty (MU-34).
fn push_route(found: &mut Found, node: Node, label: &str, namespace: &str) {
    push(found, node, label, namespace);
    if let Some((_, entry)) = found.last_mut() {
        entry.declared = Some(String::new());
    }
}

/// A function declaration with a body that no function encloses (CR-8).
fn append_function(found: &mut Found, data: &[u8], node: Node, module: &str) {
    if inside_function(node) || !has_body(node) {
        return;
    }
    if let Some(ident) = child_of_type(node, &["identifier"]) {
        push(found, node, node_text(data, ident), module);
    }
}

fn class_namespace(data: &[u8], node: Node, module: &str) -> Option<String> {
    let classes = named_ancestors(
        data,
        node,
        &["class_declaration", "abstract_class_declaration"],
        &["type_identifier", "identifier"],
    );
    (!classes.is_empty()).then(|| format!("{module}.{}", classes.join(".")))
}

/// The namespace of a method in an object literal that a declaration outside a function holds,
/// such as `shapes.store` (CR-21).
fn object_namespace(data: &[u8], method: Node, module: &str) -> Option<String> {
    let object = method.parent().filter(|parent| parent.kind() == "object")?;
    let declarator = object
        .parent()
        .filter(|parent| parent.kind() == "variable_declarator")?;
    let declaration = declarator.parent().filter(|parent| {
        matches!(
            parent.kind(),
            "lexical_declaration" | "variable_declaration"
        )
    })?;
    if inside_function(declaration) {
        return None;
    }
    let variable = child_of_type(declarator, &["identifier"])?;
    Some(format!("{module}.{}", node_text(data, variable)))
}

fn append_method(found: &mut Found, data: &[u8], node: Node, module: &str) {
    if !has_body(node) {
        return;
    }
    let Some(ident) = child_of_type(node, &["property_identifier", "identifier"]) else {
        return;
    };
    let Some(namespace) =
        class_namespace(data, node, module).or_else(|| object_namespace(data, node, module))
    else {
        return;
    };
    push(found, node, node_text(data, ident), &namespace);
}

fn arrow_name<'a>(data: &'a [u8], declarator: Node) -> Option<&'a str> {
    let ident = child_of_type(declarator, &["identifier"])?;
    child_of_type(declarator, VALUE_FUNCTIONS)?;
    Some(node_text(data, ident))
}

/// A `var`, `const`, or `let` declarator that names an arrow function or function expression,
/// when no function encloses the declaration (CR-21).
fn append_arrows(found: &mut Found, data: &[u8], node: Node, module: &str) {
    if inside_function(node) {
        return;
    }
    for declarator in children(node)
        .into_iter()
        .filter(|child| child.kind() == "variable_declarator")
    {
        if let Some(name) = arrow_name(data, declarator) {
            push(found, declarator, name, module);
        }
    }
}

/// A class field that holds an arrow function or a function expression, when no function
/// encloses the field. The namespace is the class namespace (CR-21).
fn append_field(found: &mut Found, data: &[u8], node: Node, module: &str) {
    if inside_function(node) || child_of_type(node, VALUE_FUNCTIONS).is_none() {
        return;
    }
    let Some(ident) = child_of_type(node, &["property_identifier"]) else {
        return;
    };
    if let Some(namespace) = class_namespace(data, node, module) {
        push(found, node, node_text(data, ident), &namespace);
    }
}

/// An `export default` function with no name is the entry `default` (CR-21).
fn append_default_export(found: &mut Found, node: Node, module: &str) {
    if child_of_type(node, &["default"]).is_none() {
        return;
    }
    let Some(function) = child_of_type(node, DEFAULT_FUNCTIONS) else {
        return;
    };
    if child_of_type(function, &["identifier"]).is_none() && has_body(function) {
        push(found, function, "default", module);
    }
}

fn expression(node: Node) -> Option<Node> {
    let mut current = node;
    while current.kind() == "parenthesized_expression" {
        current = children(current)
            .into_iter()
            .find(|child| !matches!(child.kind(), "(" | ")"))?;
    }
    Some(current)
}

fn call_callee(call: Node) -> Option<Node> {
    children(call)
        .into_iter()
        .find(|child| child.kind() != "arguments")
}

fn property_name<'a>(data: &'a [u8], node: Option<Node>) -> Option<&'a str> {
    let member = node.filter(|node| node.kind() == "member_expression")?;
    child_of_type(member, &["property_identifier"]).map(|ident| node_text(data, ident))
}

fn route_method(data: &[u8], call: Node) -> Option<&'static str> {
    let lowered = property_name(data, call_callee(call))?.to_lowercase();
    ROUTE_METHODS
        .iter()
        .copied()
        .find(|method| *method == lowered)
}

fn literal_text(data: &[u8], node: Node) -> Option<String> {
    match node.kind() {
        "string" => Some(
            children(node)
                .into_iter()
                .filter(|child| child.kind() == "string_fragment")
                .map(|child| node_text(data, child))
                .collect(),
        ),
        "template_string" => node_text(data, node)
            .strip_prefix('`')?
            .strip_suffix('`')
            .map(str::to_owned),
        _ => None,
    }
}

fn string_argument(data: &[u8], call: Node) -> Option<String> {
    let arguments = child_of_type(call, &["arguments"])?;
    children(arguments)
        .into_iter()
        .filter_map(expression)
        .find_map(|expr| literal_text(data, expr))
}

/// Path from a preceding `.route("/path")` in a chained call.
fn path_from_route(data: &[u8], start: Option<Node>) -> Option<String> {
    let mut current = start?;
    loop {
        match current.kind() {
            "member_expression" => current = children(current).into_iter().next()?,
            "call_expression" => {
                let callee = call_callee(current);
                if property_name(data, callee) == Some("route") {
                    return string_argument(data, current);
                }
                current = callee?;
            }
            _ => return None,
        }
    }
}

fn callbacks(call: Node) -> Vec<Node> {
    let Some(arguments) = child_of_type(call, &["arguments"]) else {
        return Vec::new();
    };
    children(arguments)
        .into_iter()
        .filter_map(expression)
        .filter(|expr| CALLBACKS.contains(&expr.kind()))
        .collect()
}

fn collect_routes<'t>(routes: &mut Vec<Route<'t>>, data: &[u8], call: Node<'t>) {
    let Some(method) = route_method(data, call) else {
        return;
    };
    let found = callbacks(call);
    if found.is_empty() {
        return;
    }
    let path = string_argument(data, call)
        .filter(|route| !route.is_empty())
        .or_else(|| path_from_route(data, call_callee(call)));
    routes.extend(found.into_iter().map(|callback| Route {
        callback,
        method,
        path: path.clone(),
    }));
}

fn route_label(method: &str, path: Option<&str>) -> String {
    let label = method.to_uppercase();
    match path {
        Some(path) if !path.is_empty() => format!("{label} {path}"),
        _ => label,
    }
}

/// Claims each route label in start-byte order. The labels have their own claim set: a nested
/// name always holds a dot, and no route label does (CR-30).
fn append_routes(found: &mut Found, mut routes: Vec<Route>, module: &str) {
    routes.sort_by_key(|route| route.callback.start_byte());
    let mut used = HashSet::new();
    for route in &routes {
        let label = route_label(route.method, route.path.as_deref());
        let name = claim(&mut used, label);
        push_route(found, route.callback, &name, module);
    }
}

/// The name node that a variable declarator or a class field gives to the function value `node`.
fn bound_name_node(node: Node) -> Option<Node> {
    let parent = node.parent()?;
    match parent.kind() {
        "variable_declarator" => child_of_type(parent, &["identifier"]),
        "public_field_definition" | "field_definition" => {
            child_of_type(parent, &["property_identifier"])
        }
        _ => None,
    }
}

/// The name that `ancestor` gives to the functions inside it: a class, a function, a method, or
/// an arrow or function expression that a declarator or a class field names. Other callbacks give
/// no name.
fn scope_name(data: &[u8], ancestor: Node) -> Option<String> {
    let name_of = |node: Node, kinds: &[&str]| {
        child_of_type(node, kinds).map(|ident| node_text(data, ident).to_owned())
    };
    match ancestor.kind() {
        "class_declaration" | "abstract_class_declaration" => {
            name_of(ancestor, &["type_identifier", "identifier"])
        }
        "function_declaration" | "generator_function_declaration" => {
            name_of(ancestor, &["identifier"])
        }
        "method_definition" => name_of(ancestor, &["property_identifier", "identifier"]),
        "arrow_function" | "function_expression" | "generator_function" => {
            bound_name_node(ancestor).map(|ident| node_text(data, ident).to_owned())
        }
        _ => None,
    }
}

/// The lexical name and the entry node of a function declaration, or of an arrow function or
/// function expression that a declarator binds, inside a function (MU-31). None for anything
/// else, and for a function that only anonymous callbacks enclose: the name needs one named
/// function, method, or class around it (MU-33).
fn nested_name<'t>(data: &[u8], node: Node<'t>) -> Option<(String, Node<'t>)> {
    let (own, entry) = match node.kind() {
        "function_declaration" | "generator_function_declaration" if has_body(node) => {
            (node_text(data, child_of_type(node, &["identifier"])?), node)
        }
        "arrow_function" | "function_expression" | "generator_function" => {
            let declarator = node
                .parent()
                .filter(|parent| parent.kind() == "variable_declarator")?;
            (node_text(data, bound_name_node(node)?), declarator)
        }
        _ => return None,
    };
    if !inside_function(node) {
        return None;
    }
    let mut scopes: Vec<String> =
        std::iter::successors(node.parent(), |ancestor| ancestor.parent())
            .filter_map(|ancestor| scope_name(data, ancestor))
            .collect();
    if scopes.is_empty() {
        return None;
    }
    scopes.reverse();
    Some((dotted(&scopes, own), entry))
}

/// Gives a nested function its name, in source order. A repeated name gets the lowest free `#N`.
fn append_nested(
    found: &mut Found,
    used: &mut HashSet<String>,
    data: &[u8],
    node: Node,
    module: &str,
) {
    if let Some((name, entry)) = nested_name(data, node) {
        push(found, entry, &claim(used, name), module);
    }
}

#[cfg(test)]
mod tests {
    use super::functions_in_source;
    use crate::model::Function;

    const BOX: &str = r#"
export function choose(x: number): number {
  if (x > 0 && x < 10) return 1;
  for (let i = 0; i < x; i++) {
    if (i === 2) return i;
  }
  try {
    return x;
  } catch (e) {
    return 0;
  }
  return x > 0 ? 1 : 0;
}

export class Box {
  open(flag?: boolean): number {
    return flag ? 1 : 0;
  }
}

const arrow = (n: number) => (n > 0 ? n : 0);

function outer() {
  function inner(n: number) {
    if (n) return 1;
    return 0;
  }
  return inner(1);
}
"#;

    const TSX: &str = r#"
export function View(ok: boolean, ready: boolean) {
  return ok && ready ? 1 : 0;
}
"#;

    const NULLISH: &str = r#"
export function choose(a, b, c) {
  return a ?? b?.c ?? c?.() ?? c?.[0];
}
export function text() {
  return "a ?? b?.c";
}
"#;

    const ROUTES: &str = r#"
export function mount(app) {
  const extra = [1].map((n) => (n ? 1 : 0));
  app.get("/users", (req, res) => {
    if (req.query.q) return 1;
    return 0;
  });
  app.post("/users", function (req, res) {
    return req.body ?? {};
  });
  app.use((req, res, next) => next());
  app.route("/items").get((req, res) => res.send(1)).post((req, res) => res.send(2));
  return extra;
}
app.get("/health", async (req, res) => res.send(req.query.ok ?? "no"));
app.get("/users", (req, res, next) => next(), (req, res) => res.send(req.id ?? 0));
app.delete(`/users/${id}`, ((req, res) => res.send(1)));
"#;

    const NESTED: &str = r#"
function outer() {
  const values = [1].map((n) => (n ? 1 : 0));
  return values;
}
"#;

    const JS: &str = r#"
export function choose(a, b, c) {
  return a ?? b?.c ?? c?.() ?? c?.[0];
}
app.get("/users", (req, res) => req.id ?? 0);
"#;

    fn entries(functions: &[Function]) -> Vec<(&str, &str)> {
        functions
            .iter()
            .map(|f| (f.namespace.as_str(), f.name.as_str()))
            .collect()
    }

    fn names(functions: &[Function]) -> Vec<&str> {
        functions.iter().map(|f| f.name.as_str()).collect()
    }

    fn lines(functions: &[Function]) -> Vec<(usize, usize)> {
        functions
            .iter()
            .map(|f| (f.start_line, f.end_line))
            .collect()
    }

    fn text_of<'a>(source: &'a str, function: &Function) -> &'a str {
        &source[function.start_byte.unwrap_or(0)..function.end_byte.unwrap_or(0)]
    }

    /// MU-9: functions, class methods (`module.Class`), and arrow declarators are separate
    /// entries with their line spans, and a nested function declaration is its own entry (MU-31).
    #[test]
    fn mu_9_function_class_method_and_arrow_are_separate_entries() {
        let functions = functions_in_source(BOX, "src/demo/box.ts", Some("/proj"));
        assert_eq!(
            entries(&functions),
            [
                ("demo.box", "choose"),
                ("demo.box.Box", "open"),
                ("demo.box", "arrow"),
                ("demo.box", "outer"),
                ("demo.box", "outer.inner"),
            ]
        );
        assert_eq!(
            lines(&functions),
            [(2, 13), (16, 18), (21, 21), (23, 29), (24, 27)]
        );
    }

    /// MU-9: byte spans cover the function, method, and arrow declarator nodes exactly.
    #[test]
    fn mu_9_byte_spans_cover_the_node_text() {
        let functions = functions_in_source(BOX, "src/demo/box.ts", Some("/proj"));
        let choose = text_of(BOX, &functions[0]);
        assert!(choose.starts_with("function choose(x: number): number {"));
        assert!(choose.ends_with("return x > 0 ? 1 : 0;\n}"));
        assert_eq!(
            text_of(BOX, &functions[1]),
            "open(flag?: boolean): number {\n    return flag ? 1 : 0;\n  }"
        );
        assert_eq!(
            text_of(BOX, &functions[2]),
            "arrow = (n: number) => (n > 0 ? n : 0)"
        );
    }

    /// MU-9: a .tsx file is parsed with the TSX grammar and keeps its module namespace.
    #[test]
    fn mu_9_tsx_file_is_parsed_and_namespaced() {
        let functions = functions_in_source(TSX, "src/ui/view.tsx", Some("/proj"));
        assert_eq!(entries(&functions), [("ui.view", "View")]);
        assert_eq!(lines(&functions), [(2, 4)]);
    }

    /// MU-9: nullish and optional-chain bodies are entries; string text is not code.
    #[test]
    fn mu_9_nullish_and_optional_chain_functions_are_found() {
        let functions = functions_in_source(NULLISH, "src/demo/box.ts", Some("/proj"));
        assert_eq!(names(&functions), ["choose", "text"]);
        assert_eq!(lines(&functions), [(2, 4), (5, 7)]);
    }

    /// MU-9: Express handlers are entries named by method and path; the parent keeps its span.
    #[test]
    fn mu_9_express_handlers_are_entries_and_leave_the_parent() {
        let functions = functions_in_source(ROUTES, "src/demo/routes.ts", Some("/proj"));
        assert_eq!(
            names(&functions),
            [
                "mount",
                "GET /users",
                "POST /users",
                "USE",
                "GET /items",
                "POST /items",
                "GET /health",
                "GET /users#2",
                "GET /users#3",
                "DELETE /users/${id}",
            ]
        );
        assert!(functions.iter().all(|f| f.namespace == "demo.routes"));
        assert_eq!(
            lines(&functions),
            [
                (2, 14),
                (4, 7),
                (8, 10),
                (11, 11),
                (12, 12),
                (12, 12),
                (15, 15),
                (16, 16),
                (16, 16),
                (17, 17),
            ]
        );
    }

    /// MU-9: a route callback span is the callback node, without the call or its parentheses.
    #[test]
    fn mu_9_route_callback_spans_exclude_the_call() {
        let functions = functions_in_source(ROUTES, "src/demo/routes.ts", Some("/proj"));
        assert_eq!(
            text_of(ROUTES, &functions[1]),
            "(req, res) => {\n    if (req.query.q) return 1;\n    return 0;\n  }"
        );
        assert_eq!(text_of(ROUTES, &functions[9]), "(req, res) => res.send(1)");
    }

    /// MU-9: a nested callback that is not a route stays inside its enclosing function.
    #[test]
    fn mu_9_nested_callback_that_is_not_a_route_stays_inside_its_function() {
        let functions = functions_in_source(NESTED, "src/demo/box.ts", Some("/proj"));
        assert_eq!(entries(&functions), [("demo.box", "outer")]);
        assert_eq!(lines(&functions), [(2, 5)]);
    }

    /// MU-9: .mjs and .js files use the JavaScript grammar with the same rules.
    #[test]
    fn mu_9_javascript_files_use_the_same_rules() {
        let mjs = functions_in_source(JS, "src/demo/app.mjs", Some("/proj"));
        assert_eq!(
            entries(&mjs),
            [("demo.app", "choose"), ("demo.app", "GET /users")]
        );
        assert_eq!(lines(&mjs), [(2, 4), (5, 5)]);
        let js = functions_in_source(JS, "src/demo/app.js", Some("/proj"));
        assert_eq!(names(&js), ["choose", "GET /users"]);
    }

    /// MU-9: a route with no string path is its bare method; repeats claim `#2`, `#3`.
    #[test]
    fn mu_9_route_without_path_is_bare_method_and_duplicates_claim_suffixes() {
        let source = r#"
app.get((req, res) => res.send(1));
app.get((req, res) => 1);
app.get((req, res) => 2);
"#;
        let functions = functions_in_source(source, "src/demo/bare.js", None);
        assert_eq!(names(&functions), ["GET", "GET#2", "GET#3"]);
    }

    /// MU-9: the module namespace strips the project root, the src/ dir, and the script suffix.
    #[test]
    fn mu_9_namespace_strips_root_src_and_script_suffix() {
        let source = "\nexport function f() {\n  return 1;\n}\n";
        let cases = [
            ("/proj/src/demo/box.ts", Some("/proj"), "demo.box"),
            ("lib/util.ts", None, "lib.util"),
            ("./src/a.tsx", None, "a"),
            ("src/x.mjs", None, "x"),
            ("src\\demo\\box.ts", None, "demo.box"),
            ("pkg/src/inner/m.cts", Some("."), "inner.m"),
        ];
        for (path, root, expected) in cases {
            let functions = functions_in_source(source, path, root);
            assert_eq!(entries(&functions), [(expected, "f")], "path {path}");
        }
    }

    /// MU-33 (CR-21): a method of an object literal that a declaration outside a function holds is an
    /// entry in the namespace `module.variable`. A method of an object literal in a function is not.
    #[test]
    fn mu_33_object_methods_of_top_level_declarations_are_entries() {
        let source = "const o = { m() { return 1; } };\nvar v = { w() { return 2; } };\nfunction f() {\n  const p = { n() { return 3; } };\n}\n";
        let functions = functions_in_source(source, "src/demo/obj.ts", Some("/proj"));
        assert_eq!(
            entries(&functions),
            [("demo.obj.o", "m"), ("demo.obj.v", "w"), ("demo.obj", "f")]
        );
        assert_eq!(lines(&functions), [(1, 1), (2, 2), (3, 5)]);
    }

    /// MU-33 (CR-21): a `var` declarator of an arrow function or a function expression is an entry,
    /// and a field of a class that holds one is an entry in the namespace of the class. A field in a
    /// class in a function, and a field that holds no function, are not.
    #[test]
    fn mu_33_var_declarators_and_class_fields_are_entries() {
        let source = "var a = () => 1;\nvar b = function () { return 2; };\nvar c = 3;\nclass Box {\n  go = () => 4;\n  by = function () { return 5; };\n  n = 6;\n}\nfunction f() {\n  class Local {\n    field = () => 7;\n  }\n}\n";
        let functions = functions_in_source(source, "src/demo/shape.ts", Some("/proj"));
        assert_eq!(
            entries(&functions),
            [
                ("demo.shape", "a"),
                ("demo.shape", "b"),
                ("demo.shape.Box", "go"),
                ("demo.shape.Box", "by"),
                ("demo.shape", "f")
            ]
        );
        assert_eq!(lines(&functions), [(1, 1), (2, 2), (5, 5), (6, 6), (9, 13)]);
    }

    /// MU-33 (CR-21): an `export default` function with no name is the entry `default`. A named one
    /// keeps its name, and an `export default` of another kind makes no entry.
    #[test]
    fn mu_33_unnamed_default_export_is_the_entry_default() {
        let unnamed = functions_in_source(
            "export default function () {\n  return 1;\n}\n",
            "src/demo/a.ts",
            Some("/proj"),
        );
        assert_eq!(entries(&unnamed), [("demo.a", "default")]);
        assert_eq!(lines(&unnamed), [(1, 3)]);
        let named = functions_in_source(
            "export default function run() {\n  return 1;\n}\nexport const k = 2;\nexport default 3;\n",
            "src/demo/b.ts",
            Some("/proj"),
        );
        assert_eq!(entries(&named), [("demo.b", "run")]);
    }

    /// MU-33 (CR-30): a function that only anonymous callbacks enclose is no entry, and a class field
    /// that holds a function adds its name to the functions inside it.
    #[test]
    fn mu_33_nested_name_needs_a_named_scope_and_counts_fields() {
        let source = "[1].forEach(() => {\n  function lost() {}\n  const gone = () => 1;\n});\nclass Box {\n  go = () => {\n    function step() {}\n  };\n}\n";
        let functions = functions_in_source(source, "src/demo/app.ts", Some("/proj"));
        assert_eq!(
            entries(&functions),
            [("demo.app.Box", "go"), ("demo.app", "Box.go.step")]
        );
    }

    const NESTED_ENTRIES: &str = r#"
export function outer(items) {
  function helper(x) {
    return x > 1;
  }
  const arrow = (y) => y > 2;
  var fexp = function (z) {
    return z;
  };
  const values = items.map((n) => (n ? 1 : 0));
  setTimeout(function later() {
    return 1;
  }, 1);
  app.get("/x", (req, res) => {
    function inRoute() {}
    return res;
  });
  return helper;
}

export class Box {
  open() {
    function helper() {}
    class Local {
      run() {
        const go = () => 1;
      }
    }
  }
}

function helper() {}
[1].forEach(() => {
  function helper() {}
});
"#;

    /// MU-31: a function declaration, and an arrow or function expression that a declarator
    /// names, inside a function are entries named by the enclosing names. Callbacks stay inside,
    /// and an anonymous callback adds no name, also when it is a route handler. A function that
    /// only anonymous callbacks enclose is no entry (MU-33).
    #[test]
    fn mu_31_nested_named_functions_are_entries() {
        let functions = functions_in_source(NESTED_ENTRIES, "src/demo/nested.ts", Some("/proj"));
        assert_eq!(
            entries(&functions),
            [
                ("demo.nested", "outer"),
                ("demo.nested", "outer.helper"),
                ("demo.nested", "outer.arrow"),
                ("demo.nested", "outer.fexp"),
                ("demo.nested", "GET /x"),
                ("demo.nested", "outer.inRoute"),
                ("demo.nested.Box", "open"),
                ("demo.nested", "Box.open.helper"),
                ("demo.nested.Box.Local", "run"),
                ("demo.nested", "Box.open.Local.run.go"),
                ("demo.nested", "helper"),
            ]
        );
        assert_eq!(
            lines(&functions),
            [
                (2, 19),
                (3, 5),
                (6, 6),
                (7, 9),
                (14, 17),
                (15, 15),
                (22, 29),
                (23, 23),
                (25, 27),
                (26, 26),
                (32, 32),
            ]
        );
    }

    /// MU-31: the same rules hold in a JavaScript file.
    #[test]
    fn mu_31_nested_named_functions_in_javascript() {
        let source =
            "function outer() {\n  function inner() {\n    return 1;\n  }\n  return inner;\n}\n";
        let functions = functions_in_source(source, "src/demo/app.js", Some("/proj"));
        assert_eq!(names(&functions), ["outer", "outer.inner"]);
    }

    /// MU-33: a route label and a nested name never meet. A function that only an anonymous callback
    /// encloses is no entry, so the label `GET` stays alone, and the repeated label gets `#2`.
    #[test]
    fn mu_33_route_labels_have_their_own_claims() {
        let source = "[1].forEach(() => {\n  function GET() {}\n});\napp.get((req, res) => 1);\napp.get((req, res) => 2);\nfunction GET() {\n  function inner() {}\n}\n";
        let functions = functions_in_source(source, "src/demo/app.js", None);
        assert_eq!(
            lines(&functions)
                .into_iter()
                .zip(names(&functions))
                .collect::<Vec<_>>(),
            [
                ((4, 4), "GET"),
                ((5, 5), "GET#2"),
                ((6, 8), "GET"),
                ((7, 7), "GET.inner")
            ]
        );
    }

    /// MU-31: a callback that is an argument adds no name, also when an identifier stands next to
    /// it in the call.
    #[test]
    fn mu_31_callback_argument_adds_no_name() {
        let source = "function outer(handler) {\n  register(handler, () => {\n    function h() {}\n  });\n}\n";
        let functions = functions_in_source(source, "src/demo/app.js", None);
        assert_eq!(names(&functions), ["outer", "outer.h"]);
    }

    /// MU-33: a generator is a function. A declaration, an async generator, and a generator expression
    /// that a declarator or a class field binds are entries, and each is an enclosing function.
    #[test]
    fn mu_33_generators_are_entries_and_enclosing_functions() {
        let source = "function* gen(x) {\n  function helper(y) {}\n}\nasync function* feed(x) {\n  const step = (n) => n;\n}\nconst made = function* (x) {\n  function local(y) {}\n};\nclass Box {\n  walk = function* () {\n    function turn(z) {}\n  };\n}\nfunction outer() {\n  function* inner(x) {}\n  const bound = function* (x) {};\n}\n";
        let functions = functions_in_source(source, "src/demo/gen.js", Some("/proj"));
        assert_eq!(
            entries(&functions),
            [
                ("demo.gen", "gen"),
                ("demo.gen", "gen.helper"),
                ("demo.gen", "feed"),
                ("demo.gen", "feed.step"),
                ("demo.gen", "made"),
                ("demo.gen", "made.local"),
                ("demo.gen.Box", "walk"),
                ("demo.gen", "Box.walk.turn"),
                ("demo.gen", "outer"),
                ("demo.gen", "outer.inner"),
                ("demo.gen", "outer.bound"),
            ]
        );
    }

    /// MU-33: an anonymous generator callback is no entry and adds no name.
    #[test]
    fn mu_33_anonymous_generator_callbacks_stay_inside() {
        let source =
            "export function* gen(x) {\n  run(function* () {\n    function h() {}\n  });\n}\n";
        let functions = functions_in_source(source, "src/demo/gen.ts", Some("/proj"));
        assert_eq!(names(&functions), ["gen", "gen.h"]);
    }
}
