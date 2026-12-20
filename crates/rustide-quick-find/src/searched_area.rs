//! The [`SearchedArea`] type.

use std::sync::Arc;

use rustide_editor::{StepId, TextBlock};
use rustide_text::{Bias, ByteOffset, TextVersion};
use rustide_text_search::SearchedParts;

/// The part of the document that an open box searches: a selection (QUICKFIND-034) or a block (QUICKFIND-038).
#[derive(Debug, Clone)]
pub(crate) struct SearchedArea {
    /// Tells it from all other areas of the document. It stays when the area moves with edits.
    pub(crate) number: u64,
    /// Where it is in the text at `version`, or `None` while the blocks are not known of which it will be one. Nothing is left of it when there are no parts.
    parts: Option<SearchedParts>,
    /// The version.
    version: TextVersion,
    /// What a block is called.
    pub(crate) label: Arc<str>,
    /// Whether the next step begins at its edge and not at the caret, as right after it was chosen.
    pub(crate) begins_at_edge: bool,
    /// What was replaced in it, the latest last.
    replacements: Vec<AreaReplacement>,
}

/// A replacement in an area, after which that is not where the edits alone would move it.
#[derive(Debug, Clone)]
struct AreaReplacement {
    /// The step in the history of the document.
    step: StepId,
    /// Where the area was before it.
    before: SearchedParts,
    /// Where it was after it.
    after: SearchedParts,
}

/// The steps of a document that Undo and Redo take next.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct NextSteps {
    /// The step that Undo takes back.
    pub(crate) undo: Option<StepId>,
    /// The step that Redo makes again.
    pub(crate) redo: Option<StepId>,
}

/// The blocks of the document.
#[derive(Debug, Clone)]
pub(crate) struct KnownBlocks {
    /// The version of the text that they are of.
    pub(crate) version: TextVersion,
    /// The blocks, as [`TextBlock::all_in`] orders them.
    pub(crate) blocks: Arc<[TextBlock]>,
}

impl SearchedArea {
    /// Creates the area with the number `number` at `parts` of the text at `version`, which somebody has selected.
    pub(crate) fn of_selection(number: u64, parts: SearchedParts, version: TextVersion) -> Self {
        Self { number, parts: Some(parts), version, label: Arc::default(), begins_at_edge: true, replacements: Vec::new() }
    }

    /// Creates the area with the number `number` that is `block` of the text at `version`.
    pub(crate) fn of_block(number: u64, block: &TextBlock, version: TextVersion) -> Self {
        let parts = SearchedParts::new([block.range.clone()]);
        Self { number, parts: Some(parts), version, label: Arc::clone(&block.label), begins_at_edge: false, replacements: Vec::new() }
    }

    /// Creates the area with the number `number` for a block that is not known yet.
    pub(crate) fn of_unknown_block(number: u64, version: TextVersion) -> Self {
        Self { number, parts: None, version, label: Arc::default(), begins_at_edge: false, replacements: Vec::new() }
    }

    /// Returns where it is, or `None` while that is not known.
    pub(crate) const fn parts(&self) -> Option<&SearchedParts> {
        self.parts.as_ref()
    }

    /// Returns the version of the text that [`Self::parts`] are in.
    pub(crate) const fn version(&self) -> TextVersion {
        self.version
    }

    /// Returns whether all of its text is gone.
    pub(crate) fn is_gone(&self) -> bool {
        self.parts.as_ref().is_some_and(SearchedParts::is_empty)
    }

    /// Returns whether it is exactly `block`.
    pub(crate) fn is(&self, block: &TextBlock) -> bool {
        self.parts.as_ref().is_some_and(|parts| parts.ranges().iter().eq([&block.range]))
    }

    /// Moves it to the text at `version`, when `map` says where each place of the text before is now and `next` what Undo and Redo do next. Undoing a
    /// replacement or making it again brings it to where it was before or after that.
    pub(crate) fn move_to(&mut self, version: TextVersion, next: NextSteps, map: impl Fn(ByteOffset, Bias) -> Option<ByteOffset>) {
        let of_replacement = self.replacements.iter().rev().find_map(|replacement| match replacement.step {
            step if next.redo == Some(step) => Some(replacement.before.clone()),
            step if next.undo == Some(step) => Some(replacement.after.clone()),
            _ => None,
        });
        if let Some(parts) = &self.parts {
            self.parts = Some(of_replacement.or_else(|| parts.moved(map)).unwrap_or_else(|| SearchedParts::new([])));
        }
        self.version = version;
    }

    /// Moves it to `after`, where it is in the text at `version`, which the replacement `step` has made.
    pub(crate) fn note_replacement(&mut self, step: StepId, after: SearchedParts, version: TextVersion) {
        if let Some(before) = self.parts.replace(after.clone()) {
            self.replacements.push(AreaReplacement { step, before, after });
        }
        self.version = version;
    }
}

#[cfg(test)]
#[path = "../tests/unit/searched_area.rs"]
mod tests;
