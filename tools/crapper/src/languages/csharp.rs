// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! C# functions, methods, constructors, operators, accessors, routes, and complexity.
//!
//! A `method_declaration`, a constructor (`.ctor` or `.cctor`), a finalizer (`.dtor`), an
//! operator (`operator +`), a conversion operator (`operator int`), an accessor
//! (`get_X`, `set_X`, `init_X`, `add_X`, `remove_X`, or `Item` for an indexer), and an
//! expression-bodied property or indexer are entries. A field that holds a lambda or an
//! anonymous method is an entry with the field name. In top-level statements, a local
//! function and a bound lambda are entries in the namespace `Program`. Inside an entry, a
//! local function and a bound lambda are entries of their own, named after the enclosing
//! types and entries, for example `Board.Total.add`. The namespace of a member is the
//! declared namespace plus the type names, for example `Ns.Outer.Inner`. A route lambda is
//! an entry named like `GET /users`. The rules follow the TypeScript rules of the port
//! (CR-8, CR-11, CR-21, CR-30, CR-39).

use std::collections::HashSet;

use tree_sitter::Node;

use crate::languages::ts::{
    child_of_type, claim, complexity, descendants, end_line, node_text, parse, start_line, Grammar,
};
use crate::model::Function;

const DECISION_TYPES: &[&str] = &[
    "if_statement",
    "for_statement",
    "foreach_statement",
    "while_statement",
    "do_statement",
    "catch_clause",
    "conditional_expression",
    "switch_section",
    "conditional_access_expression",
    "catch_filter_clause",
    "when_clause",
    "switch_expression_arm",
    "and_pattern",
    "or_pattern",
];
const LOGIC_OPERATORS: &[&str] = &["&&", "||", "??"];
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
pub fn functions_in_source(source: &str, path: &str, _project_root: &str) -> Vec<Function> {
    let (data, tree) = parse(source, Grammar::CSharp);
    let mut found = Vec::new();
    let mut routes = Vec::new();
    let mut used = HashSet::new();
    for node in descendants(tree.root_node()) {
        if node.kind() == "invocation_expression" {
            collect_routes(&mut routes, &data, node);
        } else {
            append_declaration(&mut found, &mut used, &data, node, path);
        }
    }
    append_routes(&mut found, routes, &data, path);
    found.sort_by_key(|(start, _)| *start);
    found.into_iter().map(|(_, function)| function).collect()
}

fn append_declaration(
    found: &mut Vec<(usize, Function)>,
    used: &mut HashSet<String>,
    data: &[u8],
    node: Node<'_>,
    path: &str,
) {
    match node.kind() {
        "method_declaration"
        | "constructor_declaration"
        | "destructor_declaration"
        | "operator_declaration"
        | "conversion_operator_declaration"
        | "accessor_declaration" => append_body_member(found, data, node, path),
        "property_declaration" | "indexer_declaration" | "field_declaration" => {
            append_property_or_field(found, data, node, path)
        }
        "local_function_statement" | "variable_declarator" => {
            append_nested_declaration(found, used, data, node, path)
        }
        _ => {}
    }
}

fn children(node: Node<'_>) -> Vec<Node<'_>> {
    let mut cursor = node.walk();
    node.children(&mut cursor).collect()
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

fn is_decision(node: Node<'_>) -> bool {
    if DECISION_TYPES.contains(&node.kind()) {
        return true;
    }
    node.kind() == "binary_expression"
        && children(node)
            .iter()
            .any(|child| LOGIC_OPERATORS.contains(&child.kind()))
}

fn complexity_of(data: &[u8], root: Node<'_>) -> u32 {
    let root_id = root.id();
    complexity(root, is_decision, |current| {
        current.id() != root_id && is_complexity_skip(data, current)
    })
}

fn is_complexity_skip(data: &[u8], node: Node<'_>) -> bool {
    if TYPE_TYPES.contains(&node.kind()) || is_route_callback(data, node) {
        return true;
    }
    if node.kind() == "local_function_statement" {
        return nested_function_base(data, node).is_some();
    }
    node.kind() == "variable_declarator" && nested_lambda_base(data, node).is_some()
}

fn push_entry(
    found: &mut Vec<(usize, Function)>,
    node: Node<'_>,
    name: &str,
    namespace: &str,
    complexity: u32,
    path: &str,
) {
    found.push((
        node.start_byte(),
        Function {
            name: name.to_string(),
            namespace: namespace.to_string(),
            complexity,
            start_line: start_line(node),
            end_line: end_line(node),
            path: path.to_string(),
            language: "csharp".to_string(),
            jacoco_class: None,
        },
    ));
}

fn append_named(
    found: &mut Vec<(usize, Function)>,
    data: &[u8],
    node: Node<'_>,
    name: Option<String>,
    path: &str,
) {
    if !has_body(node) {
        return;
    }
    let Some(name) = name else {
        return;
    };
    let namespace = member_namespace(data, node);
    let complexity = complexity_of(data, node);
    push_entry(found, node, &name, &namespace, complexity, path);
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

fn append_body_member(found: &mut Vec<(usize, Function)>, data: &[u8], node: Node<'_>, path: &str) {
    let name = member_name(data, node);
    append_named(found, data, node, name, path);
}

fn append_property_or_field(
    found: &mut Vec<(usize, Function)>,
    data: &[u8],
    node: Node<'_>,
    path: &str,
) {
    match node.kind() {
        "property_declaration" => {
            append_expression_bodied(found, data, node, getter_name(data, node), path)
        }
        "indexer_declaration" => {
            append_expression_bodied(found, data, node, Some("get_Item".to_string()), path)
        }
        "field_declaration" => append_field(found, data, node, path),
        _ => {}
    }
}

fn append_nested_declaration(
    found: &mut Vec<(usize, Function)>,
    used: &mut HashSet<String>,
    data: &[u8],
    node: Node<'_>,
    path: &str,
) {
    match node.kind() {
        "local_function_statement" => append_local_function(found, used, data, node, path),
        "variable_declarator" => append_bound_lambda(found, used, data, node, path),
        _ => {}
    }
}

fn append_expression_bodied(
    found: &mut Vec<(usize, Function)>,
    data: &[u8],
    node: Node<'_>,
    name: Option<String>,
    path: &str,
) {
    let Some(body) = arrow_body(node) else {
        return;
    };
    let Some(name) = name else {
        return;
    };
    let namespace = member_namespace(data, node);
    let complexity = complexity_of(data, body);
    push_entry(found, node, &name, &namespace, complexity, path);
}

fn append_field(found: &mut Vec<(usize, Function)>, data: &[u8], node: Node<'_>, path: &str) {
    let Some(declaration) = child_of_type(node, &["variable_declaration"]) else {
        return;
    };
    let namespace = member_namespace(data, node);
    for declarator in children(declaration) {
        if declarator.kind() != "variable_declarator" {
            continue;
        }
        let Some(value) = bound_lambda(declarator) else {
            continue;
        };
        let Some(name) = field_text(data, declarator, "name") else {
            continue;
        };
        let complexity = complexity_of(data, value);
        push_entry(found, node, &name, &namespace, complexity, path);
    }
}

fn append_local_function(
    found: &mut Vec<(usize, Function)>,
    used: &mut HashSet<String>,
    data: &[u8],
    node: Node<'_>,
    path: &str,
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
        let complexity = complexity_of(data, node);
        let name = claim(used, base);
        push_entry(found, node, &name, &namespace, complexity, path);
    } else if inside_global_statement(node) {
        let complexity = complexity_of(data, node);
        push_entry(found, node, &name, "Program", complexity, path);
    }
}

fn append_bound_lambda(
    found: &mut Vec<(usize, Function)>,
    used: &mut HashSet<String>,
    data: &[u8],
    node: Node<'_>,
    path: &str,
) {
    let Some(value) = bound_lambda(node) else {
        return;
    };
    if !is_local_declaration(node) {
        return;
    }
    let Some(name) = field_text(data, node, "name") else {
        return;
    };
    let complexity = complexity_of(data, value);
    if let Some(base) = nested_lambda_base(data, node) {
        let namespace = declared_namespace(data, node).unwrap_or_default();
        let claimed = claim(used, base);
        push_entry(found, node, &claimed, &namespace, complexity, path);
    } else if !inside_entry(data, node) && inside_global_statement(node) {
        push_entry(found, node, &name, "Program", complexity, path);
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

fn is_route_callback(data: &[u8], node: Node<'_>) -> bool {
    if !LAMBDA_TYPES.contains(&node.kind()) {
        return false;
    }
    let mut current = node.parent();
    while let Some(parent) = current {
        if parent.kind() != "parenthesized_expression" {
            break;
        }
        current = parent.parent();
    }
    let Some(argument) = current.filter(|parent| parent.kind() == "argument") else {
        return false;
    };
    let Some(list) = argument
        .parent()
        .filter(|parent| parent.kind() == "argument_list")
    else {
        return false;
    };
    let Some(call) = list
        .parent()
        .filter(|parent| parent.kind() == "invocation_expression")
    else {
        return false;
    };
    route_verb(data, call).is_some()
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

fn append_routes(
    found: &mut Vec<(usize, Function)>,
    mut routes: Vec<Route<'_>>,
    data: &[u8],
    path: &str,
) {
    routes.sort_by_key(|route| route.start);
    let mut used = HashSet::new();
    for route in routes {
        let label = claim(&mut used, route.label);
        let namespace = route_namespace(data, route.callback);
        let complexity = complexity_of(data, route.callback);
        push_entry(found, route.callback, &label, &namespace, complexity, path);
    }
}

#[cfg(test)]
mod tests {
    use super::functions_in_source;
    use crate::languages::ts::{descendants, parse, Grammar};
    use crate::model::Function;

    fn located(functions: &[Function]) -> Vec<(&str, &str, u32)> {
        functions
            .iter()
            .map(|f| (f.namespace.as_str(), f.name.as_str(), f.complexity))
            .collect()
    }

    fn kinds(source: &str) -> Vec<String> {
        let (_data, tree) = parse(source, Grammar::CSharp);
        descendants(tree.root_node())
            .into_iter()
            .map(|node| node.kind().to_string())
            .collect()
    }

    // CR-40
    #[test]
    fn cr_40_csharp_grammar_node_kinds() {
        let source = r#"
class Board
{
    int Pick(int? a, Board b)
    {
        a ??= 1;
        var x = a ?? b?.Size;
        switch (a) { case 1: break; default: break; }
        return x;
    }
}
"#;
        let found = kinds(source);
        for kind in [
            "compilation_unit",
            "class_declaration",
            "method_declaration",
            "switch_section",
            "conditional_access_expression",
            "assignment_expression",
            "binary_expression",
        ] {
            assert!(found.iter().any(|k| k == kind), "no {kind} node");
        }
    }

    // CR-40, R87, R96
    #[test]
    fn cr_40_csharp_methods_and_types() {
        let source = r#"
namespace Demo
{
    public class Box
    {
        public int Choose(int x)
        {
            if (x > 0) { return 1; }
            return 0;
        }

        public void Declare(bool flag)
        {
            if (flag) { }
        }
    }
}
"#;
        let functions = functions_in_source(source, "src/Demo/Box.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("Demo.Box", "Choose", 2), ("Demo.Box", "Declare", 2),]
        );
    }

    // CR-40, R87
    #[test]
    fn cr_40_csharp_namespaces() {
        let block = r#"
namespace Shop.Items
{
    class Outer
    {
        void Plain() { }
        class Inner
        {
            void Deep(bool a) { if (a) { } }
        }
    }
}
"#;
        let functions = functions_in_source(block, "src/Outer.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Shop.Items.Outer", "Plain", 1),
                ("Shop.Items.Outer.Inner", "Deep", 2),
            ]
        );

        let file_scoped = "namespace Shop.Items;\nclass Outer { void Plain() { } }\n";
        let functions = functions_in_source(file_scoped, "src/Outer.cs", "/proj");
        assert_eq!(located(&functions), vec![("Shop.Items.Outer", "Plain", 1)]);

        let no_namespace = "class Only { void Plain() { } }\n";
        let functions = functions_in_source(no_namespace, "src/Only.cs", "/proj");
        assert_eq!(located(&functions), vec![("Only", "Plain", 1)]);
    }

    // CR-40, R88, D13
    #[test]
    fn cr_40_csharp_constructor_names() {
        let source = r#"
namespace Demo
{
    public class Board
    {
        static Board() { }
        public Board() { }
    }
}
"#;
        let functions = functions_in_source(source, "src/Demo/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("Demo.Board", ".cctor", 1), ("Demo.Board", ".ctor", 1)]
        );
    }

    // CR-40, R88, D2
    #[test]
    fn cr_40_csharp_finalizer_and_operator_names() {
        let source = r#"
namespace Demo
{
    public class Board
    {
        ~Board() { }
        public static Board operator +(Board a, Board b) => a;
        public static Board operator checked -(Board a, Board b) => a;
        public static implicit operator int(Board b) => 1;
    }
}
"#;
        let functions = functions_in_source(source, "src/Demo/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Demo.Board", ".dtor", 1),
                ("Demo.Board", "operator +", 1),
                ("Demo.Board", "operator checked -", 1),
                ("Demo.Board", "operator int", 1),
            ]
        );
    }

    // CR-40, R89
    #[test]
    fn cr_40_csharp_constructor_initializer_decisions_count() {
        let source = "class Board { public Board(int a, int b) : base(a ?? b) { } }\n";
        let functions = functions_in_source(source, "src/Board.cs", "/proj");
        assert_eq!(located(&functions), vec![("Board", ".ctor", 2)]);
    }

    // CR-40, R88
    #[test]
    fn cr_40_csharp_primary_constructor_is_not_an_entry() {
        let source = r#"
public class D(string s) : B(s ?? "x")
{
    public int M() => 1;
}
"#;
        let functions = functions_in_source(source, "src/D.cs", "/proj");
        assert_eq!(located(&functions), vec![("D", "M", 1)]);
    }

    // CR-40, R88, D13
    #[test]
    fn cr_40_csharp_accessor_names() {
        let source = r#"
namespace Demo
{
    public class Board
    {
        public int Total { get { return 1; } set { } init { } }
        public event System.Action Changed { add { } remove { } }
        public int this[int i] { get { return i; } set { } }
    }
}
"#;
        let functions = functions_in_source(source, "src/Demo/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Demo.Board", "get_Total", 1),
                ("Demo.Board", "set_Total", 1),
                ("Demo.Board", "init_Total", 1),
                ("Demo.Board", "add_Changed", 1),
                ("Demo.Board", "remove_Changed", 1),
                ("Demo.Board", "get_Item", 1),
                ("Demo.Board", "set_Item", 1),
            ]
        );
    }

    // CR-40, R88, D12
    #[test]
    fn cr_40_csharp_expression_bodied_members_are_entries() {
        let source = r#"
namespace Demo
{
    public class Board
    {
        public int Total => 1;
        public int this[int i] => i;
    }
}
"#;
        let functions = functions_in_source(source, "src/Demo/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Demo.Board", "get_Total", 1),
                ("Demo.Board", "get_Item", 1)
            ]
        );
    }

    // CR-40, R90
    #[test]
    fn cr_40_csharp_field_lambda_is_an_entry() {
        let source = r#"
namespace Demo
{
    public class Board
    {
        private System.Func<int, int> pick = x => x;
        private System.Func<int, int> legacy = delegate(int x) { return x; };
    }
}
"#;
        let functions = functions_in_source(source, "src/Demo/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("Demo.Board", "pick", 1), ("Demo.Board", "legacy", 1)]
        );
    }

    // CR-40, R91, D3
    #[test]
    fn cr_40_csharp_top_level_functions_are_entries_in_program() {
        let source = r#"
using System;
int add(int a) => a;
var twice = (int n) => n * 2;
Console.WriteLine(add(twice(1)));
"#;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("Program", "add", 1), ("Program", "twice", 1)]
        );
    }

    // CR-40, R91
    #[test]
    fn cr_40_csharp_top_level_code_is_not_an_entry() {
        let source = "if (args.Length > 0) { }\nSystem.Console.WriteLine(1);\n";
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert!(functions.is_empty(), "{functions:?}");
    }

    // CR-40, R92
    #[test]
    fn cr_40_csharp_decisions_match_typescript() {
        let source = r#"
class Board
{
    int If(int a) { if (a > 0) { } return a; }
    int For(int a) { for (int i = 0; i < a; i++) { } return a; }
    int Each(int[] xs) { foreach (var x in xs) { } return 0; }
    int While(int a) { while (a > 0) { a--; } return a; }
    int Do(int a) { do { a++; } while (a < 1); return a; }
    int Catch(int a) { try { } catch (System.Exception) { } return a; }
    int Filter(int a) { try { } catch (System.Exception e) when (a > 0) { } return a; }
    int Cond(int a) { return a > 0 ? 1 : 0; }
    int Section(int a) { switch (a) { case 1: break; default: break; } return a; }
    int Arm(int a) { return a switch { 1 => 1, _ => 0 }; }
    int Logic(int a, int b) { return a > 0 && b > 0 || a < b ? 1 : 0; }
    int Pattern(int a) { return a is 1 and 2 ? 1 : 0; }
}
"#;
        let functions = functions_in_source(source, "src/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Board", "If", 2),
                ("Board", "For", 2),
                ("Board", "Each", 2),
                ("Board", "While", 2),
                ("Board", "Do", 2),
                ("Board", "Catch", 2),
                ("Board", "Filter", 3),
                ("Board", "Cond", 2),
                ("Board", "Section", 3),
                ("Board", "Arm", 3),
                ("Board", "Logic", 4),
                ("Board", "Pattern", 3),
            ]
        );
    }

    // CR-40, R92, D4
    #[test]
    fn cr_40_csharp_switch_sections_and_arms() {
        let source = r#"
class Board
{
    int Pick(int a)
    {
        switch (a)
        {
            case 1: break;
            case 2 when a > 0: break;
            default: break;
        }
        return a switch { 1 => 1, 2 when a > 0 => 2, _ => 0 };
    }
}
"#;
        let functions = functions_in_source(source, "src/Board.cs", "/proj");
        assert_eq!(located(&functions), vec![("Board", "Pick", 9)]);
    }

    // CR-40, R92
    #[test]
    fn cr_40_csharp_null_operators_count_like_typescript() {
        let source = r#"
class Board
{
    int Size => 1;
    int this[int i] => i;
    int Choose(int? a, Board b, Board c)
    {
        return a ?? b?.Size ?? c?.Size ?? c?[0];
    }
}
"#;
        let functions = functions_in_source(source, "src/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Board", "get_Size", 1),
                ("Board", "get_Item", 1),
                ("Board", "Choose", 7),
            ]
        );
    }

    // CR-40, R92
    #[test]
    fn cr_40_csharp_null_assignment_is_not_a_decision() {
        let source = r#"
class Board
{
    int Pick(int? a)
    {
        a ??= 1;
        return a ?? 0;
    }
}
"#;
        let functions = functions_in_source(source, "src/Board.cs", "/proj");
        assert_eq!(located(&functions), vec![("Board", "Pick", 2)]);
    }

    // CR-40, R92, D17
    #[test]
    fn cr_40_csharp_preprocessor_branches_all_count() {
        let both = r#"
class Board
{
    int F(int x)
    {
#if DEBUG
        if (x > 0) { return 1; }
#else
        if (x < 0) { return -1; }
#endif
        return 0;
    }
}
"#;
        let functions = functions_in_source(both, "src/Board.cs", "/proj");
        assert_eq!(located(&functions), vec![("Board", "F", 3)]);

        let three = r#"
class Board
{
    int G(int x)
    {
#if A
        if (x > 0) { return 1; }
#elif B
        if (x < 0) { return -1; }
#else
        if (x == 0) { return 0; }
#endif
        return 1;
    }
}
"#;
        let functions = functions_in_source(three, "src/Board.cs", "/proj");
        assert_eq!(located(&functions), vec![("Board", "G", 4)]);
    }

    // CR-40, R93, D11
    #[test]
    fn cr_40_csharp_routes() {
        let source = r#"
using Microsoft.AspNetCore.Builder;
var app = WebApplication.Create();
app.MapGet("/users", (HttpContext req) => { if (req == null) { } return 1; });
app.MapPost("/users", () => 1);
app.MapPut("/users", () => 1);
app.MapPatch("/users", () => 1);
app.MapDelete("/users", () => 1);
app.Map("/users", () => 1);
app.MapMethods("/users", new[] { "GET" }, () => 1);
class Router
{
    void Mount(WebApplication app)
    {
        app.MapGet("/x", () => { if (true) { } return 1; });
    }
}
"#;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Program", "GET /users", 2),
                ("Program", "POST /users", 1),
                ("Program", "PUT /users", 1),
                ("Program", "PATCH /users", 1),
                ("Program", "DELETE /users", 1),
                ("Program", "MAP /users", 1),
                ("Program", "MAP /users#2", 1),
                ("Router", "Mount", 1),
                ("", "GET /x", 2),
            ]
        );
    }

    // CR-40, R93, R95
    #[test]
    fn cr_40_csharp_use_is_a_route() {
        let source = r#"
var app = WebApplication.Create();
app.Use(() => 1);
"#;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert_eq!(located(&functions), vec![("Program", "USE", 1)]);
    }

    // CR-40, R94
    #[test]
    fn cr_40_csharp_route_path_kinds() {
        let source = r##"
var app = WebApplication.Create();
app.MapGet("/plain", () => 1);
app.MapGet(@"C:\verbatim", () => 1);
app.MapGet("""/raw""", () => 1);
app.MapGet($"/users/{id}", () => 1);
app.MapGet($@"/verbatim/{id}", () => 1);
app.MapGet($"""/raw-interp/{id}""", () => 1);
app.MapGet($$"""/multi/{{id}}""", () => 1);
"##;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Program", "GET /plain", 1),
                ("Program", "GET C:\\verbatim", 1),
                ("Program", "GET /raw", 1),
                ("Program", "GET /users/{id}", 1),
                ("Program", "GET /verbatim/{id}", 1),
                ("Program", "GET /raw-interp/{id}", 1),
                ("Program", "GET /multi/{{id}}", 1),
            ]
        );
    }

    // CR-40, R94
    #[test]
    fn cr_40_csharp_route_path_from_map_group() {
        let source = r#"
var app = WebApplication.Create();
app.MapGroup("/api").MapGet("", () => 1);
app.MapGroup("/api").MapGet("/health", () => 1);
app.MapGroup("/api").Map("/status", () => 1);
"#;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Program", "GET /api", 1),
                ("Program", "GET /health", 1),
                ("Program", "MAP /status", 1),
            ]
        );
    }

    // CR-40, R94, R95
    #[test]
    fn cr_40_csharp_route_named_arguments() {
        let source = r#"
var app = WebApplication.Create();
app.MapGet(path: "/named", handler: () => 1);
"#;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert_eq!(located(&functions), vec![("Program", "GET /named", 1)]);
    }

    // CR-40, R94, R95
    #[test]
    fn cr_40_csharp_route_outside_a_method_keeps_the_namespace() {
        let source = r#"
class Router
{
    Func<int, int> Get = App.MapGet("/field", (x) => x > 0 ? 1 : 0);
}
"#;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert_eq!(located(&functions), vec![("", "GET /field", 2)]);
    }

    // CR-40, R95
    #[test]
    fn cr_40_csharp_method_group_handler_is_not_a_route() {
        let source = r#"
var app = WebApplication.Create();
app.MapGet("/x", Handler);
"#;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert!(functions.is_empty(), "{functions:?}");
    }

    // CR-41, R98
    #[test]
    fn cr_41_csharp_local_function_is_its_own_entry() {
        let source = r#"
namespace Demo
{
    class Board
    {
        int Total(int a)
        {
            int add(int b) => b + 1;
            return add(a);
        }
    }
}
"#;
        let functions = functions_in_source(source, "src/Demo/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("Demo.Board", "Total", 1), ("Demo", "Board.Total.add", 1)]
        );
    }

    // CR-41, R98
    #[test]
    fn cr_41_csharp_bound_lambda_is_its_own_entry() {
        let source = r#"
class Board
{
    void Outer(int a)
    {
        System.Func<int, int> twice = (int n) => n * 2;
        System.Action act = delegate() { if (a > 0) { } };
    }
}
"#;
        let functions = functions_in_source(source, "src/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Board", "Outer", 1),
                ("", "Board.Outer.twice", 1),
                ("", "Board.Outer.act", 2),
            ]
        );
    }

    // CR-41, R99
    #[test]
    fn cr_41_csharp_nested_name_lists_types_and_entries() {
        let source = r#"
namespace Demo
{
    class Board
    {
        int Total(int a)
        {
            int add(int b)
            {
                int leaf(int c) => c;
                return leaf(b);
            }
            return add(a);
        }
    }
}
"#;
        let functions = functions_in_source(source, "src/Demo/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("Demo.Board", "Total", 1),
                ("Demo", "Board.Total.add", 1),
                ("Demo", "Board.Total.add.leaf", 1),
            ]
        );
    }

    // CR-41, R99, D13
    #[test]
    fn cr_41_csharp_nested_name_in_a_constructor_keeps_the_double_dot() {
        let source = r#"
class Board
{
    Board()
    {
        void Check() { }
        Check();
    }
}
"#;
        let functions = functions_in_source(source, "src/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("Board", ".ctor", 1), ("", "Board..ctor.Check", 1)]
        );
    }

    // CR-41, R99
    #[test]
    fn cr_41_csharp_nested_function_without_a_namespace() {
        let source = r#"
class C
{
    int Outer(int a)
    {
        int inner(int b) => b;
        return inner(a);
    }
}
"#;
        let functions = functions_in_source(source, "src/C.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("C", "Outer", 1), ("", "C.Outer.inner", 1)]
        );
    }

    // CR-41, R101
    #[test]
    fn cr_41_csharp_nested_decisions_leave_the_outer() {
        let source = r#"
class C
{
    int Outer(int a)
    {
        int inner(int b)
        {
            if (b > 0) { return 1; }
            return 0;
        }
        return inner(a);
    }
}
"#;
        let functions = functions_in_source(source, "src/C.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("C", "Outer", 1), ("", "C.Outer.inner", 2)]
        );
    }

    // CR-41, R96, R102
    #[test]
    fn cr_41_csharp_route_bound_lambda_keeps_its_decisions() {
        let source = r#"
using Microsoft.AspNetCore.Builder;
var app = WebApplication.Create();
app.MapGet("/x", () => { System.Func<int, bool> ok = n => n > 0 && n < 9; return ok(1); });
"#;
        let functions = functions_in_source(source, "src/Program.cs", "/proj");
        assert_eq!(located(&functions), vec![("Program", "GET /x", 2)]);
    }

    // CR-41, R102
    #[test]
    fn cr_41_csharp_callback_stays_inside() {
        let source = r#"
using Microsoft.AspNetCore.Builder;
class C
{
    int Outer(int a)
    {
        var values = new[] { 1, 2 }.Select(n => n > 0 ? 1 : 0);
        var table = new System.Func<int>[] { () => a > 0 ? 1 : 0 };
        var indexed = values[() => a > 0 ? 1 : 0];
        var made = new Widget(() => a > 0 ? 1 : 0);
        return a;
    }
    void Routes(WebApplication app)
    {
        app.MapGet("/x", () => { if (true) { } return 1; });
    }
}
"#;
        let functions = functions_in_source(source, "src/C.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("C", "Outer", 5), ("C", "Routes", 1), ("", "GET /x", 2),]
        );
    }

    // CR-41, R98, R99
    #[test]
    fn cr_41_csharp_local_function_in_a_field_lambda() {
        let source = r#"
class Board
{
    private System.Func<int, int> pick = x =>
    {
        int bump(int n) => n + 1;
        return bump(x);
    };
}
"#;
        let functions = functions_in_source(source, "src/Board.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![("Board", "pick", 1), ("", "Board.pick.bump", 1),]
        );
    }

    // CR-41, R100
    #[test]
    fn cr_41_csharp_repeated_nested_name_gets_a_suffix() {
        let source = r#"
using Microsoft.AspNetCore.Builder;
class C
{
    void Outer(WebApplication app)
    {
        void helper() { }
        void helper() { }
        app.MapGet("/x", () => 1);
        app.MapGet("/x", () => 2);
    }
}
"#;
        let functions = functions_in_source(source, "src/C.cs", "/proj");
        assert_eq!(
            located(&functions),
            vec![
                ("C", "Outer", 1),
                ("", "C.Outer.helper", 1),
                ("", "C.Outer.helper#2", 1),
                ("", "GET /x", 1),
                ("", "GET /x#2", 1),
            ]
        );
    }
}
