//! The [`CSharpStructureProvider`] type.

use std::{ops::Range, sync::Arc};

use rustide_editor::{ArgumentPlace, BraceStructureProvider, DeclaredName, NamedValue, NavigationOutline, StructureProvider, StructureRegion, TextBlock};
use rustide_syntax::{Node, parse_text};
use rustide_text::{ByteOffset, TextSnapshot};

use crate::{csharp_arguments, csharp_comments, csharp_named_value, csharp_navigation, csharp_pause_places, csharp_syntax_extension::CSharpSyntaxExtension};

/// How deep declarations are looked for inside each other. Nobody writes a program like that, but a file can hold it.
const MAXIMUM_DEPTH: usize = 64;

/// Finds the structure of a C# text: its regions by the braces, as for other languages, and its declarations by the syntax tree (QUICKFIND-038,
/// REFHINT-001).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CSharpStructureProvider;

impl StructureProvider for CSharpStructureProvider {
    fn regions(&self, snapshot: &TextSnapshot) -> Vec<StructureRegion> {
        BraceStructureProvider.regions(snapshot)
    }

    fn blocks(&self, snapshot: &TextSnapshot) -> Option<Vec<TextBlock>> {
        let tree = parse_text(tree_sitter_c_sharp::LANGUAGE, &CSharpSyntaxExtension, snapshot)?;
        let mut finder = DeclarationFinder { snapshot, blocks: Vec::new() };
        finder.look_into(tree.root_node(), "", 0);
        Some(finder.blocks)
    }

    fn declared_names(&self, snapshot: &TextSnapshot) -> Vec<DeclaredName> {
        let mut names = Vec::new();
        if let Some(tree) = parse_text(tree_sitter_c_sharp::LANGUAGE, &CSharpSyntaxExtension, snapshot) {
            add_declared_names(tree.root_node(), 0, &mut names);
        }
        names
    }

    fn navigation_outline(&self, snapshot: &TextSnapshot) -> Option<NavigationOutline> {
        csharp_navigation::navigation_outline(snapshot)
    }

    fn comment_lines(&self, snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        csharp_comments::comment_lines(snapshot)
    }

    fn knows_pause_places(&self) -> bool {
        true
    }

    fn pause_places(&self, snapshot: &TextSnapshot) -> Option<Vec<Range<ByteOffset>>> {
        csharp_pause_places::pause_places(snapshot)
    }

    fn named_value(&self, snapshot: &TextSnapshot, position: ByteOffset, statement: ByteOffset) -> Option<NamedValue> {
        csharp_named_value::named_value(snapshot, position, statement)
    }

    fn expression_at(&self, snapshot: &TextSnapshot, position: ByteOffset) -> Option<Range<ByteOffset>> {
        csharp_named_value::expression_at(snapshot, position)
    }

    fn argument_place(&self, snapshot: &TextSnapshot, open: ByteOffset, caret: ByteOffset) -> Option<ArgumentPlace> {
        csharp_arguments::argument_place(snapshot, open, caret)
    }
}

/// Collects the declarations of a syntax tree.
struct DeclarationFinder<'snapshot> {
    /// The text.
    snapshot: &'snapshot TextSnapshot,
    /// The declarations found so far.
    blocks: Vec<TextBlock>,
}

impl DeclarationFinder<'_> {
    /// Adds the declarations in `node`, which lies in the types that `types` names, such as `Cart.Line.`, and `depth` levels deep. What is inside a member,
    /// such as an accessor or a local function, belongs to that.
    fn look_into(&mut self, node: Node<'_>, types: &str, depth: usize) {
        if depth > MAXIMUM_DEPTH {
            return;
        }
        for child in node.named_children(&mut node.walk()) {
            if let Some(label) = self.label_of(child, types) {
                let range = ByteOffset::new(child.start_byte())..ByteOffset::new(child.end_byte());
                self.blocks.push(TextBlock { range, has_caret_at_end: false, label: Arc::from(label) });
            }
            if declares_type(child) {
                let inner = format!("{types}{}.", self.name_of(child));
                self.look_into(child, &inner, depth.saturating_add(1));
            } else if holds_declarations(child) {
                self.look_into(child, types, depth.saturating_add(1));
            }
        }
    }

    /// Returns what the declaration `node` in `types` is called, or `None` when it is none.
    fn label_of(&self, node: Node<'_>, types: &str) -> Option<String> {
        let name = || self.name_of(node);
        let parameters = || self.parameters_of(node);
        let with_type = |field: &str, rest: String| Some(format!("{} {types}{}{rest}", self.text_of_field(node, field), self.interface_of(node)));
        match node.kind() {
            "namespace_declaration" | "file_scoped_namespace_declaration" => Some(name()),
            _ if declares_type(node) => Some(format!("{types}{}{}", name(), parameters())),
            "enum_member_declaration" => Some(format!("{types}{}", name())),
            "constructor_declaration" => Some(format!("{types}{}{}", name(), parameters())),
            "destructor_declaration" => Some(format!("{types}~{}{}", name(), parameters())),
            "method_declaration" => with_type("returns", format!("{}{}", name(), parameters())),
            "delegate_declaration" => with_type("type", format!("{}{}", name(), parameters())),
            "property_declaration" | "event_declaration" => with_type("type", name()),
            "indexer_declaration" => with_type("type", format!("this{}", parameters())),
            "operator_declaration" => with_type("type", format!("{}{}", self.text_of_field(node, "operator"), parameters())),
            "conversion_operator_declaration" => {
                let direction = node.children(&mut node.walk()).map(|child| child.kind()).find(|kind| matches!(*kind, "implicit" | "explicit"))?;
                with_type("type", format!("{direction}{}", parameters()))
            }
            "field_declaration" | "event_field_declaration" => {
                let variables = child_of_kind(node, "variable_declaration")?;
                let first = child_of_kind(variables, "variable_declarator")?;
                Some(format!("{} {types}{}", self.text_of_field(variables, "type"), self.name_of(first)))
            }
            _ => None,
        }
    }

    /// Returns the name of `node` with its type parameters.
    fn name_of(&self, node: Node<'_>) -> String {
        let own = node.child_by_field_name("name").or_else(|| child_of_kind(node, "identifier"));
        let type_parameters = child_of_kind(node, "type_parameter_list");
        [own, type_parameters].into_iter().flatten().map(|part| self.text_of(part)).collect()
    }

    /// Returns the interface that the member `node` belongs to when it names one, with the dot behind it.
    fn interface_of(&self, node: Node<'_>) -> String {
        child_of_kind(node, "explicit_interface_specifier").map_or_default(|interface| self.text_of(interface))
    }

    /// Returns the parameters of `node` in their brackets, each with its type and its name, or nothing when it has no list of them.
    fn parameters_of(&self, node: Node<'_>) -> String {
        let Some(list) = child_of_kind(node, "parameter_list").or_else(|| child_of_kind(node, "bracketed_parameter_list")) else { return String::new() };
        let mut parts: Vec<String> = Vec::new();
        let mut cursor = list.walk();
        let mut has_more = cursor.goto_first_child();
        while has_more {
            let child = cursor.node();
            // The last parameter that takes any number of values has no node of its own: its type and its name stand in the list.
            match (child.kind(), cursor.field_name()) {
                ("parameter", _) => parts.push(self.type_and_name_of(child)),
                (_, Some("type")) => parts.push(self.text_of(child)),
                (_, Some("name")) => {
                    if let Some(last) = parts.last_mut() {
                        last.push(' ');
                        last.push_str(&self.text_of(child));
                    }
                }
                _ => {}
            }
            has_more = cursor.goto_next_sibling();
        }
        let (open, close) = if list.kind() == "parameter_list" { ('(', ')') } else { ('[', ']') };
        format!("{open}{}{close}", parts.join(", "))
    }

    /// Returns the type and the name of the parameter `node`, as far as it has both.
    fn type_and_name_of(&self, node: Node<'_>) -> String {
        let parts = ["type", "name"].into_iter().filter_map(|field| node.child_by_field_name(field)).map(|part| self.text_of(part));
        parts.collect::<Vec<_>>().join(" ")
    }

    /// Returns the text of the part `field` of `node`, or nothing when it has none.
    fn text_of_field(&self, node: Node<'_>, field: &str) -> String {
        node.child_by_field_name(field).map_or_default(|part| self.text_of(part))
    }

    /// Returns the text of `node` in one line.
    fn text_of(&self, node: Node<'_>) -> String {
        let text = self.snapshot.text_in(ByteOffset::new(node.start_byte())..ByteOffset::new(node.end_byte())).unwrap_or_default();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// Adds the types and members in `node` that have a hint, which lies `depth` levels deep, to `names` (REFHINT-001).
fn add_declared_names(node: Node<'_>, depth: usize, names: &mut Vec<DeclaredName>) {
    if depth > MAXIMUM_DEPTH {
        return;
    }
    for child in node.named_children(&mut node.walk()) {
        names.extend(declared_name(child));
        if declares_type(child) || holds_declarations(child) {
            add_declared_names(child, depth.saturating_add(1), names);
        }
    }
}

/// Returns where the declaration `node` begins, behind its attributes and comments, and its name, or `None` when it has no hint or, in broken code, no name.
fn declared_name(node: Node<'_>) -> Option<DeclaredName> {
    let name = match node.kind() {
        "delegate_declaration" | "constructor_declaration" | "method_declaration" | "property_declaration" => node.child_by_field_name("name"),
        "indexer_declaration" => node.children(&mut node.walk()).find(|child| child.kind() == "this"),
        _ if declares_type(node) => node.child_by_field_name("name"),
        _ => None,
    }?;
    let first = node.children(&mut node.walk()).find(|child| !child.is_extra() && child.kind() != "attribute_list")?;
    let name = ByteOffset::new(name.start_byte())..ByteOffset::new(name.end_byte());
    (!name.is_empty()).then(|| DeclaredName { start: ByteOffset::new(first.start_byte()), name })
}

/// Returns whether `node` declares a type that can have members.
fn declares_type(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "class_declaration" | "struct_declaration" | "record_declaration" | "interface_declaration" | "enum_declaration" | "union_declaration"
    )
}

/// Returns whether `node` is no type but can have declarations in it.
fn holds_declarations(node: Node<'_>) -> bool {
    matches!(
        node.kind(),
        "namespace_declaration"
            | "file_scoped_namespace_declaration"
            | "declaration_list"
            | "enum_member_declaration_list"
            | "extension_declaration"
            | "extension_body"
            | "ERROR"
    )
}

/// Returns the first child of `node` with the kind `kind`.
fn child_of_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    node.named_children(&mut node.walk()).find(|child| child.kind() == kind)
}

#[cfg(test)]
#[path = "../tests/unit/csharp_structure.rs"]
mod tests;
