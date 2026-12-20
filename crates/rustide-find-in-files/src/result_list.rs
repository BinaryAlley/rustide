//! The [`ResultList`] type.

use std::{
    collections::{BTreeSet, HashSet},
    sync::Arc,
};

use rustide_user_interface::{ListSelection, StatePart};
use rustide_workspace::{DocumentEdit, EditLog, SourcePosition};
use serde_json::{Value, json};

use crate::{
    matching_lines::{MAXIMUM_RESULT_COUNT, MAXIMUM_RESULT_SIZE},
    path_key::PathKey,
    replaced_files::ReplacedFiles,
    result_row_key::ResultRowKey,
    result_rows::{ListedFile, ResultRows, ShownResultRows},
    row_order::RowOrder,
    search_progress::{SearchBatch, SearchCounts},
    search_result::SearchResult,
    searched_file::{FoundFile, UnreadFile},
};

/// The most bytes that the results in one answer take as JSON: 8 MiB. An answer can have 16, and the rest of it needs some too.
const MAXIMUM_PART_SIZE: usize = 8 * 1024 * 1024;

/// The most deletions of places in one file that are remembered for when they are undone. Each edit that follows has to move them all.
const MAXIMUM_DELETION_COUNT: usize = 1_000;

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
    /// The results and the rows that show them.
    rows: ResultRows,
    /// The numbers that belong to the results.
    counts: SearchCounts,
    /// The unread files that are named.
    unread_files: Vec<UnreadFile>,
    /// What was replaced, when the results are those of a replacement.
    replaced: Option<ReplacedFiles>,
    /// The number of the first edit that was made after the search began.
    first_edit: u64,
    /// The memory that the results take.
    size: usize,
}

/// Where the results in a file are after some of its edits.
#[derive(Debug, Clone)]
pub(crate) struct FollowedPlaces {
    /// The places, or `None` when they are those where the results were found.
    pub(crate) moved: Option<Arc<[SourcePosition]>>,
    /// The places that an edit has deleted, for when it is undone. The latest edit is the last one.
    deleted: Arc<[DeletedPlaces]>,
    /// The number of the first edit that they do not follow yet.
    first_edit: u64,
}

/// Places that an edit has deleted.
#[derive(Debug, Clone)]
struct DeletedPlaces {
    /// The edit that would take that one back.
    undoing: DocumentEdit,
    /// The places, each with the index of its result, as they are again after that.
    places: Vec<(usize, SourcePosition)>,
    /// What was deleted before in the text that this edit deleted, which can be undone only after it.
    within: Vec<Self>,
}

/// A result of the list.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ListedResult<'list> {
    /// Its id.
    pub(crate) id: u64,
    /// Its file.
    pub(crate) file: &'list FoundFile,
    /// What was found.
    pub(crate) result: &'list SearchResult,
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
        Self { rows: ResultRows::new(first_id), first_edit, ..Self::default() }
    }

    /// Returns the same list in the order `order`.
    #[must_use]
    pub(crate) fn ordered(self, order: RowOrder) -> Self {
        Self { rows: self.rows.with_nothing_shown(order), ..self }
    }

    /// Makes `description` the line that repeats the search, which List View shows above the results.
    pub(crate) fn describe(&mut self, description: &str) {
        self.rows.describe(description);
    }

    /// Returns the same list for a replacement, whose results are the new lines.
    #[must_use]
    pub(crate) fn for_replacement(self) -> Self {
        Self { replaced: Some(ReplacedFiles::default()), ..self }
    }

    /// Returns what was replaced, when the results are those of a replacement.
    pub(crate) const fn replaced(&self) -> Option<&ReplacedFiles> {
        self.replaced.as_ref()
    }

    /// Adds what was replaced after all that is in the list.
    pub(crate) fn add_replaced(&mut self, files: ReplacedFiles) {
        if let Some(replaced) = &mut self.replaced {
            replaced.add(files);
        }
    }

    /// Returns the rows that show the results.
    pub(crate) const fn rows(&self) -> &ResultRows {
        &self.rows
    }

    /// Shows what `rows` show, which have the same results or a first part of them. Returns what was shown before.
    pub(crate) fn show_as(&mut self, rows: ResultRows) -> ShownResultRows {
        self.rows.show_as(rows)
    }

    /// Returns the numbers that belong to the results.
    pub(crate) const fn counts(&self) -> SearchCounts {
        self.counts
    }

    /// Returns how many results there are.
    pub(crate) const fn count(&self) -> usize {
        self.rows.count()
    }

    /// Returns whether more results were found than are kept (FINDFILES-041).
    pub(crate) fn has_left_out(&self) -> bool {
        self.counts.matching_lines > to_number(self.count())
    }

    /// Returns the first id that no result of this list has.
    pub(crate) fn next_id(&self) -> u64 {
        self.rows.first_id().saturating_add(to_number(self.count()))
    }

    /// Makes the list ready for the results of one more search, which come behind those that are here and begins when `first_edit` is the number of the next
    /// edit (FINDFILES-073). How many files were searched and what could not be read are told of the last search, which is also the one that the window names.
    pub(crate) fn begin_part(&mut self, first_edit: u64) {
        self.rows.begin_part();
        self.first_edit = first_edit;
        self.counts = SearchCounts { searched_files: 0, unread_files: 0, ..self.counts };
        self.unread_files.clear();
        self.replaced = None;
    }

    /// Adds what was found after all that is in the list, but for the lines that are there already after `edits`, and for those that are too many together
    /// (FINDFILES-041). It is not shown yet.
    pub(crate) fn add(&mut self, batch: SearchBatch, edits: &EditLog) {
        let mut counts = batch.counts;
        for mut found in batch.files {
            let first_edit = found.first_edit.unwrap_or(self.first_edit);
            let earlier = self.rows.find_files(&found.key);
            if !earlier.is_empty() {
                let listed_count = self.leave_out_listed(&mut found, first_edit, &earlier, edits);
                counts.matching_lines = counts.matching_lines.saturating_sub(to_number(listed_count));
                counts.matching_files = counts.matching_files.saturating_sub(1);
            }
            let room = if self.size < MAXIMUM_RESULT_SIZE { MAXIMUM_RESULT_COUNT.saturating_sub(self.count()) } else { 0 };
            found.lines.results.truncate(room);
            if !found.lines.results.is_empty() {
                self.size = self.size.saturating_add(found.lines.size);
                self.rows.add(found, first_edit);
            }
        }
        self.counts = self.counts.plus(counts);
        self.unread_files.extend(batch.unread_files);
    }

    /// Takes those results out of `found`, which follow all of `edits` but those from `first_edit` on, whose lines are in one of the files at the indexes
    /// `earlier` with the same text. Returns how many these are. A line whose text has changed since is another one, and the list shows both. Of a line
    /// that is too long to be shown whole, the list has another part for each search, so there only the line counts.
    fn leave_out_listed(&self, found: &mut FoundFile, first_edit: u64, earlier: &[usize], edits: &EditLog) -> usize {
        let path = found.key.as_path().to_path_buf();
        let line_after = |steps: &[DocumentEdit], position: SourcePosition| steps.iter().fold(position, |current, edit| edit.map(current)).line;
        let steps_from = |number: u64| -> Vec<DocumentEdit> { edits.steps(&path, number..edits.next_number()).collect() };
        let is_of_tool_window = found.is_of_tool_window();
        let mut listed: HashSet<(u32, Option<&str>)> = HashSet::new();
        for file in earlier.iter().filter_map(|index| self.rows.file(*index)) {
            let steps = steps_from(file.current.first_edit);
            let results = file.found.lines.results.iter().enumerate();
            listed.extend(results.filter_map(|(index, result)| Some((line_after(&steps, file.position_of(index)?), compared_text(result, is_of_tool_window)))));
        }
        let steps = steps_from(first_edit);
        let count_before = found.lines.results.len();
        found.lines.results.retain(|result| !listed.contains(&(line_after(&steps, result.position), compared_text(result, is_of_tool_window))));
        count_before.saturating_sub(found.lines.results.len())
    }

    /// Returns the position in the list of the result `id`, or `None` when the list has none with that id.
    pub(crate) fn position_of(&self, id: u64) -> Option<usize> {
        id.checked_sub(self.rows.first_id()).and_then(|position| usize::try_from(position).ok()).filter(|position| *position < self.count())
    }

    /// Returns the result at `position`, if there is one.
    pub(crate) fn at(&self, position: usize) -> Option<ListedResult<'_>> {
        self.rows.file(self.rows.file_index(position)).and_then(|file| self.in_file(file, position))
    }

    /// Returns whether the file with the key `key` has results.
    pub(crate) fn has_results_in(&self, key: &PathKey) -> bool {
        !self.rows.find_files(key).is_empty()
    }

    /// Returns the places in the documents with the keys `edited` with what they have to follow of `edits`. It copies only those edits that they do not follow
    /// yet.
    pub(crate) fn places_to_move(&self, edited: &BTreeSet<PathKey>, edits: &EditLog) -> Vec<PlacesToMove> {
        edited
            .iter()
            .flat_map(|key| self.rows.find_files(key).into_iter().map(move |file_index| (key, file_index)))
            .filter_map(|(key, file_index)| {
                let file = self.rows.file(file_index)?;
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
        if let Some(file) = self.rows.file_mut(places.file_index) {
            edits.forget_saved_in(file.found.key.as_path(), places.saved.first_edit);
            file.current = places.current;
            file.saved = places.saved;
        }
    }

    /// Makes the results in the document with the key `key` follow the edits once more from where they were when it was saved last, because the document was
    /// closed without saving and edits are gone.
    pub(crate) fn move_back(&mut self, key: &PathKey) {
        for index in self.rows.find_files(key) {
            if let Some(file) = self.rows.file_mut(index) {
                file.current = file.saved.clone();
            }
        }
    }

    /// Returns the results of `part` with the numbers and the unread files, as automation shows them after `edits` while the rows of `selection` are selected
    /// (FINDFILES-062). When the results of `part` are too much for one answer, it holds those that fit, and at least one (LONGSTATE-012).
    pub(crate) fn to_json(&self, part: StatePart, edits: &EditLog, selection: &ListSelection<ResultRows>) -> Value {
        let mut results = Vec::new();
        let mut size = 0_usize;
        let mut file_index = self.rows.file_index(part.start());
        for position in (part.start()..self.count()).take(part.count()) {
            file_index = if self.rows.file(file_index).is_some_and(|file| position < file.end()) { file_index } else { file_index.saturating_add(1) };
            let Some(listed) = self.rows.file(file_index).and_then(|file| self.in_file(file, position)) else { break };
            size = size.saturating_add(listed.json_size());
            if size > MAXIMUM_PART_SIZE && !results.is_empty() {
                break;
            }
            results.push(listed.to_json(edits, selection.contains(ResultRowKey::Result(listed.id))));
        }
        let unread_files: Vec<Value> = self.unread_files.iter().map(|file| json!({ "path": file.path.display().to_string(), "reason": file.reason })).collect();
        let mut state = json!({
            "results": results,
            "firstResult": part.start(),
            "resultCount": self.count(),
            "counts": self.counts,
            "unreadFiles": unread_files,
            "hasLeftOutResults": self.has_left_out(),
        });
        if let (Some(replaced), Some(fields)) = (&self.replaced, state.as_object_mut()) {
            fields.insert("unwrittenFiles".to_owned(), replaced.unwritten_to_json());
            if let Some(counts) = fields.get_mut("counts").and_then(Value::as_object_mut) {
                counts.insert("replacements".to_owned(), json!(replaced.replacement_count));
                counts.insert("unwrittenFiles".to_owned(), json!(replaced.unwritten_count));
            }
        }
        state
    }

    /// Returns the result at `position`, which is in `file`.
    fn in_file<'list>(&'list self, file: &'list ListedFile, position: usize) -> Option<ListedResult<'list>> {
        let index = position.checked_sub(file.start)?;
        Some(ListedResult {
            id: self.rows.first_id().saturating_add(to_number(position)),
            file: &file.found,
            result: file.found.lines.results.get(index)?,
            position: file.position_of(index)?,
            first_edit: file.current.first_edit,
        })
    }
}

impl FollowedPlaces {
    /// Creates the places where the results were found, which follow all edits but those from `first_edit` on.
    pub(crate) fn where_found(first_edit: u64) -> Self {
        Self { moved: None, deleted: Arc::default(), first_edit }
    }

    /// Returns the places after `edits`, which are all before the one with the number `first_edit`. The results were found at `found`.
    fn after(self, edits: &[DocumentEdit], first_edit: u64, found: &[SearchResult]) -> Self {
        if edits.is_empty() {
            return Self { first_edit, ..self };
        }
        let mut moved = self.moved.map_or_else(|| found.iter().map(|result| result.position).collect(), |places| places.to_vec());
        let mut deleted = self.deleted.to_vec();
        for edit in edits {
            let undone = deleted.iter().rposition(|known| known.undoing == *edit).map(|index| deleted.remove(index));
            // A place at the start of text that another one takes the place of stays there, and needs no note. Where nothing takes its place, undoing that
            // would move it behind the text.
            let leaves_nothing = edit.new_end == edit.replaced.start;
            let is_lost = |place: SourcePosition| edit.deletes(place) && (leaves_nothing || edit.map(place) != place);
            let places: Vec<(usize, SourcePosition)> = moved.iter().copied().enumerate().filter(|(_, place)| is_lost(*place)).collect();
            let (within, outside): (Vec<_>, Vec<_>) = deleted.into_iter().partition(|known| is_lost(known.undoing.replaced.start));
            deleted = outside;
            for place in &mut moved {
                *place = edit.map(*place);
            }
            for known in &mut deleted {
                known.follow(edit);
            }
            if let Some(known) = undone {
                for (index, place) in known.places {
                    if let Some(moved_place) = moved.get_mut(index) {
                        *moved_place = place;
                    }
                }
                deleted.extend(known.within);
            }
            if !places.is_empty() || !within.is_empty() {
                deleted.push(DeletedPlaces { undoing: edit.opposite(), places, within });
            }
            deleted.drain(..deleted.len().saturating_sub(MAXIMUM_DELETION_COUNT));
        }
        Self { moved: Some(moved.into()), deleted: deleted.into(), first_edit }
    }
}

impl DeletedPlaces {
    /// Moves everything along with `edit`, so that undoing the deletion is still recognized after that. The text that was deleted moves as a whole.
    fn follow(&mut self, edit: &DocumentEdit) {
        let before = self.undoing.replaced.start;
        let after = edit.map(before);
        if after != before {
            self.move_from(before, after);
        }
    }

    /// Moves everything as the place `before` moves to `after`.
    fn move_from(&mut self, before: SourcePosition, after: SourcePosition) {
        let moved = |place: SourcePosition| {
            let column = if place.line == before.line {
                place.column.map(|known| known.saturating_sub(before.column.unwrap_or(1)).saturating_add(after.column.unwrap_or(1)))
            } else {
                place.column
            };
            SourcePosition { line: place.line.saturating_sub(before.line).saturating_add(after.line), column }
        };
        self.undoing = DocumentEdit { replaced: moved(self.undoing.replaced.start)..moved(self.undoing.replaced.end), new_end: moved(self.undoing.new_end) };
        for (_, place) in &mut self.places {
            *place = moved(*place);
        }
        for known in &mut self.within {
            known.move_from(before, after);
        }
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

    /// Returns what automation shows of the result after `edits`, and whether it `is_selected`.
    fn to_json(self, edits: &EditLog, is_selected: bool) -> Value {
        let place = self.place(edits);
        let highlights: Vec<Value> = self.result.highlights.iter().map(|highlight| json!({ "start": highlight.start, "end": highlight.end })).collect();
        json!({
            "id": self.id,
            "path": self.file.path.display().to_string(),
            "line": place.line,
            "column": place.column,
            "text": self.result.text,
            "isCut": self.result.is_cut,
            "isSelected": is_selected,
            "highlights": highlights,
        })
    }
}

impl PlacesToMove {
    /// Returns where the results are after the edits. Call it off the user interface thread.
    pub(crate) fn follow(self) -> MovedPlaces {
        let found = &self.found.lines.results;
        let follow = |(places, edits): (FollowedPlaces, Vec<DocumentEdit>), first_edit| places.after(&edits, first_edit, found);
        MovedPlaces { file_index: self.file_index, current: follow(self.current, self.first_edit), saved: follow(self.saved, self.first_unsaved) }
    }
}

/// Returns the text by which a line is compared with a listed one. Nobody tells how the lines of a tool window move, so there even a cut one counts.
fn compared_text(result: &SearchResult, is_of_tool_window: bool) -> Option<&str> {
    (is_of_tool_window || !result.is_cut).then_some(&*result.text)
}

/// Returns `count` as a number.
pub(crate) fn to_number(count: usize) -> u64 {
    u64::try_from(count).unwrap_or(u64::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/result_list.rs"]
mod tests;
