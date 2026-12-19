//! The caret position in the bottom bar: its text, and the room it takes (EDITOR-046, EDITOR-136).

use gpui::{Pixels, Window, px};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::text_width;

/// The room of the caret position beside the horizontal scroll bar: that of the longest one possible in the document, so that moving the caret never changes
/// the scroll bar. It is measured only when the document gets longer or wider by a digit, or the font changes.
#[derive(Debug, Default)]
pub(crate) struct CaretPositionRoom {
    /// The text that was measured.
    text: String,
    /// The font it was measured in, and its size.
    font: Option<(&'static str, LogicalPixels)>,
    /// How wide it is.
    width: Pixels,
}

impl CaretPositionRoom {
    /// Returns the width.
    pub(crate) const fn width(&self) -> Pixels {
        self.width
    }

    /// Makes room for the positions of a document of `line_count` lines whose widest line spans `widest_columns` columns.
    pub(crate) fn fit(&mut self, line_count: usize, widest_columns: usize, theme: &Theme, window: &Window) {
        // Nines, because in a font whose digits are not equally wide a smaller number could be longer.
        let text = caret_position_text(all_nines(line_count), all_nines(widest_columns.saturating_add(1)));
        let font = (theme.fonts.user_interface_family, theme.fonts.user_interface_size);
        if text != self.text || self.font != Some(font) {
            let width = px(f32::from(text_width(window, theme, &text)).ceil());
            *self = Self { text, font: Some(font), width };
        }
    }
}

/// Returns the text for a caret in the line `line` before the character `character`, both counted from 1.
pub(crate) fn caret_position_text(line: usize, character: usize) -> String {
    format!("Ln: {line}   Ch: {character}")
}

/// Returns the largest number with as many digits as `number`.
fn all_nines(number: usize) -> usize {
    number.checked_ilog10().map_or(9, |exponent| 10_usize.saturating_pow(exponent.saturating_add(1)).saturating_sub(1))
}
