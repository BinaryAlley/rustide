//! The [`OpenBox`] type.

use gpui::{Entity, Task};
use rustide_commands::Guarded;
use rustide_text_search::{TextPattern, TextQuery};

use crate::{
    box_place::BoxPlace,
    document_area::WHOLE_DOCUMENT,
    document_search::SeenText,
    find_box::FindBox,
    found::{Found, Matches},
    joined_layout::TextPlace,
    searched_area::{KnownBlocks, SearchedArea},
};

/// The open box of a document.
#[derive(Debug)]
pub(crate) struct OpenBox {
    /// What it looks for.
    pub(crate) query: Guarded<TextQuery>,
    /// The same, checked, or why it cannot be looked for.
    pub(crate) pattern: Result<TextPattern, String>,
    /// What takes the place of the matches (QUICKFIND-006).
    pub(crate) new_text: String,
    /// Whether it has the row for that (QUICKFIND-023).
    pub(crate) is_replace_shown: bool,
    /// Where it looks (QUICKFIND-030).
    pub(crate) place: BoxPlace,
    /// The part of the document that is the place, when it is one.
    pub(crate) area: Option<SearchedArea>,
    /// The blocks of the document, which can be those of an older text.
    pub(crate) blocks: Option<KnownBlocks>,
    /// Looks for the blocks, while it does.
    pub(crate) finding_blocks: Option<Task<()>>,
    /// Whether the block at the caret becomes the place as soon as the blocks are known.
    pub(crate) waits_for_block: bool,
    /// Whether a command has found nothing in all of that place, since what the box looks for changed last (QUICKFIND-035).
    pub(crate) is_nowhere: bool,
    /// Where the search begins (QUICKFIND-010, QUICKFIND-018), in the text as the search saw it last.
    pub(crate) start: TextPlace,
    /// What was found last, which can be for another query or an older text.
    pub(crate) found: Option<Found>,
    /// Which of the matches, counted from 0, the marks of the matches leave out, because it has a mark of its own as the selected one.
    pub(crate) left_out: Option<usize>,
    /// What is drawn.
    pub(crate) view: Entity<FindBox>,
}

impl OpenBox {
    /// Returns what is wrong with the text (QUICKFIND-015), or `None` when nothing is or when there is none.
    pub(crate) fn error(&self) -> Option<&String> {
        if self.query.unguarded().text.is_empty() {
            return None;
        }
        let of_search = self.found_for_query().and_then(|found| found.matches.as_ref().err());
        self.pattern.as_ref().err().or(of_search)
    }

    /// Returns the matches in the text as it was `seen`, or `None` when it was not searched yet for what the box looks for.
    pub(crate) fn matches_at(&self, seen: &SeenText) -> Option<&Matches> {
        self.found.as_ref().filter(|found| found.answers(self.query.unguarded(), self.area_number(), seen))?.matches.as_ref().ok()
    }

    /// Returns whether a search for what the box looks for has ended, also in an older text.
    pub(crate) fn was_searched(&self) -> bool {
        self.found_for_query().is_some()
    }

    /// Returns what the last search found, if it looked for the same in the same area.
    fn found_for_query(&self) -> Option<&Found> {
        self.found.as_ref().filter(|found| found.query == *self.query.unguarded() && found.area == self.area_number())
    }

    /// Returns the number of the area that is searched, or [`WHOLE_DOCUMENT`].
    fn area_number(&self) -> u64 {
        self.area.as_ref().map_or(WHOLE_DOCUMENT, |area| area.number)
    }
}
