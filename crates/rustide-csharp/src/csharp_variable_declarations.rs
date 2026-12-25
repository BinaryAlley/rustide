//! Finds where a function of a C# text declares a variable, and where that variable can be used (VARIABLES-102).

use std::ops::Range;

use rustide_syntax::Node;
use rustide_text::{ByteOffset, TextSnapshot};

use crate::csharp_named_value::{Step, has_own_variables, is_variable_name, name_of, range_of};

/// The kinds of the nodes out of which no variable reaches that is declared in them.
const SCOPES: &[&str] = &[
    "block",
    "catch_clause",
    "fixed_statement",
    "for_statement",
    "foreach_statement",
    "switch_body",
    "switch_expression_arm",
    "using_statement",
    "while_statement",
];

/// A node that is still to be looked at, and where what it declares can be used.
struct Waiting<'tree> {
    /// The node.
    node: Node<'tree>,
    /// Where a variable of a declaration statement can be used.
    scope: Range<ByteOffset>,
    /// Where a variable of a pattern can be used, which in a `switch` is only the section that it is in.
    pattern_scope: Range<ByteOffset>,
}

/// Returns where the variable or the parameter `name` can be used that the function `function` declares and that can be used at `position`, or `None` when it
/// declares none. The nodes above the function are `around`.
pub(crate) fn declares_variable(
    snapshot: &TextSnapshot,
    function: Node<'_>,
    around: &[Step<'_>],
    name: &str,
    position: ByteOffset,
) -> Option<Range<ByteOffset>> {
    let whole = range_of(function);
    if declares_without_a_word(function, name) || declares_for_accessor(snapshot, function, around, name) {
        return Some(whole);
    }
    // Code can be nested as deeply as a file is long, so what is left to look at is kept here and not on the thread's stack.
    let mut waiting = vec![Waiting { node: function, scope: whole.clone(), pattern_scope: whole }];
    while let Some(Waiting { node, scope, pattern_scope }) = waiting.pop() {
        for step in steps_below(node) {
            let kind = step.node.kind();
            if is_variable_name(step, node) && name_of(snapshot, step.node).is_some_and(|declared| declared == name) {
                let usable = if node.kind() == "variable_declarator" { &scope } else { &pattern_scope };
                if usable.contains(&position) {
                    return Some(usable.clone());
                }
            }
            let is_outside = node.kind() == "compilation_unit" && kind != "global_statement";
            if has_own_variables(kind) || is_outside || kind == "attribute_list" {
                continue;
            }
            let own = range_of(step.node);
            let below = if SCOPES.contains(&kind) {
                Waiting { node: step.node, scope: own.clone(), pattern_scope: own }
            } else if kind == "switch_section" {
                Waiting { node: step.node, scope: scope.clone(), pattern_scope: own }
            } else {
                Waiting { node: step.node, scope: scope.clone(), pattern_scope: pattern_scope.clone() }
            };
            waiting.push(below);
        }
    }
    None
}

/// Returns whether the query `query` declares `name`, whose values no variable of the function holds.
pub(crate) fn query_declares(snapshot: &TextSnapshot, query: Node<'_>, name: &str) -> bool {
    let mut waiting = vec![query];
    while let Some(node) = waiting.pop() {
        for step in steps_below(node) {
            if step.field == Some("name") && name_of(snapshot, step.node).is_some_and(|declared| declared == name) {
                return true;
            }
            if matches!(step.node.kind(), "from_clause" | "join_clause" | "join_into_clause" | "let_clause") {
                waiting.push(step.node);
            }
        }
    }
    false
}

/// Returns whether `function` has `name` without declaring it: what a setter gets, and the arguments of a program whose statements stand in no type.
fn declares_without_a_word(function: Node<'_>, name: &str) -> bool {
    match function.kind() {
        "accessor_declaration" => name == "value" && function.child_by_field_name("name").is_some_and(|accessor| accessor.kind() != "get"),
        "compilation_unit" => name == "args",
        _ => false,
    }
}

/// Returns whether `function` is an accessor of an indexer, the last of which is in `around`, that has the parameter `name`.
fn declares_for_accessor(snapshot: &TextSnapshot, function: Node<'_>, around: &[Step<'_>], name: &str) -> bool {
    let is_accessor = function.kind() == "accessor_declaration";
    let Some(indexer) = around.iter().rev().take(2).find(|step| is_accessor && step.node.kind() == "indexer_declaration") else { return false };
    let Some(parameters) = indexer.node.child_by_field_name("parameters") else { return false };
    let is_named = |node: Node<'_>| {
        steps_below(node).into_iter().any(|step| is_variable_name(step, node) && name_of(snapshot, step.node).is_some_and(|declared| declared == name))
    };
    is_named(parameters) || parameters.named_children(&mut parameters.walk()).any(is_named)
}

/// Returns what is directly in `node`, with its fields.
fn steps_below(node: Node<'_>) -> Vec<Step<'_>> {
    let mut cursor = node.walk();
    let mut steps = Vec::new();
    let mut is_there = cursor.goto_first_child();
    while is_there {
        steps.push(Step { node: cursor.node(), field: cursor.field_name() });
        is_there = cursor.goto_next_sibling();
    }
    steps
}

#[cfg(test)]
#[path = "../tests/unit/csharp_variable_declarations.rs"]
mod tests;
