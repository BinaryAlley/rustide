//! Finds the places in a C# text at which a program can pause (BREAKPOINT-016).

use std::ops::Range;

use rustide_syntax::{Node, parse_text};
use rustide_text::{ByteOffset, TextSnapshot};

use crate::csharp_syntax_extension::CSharpSyntaxExtension;

/// Returns the places of `snapshot` at which a program can pause, ordered by where they begin, or `None` when the text cannot be parsed.
pub(crate) fn pause_places(snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
    let tree = parse_text(tree_sitter_c_sharp::LANGUAGE, &CSharpSyntaxExtension, snapshot)?;
    let mut places = Vec::new();
    // Code can be nested as deeply as a file is long, so what is left to look at is kept here and not on the thread's stack.
    let mut waiting = vec![tree.root_node()];
    while let Some(node) = waiting.pop() {
        add_places(node, &mut places);
        waiting.extend(node.named_children(&mut node.walk()));
    }
    places.retain(|place| place.start < place.end);
    places.sort_unstable_by_key(|place| (place.start, place.end));
    places.dedup_by_key(|place| place.start);
    Some(places)
}

/// Adds the places that `node` itself is or has. What is inside of it is looked at on its own.
fn add_places(node: Node<'_>, places: &mut Vec<Range<ByteOffset>>) {
    match node.kind() {
        "block" => places.extend(node.children(&mut node.walk()).filter(|child| matches!(child.kind(), "{" | "}")).map(range_of)),
        "expression_statement" | "return_statement" | "throw_statement" | "break_statement" | "continue_statement" | "goto_statement" | "yield_statement" => {
            places.push(range_of(node));
        }
        "local_declaration_statement" | "field_declaration" | "event_field_declaration" if gives_value(node) => places.extend(without_attributes(node)),
        "if_statement" | "while_statement" | "for_statement" | "foreach_statement" | "switch_statement" | "using_statement" | "lock_statement"
        | "fixed_statement" => places.extend(end_of_head(node).map(|end| ByteOffset::new(node.start_byte())..end)),
        "do_statement" => {
            let condition = child_of(node, "while");
            places.extend(condition.map(|keyword| ByteOffset::new(keyword.start_byte())..ByteOffset::new(node.end_byte())));
        }
        "catch_clause" => {
            let last_of_head = node.child_by_field_name("body").and_then(|body| body.prev_sibling());
            places.extend(last_of_head.map(|last| ByteOffset::new(node.start_byte())..ByteOffset::new(last.end_byte())));
        }
        "arrow_expression_clause" => places.extend(node.named_children(&mut node.walk()).find(|child| !child.is_extra()).map(range_of)),
        "lambda_expression" => places.extend(node.child_by_field_name("body").filter(|body| body.kind() != "block").map(range_of)),
        "property_declaration" => places.extend(node.child_by_field_name("value").filter(|value| value.kind() != "arrow_expression_clause").map(range_of)),
        "constructor_declaration" => places.extend(constructor_head(node)),
        _ => {}
    }
}

/// Returns where the head of the statement `node` ends, which is behind the bracket that closes it.
fn end_of_head(node: Node<'_>) -> Option<ByteOffset> {
    let bracket = child_of(node, ")").map(|bracket| bracket.end_byte());
    let value = || node.child_by_field_name("value").map(|value| value.end_byte());
    bracket.or_else(value).map(ByteOffset::new)
}

/// Returns the head of the constructor `node`: the call of another constructor when it has one, and else what is before its body.
fn constructor_head(node: Node<'_>) -> Option<Range<ByteOffset>> {
    if let Some(initializer) = child_of(node, "constructor_initializer") {
        let call = initializer.children(&mut initializer.walk()).find(|child| matches!(child.kind(), "base" | "this"))?;
        return Some(ByteOffset::new(call.start_byte())..ByteOffset::new(initializer.end_byte()));
    }
    let parameters = node.child_by_field_name("parameters")?;
    without_attributes(node).map(|whole| whole.start..ByteOffset::new(parameters.end_byte()))
}

/// Returns whether the declaration `node` gives a variable a value while the program runs, which one of a constant does not.
fn gives_value(node: Node<'_>) -> bool {
    let is_constant = node.children(&mut node.walk()).any(|child| child.kind() == "const" || (child.kind() == "modifier" && holds_const(child)));
    let Some(variables) = child_of(node, "variable_declaration") else { return false };
    !is_constant
        && variables
            .named_children(&mut variables.walk())
            .filter(|child| child.kind() == "variable_declarator")
            .any(|variable| variable.children(&mut variable.walk()).any(|child| child.kind() == "="))
}

/// Returns whether `modifier` is the word that makes a constant.
fn holds_const(modifier: Node<'_>) -> bool {
    child_of(modifier, "const").is_some()
}

/// Returns the range of `node` without the attributes before it.
fn without_attributes(node: Node<'_>) -> Option<Range<ByteOffset>> {
    let first = node.children(&mut node.walk()).find(|child| !child.is_extra() && child.kind() != "attribute_list")?;
    Some(ByteOffset::new(first.start_byte())..ByteOffset::new(node.end_byte()))
}

/// Returns the first child of `node` with the kind `kind`.
fn child_of<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    node.children(&mut node.walk()).find(|child| child.kind() == kind)
}

/// Returns the range of `node`.
fn range_of(node: Node<'_>) -> Range<ByteOffset> {
    ByteOffset::new(node.start_byte())..ByteOffset::new(node.end_byte())
}

#[cfg(test)]
#[path = "../tests/unit/csharp_pause_places.rs"]
mod tests;
