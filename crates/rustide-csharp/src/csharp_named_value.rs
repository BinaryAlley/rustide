//! Finds the value that a name in a C# text stands for while a program is paused (VARIABLES-101, VARIABLES-102), and the expression that
//! ends with a name (VARIABLES-134).

use std::ops::Range;

use rustide_editor::{NamedValue, NamedValueRoot};
use rustide_syntax::{Node, Tree, parse_text};
use rustide_text::{ByteOffset, TextSnapshot};

use crate::{
    csharp_syntax_extension::CSharpSyntaxExtension,
    csharp_variable_declarations::{declares_variable, query_declares},
};

/// The kinds of the declarations with a body that runs whatever part of them is asked about.
const FUNCTIONS: &[&str] = &[
    "method_declaration",
    "constructor_declaration",
    "destructor_declaration",
    "operator_declaration",
    "conversion_operator_declaration",
    "local_function_statement",
    "lambda_expression",
    "anonymous_method_expression",
    "accessor_declaration",
];

/// The kinds of the declarations of types, out of which no variable reaches.
const TYPES: &[&str] = &["class_declaration", "struct_declaration", "interface_declaration", "record_declaration", "enum_declaration"];

/// The kinds of the nodes in which a name is that of a type, a namespace, a label or an attribute.
const NAMES_OF_NO_VALUE: &[&str] = &[
    "alias_qualified_name",
    "attribute",
    "base_list",
    "constant_pattern",
    "explicit_interface_specifier",
    "generic_name",
    "goto_statement",
    "labeled_statement",
    "qualified_name",
    "type_argument_list",
    "type_parameter",
    "type_parameter_constraints_clause",
    "using_directive",
];

/// A node on the way from the whole text down to a place in it, and which field of the one above it is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Step<'tree> {
    /// The node.
    pub(crate) node: Node<'tree>,
    /// Its field.
    pub(crate) field: Option<&'tree str>,
}

/// The names of an expression, as they are collected from the last to the first.
struct NameChain<'tree> {
    /// The names, the last of the expression first.
    names: Vec<String>,
    /// Where the expression begins.
    start: usize,
    /// The first name.
    root: Node<'tree>,
}

/// Returns the value that the name at `position` of `snapshot` stands for while the program is paused at the statement that begins at `statement`.
pub(crate) fn named_value(snapshot: &TextSnapshot, position: ByteOffset, statement: ByteOffset) -> Option<NamedValue> {
    let tree = parse_text(tree_sitter_c_sharp::LANGUAGE, &CSharpSyntaxExtension, snapshot)?;
    let path = path_to(&tree, position)?;
    let target = expression_of_name(&path)?;
    let mut chain = name_chain(snapshot, &path, target)?;
    chain.names.reverse();
    let paused_in = innermost_function(&path_to(&tree, statement)?)?;
    let is_this = chain.root.kind() == "this";
    let root = root_of(snapshot, &path, chain.names.first().filter(|_| !is_this).map(String::as_str), Pause { function: paused_in, statement })?;
    Some(NamedValue { range: ByteOffset::new(chain.start)..ByteOffset::new(path.get(target)?.node.end_byte()), names: chain.names, root })
}

/// Returns where the expression is that ends with the name at `position` of `snapshot`, with all that stands before it, or `None` when no name of a value is
/// there.
pub(crate) fn expression_at(snapshot: &TextSnapshot, position: ByteOffset) -> Option<Range<ByteOffset>> {
    let tree = parse_text(tree_sitter_c_sharp::LANGUAGE, &CSharpSyntaxExtension, snapshot)?;
    let path = path_to(&tree, position)?;
    let target = expression_of_name(&path)?;
    let mut first = target;
    // What stands behind a question mark goes on from what is before it, which is in the access around it.
    while begins_behind_question_mark(path.get(first)?.node) {
        let is_access = |index: &usize| path.get(*index).is_some_and(|step| step.node.kind() == "conditional_access_expression");
        let is_behind = |index: &usize| path.get(index.saturating_add(1)).is_some_and(|below| below.field != Some("condition"));
        first = (0..first).rev().find(|index| is_access(index) && is_behind(index))?;
    }
    Some(ByteOffset::new(path.get(first)?.node.start_byte())..ByteOffset::new(path.get(target)?.node.end_byte()))
}

/// Returns whether `node` begins with a member or an element of what stands before a question mark.
fn begins_behind_question_mark(node: Node<'_>) -> bool {
    let mut first = Some(node);
    while let Some(part) = first {
        if matches!(part.kind(), "member_binding_expression" | "element_binding_expression") {
            return true;
        }
        first = part.child(0);
    }
    false
}

/// Where the program is paused.
#[derive(Clone, Copy)]
struct Pause<'tree> {
    /// The innermost function around the statement.
    function: Node<'tree>,
    /// Where the statement begins.
    statement: ByteOffset,
}

/// Returns the nodes from the whole text down to the token at `position`, or `None` when none is there.
///
/// It goes down once, because asking a node for the one above it starts at the top each time, which takes long in code that is nested deeply.
fn path_to(tree: &Tree, position: ByteOffset) -> Option<Vec<Step<'_>>> {
    let mut cursor = tree.walk();
    let mut path = vec![Step { node: cursor.node(), field: None }];
    while cursor.goto_first_child_for_byte(position.get()).is_some() {
        path.push(Step { node: cursor.node(), field: cursor.field_name() });
    }
    let last = path.last()?.node;
    (path.len() > 1 && range_of(last).contains(&position)).then_some(path)
}

/// Returns the index in `path` of the expression that the name at its end completes, or `None` when that name stands for no value.
fn expression_of_name(path: &[Step<'_>]) -> Option<usize> {
    let name = path.len().checked_sub(1)?;
    let (step, above) = (path.get(name)?, path.get(name.checked_sub(1)?)?);
    if path.iter().any(|around| around.node.kind() == "attribute_list") {
        return None;
    }
    let is_member = matches!(above.node.kind(), "member_access_expression" | "member_binding_expression") && step.field == Some("name");
    let can_be_value = match step.node.kind() {
        "identifier" => is_member || is_variable_name(*step, above.node) || is_used_as_value(*step, above.node),
        "implicit_parameter" => true,
        "this" => !matches!(above.node.kind(), "constructor_initializer" | "indexer_declaration" | "modifier" | "parameter"),
        _ => false,
    };
    let target = if is_member { name.checked_sub(1)? } else { name };
    (can_be_value && !names_member_to_match(path, target)).then_some(target)
}

/// Returns whether `step`, a name in `above`, is where a variable or a parameter is declared.
pub(crate) fn is_variable_name(step: Step<'_>, above: Node<'_>) -> bool {
    match step.node.kind() {
        "implicit_parameter" => true,
        "identifier" => match above.kind() {
            "variable_declarator"
            | "parameter"
            | "parameter_list"
            | "bracketed_parameter_list"
            | "declaration_expression"
            | "declaration_pattern"
            | "recursive_pattern"
            | "var_pattern"
            | "list_pattern"
            | "parenthesized_variable_designation"
            | "catch_declaration" => step.field == Some("name"),
            "foreach_statement" => step.field == Some("left"),
            _ => false,
        },
        _ => false,
    }
}

/// Returns whether `step`, a name in `above` that declares nothing, is used for its value there.
fn is_used_as_value(step: Step<'_>, above: Node<'_>) -> bool {
    let is_type =
        matches!(step.field, Some("name" | "type" | "returns")) || (step.field == Some("right") && matches!(above.kind(), "as_expression" | "is_expression"));
    let is_given_name = matches!(above.kind(), "with_initializer" | "anonymous_object_creation_expression") && is_followed_by(step.node, above, "=");
    !is_type && !is_given_name && !NAMES_OF_NO_VALUE.contains(&above.kind())
}

/// Returns whether the expression at `target` of `path` only says which member an initializer sets or a pattern looks at, or is a constant or a type that a
/// pattern compares with.
fn names_member_to_match(path: &[Step<'_>], target: usize) -> bool {
    let mut index = target;
    while let (Some(step), Some(above)) = (path.get(index), index.checked_sub(1).and_then(|above| path.get(above))) {
        match above.node.kind() {
            "member_access_expression" => index = index.saturating_sub(1),
            "subpattern" => return is_followed_by(step.node, above.node, ":"),
            "constant_pattern" => return true,
            "assignment_expression" => {
                let around = index.checked_sub(2).and_then(|around| path.get(around));
                return index == target && step.field == Some("left") && around.is_some_and(|around| around.node.kind() == "initializer_expression");
            }
            _ => return false,
        }
    }
    false
}

/// Returns whether the token `token` stands behind `node` in `above`.
fn is_followed_by(node: Node<'_>, above: Node<'_>, token: &str) -> bool {
    above.children(&mut above.walk()).skip_while(|child| *child != node).skip(1).find(|child| !child.is_extra()).is_some_and(|next| next.kind() == token)
}

/// Returns the names of the expression at `target` of `path`, or `None` when it has something else in it, such as a call.
fn name_chain<'tree>(snapshot: &TextSnapshot, path: &[Step<'tree>], target: usize) -> Option<NameChain<'tree>> {
    // The accesses with a question mark in whose second part the expression is, the innermost last. A name behind a question mark belongs to the first part.
    let mut accesses: Vec<Node<'tree>> = path
        .iter()
        .zip(path.iter().skip(1))
        .take(target)
        .filter(|(step, below)| step.node.kind() == "conditional_access_expression" && below.field != Some("condition"))
        .map(|(step, _)| step.node)
        .collect();
    let mut node = path.get(target)?.node;
    let mut start = node.start_byte();
    let mut names = Vec::new();
    loop {
        node = match node.kind() {
            "identifier" | "implicit_parameter" | "this" => {
                names.push(name_of(snapshot, node)?);
                return Some(NameChain { names, start, root: node });
            }
            "member_access_expression" => {
                names.push(member_name(snapshot, node)?);
                node.child_by_field_name("expression").filter(|_| node.children(&mut node.walk()).any(|child| child.kind() == "."))?
            }
            "member_binding_expression" => {
                names.push(member_name(snapshot, node)?);
                accesses.pop()?.child_by_field_name("condition")?
            }
            "conditional_access_expression" => {
                accesses.push(node);
                node.children(&mut node.walk()).filter(|child| !child.is_extra()).last()?
            }
            "parenthesized_expression" => node.children(&mut node.walk()).find(|child| !child.is_extra() && child.kind() != "(")?,
            "postfix_unary_expression" => {
                let is_only_mark = node.children(&mut node.walk()).any(|child| child.kind() == "!");
                node.children(&mut node.walk()).find(|child| !child.is_extra()).filter(|_| is_only_mark)?
            }
            _ => return None,
        };
        start = start.min(node.start_byte());
    }
}

/// Returns the name of the member that `access` leads to, unless it has type arguments, as only a method has.
fn member_name(snapshot: &TextSnapshot, access: Node<'_>) -> Option<String> {
    access.child_by_field_name("name").filter(|name| name.kind() == "identifier").and_then(|name| name_of(snapshot, name))
}

/// Returns what `node` is called, without the mark that lets a keyword be a name.
pub(crate) fn name_of(snapshot: &TextSnapshot, node: Node<'_>) -> Option<String> {
    let text = snapshot.text_in(range_of(node)).ok()?;
    Some(text.strip_prefix('@').unwrap_or(&text).to_owned())
}

/// Returns what `name`, or `this` when it is `None`, stands for at the end of `path`; or `None` when it is not certain that the function of `pause` knows it as
/// the same.
fn root_of(snapshot: &TextSnapshot, path: &[Step<'_>], name: Option<&str>, pause: Pause<'_>) -> Option<NamedValueRoot> {
    let position = ByteOffset::new(path.last()?.node.start_byte());
    let mut was_paused_function_passed = false;
    for (index, step) in path.iter().enumerate().rev() {
        let kind = step.node.kind();
        if TYPES.contains(&kind) {
            break;
        }
        if kind == "query_expression" && name.is_some_and(|name| query_declares(snapshot, step.node, name)) {
            return None;
        }
        if !is_function(path, index) {
            continue;
        }
        was_paused_function_passed |= step.node == pause.function;
        let Some(name) = name else { continue };
        let around = path.get(..index).unwrap_or_default();
        if let Some(scope) = declares_variable(snapshot, step.node, around, name, position) {
            return (was_paused_function_passed && scope.contains(&pause.statement)).then_some(NamedValueRoot::Variable);
        }
    }
    let root = if name.is_some() { NamedValueRoot::Member } else { NamedValueRoot::Variable };
    was_paused_function_passed.then_some(root)
}

/// Returns the innermost function on `path`.
fn innermost_function<'tree>(path: &[Step<'tree>]) -> Option<Node<'tree>> {
    let index = (0..path.len()).rev().find(|index| is_function(path, *index))?;
    path.get(index).map(|step| step.node)
}

/// Returns whether the node at `index` of `path` is a function that has the rest of the path in it: also a property with an expression as its body, and the
/// whole text for the statements outside of all types.
fn is_function(path: &[Step<'_>], index: usize) -> bool {
    let below = path.get(index.saturating_add(1)).map_or("", |below| below.node.kind());
    path.get(index).is_some_and(|step| match step.node.kind() {
        "property_declaration" | "indexer_declaration" => below == "arrow_expression_clause",
        "compilation_unit" => below == "global_statement",
        kind => FUNCTIONS.contains(&kind),
    })
}

/// Returns whether variables that are declared in a node of the kind `kind` are not those of the code around it.
pub(crate) fn has_own_variables(kind: &str) -> bool {
    FUNCTIONS.contains(&kind) || TYPES.contains(&kind)
}

/// Returns the range of `node`.
pub(crate) fn range_of(node: Node<'_>) -> Range<ByteOffset> {
    ByteOffset::new(node.start_byte())..ByteOffset::new(node.end_byte())
}

#[cfg(test)]
#[path = "../tests/unit/csharp_named_value.rs"]
mod tests;
