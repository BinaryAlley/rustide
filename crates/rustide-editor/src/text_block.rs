//! The [`TextBlock`] type, and what finds the blocks of a text.

use std::{ops::Range, sync::Arc};

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::StructureProvider;

/// What a block of a text without declarations is called (QUICKFIND-038).
const PARAGRAPH_LABEL: &str = "Current Paragraph";

/// A part of a text that belongs together, to which a search can be limited (QUICKFIND-038): a declaration of a program, or a paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextBlock {
    /// Where it is, from its first letter to behind its last one.
    pub range: Range<ByteOffset>,
    /// Whether a caret right behind its last letter is in it, as in a paragraph. In a declaration it is not.
    pub has_caret_at_end: bool,
    /// What it is called: a declaration with its types and names, such as `void Cart.Add(string name)`.
    pub label: Arc<str>,
}

impl TextBlock {
    /// Returns the blocks of `snapshot`, ordered by where they begin, and one before those inside it: the declarations that `provider` finds, or the paragraphs
    /// when it knows none of this language. It looks at the whole text, so it runs on a background thread.
    pub fn all_in(snapshot: &TextSnapshot, provider: Option<&dyn StructureProvider>) -> Vec<Self> {
        provider.and_then(|known| known.blocks(snapshot)).unwrap_or_else(|| paragraphs(snapshot))
    }

    /// Returns the innermost of `blocks` around `caret`, or `None` when it is in none. They are in the order of [`Self::all_in`].
    pub fn at(blocks: &[Self], caret: ByteOffset) -> Option<&Self> {
        let begun = blocks.partition_point(|block| block.range.start <= caret);
        blocks.get(..begun)?.iter().rev().find(|block| caret < block.range.end || (block.has_caret_at_end && caret == block.range.end))
    }
}

/// Returns the paragraphs of `snapshot`: the lines between two empty ones, where a line with nothing but white space counts as empty.
fn paragraphs(snapshot: &TextSnapshot) -> Vec<TextBlock> {
    let label: Arc<str> = PARAGRAPH_LABEL.into();
    let mut found: Vec<TextBlock> = Vec::new();
    let mut goes_on = false;
    for line in (0..snapshot.line_count()).map(LineIndex::new) {
        let is_empty = snapshot.line_text(line).is_none_or(|text| text.trim().is_empty());
        if let Some(range) = snapshot.line_start(line).zip(snapshot.line_end(line)).filter(|_| !is_empty).map(|(start, end)| start..end) {
            match found.last_mut().filter(|_| goes_on) {
                Some(paragraph) => paragraph.range.end = range.end,
                None => found.push(TextBlock { range, has_caret_at_end: true, label: Arc::clone(&label) }),
            }
        }
        goes_on = !is_empty;
    }
    found
}
