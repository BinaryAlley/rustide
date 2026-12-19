//! The [`LineMeasuring`] type.

use rustide_text::TextSnapshot;

use crate::LineWidths;

/// The measuring of every line of a long text that [`crate::EditorModel::line_measuring`] hands out, to be done in the background. The model goes by the start
/// of the text until [`crate::EditorModel::finish_line_measuring`] gets the result.
#[derive(Debug, Clone)]
pub struct LineMeasuring {
    /// The text as it was opened.
    snapshot: TextSnapshot,
    /// How many columns a tab goes to the next multiple of.
    tab_size: usize,
}

impl LineMeasuring {
    /// Creates the measuring of `snapshot`.
    pub(crate) const fn new(snapshot: TextSnapshot, tab_size: usize) -> Self {
        Self { snapshot, tab_size }
    }

    /// Measures the lines, which takes time in proportion to the length of the text.
    pub fn measure(&self) -> LineWidths {
        LineWidths::measured(&self.snapshot, self.tab_size)
    }
}
