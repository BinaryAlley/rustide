//! Measuring text.

use gpui::{Pixels, SharedString, TextRun, Window, font, px};
use rustide_theme::Theme;

use crate::to_color;

/// Returns how wide `text` is in `theme`'s user interface font.
pub(crate) fn text_width(window: &Window, theme: &Theme, text: &str) -> Pixels {
    if text.is_empty() {
        return px(0.0);
    }
    let run = TextRun {
        len: text.len(),
        font: font(theme.fonts.user_interface_family),
        color: to_color(theme.colors.text_primary),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(SharedString::from(text.to_owned()), px(theme.fonts.user_interface_size.get()), &[run], None).width()
}
