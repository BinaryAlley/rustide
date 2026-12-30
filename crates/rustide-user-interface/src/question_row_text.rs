//! The [`QuestionRowText`] type: the texts of a row of the question dialog's list, cut so that they fit (QUESTION-030).

use gpui::{Pixels, Window, px};
use rustide_theme::Theme;

use crate::{
    QuestionItem,
    middle_ellipsis::shorten_in_middle,
    text_measure::{text_width, text_width_in_weight},
};

/// The most characters of a text that are measured or drawn: more than fit in the widest dialog, also in the narrowest letters.
const MOST_CHARACTERS: usize = 1_000;

/// The most characters of a row that its tooltip shows, which is more than fit in the dialog's window.
const MOST_TOOLTIP_CHARACTERS: usize = 4_000;

/// The texts of a row as they are drawn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct QuestionRowText {
    /// The item's text.
    pub(crate) text: String,
    /// The dimmer text after it.
    pub(crate) detail: Option<String>,
    /// Whether something is left out of one of them.
    pub(crate) is_cut: bool,
    /// How wide both are, without the space between them.
    texts_width: f32,
}

impl QuestionRowText {
    /// Returns the texts of `item`, cut in the middle when both do not fit in `width`. The longer one is cut, and the other one too only when it needs more
    /// than half of the room.
    pub(crate) fn new(item: &QuestionItem, width: Pixels, theme: &Theme, window: &Window) -> Self {
        let scale = item.emphasis.size(theme) / theme.fonts.user_interface_size.get();
        let measure_text = |text: &str| f32::from(text_width_in_weight(window, theme, text, item.emphasis.weight())) * scale;
        let measure = |text: &str| f32::from(text_width(window, theme, text));
        let (text, is_text_bounded) = bounded(&item.text);
        let (detail, is_detail_bounded) = item.detail.as_ref().map_or_default(|detail| bounded(detail));
        let (text_needs, detail_needs) = (measure_text(&text), measure(&detail));
        let room = (f32::from(width) - gap_width(item.detail.is_some(), theme)).max(0.0);
        let half = room / 2.0;
        let (text_room, detail_room) = if text_needs + detail_needs <= room {
            (text_needs, detail_needs)
        } else if detail_needs <= half {
            (room - detail_needs, detail_needs)
        } else if text_needs <= half {
            (text_needs, room - text_needs)
        } else {
            (half, half)
        };
        let shown_text = shorten_in_middle(&text, text_room, measure_text);
        let shown_detail = shorten_in_middle(&detail, detail_room, measure);
        Self {
            is_cut: is_text_bounded || is_detail_bounded || shown_text != text || shown_detail != detail,
            texts_width: measure_text(&shown_text) + measure(&shown_detail),
            text: shown_text,
            detail: item.detail.is_some().then_some(shown_detail),
        }
    }

    /// Returns how wide the row's texts are, with the space between them.
    pub(crate) fn width(&self, theme: &Theme) -> Pixels {
        px(self.texts_width + gap_width(self.detail.is_some(), theme)).ceil()
    }
}

/// Returns all that the row of `item` shows when it is not cut, as far as a tooltip can show it, in lines that are no wider than `width`.
pub(crate) fn full_text_in_lines(item: &QuestionItem, width: Pixels, theme: &Theme, window: &Window) -> String {
    let detail = item.detail.iter().flat_map(|detail| "  ".chars().chain(detail.chars()));
    let characters: Vec<char> = item.text.chars().chain(detail).take(MOST_TOOLTIP_CHARACTERS).collect();
    let mut lines: Vec<String> = Vec::new();
    let mut rest = characters.as_slice();
    while !rest.is_empty() {
        let line_of = |length: usize| rest.iter().take(length).collect::<String>();
        let mut fitting = 1;
        let mut too_many = rest.len().min(MOST_CHARACTERS) + 1;
        while too_many - fitting > 1 {
            let middle = usize::midpoint(fitting, too_many);
            if text_width(window, theme, &line_of(middle)) <= width {
                fitting = middle;
            } else {
                too_many = middle;
            }
        }
        lines.push(line_of(fitting));
        rest = rest.get(fitting..).unwrap_or_default();
    }
    lines.join("\n")
}

/// Returns the space between the two texts of a row, which is there only for a row that `has_detail`.
const fn gap_width(has_detail: bool, theme: &Theme) -> f32 {
    if has_detail { theme.metrics.question_detail_gap.get() } else { 0.0 }
}

/// Returns `text`, or its start and its end when it has more characters than can ever be drawn, and whether it had. So a text of any length is measured as fast
/// as a long name.
fn bounded(text: &str) -> (String, bool) {
    let length = text.chars().count();
    if length <= MOST_CHARACTERS {
        return (text.to_owned(), false);
    }
    let half = MOST_CHARACTERS / 2;
    (text.chars().take(half).chain(text.chars().skip(length - half)).collect(), true)
}

#[cfg(test)]
#[path = "../tests/unit/question_row_text.rs"]
mod tests;
