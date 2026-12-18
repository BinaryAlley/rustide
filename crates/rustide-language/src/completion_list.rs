//! The [`CompletionList`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, TextVersion};

use crate::CompletionItem;

/// The suggestions a language service offers at a position of a document (COMPLETION-020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionList {
    /// The version of the text the list was made for (AGENTS.md rule 25).
    pub version: TextVersion,
    /// The word the list completes, in that version: committing an item replaces it (COMPLETION-065). Empty right
    /// after a `.`, a space or an opening bracket.
    pub span: Range<ByteOffset>,
    /// The suggestions, in no particular order.
    pub items: Vec<CompletionItem>,
    /// Whether the position asks for suggestion mode whatever the user's mode, such as while naming a new local
    /// (COMPLETION-009).
    pub is_suggestion_mode_required: bool,
}
