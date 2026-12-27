//! The quick actions that a language offers at a place in the code (specs/editor/quick-actions.md): [`QuickActionList`] and what is in it.

use std::ops::Range;

use rustide_text::{ByteOffset, TextVersion};

/// The quick actions that a language offers at a place, in the order of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickActionList {
    /// The list, by which [`crate::LanguageDocument::quick_action_changes`] refers to it.
    pub id: QuickActionListId,
    /// The version of the text that the actions are for.
    pub version: TextVersion,
    /// The actions, none when nothing is offered.
    pub actions: Vec<QuickAction>,
}

impl QuickActionList {
    /// Returns the action `id` of the list, also one of a submenu.
    pub fn action(&self, id: QuickActionId) -> Option<&QuickAction> {
        find_action(&self.actions, id)
    }

    /// Returns what the most important action of the list is for, which decides the glyph (QUICKACT-001), or `None` when there is no action.
    pub fn most_important_kind(&self) -> Option<QuickActionKind> {
        most_important(&self.actions)
    }
}

/// Something that a language offers to change at a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickAction {
    /// The action, by which [`crate::LanguageDocument::quick_action_changes`] refers to it. It is in its list once.
    pub id: QuickActionId,
    /// What it does, in the words of the language.
    pub title: String,
    /// The number of its group, which is the same for neighbors without a line between them.
    pub group: u32,
    /// What it is for.
    pub kind: QuickActionKind,
    /// What it fixes, or `None` for a refactoring.
    pub diagnostic: Option<QuickActionDiagnostic>,
    /// The actions of its submenu. An action that has some only opens the submenu.
    pub children: Vec<Self>,
}

/// What a [`QuickAction`] is for, the most important first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum QuickActionKind {
    /// It fixes an error.
    Error,
    /// It fixes a warning.
    Warning,
    /// It follows a suggestion.
    Suggestion,
    /// It rewrites code that is fine.
    Refactoring,
}

/// The diagnostic that a [`QuickAction`] fixes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickActionDiagnostic {
    /// Its id, such as `CS0246`.
    pub id: String,
    /// What is wrong, in the words of the compiler.
    pub message: String,
    /// Its place.
    pub range: Range<ByteOffset>,
}

/// Identifies a [`QuickActionList`] for the language service that made it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QuickActionListId(u64);

impl QuickActionListId {
    /// Creates the identifier `value`.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the number that identifies the list.
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Identifies a [`QuickAction`] within its list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QuickActionId(u32);

impl QuickActionId {
    /// Creates the identifier `value`.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the number that identifies the action.
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Returns the action `id` of `actions` or of one of their submenus.
fn find_action(actions: &[QuickAction], id: QuickActionId) -> Option<&QuickAction> {
    actions.iter().find_map(|action| if action.id == id { Some(action) } else { find_action(&action.children, id) })
}

/// Returns what the most important of `actions` and of those in their submenus is for.
fn most_important(actions: &[QuickAction]) -> Option<QuickActionKind> {
    actions.iter().flat_map(|action| [Some(action.kind), most_important(&action.children)]).flatten().min()
}

#[cfg(test)]
#[path = "../tests/unit/quick_action.rs"]
mod tests;
