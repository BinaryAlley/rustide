//! The [`DescriptionLine`] type.

use std::ops::Range;

use gpui::{HighlightStyle, Pixels, SharedString, StyledText, Window};
use rustide_language::DescriptionPart;
use rustide_theme::Theme;
use rustide_user_interface::{text_width, to_color};

/// A line of what a language service describes, its code colored like the editor's. The boxes that show descriptions draw their text with it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct DescriptionLine {
    /// The text, without a line break.
    text: SharedString,
    /// The colored pieces of the text. The others have the color of the box.
    colors: Vec<(Range<usize>, HighlightStyle)>,
}

impl DescriptionLine {
    /// Returns the lines of `parts`, at least one.
    pub(crate) fn all_of(parts: &[DescriptionPart], theme: &Theme) -> Vec<Self> {
        let mut lines = Vec::new();
        let (mut text, mut colors) = (String::new(), Vec::new());
        for part in parts {
            let style = part.classification.as_ref().and_then(|classification| theme.classification_styles.style_for(classification.name()));
            for (index, piece) in part.text.split('\n').enumerate() {
                if index > 0 {
                    lines.push(Self { text: text.split_off(0).into(), colors: colors.split_off(0) });
                }
                let start = text.len();
                text.push_str(piece);
                if let Some(style) = style.filter(|_| !piece.is_empty()) {
                    colors.push((start..text.len(), HighlightStyle { color: Some(to_color(style.color)), ..HighlightStyle::default() }));
                }
            }
        }
        lines.push(Self { text: text.into(), colors });
        lines
    }

    /// Returns the line, which has no colors yet, with its first `length` bytes in the color of links.
    pub(crate) fn with_link(mut self, length: usize, theme: &Theme) -> Self {
        self.colors = vec![(0..length, HighlightStyle { color: Some(to_color(theme.colors.link_text)), ..HighlightStyle::default() })];
        self
    }

    /// Returns how wide the line is in the font of the user interface when it does not wrap.
    pub(crate) fn width(&self, theme: &Theme, window: &Window) -> Pixels {
        text_width(window, theme, &self.text)
    }

    /// Returns the text to draw, which wraps where its element lets it.
    pub(crate) fn styled_text(self) -> StyledText {
        StyledText::new(self.text).with_highlights(self.colors)
    }
}

#[cfg(test)]
#[path = "../tests/unit/description_text.rs"]
mod tests;
