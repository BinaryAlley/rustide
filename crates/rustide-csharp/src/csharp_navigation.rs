//! The navigation outline of a C# text: the types and members the navigation bar shows and lists (DOCWELL-042, DOCWELL-046).

use std::ops::Range;

use rustide_editor::{NavigationMember, NavigationOutline, NavigationType};
use rustide_language::{Accessibility, CompletionItemKind};
use rustide_syntax::{Node, parse_text};
use rustide_text::{ByteOffset, TextSnapshot};

use crate::csharp_syntax_extension::CSharpSyntaxExtension;

/// How deep declarations are looked for inside each other. Nobody writes a program like that, but a file can hold it.
const MAXIMUM_DEPTH: usize = 64;

/// Returns the navigation outline of `snapshot`, or `None` when its syntax tree cannot be made.
pub(crate) fn navigation_outline(snapshot: &TextSnapshot) -> Option<NavigationOutline> {
    let tree = parse_text(tree_sitter_c_sharp::LANGUAGE, &CSharpSyntaxExtension, snapshot)?;
    let mut finder = OutlineFinder { snapshot, types: Vec::new() };
    finder.look_into_children(tree.root_node(), &[], None, 0);
    Some(NavigationOutline::new(finder.types, snapshot))
}

/// Collects the types of a syntax tree and their members.
struct OutlineFinder<'snapshot> {
    /// The text.
    snapshot: &'snapshot TextSnapshot,
    /// The types found so far, in the order in which they begin.
    types: Vec<NavigationType>,
}

impl OutlineFinder<'_> {
    /// Looks for declarations in the children of `node`, which lie in the namespaces `namespaces` and, when `enclosing` is there, in the type it names.
    fn look_into_children(&mut self, node: Node<'_>, namespaces: &[String], enclosing: Option<&str>, depth: usize) {
        if depth > MAXIMUM_DEPTH {
            return;
        }
        for child in node.named_children(&mut node.walk()) {
            match child.kind() {
                "namespace_declaration" => self.look_into_namespace(child, namespaces, enclosing, depth),
                "file_scoped_namespace_declaration" => self.look_into_file_namespace(child, namespaces, enclosing, depth),
                kind if is_type_declaration(kind) => self.add_type(child, namespaces, enclosing, depth.saturating_add(1)),
                _ => {}
            }
        }
    }

    /// Looks into the block `node` of a namespace declaration.
    fn look_into_namespace(&mut self, node: Node<'_>, namespaces: &[String], enclosing: Option<&str>, depth: usize) {
        let Some(name) = self.namespace_name(node) else { return };
        let mut inner = namespaces.to_vec();
        inner.push(name);
        if let Some(body) = node.child_by_field_name("body") {
            self.look_into_children(body, &inner, enclosing, depth.saturating_add(1));
        }
    }

    /// Looks into the declarations that a file-scoped namespace `node` holds.
    fn look_into_file_namespace(&mut self, node: Node<'_>, namespaces: &[String], enclosing: Option<&str>, depth: usize) {
        let Some(name) = self.namespace_name(node) else { return };
        let mut inner = namespaces.to_vec();
        inner.push(name);
        self.look_into_children(node, &inner, enclosing, depth.saturating_add(1));
    }

    /// Adds the type `node`, which lies in `namespaces` and `enclosing`, and then the types nested in it.
    fn add_type(&mut self, node: Node<'_>, namespaces: &[String], enclosing: Option<&str>, depth: usize) {
        if depth > MAXIMUM_DEPTH {
            return;
        }
        let kind = type_kind(node);
        let Some(name) = self.name_with_parameters(node) else { return };
        let local_name = enclosing.map_or_else(|| name.clone(), |outer| format!("{outer}.{name}"));
        let full_name = if namespaces.is_empty() { local_name.clone() } else { format!("{}.{local_name}", namespaces.join(".")) };
        let Some(name_range) = node.child_by_field_name("name").map(node_range).filter(|range| range.start < range.end) else { return };
        let default_member = if kind == CompletionItemKind::Interface { Accessibility::Public } else { Accessibility::Private };
        let mut members = Vec::new();
        let mut nested = Vec::new();
        if let Some(body) = node.child_by_field_name("body") {
            for child in body.named_children(&mut body.walk()) {
                if is_type_declaration(child.kind()) {
                    nested.push(child);
                } else {
                    members.extend(self.members_of(child, default_member));
                }
            }
        }
        self.types.push(NavigationType {
            full_name,
            kind,
            accessibility: self.accessibility_of(node, if enclosing.is_some() { Accessibility::Private } else { Accessibility::Internal }),
            declaration: self.declaration_range(node),
            name: name_range,
            members,
        });
        for child in nested {
            self.add_type(child, namespaces, Some(&local_name), depth.saturating_add(1));
        }
    }

    /// Returns the members that `node`, a direct child of a type's body, declares.
    fn members_of(&self, node: Node<'_>, default: Accessibility) -> Vec<NavigationMember> {
        let declaration = self.declaration_range(node);
        if declaration.start >= declaration.end {
            return Vec::new();
        }
        match node.kind() {
            "field_declaration" => self.variable_members(node, CompletionItemKind::Field, default, &declaration),
            "event_field_declaration" => self.variable_members(node, CompletionItemKind::Event, default, &declaration),
            "method_declaration" | "constructor_declaration" => {
                let kind = if self.extends_a_type(node) { CompletionItemKind::ExtensionMethod } else { CompletionItemKind::Method };
                self.single_member(node, kind, default, declaration, false).into_iter().collect()
            }
            "destructor_declaration" => self.single_member(node, CompletionItemKind::Method, Accessibility::Protected, declaration, true).into_iter().collect(),
            "property_declaration" => self.single_member(node, CompletionItemKind::Property, default, declaration, false).into_iter().collect(),
            "event_declaration" => self.single_member(node, CompletionItemKind::Event, default, declaration, false).into_iter().collect(),
            "indexer_declaration" => vec![self.indexer_member(node, default, declaration)],
            "operator_declaration" => vec![self.operator_member(node, default, declaration)],
            "conversion_operator_declaration" => self.conversion_member(node, default, declaration).into_iter().collect(),
            "enum_member_declaration" => {
                self.single_member(node, CompletionItemKind::EnumMember, Accessibility::Public, declaration, false).into_iter().collect()
            }
            _ => Vec::new(),
        }
    }

    /// Returns one member for each variable that the field or event declaration `node` names.
    fn variable_members(&self, node: Node<'_>, kind: CompletionItemKind, default: Accessibility, declaration: &Range<ByteOffset>) -> Vec<NavigationMember> {
        let accessibility = self.accessibility_of(node, default);
        let Some(variables) = child_of_kind(node, "variable_declaration") else { return Vec::new() };
        let mut members = Vec::new();
        for declarator in variables.named_children(&mut variables.walk()).filter(|child| child.kind() == "variable_declarator") {
            let Some(name_node) = declarator.child_by_field_name("name") else { continue };
            let Some(name_range) = non_empty_range(name_node) else { continue };
            let name = self.text_of(name_node);
            members.push(NavigationMember { signature: name.clone(), name, kind, accessibility, declaration: declaration.clone(), name_range });
        }
        members
    }

    /// Returns the member `node` declares with its own name, optionally with a leading `~` for a destructor.
    fn single_member(
        &self,
        node: Node<'_>,
        kind: CompletionItemKind,
        default: Accessibility,
        declaration: Range<ByteOffset>,
        is_destructor: bool,
    ) -> Option<NavigationMember> {
        let name_node = node.child_by_field_name("name")?;
        let name_range = non_empty_range(name_node)?;
        let base = self.name_with_interface(node)?;
        let takes_parameters = takes_parameters(node.kind());
        let signature = if is_destructor {
            format!("~{base}{}", self.parameters_of(node))
        } else if takes_parameters {
            format!("{base}{}", self.parameters_of(node))
        } else {
            base.clone()
        };
        let name = if is_destructor { format!("~{base}") } else { base };
        Some(NavigationMember { signature, name, kind, accessibility: self.accessibility_of(node, default), declaration, name_range })
    }

    /// Returns the member of the indexer `node`.
    fn indexer_member(&self, node: Node<'_>, default: Accessibility, declaration: Range<ByteOffset>) -> NavigationMember {
        let name_range = node.children(&mut node.walk()).find(|child| child.kind() == "this").and_then(non_empty_range).unwrap_or_else(|| declaration.clone());
        let signature = format!("this{}", self.parameters_of(node));
        NavigationMember {
            signature,
            name: "this".to_owned(),
            kind: CompletionItemKind::Property,
            accessibility: self.accessibility_of(node, default),
            declaration,
            name_range,
        }
    }

    /// Returns the member of the operator `node`.
    fn operator_member(&self, node: Node<'_>, default: Accessibility, declaration: Range<ByteOffset>) -> NavigationMember {
        let operator = node.child_by_field_name("operator").map_or_default(|child| self.text_of(child));
        let name = format!("operator {operator}");
        let signature = format!("{name}{}", self.parameters_of(node));
        let name_range = node.child_by_field_name("operator").and_then(non_empty_range).unwrap_or_else(|| declaration.clone());
        NavigationMember { signature, name, kind: CompletionItemKind::Method, accessibility: self.accessibility_of(node, default), declaration, name_range }
    }

    /// Returns the member of the conversion operator `node`.
    fn conversion_member(&self, node: Node<'_>, default: Accessibility, declaration: Range<ByteOffset>) -> Option<NavigationMember> {
        let direction = node.children(&mut node.walk()).find(|child| matches!(child.kind(), "implicit" | "explicit"))?;
        let target = node.child_by_field_name("type").map_or_default(|child| self.text_of(child));
        let name = format!("{} operator {target}", self.text_of(direction));
        let signature = format!("{name}{}", self.parameters_of(node));
        let name_range = non_empty_range(direction).unwrap_or_else(|| declaration.clone());
        Some(NavigationMember {
            signature,
            name,
            kind: CompletionItemKind::Method,
            accessibility: self.accessibility_of(node, default),
            declaration,
            name_range,
        })
    }

    /// Returns the name of `node` with its type parameters when it has them, such as `Box<T>`.
    fn name_with_parameters(&self, node: Node<'_>) -> Option<String> {
        let name = node.child_by_field_name("name")?;
        let own = self.text_of(name);
        let parameters = child_of_kind(node, "type_parameter_list").map_or_default(|list| self.text_of_compact(list));
        Some(format!("{own}{parameters}"))
    }

    /// Returns the name of the method-like `node` with any explicit interface before it, such as `IShop.Open` for `void IShop.Open()`.
    fn name_with_interface(&self, node: Node<'_>) -> Option<String> {
        let name_node = node.child_by_field_name("name")?;
        let interface = child_of_kind(node, "explicit_interface_specifier").map_or_default(|specifier| self.text_of_compact(specifier));
        let parameters = child_of_kind(node, "type_parameter_list").map_or_default(|list| self.text_of_compact(list));
        let name = self.text_of(name_node);
        let with_parameters = format!("{interface}{name}{parameters}");
        Some(if node.kind() == "destructor_declaration" { name } else { with_parameters })
    }

    /// Returns the text of the parameter list of `node`, in its parentheses or square brackets, with each parameter's type, name and default value.
    fn parameters_of(&self, node: Node<'_>) -> String {
        let Some(list) = child_of_kind(node, "parameter_list").or_else(|| child_of_kind(node, "bracketed_parameter_list")) else { return String::new() };
        let mut parts: Vec<String> = Vec::new();
        let mut modifiers: Vec<String> = Vec::new();
        let mut cursor = list.walk();
        let mut has_more = cursor.goto_first_child();
        while has_more {
            let child = cursor.node();
            match (child.kind(), cursor.field_name()) {
                ("parameter", _) => parts.push(self.parameter_text(child)),
                ("attribute_list", _) => {}
                (kind, _) if is_parameter_modifier(kind) => modifiers.push(self.text_of(child)),
                (_, Some("type")) => {
                    let mut text = modifiers.join(" ");
                    if !text.is_empty() {
                        text.push(' ');
                    }
                    text.push_str(&self.text_of(child));
                    modifiers.clear();
                    parts.push(text);
                }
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

    /// Returns whether the method `node` extends the type of its first parameter, which `this` stands before.
    fn extends_a_type(&self, node: Node<'_>) -> bool {
        let first = child_of_kind(node, "parameter_list").and_then(|list| child_of_kind(list, "parameter"));
        first.is_some_and(|parameter| parameter.children(&mut parameter.walk()).any(|child| child.kind() == "modifier" && self.text_of(child) == "this"))
    }

    /// Returns the text of one parameter `node`: its modifiers but for the `this` of an extension method (DOCWELL-046), type and name, and its default value
    /// when it has one.
    fn parameter_text(&self, node: Node<'_>) -> String {
        let mut modifiers: Vec<String> = Vec::new();
        let mut default_value: Option<String> = None;
        let mut is_after_equals = false;
        for child in node.children(&mut node.walk()) {
            if child.kind() == "=" {
                is_after_equals = true;
            } else if is_after_equals && child.is_named() {
                default_value = Some(self.text_of(child));
            } else if child.kind() == "modifier" {
                modifiers.push(self.text_of(child));
                modifiers.retain(|modifier| modifier != "this");
            }
        }
        let mut text = modifiers.join(" ");
        for field in ["type", "name"] {
            if let Some(part) = node.child_by_field_name(field) {
                if !text.is_empty() {
                    text.push(' ');
                }
                text.push_str(&self.text_of(part));
            }
        }
        if let Some(default) = default_value {
            text.push_str(" = ");
            text.push_str(&default);
        }
        text
    }

    /// Returns the namespace name of `node`, without white space.
    fn namespace_name(&self, node: Node<'_>) -> Option<String> {
        let name = self.text_of_compact(node.child_by_field_name("name")?);
        (!name.is_empty()).then_some(name)
    }

    /// Returns who may use `node`, or `default` when its modifiers name no accessibility.
    fn accessibility_of(&self, node: Node<'_>, default: Accessibility) -> Accessibility {
        let mut found = None;
        for modifier in node.children(&mut node.walk()).filter(|child| child.kind() == "modifier") {
            match self.text_of(modifier).as_str() {
                "private" => return Accessibility::Private,
                "public" => return Accessibility::Public,
                "protected" => found = Some(Accessibility::Protected),
                "internal" | "file" if found.is_none_or(|current| current == Accessibility::Internal) => found = Some(Accessibility::Internal),
                _ => {}
            }
        }
        found.unwrap_or(default)
    }

    /// Returns the range the declaration of `node` covers, from its leading documentation comments through its end, so that a caret in a documentation comment
    /// is in the declaration it describes (DOCWELL-042).
    fn declaration_range(&self, node: Node<'_>) -> Range<ByteOffset> {
        let mut start = node.start_byte();
        let mut previous = node.prev_sibling();
        while let Some(comment) = previous {
            let Some(text) = self.snapshot.text_in(ByteOffset::new(comment.start_byte())..ByteOffset::new(comment.end_byte())).ok() else { break };
            let trimmed = text.trim_start();
            let is_documentation_comment = comment.kind() == "documentation_comment" || (comment.kind() == "comment" && trimmed.starts_with("/**"));
            if !is_documentation_comment {
                break;
            }
            start = comment.start_byte();
            previous = comment.prev_sibling();
        }
        ByteOffset::new(start)..ByteOffset::new(node.end_byte())
    }

    /// Returns the text of `node` with its white space runs collapsed to one space.
    fn text_of(&self, node: Node<'_>) -> String {
        let text = self.snapshot.text_in(ByteOffset::new(node.start_byte())..ByteOffset::new(node.end_byte())).unwrap_or_default();
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Returns the text of `node` with every white space character removed.
    fn text_of_compact(&self, node: Node<'_>) -> String {
        self.text_of(node).chars().filter(|character| !character.is_whitespace()).collect()
    }
}

/// Returns the kind of the type `node` declares.
fn type_kind(node: Node<'_>) -> CompletionItemKind {
    match node.kind() {
        "struct_declaration" => CompletionItemKind::Structure,
        "interface_declaration" => CompletionItemKind::Interface,
        "enum_declaration" => CompletionItemKind::Enum,
        "delegate_declaration" => CompletionItemKind::Delegate,
        "record_declaration" if node.children(&mut node.walk()).any(|child| child.kind() == "struct") => CompletionItemKind::Structure,
        _ => CompletionItemKind::Class,
    }
}

/// Returns whether `kind` declares a type.
fn is_type_declaration(kind: &str) -> bool {
    matches!(
        kind,
        "class_declaration"
            | "struct_declaration"
            | "record_declaration"
            | "interface_declaration"
            | "enum_declaration"
            | "delegate_declaration"
            | "union_declaration"
    )
}

/// Returns whether a member of `kind` shows a parameter list in its signature.
fn takes_parameters(kind: &str) -> bool {
    matches!(kind, "method_declaration" | "constructor_declaration" | "destructor_declaration")
}

/// Returns whether the token `kind` is a parameter modifier that the grammar leaves as a token of its own.
fn is_parameter_modifier(kind: &str) -> bool {
    kind == "params"
}

/// Returns the byte range `node` covers, or `None` when it is empty.
fn non_empty_range(node: Node<'_>) -> Option<Range<ByteOffset>> {
    let start = ByteOffset::new(node.start_byte());
    let end = ByteOffset::new(node.end_byte());
    (start < end).then_some(start..end)
}

/// Returns the byte range `node` covers.
fn node_range(node: Node<'_>) -> Range<ByteOffset> {
    ByteOffset::new(node.start_byte())..ByteOffset::new(node.end_byte())
}

/// Returns the first child of `node` with the kind `kind`.
fn child_of_kind<'tree>(node: Node<'tree>, kind: &str) -> Option<Node<'tree>> {
    node.named_children(&mut node.walk()).find(|child| child.kind() == kind)
}

#[cfg(test)]
#[path = "../tests/unit/csharp_navigation.rs"]
mod tests;
