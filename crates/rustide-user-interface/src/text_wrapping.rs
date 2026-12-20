//! The [`TextWrapping`] type, and how tabs are shown in a text field.

use std::borrow::Cow;

use gpui::{App, Font, IndentAdjustment, LineFragment, LineWrapper, Pixels};

use crate::to_count;

/// What a tab is shown as: it is as wide as four spaces wherever it stands (TEXTFIELD-003).
const SHOWN_TAB: &str = "    ";

/// How many characters are looked at first to find the end of a row, for each time the font size fits in its width. Narrow characters need more, which are
/// looked at when these are not enough.
const CHARACTERS_LOOKED_AT: f32 = 4.0;

/// Where a text field wraps its lines: between words, and inside a word that is wider than the field (TEXTFIELD-020).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextWrapping {
    /// The font of the text.
    pub(crate) font: Font,
    /// Its size.
    pub(crate) font_size: Pixels,
    /// How wide a row is at most. Spaces at its end may go over it, so that a word stays where it is when a space is typed after it.
    pub(crate) width: Pixels,
}

impl TextWrapping {
    /// Returns a function that returns how many bytes of the line it gets fit in a row.
    pub(crate) fn row_length(&self, app: &App) -> impl FnMut(&str) -> usize + use<> {
        let mut wrapper = app.text_system().line_wrapper(self.font.clone(), self.font_size);
        let width = self.width;
        let looked_at = to_count(width / self.font_size * CHARACTERS_LOOKED_AT).max(1);
        move |line| row_length(&mut wrapper, line, width, looked_at)
    }
}

/// Returns how many bytes of `line` fit in a row as wide as `width`, looking at `looked_at` of them first.
fn row_length(wrapper: &mut LineWrapper, line: &str, width: Pixels, looked_at: usize) -> usize {
    let mut looked_at = looked_at;
    loop {
        let part = line.get(..line.floor_char_boundary(looked_at)).unwrap_or(line);
        let shown = shown_text(part);
        if let Some(end) = first_row_end(wrapper, &shown, width) {
            // A space that did not fit goes over the end of the row, and the word before it stays.
            let word_length = shown.get(end..).map_or(0, |rest| rest.find(' ').unwrap_or(rest.len()));
            let word_end = end.saturating_add(word_length);
            let fits = word_length == 0 || shown.get(..word_end).is_some_and(|words| first_row_end(wrapper, words, width).is_none());
            let offset = offset_of_shown(part, if fits { word_end } else { end });
            let blanks = line.get(offset..).map_or(0, |rest| rest.len().saturating_sub(rest.trim_start_matches([' ', '\t']).len()));
            // No row starts inside a tab: the tab goes over the end of the row like a space.
            return offset.saturating_add(if fits { blanks } else { 0 });
        }
        if part.len() == line.len() {
            return line.len();
        }
        looked_at = looked_at.saturating_mul(2);
    }
}

/// Returns where the first row of `shown` ends, or `None` when all of it fits in `width`.
fn first_row_end(wrapper: &mut LineWrapper, shown: &str, width: Pixels) -> Option<usize> {
    wrapper.wrap_line(&[LineFragment::text(shown)], width, IndentAdjustment::NoIndent).next().map(|boundary| boundary.ix)
}

/// Returns `text`, a row, as it is drawn: with its tabs as spaces.
pub(crate) fn shown_text(text: &str) -> Cow<'_, str> {
    if text.contains('\t') { Cow::Owned(text.replace('\t', SHOWN_TAB)) } else { Cow::Borrowed(text) }
}

/// Returns which byte of [`shown_text`] shows the byte `offset` of `text`.
pub(crate) fn shown_offset(text: &str, offset: usize) -> usize {
    let tabs = text.get(..offset).map_or(0, |before| before.matches('\t').count());
    offset.saturating_add(tabs.saturating_mul(SHOWN_TAB.len().saturating_sub(1)))
}

/// Returns the byte of `text` whose character is shown at the byte `shown` of [`shown_text`], which is the tab for each of its spaces.
pub(crate) fn offset_of_shown(text: &str, shown: usize) -> usize {
    let mut passed = 0_usize;
    for (offset, character) in text.char_indices() {
        passed = passed.saturating_add(if character == '\t' { SHOWN_TAB.len() } else { character.len_utf8() });
        if passed > shown {
            return offset;
        }
    }
    text.len()
}

#[cfg(test)]
#[path = "../tests/unit/text_wrapping.rs"]
mod tests;
