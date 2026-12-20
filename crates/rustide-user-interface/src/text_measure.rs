//! Measuring text.

use gpui::{Font, FontWeight, Pixels, SharedString, TextRun, Window, font, px};
use rustide_theme::Theme;

use crate::to_color;

/// Returns how wide `text` is in `theme`'s user interface font.
pub fn text_width(window: &Window, theme: &Theme, text: &str) -> Pixels {
    text_width_in_weight(window, theme, text, FontWeight::NORMAL)
}

/// Returns how wide `text` is in `font`, the font of the editor, at `theme`'s size for it.
pub(crate) fn text_width_in_editor_font(text: SharedString, font: Font, theme: &Theme, window: &Window) -> Pixels {
    let run = TextRun { len: text.len(), font, color: to_color(theme.colors.text_primary), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(text, px(theme.fonts.editor_size.get()), &[run], None).width()
}

/// Returns how wide `text` is in `theme`'s user interface font at `weight`.
pub(crate) fn text_width_in_weight(window: &Window, theme: &Theme, text: &str, weight: FontWeight) -> Pixels {
    if text.is_empty() {
        return px(0.0);
    }
    let mut run_font = font(theme.fonts.user_interface_family);
    run_font.weight = weight;
    let run =
        TextRun { len: text.len(), font: run_font, color: to_color(theme.colors.text_primary), background_color: None, underline: None, strikethrough: None };
    window.text_system().shape_line(SharedString::from(text.to_owned()), px(theme.fonts.user_interface_size.get()), &[run], None).width()
}
