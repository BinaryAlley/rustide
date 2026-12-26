//! The [`JoinedText`] type.

use std::{fmt, ops::Range, rc::Rc};

use gpui::App;
use rustide_text::{ByteOffset, ComparedSide, TextComparison};

use crate::TextSurfaceHandle;

/// Selects what is seen between two places, each in the text on its side, with the caret at the second, and shows it.
pub type SelectInJoinedText = Rc<dyn Fn([(ComparedSide, ByteOffset); 2], &mut App)>;

/// The removed lines that one editor shows between the lines of a text, as a comparison does in its inline mode (COMPARE-053). The text itself is the right one
/// of the comparison, and has the lines that are equal.
///
/// It is as it was when it was asked for, so a feature asks again after each change of the text or of [`Self::removed`].
#[derive(Clone)]
pub struct JoinedText {
    /// Both texts as they are now and how their lines belong together.
    pub comparison: TextComparison,
    /// What draws the removed lines, for marks in them. Its other lines are not seen.
    pub removed: TextSurfaceHandle,
    /// What is selected in the left text when that takes in removed lines, or the place of the caret when it is in one. `None` when no removed line has
    /// either.
    pub selected_removed: Option<Range<ByteOffset>>,
    /// Selects something in both texts. Selecting on one surface alone brings the other text up to date only later.
    pub select: SelectInJoinedText,
}

impl fmt::Debug for JoinedText {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("JoinedText").field("removed", &self.removed).field("selected_removed", &self.selected_removed).finish_non_exhaustive()
    }
}
