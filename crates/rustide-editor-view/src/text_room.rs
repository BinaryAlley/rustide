//! The [`TextRoom`] type.

use gpui::{Pixels, Window, px};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::text_width;

/// The room of a text in the bottom bar beside the horizontal scroll bar: that of the longest one possible in the document, so that moving the caret and
/// selecting never change the scroll bar (EDITOR-136, SELCOUNT-003). It is measured only when that text gets another one, or the font changes.
#[derive(Debug, Default)]
pub(crate) struct TextRoom {
    /// The text that was measured.
    text: String,
    /// The font it was measured in, and its size.
    font: Option<(&'static str, LogicalPixels)>,
    /// How wide it is.
    width: Pixels,
}

impl TextRoom {
    /// Returns the width.
    pub(crate) const fn width(&self) -> Pixels {
        self.width
    }

    /// Makes room for `text`.
    pub(crate) fn fit(&mut self, text: String, theme: &Theme, window: &Window) {
        let font = (theme.fonts.user_interface_family, theme.fonts.user_interface_size);
        if text != self.text || self.font != Some(font) {
            let width = px(f32::from(text_width(window, theme, &text)).ceil());
            *self = Self { text, font: Some(font), width };
        }
    }
}

/// Returns the largest number with as many digits as `number`: in a font whose digits are not equally wide a smaller number could be longer.
pub(crate) fn all_nines(number: usize) -> usize {
    number.checked_ilog10().map_or(9, |exponent| 10_usize.saturating_pow(exponent.saturating_add(1)).saturating_sub(1))
}
