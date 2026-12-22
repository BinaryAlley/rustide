//! The [`NavigationOutline`] type.

use std::ops::Range;

use rustide_language::{Accessibility, CompletionItemKind};
use rustide_text::{Bias, ByteOffset, TextBuffer, TextSnapshot, TextVersion};

/// The types and their members that a text declares, as the navigation bar shows and lists them (DOCWELL-042, DOCWELL-046).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NavigationOutline {
    /// The types, in the order in which they begin, an enclosing type before the types inside it.
    types: Vec<NavigationType>,
    /// The version of the text they were found in.
    version: TextVersion,
}

impl NavigationOutline {
    /// Creates the outline of `types` found in `snapshot`.
    pub fn new(types: Vec<NavigationType>, snapshot: &TextSnapshot) -> Self {
        Self { types, version: snapshot.version() }
    }

    /// Returns the types, in the order in which they begin.
    pub fn types(&self) -> &[NavigationType] {
        &self.types
    }

    /// Returns the innermost type whose declaration holds `offset`, if there is one.
    pub fn type_at(&self, offset: ByteOffset) -> Option<&NavigationType> {
        self.types.iter().rev().find(|navigation_type| holds(&navigation_type.declaration, offset))
    }

    /// Returns the type the navigation bar shows for a caret at `offset` (DOCWELL-042): the innermost type that holds it, or else the first type that
    /// begins after it, or else the type that ends last before it. It is `None` only when there is no type.
    pub fn type_near(&self, offset: ByteOffset) -> Option<&NavigationType> {
        self.type_at(offset)
            .or_else(|| self.types.iter().find(|navigation_type| navigation_type.declaration.start > offset))
            .or_else(|| self.types.iter().max_by_key(|navigation_type| navigation_type.declaration.end))
    }

    /// Returns the version of the text the outline was found in.
    pub(crate) const fn version(&self) -> TextVersion {
        self.version
    }

    /// Moves the outline from version `from` to the current version of `buffer`, dropping types and members whose deletion broke them. An unknown version
    /// leaves nothing, as nothing can be mapped.
    pub(crate) fn map_forward(&mut self, buffer: &TextBuffer, from: TextVersion) {
        let snapshot = buffer.snapshot();
        self.version = snapshot.version();
        let Ok(change) = buffer.changed_since(from) else {
            self.types.clear();
            return;
        };
        if change.is_none() {
            return;
        }
        let map_range = |range: &Range<ByteOffset>| -> Option<Range<ByteOffset>> {
            let start = buffer.map_offset(range.start, from, Bias::Right).ok()?;
            let end = buffer.map_offset(range.end, from, Bias::Left).ok()?;
            (start < end).then_some(start..end)
        };
        self.types.retain_mut(|navigation_type| {
            let (Some(declaration), Some(name)) = (map_range(&navigation_type.declaration), map_range(&navigation_type.name)) else { return false };
            navigation_type.declaration = declaration;
            navigation_type.name = name;
            navigation_type.members.retain_mut(|member| {
                let (Some(member_declaration), Some(member_name_range)) = (map_range(&member.declaration), map_range(&member.name_range)) else {
                    return false;
                };
                member.declaration = member_declaration;
                member.name_range = member_name_range;
                true
            });
            true
        });
    }
}

/// A type a text declares, with the members declared directly in it (DOCWELL-042, DOCWELL-046).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationType {
    /// The name shown and listed: the namespace and enclosing types followed by the type's name.
    pub full_name: String,
    /// What kind of type it is, which chooses its icon.
    pub kind: CompletionItemKind,
    /// Who may use the type, which draws the overlay on its icon.
    pub accessibility: Accessibility,
    /// The whole declaration, from its first token through its closing brace or semicolon.
    pub declaration: Range<ByteOffset>,
    /// The name the list jumps to.
    pub name: Range<ByteOffset>,
    /// The members declared directly in the type, in the order in which they begin.
    pub members: Vec<NavigationMember>,
}

impl NavigationType {
    /// Returns the member whose declaration holds `offset`. When several share a declaration, as the variables of one field do, it is the one whose
    /// name holds `offset`, or else the last of them.
    pub fn member_at(&self, offset: ByteOffset) -> Option<&NavigationMember> {
        let mut found = None;
        for member in &self.members {
            if !holds(&member.declaration, offset) {
                continue;
            }
            if holds(&member.name_range, offset) {
                return Some(member);
            }
            found.get_or_insert(member);
        }
        found
    }

    /// Returns the member the navigation bar shows for a caret at `offset` (DOCWELL-042): the member [`Self::member_at`] finds, or else the first member
    /// that begins after it, or else the member that ends last before it. It is `None` only when the type has no member.
    pub fn member_near(&self, offset: ByteOffset) -> Option<&NavigationMember> {
        self.member_at(offset)
            .or_else(|| self.members.iter().find(|member| member.declaration.start > offset))
            .or_else(|| self.members.iter().max_by_key(|member| member.declaration.end))
    }
}

/// A member a type declares, as the member list and the member box show it (DOCWELL-042, DOCWELL-046).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationMember {
    /// The text shown: the name, and for a method, constructor, indexer or operator its parameters too.
    pub signature: String,
    /// The plain name by which the member list orders members.
    pub name: String,
    /// What kind of member it is, which chooses its icon.
    pub kind: CompletionItemKind,
    /// Who may use the member, which draws the overlay on its icon.
    pub accessibility: Accessibility,
    /// The whole declaration.
    pub declaration: Range<ByteOffset>,
    /// The name the list jumps to.
    pub name_range: Range<ByteOffset>,
}

/// Returns whether `range` holds `offset`, its start included and its end left out.
fn holds(range: &Range<ByteOffset>, offset: ByteOffset) -> bool {
    range.start <= offset && offset < range.end
}

#[cfg(test)]
#[path = "../tests/unit/navigation_outline.rs"]
mod tests;
