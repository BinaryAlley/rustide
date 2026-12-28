//! The [`SearchRound`] type: a search that goes from match to match through many files and ends where it began (QUICKFIND-035).

use std::{collections::HashMap, ops::Range};

use rustide_text::TextVersion;
use rustide_text_search::TextQuery;
use rustide_workspace::{DocumentEdit, SourcePosition};

use crate::{
    file_to_search::FileToSearch,
    find_step::{Look, StepDirection, StepStart, WantedMatch},
    look_in::LookIn,
    path_key::PathKey,
};

/// A round of steps that visits each match once. An open document is searched from its caret round to its caret, a file that is closed as a whole, and then
/// comes the next file, until the one in which the round began.
///
/// It is kept from one step to the next. A step goes on with it only from the match that the last one went to.
#[derive(Debug, Clone)]
pub(crate) struct SearchRound {
    /// What it looks for.
    pub(crate) query: TextQuery,
    /// Where.
    pub(crate) look_in: LookIn,
    /// Which way it goes.
    pub(crate) direction: StepDirection,
    /// The key of the file in which it is.
    pub(crate) key: PathKey,
    /// The match there to which it went last, in the text as it is now ([`Self::keep_match_at`]).
    pub(crate) last: Range<SourcePosition>,
    /// How far it is.
    pub(crate) stand: RoundStand,
}

impl SearchRound {
    /// Moves the match to which the round went last along with `edit` of the document in which it is, and returns whether the match is still there. It is not
    /// when the edit changed something in it.
    ///
    /// It is a line and a column, so this needs no text, which a file that was closed does not have until it is loaded.
    #[must_use]
    pub(crate) fn keep_match_at(&mut self, edit: &DocumentEdit) -> bool {
        let kept = edit.places_around(&self.last).try_fold(self.last.clone(), |last, place| {
            // What is put right behind the match does not become part of it.
            let is_behind = place.replaced.start >= last.end;
            if is_behind { Some(last) } else { (place.replaced.end <= last.start).then(|| place.map(last.start)..place.map(last.end)) }
        });
        let is_kept = kept.is_some();
        self.last = kept.unwrap_or_else(|| self.last.clone());
        is_kept
    }
}

/// How far a round is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoundStand {
    /// The key of the file in which it began, and before which it ends.
    pub(crate) first: PathKey,
    /// How far it is in the file in which it is.
    pub(crate) in_file: FileStand,
}

/// How far a round is in one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileStand {
    /// Where it began there, or `None` when it goes through the file from one end to the other.
    pub(crate) origin: Option<RoundOrigin>,
    /// Whether it has passed the end of the file on its way and goes towards the origin now.
    pub(crate) has_passed_end: bool,
}

/// Where a round began in an open document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RoundOrigin {
    /// The place, in bytes.
    pub(crate) offset: usize,
    /// The version of the text in which that is the place.
    pub(crate) version: TextVersion,
}

/// What is selected in an open document when a step begins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocumentCaret {
    /// The selection, in bytes.
    pub(crate) selection: Range<usize>,
    /// The version of the text.
    pub(crate) version: TextVersion,
}

/// What a step of a round has to know besides.
#[derive(Debug, Clone)]
pub(crate) struct RoundCourse {
    /// How far the round is, with its origin in the text as it is now, or `None` when a new one begins.
    pub(crate) going: Option<RoundStand>,
    /// The carets of the open documents, by their keys.
    pub(crate) carets: HashMap<PathKey, DocumentCaret>,
}

impl RoundCourse {
    /// Returns the looks that a step in `direction` from `start` takes at `files`, in the order in which their matches count, with the key of the file in which
    /// the round began. When the active document is not among the files, a new round goes through them from one end to the other.
    pub(crate) fn looks(&self, files: &[FileToSearch], direction: StepDirection, start: Option<StepStart>) -> (Vec<Look>, Option<PathKey>) {
        let is_backward = direction == StepDirection::Previous;
        let started = start.and_then(|known| Some((files.binary_search_by(|file| file.key.cmp(&known.key)).ok()?, known)));
        let Some((present, known)) = started else {
            let in_order: Vec<usize> = if is_backward { (0..files.len()).rev().collect() } else { (0..files.len()).collect() };
            let first = in_order.first().and_then(|index| files.get(*index)).map(|file| file.key.clone());
            return (in_order.into_iter().flat_map(|index| self.looks_at(files, index, direction)).collect(), first);
        };
        let stand = self.going.clone().unwrap_or_else(|| RoundStand { first: known.key.clone(), in_file: self.beginning_at(&known, direction) });
        let here = looks_round(present, direction, Some(&known.selection), stand.in_file);
        // The file in which the round began can be gone. Then it ends before the one that came next, which is the one at the other end after the last one.
        let first = files.binary_search_by(|file| file.key.cmp(&stand.first)).unwrap_or_else(|next| {
            let last = files.len().saturating_sub(1);
            match (is_backward, next) {
                (true, 0) => last,
                (true, behind_it) => behind_it.saturating_sub(1),
                (false, behind_it) if behind_it > last => 0,
                (false, behind_it) => behind_it,
            }
        });
        let behind = present.saturating_add(1)..files.len();
        let others: Vec<usize> = if is_backward { (0..present).rev().chain(behind.rev()).collect() } else { behind.chain(0..present).collect() };
        let not_yet = others.into_iter().take_while(|index| *index != first);
        (here.into_iter().chain(not_yet.flat_map(|index| self.looks_at(files, index, direction))).collect(), Some(stand.first))
    }

    /// Returns the looks at the file with the index `index`, in which the round has not been.
    fn looks_at(&self, files: &[FileToSearch], index: usize, direction: StepDirection) -> Vec<Look> {
        let caret = files.get(index).and_then(|file| self.carets.get(&file.key));
        let origin = caret.map(|known| RoundOrigin { offset: edge_of(&known.selection, direction), version: known.version });
        looks_round(index, direction, caret.map(|known| &known.selection), FileStand { origin, has_passed_end: false })
    }

    /// Returns how far a round is that begins at `start`.
    fn beginning_at(&self, start: &StepStart, direction: StepDirection) -> FileStand {
        let version = self.carets.get(&start.key).map(|caret| caret.version);
        let origin = version.map(|known| RoundOrigin { offset: edge_of(&start.selection, direction), version: known });
        FileStand { origin, has_passed_end: false }
    }
}

/// Returns the end of `selection` at which a search in `direction` begins.
const fn edge_of(selection: &Range<usize>, direction: StepDirection) -> usize {
    match direction {
        StepDirection::Next | StepDirection::SkipFile => selection.end,
        StepDirection::Previous => selection.start,
    }
}

/// Returns the looks at the file with the index `file_index` from `selection` on, or from its end without one, for a round that is there as `stand` says: first
/// what lies before the end of the file, and then what lies on the other side, as far as the origin.
fn looks_round(file_index: usize, direction: StepDirection, selection: Option<&Range<usize>>, stand: FileStand) -> Vec<Look> {
    let is_backward = direction == StepDirection::Previous;
    let before_the_end = match selection {
        None if is_backward => WantedMatch::Last,
        None => WantedMatch::First,
        Some(selected) if is_backward => WantedMatch::LastBefore(selected.start),
        Some(selected) => WantedMatch::FirstAfter(selected.clone()),
    };
    // Having passed the end, the search goes on from the last match, and otherwise it begins at the other end.
    let from = selection.filter(|_| stand.has_passed_end);
    let up_to =
        |origin: usize| if is_backward { WantedMatch::LastFrom(origin, from.map(|place| place.start)) } else { WantedMatch::FirstUpTo(from.cloned(), origin) };
    let look = |wanted: WantedMatch, has_passed_end: bool| Look {
        file_index,
        wanted,
        has_begun_again: has_passed_end && !stand.has_passed_end,
        stand: Some(FileStand { has_passed_end, ..stand }),
    };
    let first_half = (!stand.has_passed_end).then(|| look(before_the_end, false));
    let second_half = stand.origin.map(|origin| look(up_to(origin.offset), true));
    first_half.into_iter().chain(second_half).collect()
}

#[cfg(test)]
#[path = "../tests/unit/search_round.rs"]
mod tests;
