//! The [`BoxLook`] type.

use rustide_text_search::TextQuery;
use rustide_user_interface::NewText;

use crate::box_place::BoxPlace;

/// What the box shows of the search in its document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BoxLook {
    /// What is looked for.
    pub(crate) query: TextQuery,
    /// What is wrong with it (QUICKFIND-015), or `None`.
    pub(crate) error: Option<String>,
    /// How many matches there are, or `None` while they are counted or there is nothing to look for.
    pub(crate) number: Option<MatchNumber>,
    /// Whether something is selected, so that the selection is offered as a place.
    pub(crate) has_selection: bool,
    /// Where it is looked for.
    pub(crate) place: BoxPlace,
    /// Whether a command has found nothing in all of that place, which can be wider than the document.
    pub(crate) is_nowhere: bool,
}

/// Which match is selected and how many there are (QUICKFIND-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MatchNumber {
    /// Which one is selected, counted from 1, or `None` when the selection is no match.
    pub(crate) selected: Option<usize>,
    /// How many there are, as far as they are counted.
    pub(crate) count: usize,
    /// Whether there are no more.
    pub(crate) is_complete: bool,
}

/// What the box has for replacing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplaceLook {
    /// Whether it has the row for the new text (QUICKFIND-023).
    pub(crate) is_shown: bool,
    /// What takes the place of the matches, which stays while the row is not there.
    pub(crate) new_text: NewText,
}

impl BoxLook {
    /// Returns what the box says about the number of matches in the document, which is nothing without a text that can be looked for. Where a wider place is
    /// searched, others can have some, so it says that there are none at all only when that is known (QUICKFIND-035).
    pub(crate) fn number_text(&self) -> String {
        if self.query.text.is_empty() || self.error.is_some() {
            return String::new();
        }
        let Some(MatchNumber { selected, count, is_complete }) = self.number else { return "...".to_owned() };
        let total = format!("{}{}", with_commas(count), if is_complete { "" } else { "+" });
        match (selected, count) {
            (Some(index), _) => format!("{} of {total}", with_commas(index)),
            (None, 0) if self.place.is_wider() && !self.is_nowhere => "No matches in this document".to_owned(),
            (None, 0) => "No matches".to_owned(),
            (None, 1) => "1 match".to_owned(),
            (None, _) => format!("{total} matches"),
        }
    }
}

/// Returns `number` with a comma after each three digits from its end.
fn with_commas(number: usize) -> String {
    let digits = number.to_string();
    let mut text = String::with_capacity(digits.len().saturating_mul(2));
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && digits.len().saturating_sub(index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
#[path = "../tests/unit/box_look.rs"]
mod tests;
