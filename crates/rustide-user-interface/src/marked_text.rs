//! The [`MarkedText`] trait.

use rustide_editor::{DisplayMap, EditorModel, LineLayout, TextMarks};
use rustide_text::{Bias, ByteOffset, LineIndex, TextChange, TextSnapshot, TextVersion};

/// A text that a [`crate::TextSurface`] draws marks on ([`crate::SurfaceMarks`]): that of an editor, or one without an editor, such as an output.
pub trait MarkedText {
    /// Returns the text as it is now.
    fn snapshot(&self) -> TextSnapshot;

    /// Returns how the text differs from that at `version`, or `None` when it does not, or when it does not know that version.
    fn change_since(&self, version: TextVersion) -> Option<TextChange>;

    /// Returns where `offset` of the text at `version` is now, or `None` when it does not know that version. `bias` says to which side of text that was put in
    /// right there it keeps.
    fn offset_now(&self, offset: ByteOffset, version: TextVersion, bias: Bias) -> Option<ByteOffset>;

    /// Returns which lines are shown as which rows.
    fn display_map(&self) -> &DisplayMap;

    /// Returns how many columns a tab reaches at most.
    fn tab_size(&self) -> usize;

    /// Returns how `line` is drawn. A text without an editor has no placeholders for characters that cannot be seen.
    fn line_layout(&self, _line: LineIndex) -> LineLayout<'_> {
        self.tab_size().into()
    }

    /// Returns whether the text knows the version of `marks`. Those of another one are not drawn.
    fn knows(&self, marks: &TextMarks) -> bool {
        marks.version() <= self.snapshot().version()
    }

    /// Returns what says where an offset of `marks` is in the text now. Only between the first and the last place that was edited since does it go through the
    /// edits: what is before them has not moved, and what is behind them has moved as a whole. So typing on, which edits one place, costs the same after many
    /// letters as after one.
    fn map_from(&self, marks: &TextMarks) -> impl Fn(ByteOffset, Bias) -> ByteOffset {
        let version = marks.version();
        let change = self.change_since(version);
        move |offset, bias| match change {
            None => offset,
            Some(edited) if offset < edited.start => offset,
            Some(edited) if offset > edited.old_end => ByteOffset::new(offset.get().saturating_sub(edited.old_end.get()).saturating_add(edited.new_end.get())),
            Some(_) => self.offset_now(offset, version, bias).unwrap_or(offset),
        }
    }
}

impl MarkedText for EditorModel {
    fn snapshot(&self) -> TextSnapshot {
        Self::snapshot(self)
    }

    fn change_since(&self, version: TextVersion) -> Option<TextChange> {
        self.changed_since(version).ok().flatten()
    }

    fn offset_now(&self, offset: ByteOffset, version: TextVersion, bias: Bias) -> Option<ByteOffset> {
        self.map_offset(offset, version, bias).ok()
    }

    fn display_map(&self) -> &DisplayMap {
        self.outlining().display_map()
    }

    fn tab_size(&self) -> usize {
        self.settings().tab_size
    }

    fn line_layout(&self, line: LineIndex) -> LineLayout<'_> {
        Self::line_layout(self, line)
    }
}

#[cfg(test)]
#[path = "../tests/unit/marked_text.rs"]
mod tests;
