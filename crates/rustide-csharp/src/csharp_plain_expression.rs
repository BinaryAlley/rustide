//! Finds out whether a debugger can evaluate a C# expression as it was typed, when nothing but its syntax is known (EXPREAD-004).

use rustide_syntax::{Node, Tree, parse_text};
use rustide_text::TextBuffer;
use rustide_user_interface::PlainSyntax;

use crate::csharp_syntax_extension::CSharpSyntaxExtension;

/// What stands in front of the expression, so that the parser takes it for one and not for a statement.
const BEFORE: &str = "x = ";

/// The kinds of the nodes, tokens included, that a plain expression is made of. Everything else needs the language service.
const PLAIN_KINDS: &[&str] = &[
    "identifier",
    "this",
    "member_access_expression",
    ".",
    "element_access_expression",
    "bracketed_argument_list",
    "argument",
    "[",
    "]",
    ",",
    "parenthesized_expression",
    "(",
    ")",
    "prefix_unary_expression",
    "binary_expression",
    "+",
    "-",
    "*",
    "/",
    "%",
    "<",
    "<=",
    ">",
    ">=",
    "==",
    "!=",
];

/// The kinds of the literals. What is in them is not looked at.
const LITERAL_KINDS: &[&str] = &[
    "integer_literal",
    "real_literal",
    "character_literal",
    "string_literal",
    "verbatim_string_literal",
    "raw_string_literal",
    "boolean_literal",
    "null_literal",
];

/// The kinds of the literals that the debugger does not compare as C# does: it takes an empty text and `null` for equal.
const INCOMPARABLE_KINDS: &[&str] = &["null_literal", "string_literal", "verbatim_string_literal", "raw_string_literal"];

/// The kinds of the expressions that a value can be assigned to, whatever they are made of (VARIABLES-118).
const SETTABLE_KINDS: &[&str] = &["identifier", "member_access_expression", "element_access_expression"];

/// Returns whether `expression` is a name, a member or an element, so that its syntax allows a value to be assigned to it (VARIABLES-118).
pub(crate) fn looks_settable(expression: &str) -> bool {
    let expression = expression.trim();
    let tree = tree_of(expression);
    tree.is_some_and(|read| whole_expression(&read, expression.len()).is_some_and(|whole| SETTABLE_KINDS.contains(&whole.kind())))
}

/// Returns the text of what `expression` sets when it is an assignment as a whole, simple or compound, or has `++` or `--` at one of its ends.
pub(crate) fn assigned_target(expression: &str) -> Option<String> {
    let expression = expression.trim();
    let tree = tree_of(expression)?;
    let mut whole = whole_expression(&tree, expression.len())?;
    while whole.kind() == "parenthesized_expression" {
        whole = only_child(whole, &["(", ")"])?;
    }
    let target = match whole.kind() {
        "assignment_expression" => whole.child_by_field_name("left")?,
        "prefix_unary_expression" | "postfix_unary_expression" => {
            let changes = whole.children(&mut whole.walk()).any(|child| ["++", "--"].contains(&child.kind()));
            only_child(whole, &["++", "--"]).filter(|_| changes)?
        }
        _ => return None,
    };
    let start = target.start_byte().checked_sub(BEFORE.len())?;
    expression.get(start..target.end_byte().checked_sub(BEFORE.len())?).map(str::to_owned)
}

/// Returns the syntax of a statement with `expression` in it.
fn tree_of(expression: &str) -> Option<Tree> {
    // The line break ends a comment that would hide the semicolon.
    let snapshot = TextBuffer::new(&format!("{BEFORE}{expression}\n;")).snapshot();
    parse_text(tree_sitter_c_sharp::LANGUAGE, &CSharpSyntaxExtension, &snapshot)
}

/// Returns what the syntax of `expression` shows.
pub(crate) fn plain_syntax(expression: &str) -> PlainSyntax {
    let expression = expression.trim();
    let Some(tree) = tree_of(expression) else { return PlainSyntax::Other };
    match whole_expression(&tree, expression.len()) {
        Some(whole) if whole.kind() == "identifier" => PlainSyntax::Name,
        Some(whole) if is_plain(whole) => PlainSyntax::Compound,
        Some(_) | None => PlainSyntax::Other,
    }
}

/// Returns the expression in `tree`, or `None` when the text, which has `length` bytes, is not exactly one expression.
fn whole_expression(tree: &Tree, length: usize) -> Option<Node<'_>> {
    let root = tree.root_node();
    if root.has_error() {
        return None;
    }
    let assignment = only_child(only_child(only_child(root, &[])?, &[])?, &[";"])?;
    let whole = assignment.child_by_field_name("right").filter(|_| assignment.kind() == "assignment_expression")?;
    let range = BEFORE.len()..BEFORE.len().saturating_add(length);
    (whole.byte_range() == range).then_some(whole)
}

/// Returns the only child of `node` beside the tokens `others`, or `None` when there are none or several.
fn only_child<'tree>(node: Node<'tree>, others: &[&str]) -> Option<Node<'tree>> {
    let mut cursor = node.walk();
    let mut children = node.children(&mut cursor).filter(|child| !others.contains(&child.kind()));
    children.next().filter(|_| children.next().is_none())
}

/// Returns whether `whole` is made of nothing but what is plain. It keeps the nodes in a list of its own, because an expression can be nested deeply.
fn is_plain(whole: Node<'_>) -> bool {
    let mut left = vec![whole];
    while let Some(node) = left.pop() {
        if LITERAL_KINDS.contains(&node.kind()) {
            continue;
        }
        if !PLAIN_KINDS.contains(&node.kind()) || compares_incomparable(node) || goes_by_pointer(node) {
            return false;
        }
        left.extend(node.children(&mut node.walk()));
    }
    true
}

/// Returns whether `node` compares something with a literal that the debugger does not compare as C# does.
fn compares_incomparable(node: Node<'_>) -> bool {
    let children: Vec<&str> = node.children(&mut node.walk()).map(|child| innermost(child).kind()).collect();
    children.iter().any(|kind| matches!(*kind, "==" | "!=")) && children.iter().any(|kind| INCOMPARABLE_KINDS.contains(kind))
}

/// Returns whether `node` reads what a pointer points to, whose sign is that of a multiplication as well.
fn goes_by_pointer(node: Node<'_>) -> bool {
    node.kind() == "prefix_unary_expression" && node.child(0).is_none_or(|sign| !matches!(sign.kind(), "+" | "-"))
}

/// Returns what is in the brackets around `node`, or `node` itself when there are none.
fn innermost(mut node: Node<'_>) -> Node<'_> {
    while let Some(inner) = Some(node).filter(|around| around.kind() == "parenthesized_expression").and_then(|around| only_child(around, &["(", ")"])) {
        node = inner;
    }
    node
}

#[cfg(test)]
#[path = "../tests/unit/csharp_plain_expression.rs"]
mod tests;
