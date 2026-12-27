//! The [`TextFollowers`] type.

use rustide_text::{Bias, ByteOffset, EditedText, TextBuffer, TextEdit, TextSnapshot, TextVersion};

use crate::{
    ClassificationMap, ColumnLayout, Outlining, diagnostics_map::DiagnosticsMap, undo_history::RegionReach, unnecessary_code_map::UnnecessaryCodeMap,
    widest_line::WidestLine,
};

/// What is worked out from a text and moves along with its edits: the regions and rows, the width of the lines, and the classifications.
///
/// A copy shares what is large with the one it was made of, so copying is quick, and an edit of one of them copies only the parts it changes.
#[derive(Debug, Clone)]
pub(crate) struct TextFollowers {
    /// The collapsible regions and the rows shown.
    pub(crate) outlining: Outlining,
    /// How wide the widest line is that is not hidden.
    pub(crate) widest_line: WidestLine,
    /// What each piece of the text is, which the editor colors it by.
    pub(crate) classifications: ClassificationMap,
    /// Whether they were worked out for exactly this text. After an edit they are not until the next update, which is only about what the edit changed.
    pub(crate) is_classified: bool,
    /// The classifications of the semantic pass, which color over the syntax pass's.
    pub(crate) semantic_classifications: ClassificationMap,
    /// The pieces that do nothing, which are faded.
    pub(crate) unnecessary_code: UnnecessaryCodeMap,
    /// The errors, warnings and messages, which are underlined.
    pub(crate) diagnostics: DiagnosticsMap,
}

impl TextFollowers {
    /// Works out the rows and widths of `snapshot`, which was just opened and has no regions and colors yet.
    pub(crate) fn new(snapshot: &TextSnapshot, layout: ColumnLayout) -> Self {
        let mut outlining = Outlining::default();
        outlining.rebuild(snapshot);
        let widest_line = WidestLine::new(snapshot, layout, outlining.display_map());
        Self {
            outlining,
            widest_line,
            classifications: ClassificationMap::default(),
            is_classified: false,
            semantic_classifications: ClassificationMap::default(),
            unnecessary_code: UnnecessaryCodeMap::default(),
            diagnostics: DiagnosticsMap::default(),
        }
    }

    /// Follows `edits`, which made the text of `buffer` from `before`, as `edited` has them. Collapsed regions that they change do as `reach` says.
    pub(crate) fn follow(&mut self, edits: &[TextEdit], edited: &EditedText, buffer: &TextBuffer, reach: RegionReach) {
        let (before, after) = (edited.before(), edited.after());
        self.classifications.apply_edits(edits, before, after);
        self.is_classified = false;
        self.semantic_classifications.apply_edits_by_meaning(edits, before, after);
        self.unnecessary_code.apply_edits(edits);
        self.diagnostics.apply_edits(edits, after);
        let ranges: Vec<_> = edited.new_ranges().collect();
        match reach {
            RegionReach::Expands => self.outlining.map_forward(buffer, before.version(), &ranges),
            RegionReach::StaysCollapsed => self.outlining.map_forward_collapsed(buffer, before.version(), &ranges),
        }
        self.widest_line.apply_edits(edits, before, after);
        self.follow_rows();
    }

    /// Measures the lines of `snapshot`, the text as it is now, anew after `layout` changed how many columns the characters take.
    pub(crate) fn lay_out(&mut self, snapshot: &TextSnapshot, layout: ColumnLayout) {
        self.widest_line = WidestLine::new(snapshot, layout, self.outlining.display_map());
    }

    /// Finds the widest line again after other rows show.
    pub(crate) fn follow_rows(&mut self) {
        self.widest_line.follow_rows(self.outlining.display_map());
    }

    /// Collapses the regions that are collapsed in `other`, whose text at `version` became that of `buffer` by `edited`, except those that an edit reached
    /// into, and expands all others. The regions are worked out a moment after an edit, so one that is collapsed there can be unknown here. Then the regions
    /// are those of `other`, moved along.
    pub(crate) fn collapse_as_in(&mut self, other: &Self, (edited, version): (&EditedText, TextVersion), buffer: &TextBuffer) {
        let snapshot = buffer.snapshot();
        let map = |header: ByteOffset| buffer.map_offset(header, version, Bias::Right).unwrap_or(header);
        let headers = other.outlining.regions().collapsed().map(|region| map(region.header));
        if !self.outlining.collapse_only(headers, |hidden| !edited.touches(hidden), &snapshot) {
            let ranges: Vec<_> = edited.new_ranges().collect();
            self.outlining = other.outlining.clone();
            self.outlining.map_forward(buffer, version, &ranges);
        }
        self.outlining.take_reference_hints(&other.outlining, version, buffer);
        self.follow_rows();
    }
}
