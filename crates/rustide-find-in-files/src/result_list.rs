//! The [`ResultList`] type.

use std::{collections::BTreeSet, ops::Range, sync::Arc};

use rustide_user_interface::StatePart;
use rustide_workspace::{DocumentEdit, EditLog, SourcePosition};
use serde_json::{Value, json};

use crate::{
    path_key::PathKey,
    search_progress::{SearchBatch, SearchCounts},
    search_result::SearchResult,
    searched_file::{FoundFile, UnreadFile},
};

/// The most bytes that the results in one answer take as JSON: 8 MiB. An answer can have 16, and the rest of it needs some too.
const MAXIMUM_PART_SIZE: usize = 8 * 1024 * 1024;

/// The most bytes that one byte of a text takes as JSON: those of `\u0001`.
const JSON_SIZE_OF_A_BYTE: usize = 6;

/// The most bytes that a result takes as JSON beside its text, path and highlights.
const JSON_SIZE_OF_A_RESULT: usize = 300;

/// The most bytes that a highlight takes as JSON.
const JSON_SIZE_OF_A_HIGHLIGHT: usize = 40;

/// The results of a search in their order, and where they are after the edits made since (FINDFILES-039, FINDFILES-041).
///
/// Each result has an id that no other result ever gets, also none of a later search. The edits themselves are in an [`EditLog`], by the keys of the files.
#[derive(Debug, Default)]
pub(crate) struct ResultList {
    /// The files that have results, in their order.
    files: Vec<ListedFile>,
    /// How many results there are.
    count: usize,
    /// The id of the first result. The others count on from it.
    first_id: u64,
    /// The numbers that belong to the results.
    counts: SearchCounts,
    /// The unread files that are named.
    unread_files: Vec<UnreadFile>,
    /// The number of the first edit that was made after the search began.
    first_edit: u64,
}

/// A file with its results in the list.
#[derive(Debug)]
struct ListedFile {
    /// What was found, shared with what works out the places after edits.
    found: Arc<FoundFile>,
    /// The position of its first result in the list.
    start: usize,
    /// Where its results are in the document.
    current: FollowedPlaces,
    /// Where they were when the document was saved last, or when they were found if that was later. When the document is closed without saving, the results
    /// follow the edits from there, without those that are gone.
    saved: FollowedPlaces,
}

/// Where the results in a file are after some of its edits.
#[derive(Debug, Clone)]
pub(crate) struct FollowedPlaces {
    /// The places, or `None` when they are those where the results were found.
    moved: Option<Arc<[SourcePosition]>>,
    /// The number of the first edit that they do not follow yet.
    first_edit: u64,
}

/// A result of the list.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ListedResult<'list> {
    /// Its id.
    pub(crate) id: u64,
    /// Its file.
    pub(crate) file: &'list FoundFile,
    /// What was found.
    result: &'list SearchResult,
    /// Where it is, but for the edits from `first_edit` on.
    position: SourcePosition,
    /// The number of the first edit that the place does not follow yet.
    first_edit: u64,
}

/// The places of the results in one file, which have to follow edits.
#[derive(Debug)]
pub(crate) struct PlacesToMove {
    /// The index of the file in the list.
    file_index: usize,
    /// The file.
    found: Arc<FoundFile>,
    /// Where the results in the document were before the edits, and the edits.
    current: (FollowedPlaces, Vec<DocumentEdit>),
    /// The same for the results in the file, with those edits that were saved.
    saved: (FollowedPlaces, Vec<DocumentEdit>),
    /// The number of the first edit that the places in the document do not follow then.
    first_edit: u64,
    /// The number of the first edit that the places in the file do not follow then.
    first_unsaved: u64,
}

/// The places of the results in one file, which followed edits.
#[derive(Debug)]
pub(crate) struct MovedPlaces {
    /// The index of the file in the list.
    file_index: usize,
    /// Where the results are in the document.
    current: FollowedPlaces,
    /// Where they are in the file.
    saved: FollowedPlaces,
}

impl ResultList {
    /// Creates the list of a search that begins when `first_edit` is the number of the next edit, whose results have ids from `first_id` on.
    pub(crate) fn new(first_id: u64, first_edit: u64) -> Self {
        Self { first_id, first_edit, ..Self::default() }
    }

    /// Returns how many results there are.
    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// Returns the first id that no result of this list has.
    pub(crate) fn next_id(&self) -> u64 {
        self.first_id.saturating_add(to_number(self.count))
    }

    /// Adds what was found after all that is in the list.
    pub(crate) fn add(&mut self, batch: SearchBatch) {
        for found in batch.files {
            let start = self.count;
            self.count = self.count.saturating_add(found.lines.results.len());
            let places = FollowedPlaces { moved: None, first_edit: found.first_edit.unwrap_or(self.first_edit) };
            self.files.push(ListedFile { found: Arc::new(found), start, current: places.clone(), saved: places });
        }
        self.counts = self.counts.plus(batch.counts);
        self.unread_files.extend(batch.unread_files);
    }

    /// Returns the position in the list of the result `id`, or `None` when the list has none with that id.
    pub(crate) fn position_of(&self, id: u64) -> Option<usize> {
        id.checked_sub(self.first_id).and_then(|position| usize::try_from(position).ok()).filter(|position| *position < self.count)
    }

    /// Returns the result at `position`, if there is one.
    pub(crate) fn at(&self, position: usize) -> Option<ListedResult<'_>> {
        self.files.get(self.file_index(position)).and_then(|file| file.at(position, self.first_id))
    }

    /// Returns the positions of the results in the file of the result at `position`.
    pub(crate) fn positions_in_file(&self, position: usize) -> Range<usize> {
        self.files.get(self.file_index(position)).map_or(position..position, |file| file.start..file.end())
    }

    /// Returns whether the file with the key `key` has results.
    pub(crate) fn has_results_in(&self, key: &PathKey) -> bool {
        self.files.binary_search_by(|file| file.found.key.cmp(key)).is_ok()
    }

    /// Returns the places in the documents with the keys `edited` with what they have to follow of `edits`. It copies only those edits that they do not follow
    /// yet.
    pub(crate) fn places_to_move(&self, edited: &BTreeSet<PathKey>, edits: &EditLog) -> Vec<PlacesToMove> {
        edited
            .iter()
            .filter_map(|key| {
                let file_index = self.files.binary_search_by(|file| file.found.key.cmp(key)).ok()?;
                let file = self.files.get(file_index)?;
                let (first_edit, first_unsaved) = (edits.next_number(), edits.first_unsaved(key.as_path()).max(file.saved.first_edit));
                let to_follow = |places: &FollowedPlaces, end| {
                    let followed = edits.steps(key.as_path(), places.first_edit..end).collect();
                    (places.clone(), followed)
                };
                Some(PlacesToMove {
                    file_index,
                    found: Arc::clone(&file.found),
                    current: to_follow(&file.current, first_edit),
                    saved: to_follow(&file.saved, first_unsaved),
                    first_edit,
                    first_unsaved,
                })
            })
            .collect()
    }

    /// Puts the results of a file at `places`, and forgets those of `edits` that nothing needs any more: the places in the file follow them.
    pub(crate) fn move_to(&mut self, places: MovedPlaces, edits: &mut EditLog) {
        if let Some(file) = self.files.get_mut(places.file_index) {
            edits.forget_saved_in(file.found.key.as_path(), places.saved.first_edit);
            file.current = places.current;
            file.saved = places.saved;
        }
    }

    /// Makes the results in the document with the key `key` follow the edits once more from where they were when it was saved last, because the document was
    /// closed without saving and edits are gone.
    pub(crate) fn move_back(&mut self, key: &PathKey) {
        let file = self.files.binary_search_by(|file| file.found.key.cmp(key)).ok().and_then(|index| self.files.get_mut(index));
        if let Some(file) = file {
            file.current = file.saved.clone();
        }
    }

    /// Returns the results of `part` with the numbers and the unread files, as automation shows them after `edits` while the result `selected` is selected
    /// (FINDFILES-062). When the results of `part` are too much for one answer, it holds those that fit, and at least one (LONGSTATE-012).
    pub(crate) fn to_json(&self, part: StatePart, edits: &EditLog, selected: Option<u64>) -> Value {
        let mut results = Vec::new();
        let mut size = 0_usize;
        let mut file_index = self.file_index(part.start());
        for position in (part.start()..self.count).take(part.count()) {
            file_index = if self.files.get(file_index).is_some_and(|file| position < file.end()) { file_index } else { file_index.saturating_add(1) };
            let Some(listed) = self.files.get(file_index).and_then(|file| file.at(position, self.first_id)) else { break };
            size = size.saturating_add(listed.json_size());
            if size > MAXIMUM_PART_SIZE && !results.is_empty() {
                break;
            }
            results.push(listed.to_json(edits, selected));
        }
        let unread_files: Vec<Value> = self.unread_files.iter().map(|file| json!({ "path": file.path.display().to_string(), "reason": file.reason })).collect();
        json!({
            "results": results,
            "firstResult": part.start(),
            "resultCount": self.count,
            "counts": self.counts,
            "unreadFiles": unread_files,
            "hasLeftOutResults": self.counts.matching_lines > to_number(self.count),
        })
    }

    /// Returns the index of the file that holds the result at `position`, or one past the last file when there is none.
    fn file_index(&self, position: usize) -> usize {
        self.files.partition_point(|file| file.end() <= position)
    }
}

impl ListedFile {
    /// Returns the position behind its last result.
    fn end(&self) -> usize {
        self.start.saturating_add(self.found.lines.results.len())
    }

    /// Returns its result at `position` of a list whose ids begin with `first_id`.
    fn at(&self, position: usize, first_id: u64) -> Option<ListedResult<'_>> {
        let index = position.checked_sub(self.start)?;
        let result = self.found.lines.results.get(index)?;
        let moved = self.current.moved.as_ref().and_then(|places| places.get(index)).copied();
        Some(ListedResult {
            id: first_id.saturating_add(to_number(position)),
            file: &self.found,
            result,
            position: moved.unwrap_or(result.position),
            first_edit: self.current.first_edit,
        })
    }
}

impl ListedResult<'_> {
    /// Returns where the first match is after `edits`.
    pub(crate) fn place(&self, edits: &EditLog) -> SourcePosition {
        edits.map(self.file.key.as_path(), self.position, self.first_edit)
    }

    /// Returns the most bytes that the result takes as JSON.
    fn json_size(&self) -> usize {
        let text_size = self.result.text.len().saturating_add(self.file.path.as_os_str().len()).saturating_mul(JSON_SIZE_OF_A_BYTE);
        self.result.highlights.len().saturating_mul(JSON_SIZE_OF_A_HIGHLIGHT).saturating_add(text_size).saturating_add(JSON_SIZE_OF_A_RESULT)
    }

    /// Returns what automation shows of the result after `edits` while the result `selected` is selected.
    fn to_json(self, edits: &EditLog, selected: Option<u64>) -> Value {
        let place = self.place(edits);
        let highlights: Vec<Value> = self.result.highlights.iter().map(|highlight| json!({ "start": highlight.start, "end": highlight.end })).collect();
        json!({
            "id": self.id,
            "path": self.file.path.display().to_string(),
            "line": place.line,
            "column": place.column,
            "text": self.result.text,
            "isCut": self.result.is_cut,
            "isSelected": selected == Some(self.id),
            "highlights": highlights,
        })
    }
}

impl PlacesToMove {
    /// Returns where the results are after the edits. Call it off the user interface thread.
    pub(crate) fn follow(self) -> MovedPlaces {
        let found = &self.found.lines.results;
        let follow = |(places, edits): (FollowedPlaces, Vec<DocumentEdit>), first_edit| {
            if edits.is_empty() {
                return FollowedPlaces { first_edit, ..places };
            }
            let after = |position: SourcePosition| edits.iter().fold(position, |current, edit| edit.map(current));
            let moved = match &places.moved {
                Some(earlier) => earlier.iter().copied().map(after).collect(),
                None => found.iter().map(|result| after(result.position)).collect(),
            };
            FollowedPlaces { moved: Some(moved), first_edit }
        };
        MovedPlaces { file_index: self.file_index, current: follow(self.current, self.first_edit), saved: follow(self.saved, self.first_unsaved) }
    }
}

/// Returns `count` as a number.
fn to_number(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/result_list.rs"]
mod tests;
