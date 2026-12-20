//! The [`OpenBox`] type.

use gpui::Entity;
use rustide_text::{ByteOffset, TextVersion};
use rustide_text_search::{TextPattern, TextQuery};

use crate::{
    box_place::BoxPlace,
    find_box::FindBox,
    found::{Found, Matches},
};

/// The open box of a document.
#[derive(Debug)]
pub(crate) struct OpenBox {
    /// What it looks for.
    pub(crate) query: TextQuery,
    /// The same, checked, or why it cannot be looked for.
    pub(crate) pattern: Result<TextPattern, String>,
    /// What takes the place of the matches (QUICKFIND-006).
    pub(crate) new_text: String,
    /// Whether it has the row for that (QUICKFIND-023).
    pub(crate) is_replace_shown: bool,
    /// Where it looks (QUICKFIND-030).
    pub(crate) place: BoxPlace,
    /// Whether a command has found nothing in all of that place, since what the box looks for changed last (QUICKFIND-035).
    pub(crate) is_nowhere: bool,
    /// Where the search begins (QUICKFIND-010, QUICKFIND-018), in the text as the search saw it last.
    pub(crate) start: ByteOffset,
    /// What was found last, which can be for another query or an older text.
    pub(crate) found: Option<Found>,
    /// What is drawn.
    pub(crate) view: Entity<FindBox>,
}

impl OpenBox {
    /// Returns what is wrong with the text (QUICKFIND-015), or `None` when nothing is or when there is none.
    pub(crate) fn error(&self) -> Option<&String> {
        if self.query.text.is_empty() {
            return None;
        }
        let of_search = self.found_for_query().and_then(|found| found.matches.as_ref().err());
        self.pattern.as_ref().err().or(of_search)
    }

    /// Returns the matches in the text at `version`, or `None` when it was not searched yet for what the box looks for.
    pub(crate) fn matches_at(&self, version: TextVersion) -> Option<&Matches> {
        self.found.as_ref().filter(|found| found.answers(&self.query, version))?.matches.as_ref().ok()
    }

    /// Returns whether a search for what the box looks for has ended, also in an older text.
    pub(crate) fn was_searched(&self) -> bool {
        self.found_for_query().is_some()
    }

    /// Returns what the last search found, if it looked for the same.
    fn found_for_query(&self) -> Option<&Found> {
        self.found.as_ref().filter(|found| found.query == self.query)
    }
}
