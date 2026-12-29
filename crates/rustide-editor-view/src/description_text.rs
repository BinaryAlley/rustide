//! The [`DescriptionLine`] type.

use std::ops::Range;

use gpui::{HighlightStyle, Pixels, SharedString, StyledText, TextRun, Window, font};
use rustide_language::DescriptionPart;
use rustide_theme::Theme;
use rustide_user_interface::{text_width, to_color, to_pixels};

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
        Self::styled(parts.iter().map(|part| (part, HighlightStyle::default())), theme)
    }

    /// Returns `parts` as one line, a line break in them as a blank, each with the weight and the slant beside it.
    pub(crate) fn joined<'part>(parts: impl IntoIterator<Item = (&'part DescriptionPart, HighlightStyle)>, theme: &Theme) -> Self {
        let mut lines = Self::styled(parts, theme).into_iter();
        let mut joined = lines.next().unwrap_or_else(|| Self { text: SharedString::default(), colors: Vec::new() });
        for line in lines {
            let start = joined.text.len().saturating_add(1);
            joined.text = format!("{} {}", joined.text, line.text).into();
            let moved = |range: Range<usize>| range.start.saturating_add(start)..range.end.saturating_add(start);
            joined.colors.extend(line.colors.into_iter().map(|(range, style)| (moved(range), style)));
        }
        joined
    }

    /// Returns the lines of `parts`, at least one, each part with the weight and the slant beside it.
    pub(crate) fn styled<'part>(parts: impl IntoIterator<Item = (&'part DescriptionPart, HighlightStyle)>, theme: &Theme) -> Vec<Self> {
        let mut lines = Vec::new();
        let (mut text, mut colors) = (String::new(), Vec::new());
        for (part, emphasis) in parts {
            let style = part.classification.as_ref().and_then(|classification| theme.classification_styles.style_for(classification.name()));
            for (index, piece) in part.text.split('\n').enumerate() {
                if index > 0 {
                    lines.push(Self { text: text.split_off(0).into(), colors: colors.split_off(0) });
                }
                let start = text.len();
                text.push_str(piece);
                let drawn = HighlightStyle { color: style.map(|style| to_color(style.color)), ..emphasis };
                if !piece.is_empty() && drawn != HighlightStyle::default() {
                    colors.push((start..text.len(), drawn));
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

    /// Returns the first rows of `lines` when they wrap at `room`, `count` at most, with an ellipsis where more would follow.
    pub(crate) fn first_rows(lines: Vec<Self>, count: usize, room: Pixels, theme: &Theme, window: &Window) -> Vec<Self> {
        let mut left = count;
        let mut kept: Vec<Self> = Vec::new();
        for mut line in lines {
            if left == 0 {
                if let Some(last) = kept.last_mut() {
                    last.cut(last.text.len());
                }
                break;
            }
            let breaks = line.breaks(room, theme, window);
            if let Some(end) = left.checked_sub(1).and_then(|index| breaks.get(index)) {
                line.cut(*end);
                kept.push(line);
                break;
            }
            left = left.saturating_sub(breaks.len().saturating_add(1));
            kept.push(line);
        }
        kept
    }

    /// Returns where each row but the first begins in the text when the line wraps at `room`.
    fn breaks(&self, room: Pixels, theme: &Theme, window: &Window) -> Vec<usize> {
        let shaped = window.text_system().shape_text(self.text.clone(), to_pixels(theme.fonts.user_interface_size), &self.runs(theme), Some(room), None);
        let Ok(shaped) = shaped else { return Vec::new() };
        let mut breaks = Vec::new();
        for line in &shaped {
            for boundary in line.wrap_boundaries() {
                let run = line.unwrapped_layout.runs.get(boundary.run_ix);
                breaks.extend(run.and_then(|run| run.glyphs.iter().nth(boundary.glyph_ix)).map(|glyph| glyph.index));
            }
        }
        breaks
    }

    /// Ends the text before `end`, with an ellipsis that has room where the text was.
    fn cut(&mut self, end: usize) {
        let kept = self.text.get(..end).unwrap_or(&self.text).trim_end();
        let shortened = kept.char_indices().rev().nth(1).map_or("", |(index, _)| kept.get(..index).unwrap_or(kept)).trim_end();
        let length = shortened.len();
        self.text = format!("{shortened}\u{2026}").into();
        self.colors.retain_mut(|(range, _)| {
            range.end = range.end.min(length);
            range.start < range.end
        });
    }

    /// Returns how wide the line is in the font of the user interface when it does not wrap.
    pub(crate) fn width(&self, theme: &Theme, window: &Window) -> Pixels {
        if self.colors.iter().all(|(_, style)| style.font_weight.is_none() && style.font_style.is_none()) {
            return text_width(window, theme, &self.text);
        }
        window.text_system().shape_line(self.text.clone(), to_pixels(theme.fonts.user_interface_size), &self.runs(theme), None).width()
    }

    /// Returns the pieces of the text with their fonts, to measure it. Colors make no difference for that.
    fn runs(&self, theme: &Theme) -> Vec<TextRun> {
        let run = |len: usize, style: HighlightStyle| {
            let mut run_font = font(theme.fonts.user_interface_family);
            run_font.weight = style.font_weight.unwrap_or_default();
            run_font.style = style.font_style.unwrap_or_default();
            TextRun { len, font: run_font, color: to_color(theme.colors.text_primary), background_color: None, underline: None, strikethrough: None }
        };
        let mut runs = Vec::new();
        let mut end = 0_usize;
        for (range, style) in &self.colors {
            if end < range.start {
                runs.push(run(range.start.saturating_sub(end), HighlightStyle::default()));
            }
            runs.push(run(range.len(), *style));
            end = range.end;
        }
        if end < self.text.len() {
            runs.push(run(self.text.len().saturating_sub(end), HighlightStyle::default()));
        }
        runs
    }

    /// Returns the text to draw, which wraps where its element lets it.
    pub(crate) fn styled_text(self) -> StyledText {
        StyledText::new(self.text).with_highlights(self.colors)
    }
}

#[cfg(test)]
#[path = "../tests/unit/description_text.rs"]
mod tests;
