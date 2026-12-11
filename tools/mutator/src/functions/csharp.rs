// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of the C# scanner of crapper languages/csharp.rs, for MU-33.
//!
//! A `method_declaration`, a constructor (`.ctor` or `.cctor`), a finalizer (`.dtor`), an
//! operator (`operator +`), a conversion operator (`operator int`), and an accessor
//! (`get_X`, `set_X`, `init_X`, `add_X`, `remove_X`, or `Item` for an indexer) are entries. So are
//! an expression-bodied property or indexer and a field that holds a lambda or an anonymous method.
//! In top-level statements, a local function and a bound lambda are entries in the namespace
//! `Program`. Inside an entry, a local function and a bound lambda are entries of their own when
//! the enclosing types and entries name them, for example `Board..ctor.Check`. A bound lambda that
//! no enclosing name names, for example in a route callback at the top level, makes no entry. The
//! namespace of a member is the declared namespace plus the type names, for example `Ns.Outer.Inner`.
//! A route lambda is an entry named like `GET /users` (MU-31, MU-33).

use std::collections::HashSet;

use tree_sitter::Node;

use super::{children, claim};
use crate::model::Function;
use crate::ts::{child_of_type, descendants, end_line, node_text, parse, start_line};

type Found = Vec<(usize, Function)>;

const TYPE_TYPES: &[&str] = &[
    "class_declaration",
    "struct_declaration",
    "record_declaration",
    "interface_declaration",
];
const NAMESPACE_TYPES: &[&str] = &["namespace_declaration", "file_scoped_namespace_declaration"];
const BODY_TYPES: &[&str] = &["block", "arrow_expression_clause"];
const LAMBDA_TYPES: &[&str] = &["lambda_expression", "anonymous_method_expression"];

struct Route<'t> {
    start: usize,
    callback: Node<'t>,
    label: String,
}

/// Functions, methods, accessors, operators, and route callbacks of one C# file, in source order.
pub fn functions_in_source(
    source: &str,
    _path: &str,
    _project_root: Option<&str>,
) -> Vec<Function> {
    let Some(tree) = parse(source, "csharp") else {
        return Vec::new();
    };
    let data = source.as_bytes();
    let mut found = Vec::new();
    let mut routes = Vec::new();
    let mut used = HashSet::new();
    for node in descendants(tree.root_node()) {
        if node.kind() == "invocation_expression" {
            collect_routes(&mut routes, data, node);
        } else {
            append_declaration(&mut found, &mut used, data, node);
        }
    }
    append_routes(&mut found, routes, data);
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, function)| function).collect()
}

fn append_declaration(found: &mut Found, used: &mut HashSet<String>, data: &[u8], node: Node<'_>) {
    match node.kind() {
        "method_declaration"
        | "constructor_declaration"
        | "destructor_declaration"
        | "operator_declaration"
        | "conversion_operator_declaration"
        | "accessor_declaration" => append_body_member(found, data, node),
        "property_declaration" | "indexer_declaration" | "field_declaration" => {
            append_property_or_field(found, data, node);
        }
        "local_function_statement" | "variable_declarator" => {
            append_nested_declaration(found, used, data, node);
        }
        _ => {}
    }
}

fn ancestors(node: Node<'_>) -> impl Iterator<Item = Node<'_>> {
    std::iter::successors(node.parent(), |parent| parent.parent())
}

fn field_text(data: &[u8], node: Node<'_>, field: &str) -> Option<String> {
    node.child_by_field_name(field)
        .map(|child| node_text(data, child).to_string())
}

fn has_body(node: Node<'_>) -> bool {
    child_of_type(node, BODY_TYPES).is_some()
}

fn has_static_modifier(data: &[u8], node: Node<'_>) -> bool {
    children(node)
        .into_iter()
        .any(|child| child.kind() == "modifier" && node_text(data, child) == "static")
}

fn constructor_name(data: &[u8], node: Node<'_>) -> String {
    if has_static_modifier(data, node) {
        ".cctor".to_string()
    } else {
        ".ctor".to_string()
    }
}

fn operator_name(data: &[u8], node: Node<'_>) -> Option<String> {
    let operator = node.child_by_field_name("operator")?;
    let checked = child_of_type(node, &["checked"]).is_some();
    Some(format!(
        "operator {}{}",
        if checked { "checked " } else { "" },
        node_text(data, operator)
    ))
}

fn conversion_name(data: &[u8], node: Node<'_>) -> Option<String> {
    let target = node.child_by_field_name("type")?;
    Some(format!("operator {}", node_text(data, target)))
}

fn accessor_name(data: &[u8], node: Node<'_>) -> Option<String> {
    let accessor = node.child_by_field_name("name")?;
    let prefix = node_text(data, accessor);
    let list = node
        .parent()
        .filter(|parent| parent.kind() == "accessor_list")?;
    let owner = list.parent()?;
    let name = match owner.kind() {
        "indexer_declaration" => "Item".to_string(),
        "property_declaration" | "event_declaration" => field_text(data, owner, "name")?,
        _ => return None,
    };
    Some(format!("{prefix}_{name}"))
}

/// The arrow body of an expression-bodied property or indexer.
fn arrow_body(node: Node<'_>) -> Option<Node<'_>> {
    node.child_by_field_name("value")
        .filter(|value| value.kind() == "arrow_expression_clause")
}

fn getter_name(data: &[u8], node: Node<'_>) -> Option<String> {
    Some(format!("get_{}", field_text(data, node, "name")?))
}

fn file_scoped_namespace(data: &[u8], node: Node<'_>) -> Option<String> {
    let unit = ancestors(node).find(|ancestor| ancestor.kind() == "compilation_unit")?;
    children(unit)
        .into_iter()
        .find(|child| child.kind() == "file_scoped_namespace_declaration")
        .and_then(|declaration| field_text(data, declaration, "name"))
}

fn namespace_parts(data: &[u8], node: Node<'_>) -> Vec<String> {
    let mut names: Vec<String> = ancestors(node)
        .filter(|ancestor| NAMESPACE_TYPES.contains(&ancestor.kind()))
        .filter_map(|ancestor| field_text(data, ancestor, "name"))
        .collect();
    names.reverse();
    if let Some(name) = file_scoped_namespace(data, node) {
        names.insert(0, name);
    }
    names
}

fn type_names(data: &[u8], node: Node<'_>) -> Vec<String> {
    let mut names: Vec<String> = ancestors(node)
        .filter(|ancestor| TYPE_TYPES.contains(&ancestor.kind()))
        .filter_map(|ancestor| field_text(data, ancestor, "name"))
        .collect();
    names.reverse();
    names
}

fn declared_namespace(data: &[u8], node: Node<'_>) -> Option<String> {
    let parts = namespace_parts(data, node);
    (!parts.is_empty()).then(|| parts.join("."))
}

/// The declared namespace plus the enclosing type names, for example `Ns.Outer.Inner`.
fn member_namespace(data: &[u8], node: Node<'_>) -> String {
    let mut parts = namespace_parts(data, node);
    parts.extend(type_names(data, node));
    parts.join(".")
}

fn inside_global_statement(node: Node<'_>) -> bool {
    ancestors(node).any(|ancestor| ancestor.kind() == "global_statement")
}

fn bound_lambda(node: Node<'_>) -> Option<Node<'_>> {
    child_of_type(node, LAMBDA_TYPES)
}

fn is_local_declaration(node: Node<'_>) -> bool {
    node.parent()
        .filter(|parent| parent.kind() == "variable_declaration")
        .and_then(|parent| parent.parent())
        .is_some_and(|parent| parent.kind() == "local_declaration_statement")
}

fn field_holds_lambda(node: Node<'_>) -> bool {
    child_of_type(node, &["variable_declaration"]).is_some_and(|declaration| {
        children(declaration)
            .into_iter()
            .any(|child| bound_lambda(child).is_some())
    })
}

/// A node that holds an entry and gives it a lexical name in a nested name.
fn is_entry_node(data: &[u8], node: Node<'_>) -> bool {
    match node.kind() {
        "method_declaration"
        | "constructor_declaration"
        | "destructor_declaration"
        | "operator_declaration"
        | "conversion_operator_declaration"
        | "accessor_declaration"
        | "local_function_statement" => has_body(node),
        "property_declaration" | "indexer_declaration" => arrow_body(node).is_some(),
        "variable_declarator" => bound_lambda(node).is_some(),
        "field_declaration" => field_holds_lambda(node),
        "lambda_expression" | "anonymous_method_expression" => is_route_callback(data, node),
        _ => false,
    }
}

fn inside_entry(data: &[u8], node: Node<'_>) -> bool {
    ancestors(node).any(|ancestor| is_entry_node(data, ancestor))
}

/// One segment of a nested name for a type, a member, or a nested entry.
fn lexical_segment(data: &[u8], node: Node<'_>) -> Option<String> {
    if TYPE_TYPES.contains(&node.kind()) {
        return field_text(data, node, "name");
    }
    member_name(data, node).or_else(|| nested_segment(data, node))
}

fn nested_segment(data: &[u8], node: Node<'_>) -> Option<String> {
    match node.kind() {
        "property_declaration" if arrow_body(node).is_some() => getter_name(data, node),
        "indexer_declaration" if arrow_body(node).is_some() => Some("get_Item".to_string()),
        "local_function_statement" if has_body(node) => field_text(data, node, "name"),
        "variable_declarator" if bound_lambda(node).is_some() => field_text(data, node, "name"),
        _ => None,
    }
}

/// The enclosing types and entries, outermost first. `None` when nothing names the node.
fn lexical_chain(data: &[u8], node: Node<'_>) -> Option<Vec<String>> {
    let mut names: Vec<String> = ancestors(node)
        .filter_map(|ancestor| lexical_segment(data, ancestor))
        .collect();
    if names.is_empty() {
        return None;
    }
    names.reverse();
    Some(names)
}

/// The base name of a local function that is an entry of its own, if it is one.
fn nested_function_base(data: &[u8], node: Node<'_>) -> Option<String> {
    let name = field_text(data, node, "name")?;
    let chain = lexical_chain(data, node)?;
    Some(format!("{}.{}", chain.join("."), name))
}

/// The base name of a bound lambda that is an entry of its own, if it is one.
fn nested_lambda_base(data: &[u8], node: Node<'_>) -> Option<String> {
    if !is_local_declaration(node) {
        return None;
    }
    bound_lambda(node)?;
    if !inside_entry(data, node) {
        return None;
    }
    let name = field_text(data, node, "name")?;
    let chain = lexical_chain(data, node)?;
    Some(format!("{}.{}", chain.join("."), name))
}

fn push_entry(found: &mut Found, node: Node<'_>, name: &str, namespace: &str) {
    found.push((
        node.start_byte(),
        Function {
            name: name.to_string(),
            namespace: namespace.to_string(),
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
fn push_route(found: &mut Found, node: Node<'_>, label: &str, namespace: &str) {
    push_entry(found, node, label, namespace);
    if let Some((_, entry)) = found.last_mut() {
        entry.declared = Some(String::new());
    }
}

fn append_named(found: &mut Found, data: &[u8], node: Node<'_>, name: Option<String>) {
    if !has_body(node) {
        return;
    }
    let Some(name) = name else {
        return;
    };
    let namespace = member_namespace(data, node);
    push_entry(found, node, &name, &namespace);
}

/// The own name of an entry that has a body: a method, a constructor, a finalizer, an
/// operator, a conversion operator, or an accessor.
fn member_name(data: &[u8], node: Node<'_>) -> Option<String> {
    match node.kind() {
        "method_declaration" => field_text(data, node, "name"),
        "constructor_declaration" => Some(constructor_name(data, node)),
        "destructor_declaration" => Some(".dtor".to_string()),
        "operator_declaration" => operator_name(data, node),
        "conversion_operator_declaration" => conversion_name(data, node),
        "accessor_declaration" => accessor_name(data, node),
        _ => None,
    }
}

fn append_body_member(found: &mut Found, data: &[u8], node: Node<'_>) {
    let name = member_name(data, node);
    append_named(found, data, node, name);
}

fn append_property_or_field(found: &mut Found, data: &[u8], node: Node<'_>) {
    match node.kind() {
        "property_declaration" => {
            append_expression_bodied(found, data, node, getter_name(data, node))
        }
        "indexer_declaration" => {
            append_expression_bodied(found, data, node, Some("get_Item".to_string()))
        }
        "field_declaration" => append_field(found, data, node),
        _ => {}
    }
}

fn append_nested_declaration(
    found: &mut Found,
    used: &mut HashSet<String>,
    data: &[u8],
    node: Node<'_>,
) {
    match node.kind() {
        "local_function_statement" => append_local_function(found, used, data, node),
        "variable_declarator" => append_bound_lambda(found, used, data, node),
        _ => {}
    }
}

fn append_expression_bodied(found: &mut Found, data: &[u8], node: Node<'_>, name: Option<String>) {
    if arrow_body(node).is_none() {
        return;
    }
    let Some(name) = name else {
        return;
    };
    let namespace = member_namespace(data, node);
    push_entry(found, node, &name, &namespace);
}

fn append_field(found: &mut Found, data: &[u8], node: Node<'_>) {
    let Some(declaration) = child_of_type(node, &["variable_declaration"]) else {
        return;
    };
    let namespace = member_namespace(data, node);
    for declarator in children(declaration) {
        if declarator.kind() != "variable_declarator" {
            continue;
        }
        if bound_lambda(declarator).is_none() {
            continue;
        }
        let Some(name) = field_text(data, declarator, "name") else {
            continue;
        };
        push_entry(found, node, &name, &namespace);
    }
}

fn append_local_function(
    found: &mut Found,
    used: &mut HashSet<String>,
    data: &[u8],
    node: Node<'_>,
) {
    if !has_body(node) {
        return;
    }
    let Some(name) = field_text(data, node, "name") else {
        return;
    };
    if inside_entry(data, node) {
        let Some(base) = nested_function_base(data, node) else {
            return;
        };
        let namespace = declared_namespace(data, node).unwrap_or_default();
        let name = claim(used, base);
        push_entry(found, node, &name, &namespace);
    } else if inside_global_statement(node) {
        push_entry(found, node, &name, "Program");
    }
}

fn append_bound_lambda(found: &mut Found, used: &mut HashSet<String>, data: &[u8], node: Node<'_>) {
    if bound_lambda(node).is_none() {
        return;
    }
    if !is_local_declaration(node) {
        return;
    }
    let Some(name) = field_text(data, node, "name") else {
        return;
    };
    if let Some(base) = nested_lambda_base(data, node) {
        let namespace = declared_namespace(data, node).unwrap_or_default();
        let claimed = claim(used, base);
        push_entry(found, node, &claimed, &namespace);
    } else if !inside_entry(data, node) && inside_global_statement(node) {
        push_entry(found, node, &name, "Program");
    }
}

fn unwrap_parenthesized(node: Node<'_>) -> Node<'_> {
    let mut current = node;
    while current.kind() == "parenthesized_expression" {
        let Some(inner) = children(current).into_iter().find(|child| child.is_named()) else {
            break;
        };
        current = inner;
    }
    current
}

fn argument_expression(argument: Node<'_>) -> Option<Node<'_>> {
    children(argument)
        .into_iter()
        .find(|child| child.is_named() && child.kind() != "identifier")
}

fn call_function(call: Node<'_>) -> Option<Node<'_>> {
    call.child_by_field_name("function")
}

fn callee_name<'a>(data: &'a [u8], call: Node<'_>) -> Option<&'a str> {
    let function = call_function(call)?;
    if function.kind() != "member_access_expression" {
        return None;
    }
    let name = function.child_by_field_name("name")?;
    Some(node_text(data, name))
}

const ROUTE_VERBS: &[(&str, &str)] = &[
    ("Use", "USE"),
    ("MapGet", "GET"),
    ("MapPost", "POST"),
    ("MapPut", "PUT"),
    ("MapPatch", "PATCH"),
    ("MapDelete", "DELETE"),
    ("Map", "MAP"),
    ("MapMethods", "MAP"),
];

fn route_verb(data: &[u8], call: Node<'_>) -> Option<&'static str> {
    let name = callee_name(data, call)?;
    ROUTE_VERBS
        .iter()
        .find_map(|(method, verb)| (*method == name).then_some(*verb))
}

fn route_callbacks(call: Node<'_>) -> Vec<Node<'_>> {
    let Some(arguments) = call.child_by_field_name("arguments") else {
        return Vec::new();
    };
    children(arguments)
        .into_iter()
        .filter(|child| child.kind() == "argument")
        .filter_map(argument_expression)
        .map(unwrap_parenthesized)
        .filter(|value| LAMBDA_TYPES.contains(&value.kind()))
        .collect()
}

/// True when `node` is a lambda that a route call holds as an argument, through parentheses.
/// The grammar wraps the expression of an argument in an `argument` node, and its list in an
/// `invocation_expression`, so the walk needs no test of those three kinds.
fn is_route_callback(data: &[u8], node: Node<'_>) -> bool {
    let mut current = node;
    while let Some(parent) = current
        .parent()
        .filter(|parent| parent.kind() == "parenthesized_expression")
    {
        current = parent;
    }
    current
        .parent()
        .and_then(|argument| argument.parent())
        .and_then(|list| list.parent())
        .is_some_and(|call| route_verb(data, call).is_some())
}

fn string_argument(data: &[u8], call: Node<'_>) -> Option<String> {
    let arguments = call.child_by_field_name("arguments")?;
    children(arguments)
        .into_iter()
        .filter(|child| child.kind() == "argument")
        .filter_map(argument_expression)
        .map(unwrap_parenthesized)
        .find_map(|value| literal_text(data, value))
}

/// Path from a preceding `.MapGroup("/path")` call in the chain.
fn path_from_map_group(data: &[u8], callee: Option<Node<'_>>) -> Option<String> {
    let mut current = callee;
    while let Some(link) = current {
        match link.kind() {
            "member_access_expression" => current = link.child_by_field_name("expression"),
            "invocation_expression" => {
                if callee_name(data, link) == Some("MapGroup") {
                    return string_argument(data, link);
                }
                current = call_function(link);
            }
            _ => return None,
        }
    }
    None
}

fn literal_text(data: &[u8], node: Node<'_>) -> Option<String> {
    match node.kind() {
        "string_literal" => Some(content_parts(data, node, "string_literal_content")),
        "verbatim_string_literal" => {
            Some(strip_quotes(string_prefix(node_text(data, node))).replace("\"\"", "\""))
        }
        "raw_string_literal" => Some(content_parts(data, node, "raw_string_content")),
        "interpolated_string_expression" => interpolation_body(data, node),
        _ => None,
    }
}

/// The text between the opening and the closing quote of an interpolated string. A raw
/// interpolated string opens with three or more quotes after one or more `$` signs.
fn interpolation_body(data: &[u8], node: Node<'_>) -> Option<String> {
    let quotes: Vec<Node<'_>> = children(node)
        .into_iter()
        .filter(|child| matches!(child.kind(), "\"" | "interpolation_quote"))
        .collect();
    let start = quotes.first()?;
    let end = quotes.last()?;
    if start.id() == end.id() {
        return None;
    }
    let body = data.get(start.end_byte()..end.start_byte())?;
    Some(String::from_utf8_lossy(body).into_owned())
}

/// The text of the named content children, else the text without its outer quotes.
fn content_parts(data: &[u8], node: Node<'_>, kind: &str) -> String {
    let parts: String = children(node)
        .into_iter()
        .filter(|child| child.kind() == kind)
        .map(|child| node_text(data, child))
        .collect();
    if parts.is_empty() {
        strip_quotes(node_text(data, node))
    } else {
        parts
    }
}

fn strip_quotes(text: &str) -> String {
    text.strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(text)
        .to_string()
}

/// The text of a string after its `$`, `@`, `$@`, or `@$` prefix.
fn string_prefix(text: &str) -> &str {
    ["$@", "@$", "@", "$"]
        .iter()
        .find_map(|prefix| text.strip_prefix(prefix))
        .unwrap_or(text)
}

fn collect_routes<'t>(routes: &mut Vec<Route<'t>>, data: &[u8], call: Node<'t>) {
    let Some(verb) = route_verb(data, call) else {
        return;
    };
    let callbacks = route_callbacks(call);
    if callbacks.is_empty() {
        return;
    }
    let path = string_argument(data, call)
        .filter(|path| !path.is_empty())
        .or_else(|| path_from_map_group(data, call_function(call)));
    let label = match path.filter(|path| !path.is_empty()) {
        Some(path) => format!("{verb} {path}"),
        None => verb.to_string(),
    };
    routes.extend(callbacks.into_iter().map(|callback| Route {
        start: callback.start_byte(),
        callback,
        label: label.clone(),
    }));
}

fn route_namespace(data: &[u8], callback: Node<'_>) -> String {
    if inside_global_statement(callback) && !inside_entry(data, callback) {
        "Program".to_string()
    } else {
        declared_namespace(data, callback).unwrap_or_default()
    }
}

fn append_routes(found: &mut Found, mut routes: Vec<Route<'_>>, data: &[u8]) {
    routes.sort_by_key(|route| route.start);
    let mut used = HashSet::new();
    for route in routes {
        let label = claim(&mut used, route.label);
        let namespace = route_namespace(data, route.callback);
        push_route(found, route.callback, &label, &namespace);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(source: &str) -> Vec<Function> {
        functions_in_source(source, "src/Demo/Program.cs", None)
    }

    // MU-41: an interpolated route path keeps its body as the label, and a route callback that
    // holds a local function stays a route entry.
    #[test]
    fn mu_41_csharp_interpolated_route_path_is_the_label() {
        let source = "app.MapGet($\"/users/{id}\", () =>\n{\n    int Next(int x) => x + 1;\n    return Next(0);\n});\n";
        let found = entries(source);
        let route = found
            .iter()
            .find(|entry| entry.declared.as_deref() == Some(""))
            .expect("route entry");
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(route.name, "GET /users/{id}");
        assert_eq!(route.namespace, "Program");
    }

    // MU-41: a bound lambda that is not a route callback makes no route entry, and the local
    // function inside it is a nested entry of the method.
    #[test]
    fn mu_41_csharp_lambda_in_a_method_is_not_a_route() {
        let source = "class Board\n{\n    void Run()\n    {\n        Action a = () =>\n        {\n            int Inner(int x) => x + 1;\n            _ = Inner(0);\n        };\n        a();\n    }\n}\n";
        let found = entries(source);
        let names: Vec<&str> = found.iter().map(|entry| entry.name.as_str()).collect();
        assert_eq!(names, ["Run", "Board.Run.a", "Board.Run.a.Inner"]);
        assert!(found.iter().all(|entry| entry.declared.is_none()));
    }

    // MU-41: a static constructor is `.cctor`, and a file-scoped namespace gives every entry
    // that namespace.
    #[test]
    fn mu_41_csharp_static_constructor_and_file_scoped_namespace() {
        let source = "namespace Shop.Items;\n\nclass Board\n{\n    static Board() { }\n\n    public Board(int n) { }\n}\n";
        let found = entries(source);
        let names: Vec<(&str, &str)> = found
            .iter()
            .map(|entry| (entry.name.as_str(), entry.namespace.as_str()))
            .collect();
        assert_eq!(
            names,
            [
                (".cctor", "Shop.Items.Board"),
                (".ctor", "Shop.Items.Board")
            ]
        );
    }

    // MU-41: a named argument to a route call keeps the route path.
    #[test]
    fn mu_41_csharp_named_argument_route_keeps_its_path() {
        let source = "app.MapGet(pattern: \"/named\", handler: () => \"ok\");\n";
        let found = entries(source);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, "GET /named");
    }

    // MU-41: a route call in a field initializer is not in the namespace Program, and a route
    // callback in parentheses is still a route entry.
    #[test]
    fn mu_41_csharp_route_in_a_field_and_in_parentheses() {
        let source = "namespace Demo\n{\n    class Startup\n    {\n        static object routes = app.MapGet(\"/health\", (() => \"ok\"));\n    }\n}\n";
        let found = entries(source);
        let routes: Vec<(&str, &str)> = found
            .iter()
            .map(|entry| (entry.name.as_str(), entry.namespace.as_str()))
            .collect();
        assert_eq!(routes, [("GET /health", "Demo")]);
    }
}
