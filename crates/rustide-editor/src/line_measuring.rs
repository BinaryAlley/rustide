//! The [`LineMeasuring`] type.

use rustide_text::TextSnapshot;

use crate::{ColumnLayout, LineWidths};

/// The measuring of every line of a long text that [`crate::EditorModel::line_measuring`] hands out, to be done in the background. The model goes by the start
/// of the text until [`crate::EditorModel::finish_line_measuring`] gets the result.
#[derive(Debug, Clone)]
pub struct LineMeasuring {
    /// The text as it was opened.
    snapshot: TextSnapshot,
    /// How many columns each character takes.
    layout: ColumnLayout,
}

impl LineMeasuring {
    /// Creates the measuring of `snapshot`.
    pub(crate) const fn new(snapshot: TextSnapshot, layout: ColumnLayout) -> Self {
        Self { snapshot, layout }
    }

    /// Measures the lines, which takes time in proportion to the length of the text.
    pub fn measure(&self) -> LineWidths {
        LineWidths::measured(&self.snapshot, self.layout)
    }
}
