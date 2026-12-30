//! The [`SymbolResultsRows`] type: the rows of the Find Symbol Results window, with their groups and keys.

use std::{collections::HashSet, ops::Range, path::Path, sync::Arc};

use rustide_language::{DescriptionPart, ReferenceDefinition, ReferenceKind, ReferencePlace, SymbolLocation};
use rustide_user_interface::ListRows;
use rustide_workspace::{EditLog, SourcePosition};

use crate::{
    symbol_reference_definitions::SymbolReferenceDefinitions,
    symbol_result_arrangement::{SymbolResultArrangement, SymbolResultGroup},
    symbol_result_files::SymbolResultFile,
    symbol_result_places::SymbolResultPlaces,
};

/// The heading of the group for places that belong to no project.
pub(crate) const MISCELLANEOUS_PROJECT: &str = "Miscellaneous Files";

/// How a place uses a definition (FINDREF-022).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SymbolResultUsage {
    /// The number of the definition.
    pub(crate) definition: u32,
    /// How it is used.
    pub(crate) kind: ReferenceKind,
    /// Where its name stands in the code of the place, in bytes.
    pub(crate) name: Range<usize>,
}

/// A place shown in the Find Symbol Results window (GODEF-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SymbolResultEntry {
    /// What the Code column shows: the declaration's label, such as `class Shelf` (GODEF-015), or the line of code that uses the symbol (FINDREF-008). It is
    /// the texts of its parts, joined.
    pub(crate) code: String,
    /// The parts of the code, in reading order, each with what colors it.
    pub(crate) code_parts: Vec<DescriptionPart>,
    /// The file of the place.
    pub(crate) file: Arc<SymbolResultFile>,
    /// The line where the name began when the place was found, counted from 1.
    pub(crate) start_line: u32,
    /// The column where the name began then, counted from 1 in UTF-16 code units.
    pub(crate) start_column: u32,
    /// The line behind the last character of the name, counted from 1.
    pub(crate) end_line: u32,
    /// The column behind the last character of the name, counted from 1 in UTF-16 code units.
    pub(crate) end_column: u32,
    /// The name of the project the file belongs to, or [`MISCELLANEOUS_PROJECT`].
    pub(crate) project: String,
    /// How the place uses a definition, or `None` for an implementation.
    pub(crate) usage: Option<SymbolResultUsage>,
    /// The number of the first edit after the place was found, which it follows from then on (FINDREF-016), or `None` for one that follows none.
    pub(crate) first_edit: Option<u64>,
}

impl SymbolResultEntry {
    /// Creates the entry of `location` in `file`, which belongs to `project`.
    pub(crate) fn new(location: &SymbolLocation, file: Arc<SymbolResultFile>, project: String) -> Self {
        Self {
            code: joined(&location.code),
            code_parts: location.code.clone(),
            file,
            start_line: location.start_line,
            start_column: location.start_column,
            end_line: location.end_line,
            end_column: location.end_column,
            project,
            usage: None,
            first_edit: None,
        }
    }

    /// Creates the entry of `place` in `file`, which was found before the edit with the number `first_edit`.
    pub(crate) fn of_reference(place: ReferencePlace, file: Arc<SymbolResultFile>, first_edit: u64) -> Self {
        Self {
            code: joined(&place.code),
            code_parts: place.code,
            file,
            start_line: place.start_line,
            start_column: place.start_column,
            end_line: place.end_line,
            end_column: place.end_column,
            project: place.project.to_string(),
            usage: Some(SymbolResultUsage {
                definition: place.definition,
                kind: place.kind,
                name: place.name_in_code.start.get()..place.name_in_code.end.get(),
            }),
            first_edit: Some(first_edit),
        }
    }

    /// Returns where the name begins and ends after the edits in `edits` that came since it was found.
    pub(crate) fn span_after(&self, edits: &EditLog) -> Range<SourcePosition> {
        let start = SourcePosition { line: self.start_line, column: Some(self.start_column) };
        let end = SourcePosition { line: self.end_line, column: Some(self.end_column) };
        match self.first_edit {
            Some(first) if first < edits.next_number() => edits.map(&self.file.path, start, first)..edits.map(&self.file.path, end, first),
            Some(_) | None => start..end,
        }
    }

    /// Returns the entry where it is before the edit with the number `end` in `edits`, which it follows from that one on.
    pub(crate) fn moved_to(&self, end: u64, edits: &EditLog) -> Self {
        let steps: Vec<_> = self.first_edit.map_or_else(Vec::new, |first| edits.steps(&self.file.path, first..end).collect());
        let moved = |line: u32, column: u32| {
            let place = steps.iter().fold(SourcePosition { line, column: Some(column) }, |current, edit| edit.map(current));
            (place.line, place.column.unwrap_or(column))
        };
        let ((start_line, start_column), (end_line, end_column)) = (moved(self.start_line, self.start_column), moved(self.end_line, self.end_column));
        Self { start_line, start_column, end_line, end_column, first_edit: Some(end), ..self.clone() }
    }
}

/// Returns the texts of `parts`, joined.
fn joined(parts: &[DescriptionPart]) -> String {
    parts.iter().map(|part| part.text.as_str()).collect()
}

/// What tells a row of the results apart from every other row (GODEF-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SymbolResultKey {
    /// The heading of the group with this number. A group keeps its number while others come before it.
    Group(usize),
    /// The place with this position among the entries.
    Location(usize),
}

/// What a row of the results shows.
#[derive(Debug, Clone, Copy)]
pub(crate) enum SymbolResultRowRef<'rows> {
    /// A heading.
    Group(&'rows SymbolResultGroup),
    /// A place.
    Location(&'rows SymbolResultEntry),
}

/// A heading that is shown with the places directly below it, or places without a heading.
#[derive(Debug, Clone, Copy)]
struct RowsSegment {
    /// The row of its heading, or of its first place when it has none.
    first_row: usize,
    /// The position of the group among all groups, or `None` without a heading.
    group: Option<usize>,
    /// The position of its first place in the order.
    first_place: usize,
    /// How many places are shown below the heading.
    shown_places: usize,
}

/// The places and groups of a results window, from which its rows are made.
#[derive(Debug, Clone, Default)]
pub(crate) struct ArrangedPlaces {
    /// All places.
    pub(crate) places: SymbolResultPlaces,
    /// Which of them are shown, in which order and groups.
    pub(crate) arrangement: Arc<SymbolResultArrangement>,
    /// The number of each group ([`SymbolResultKey::Group`]), in the order of the groups.
    pub(crate) group_numbers: Arc<[usize]>,
    /// The definitions that headings name.
    pub(crate) definitions: SymbolReferenceDefinitions,
    /// The folder of the solution, from which on the headings of files name their folders (REFHINT-054).
    pub(crate) solution_folder: Option<Arc<Path>>,
}

/// The rows that the Find Symbol Results window shows at one moment: a heading for each group and, unless that is collapsed, what is in it. Only the rows of
/// the headings are kept, so that collapsing a group costs the number of groups and not that of the places (GODEF-020).
#[derive(Debug, Clone, Default)]
pub(crate) struct SymbolResultsRows {
    /// The places and groups.
    arranged: ArrangedPlaces,
    /// The headings that are shown with the places below them, from the top on.
    segments: Arc<[RowsSegment]>,
    /// The row of each heading that is shown, by the number of its group.
    heading_rows: Arc<[Option<usize>]>,
    /// The numbers of the groups that are collapsed.
    collapsed: Arc<HashSet<usize>>,
    /// How many rows are shown.
    row_count: usize,
}

impl SymbolResultsRows {
    /// Creates the rows of `arranged` with a heading for each group, leaving out what is in the groups with the numbers `collapsed`.
    pub(crate) fn new(arranged: ArrangedPlaces, collapsed: &HashSet<usize>) -> Self {
        if arranged.arrangement.groups().is_empty() {
            return Self::without_headings(arranged);
        }
        let groups = arranged.arrangement.groups();
        let mut segments = Vec::with_capacity(groups.len());
        let mut heading_rows = vec![None; arranged.group_numbers.iter().max().map_or(0, |largest| largest.saturating_add(1))];
        let mut row_count = 0_usize;
        // The level of the collapsed group whose groups are being passed over.
        let mut folded: Option<usize> = None;
        for (index, (group, number)) in groups.iter().zip(arranged.group_numbers.iter()).enumerate() {
            if folded.is_some_and(|level| group.level > level) {
                continue;
            }
            let is_collapsed = collapsed.contains(number);
            folded = is_collapsed.then_some(group.level);
            let holds_groups = groups.get(index.saturating_add(1)).is_some_and(|next| next.level > group.level);
            let shown_places = if is_collapsed || holds_groups { 0 } else { group.count };
            if let Some(row) = heading_rows.get_mut(*number) {
                *row = Some(row_count);
            }
            segments.push(RowsSegment { first_row: row_count, group: Some(index), first_place: group.first, shown_places });
            row_count = row_count.saturating_add(1).saturating_add(shown_places);
        }
        Self { segments: Arc::from(segments), heading_rows: Arc::from(heading_rows), collapsed: Arc::new(collapsed.clone()), row_count, arranged }
    }

    /// Creates the rows of the places of `arranged` alone, in their order (FINDREF-017).
    pub(crate) fn without_headings(arranged: ArrangedPlaces) -> Self {
        let row_count = arranged.arrangement.order().len();
        let all = RowsSegment { first_row: 0, group: None, first_place: 0, shown_places: row_count };
        Self { segments: Arc::from([all]), heading_rows: Arc::from([]), collapsed: Arc::default(), row_count, arranged }
    }

    /// Returns the places and groups that the rows are made of.
    pub(crate) const fn arranged(&self) -> &ArrangedPlaces {
        &self.arranged
    }

    /// Returns what the row at `position` shows, or `None` past the last row.
    pub(crate) fn row_at(&self, position: usize) -> Option<SymbolResultRowRef<'_>> {
        match self.key_at(position)? {
            SymbolResultKey::Group(number) => self.group(number).map(SymbolResultRowRef::Group),
            SymbolResultKey::Location(index) => self.arranged.places.get(index).map(SymbolResultRowRef::Location),
        }
    }

    /// Returns the group with the number `number` when its heading is shown.
    pub(crate) fn group(&self, number: usize) -> Option<&SymbolResultGroup> {
        let segment = self.segment_of_row(self.heading_row(number)?)?;
        self.arranged.arrangement.groups().get(segment.group?)
    }

    /// Returns whether the row at `position` is the heading of a group that is collapsed (GODEF-017).
    pub(crate) fn is_collapsed_at(&self, position: usize) -> bool {
        match self.key_at(position) {
            Some(SymbolResultKey::Group(number)) => self.collapsed.contains(&number),
            Some(SymbolResultKey::Location(_)) | None => false,
        }
    }

    /// Returns the place shown at `position`, or `None` when the row is a heading or past the last row.
    pub(crate) fn entry_at(&self, position: usize) -> Option<&SymbolResultEntry> {
        match self.row_at(position)? {
            SymbolResultRowRef::Location(entry) => Some(entry),
            SymbolResultRowRef::Group(_) => None,
        }
    }

    /// Returns where the name of `entry` begins and ends now.
    pub(crate) fn span(&self, entry: &SymbolResultEntry) -> Range<SourcePosition> {
        self.arranged.places.span(entry)
    }

    /// Returns the definition with the number `number`.
    pub(crate) fn definition(&self, number: u32) -> Option<&ReferenceDefinition> {
        self.arranged.definitions.get(number)
    }

    /// Returns the folder of the file at `path` from the folder of the solution on, with the separator behind it, and the name of the file. Outside that folder
    /// it is the whole one (REFHINT-054).
    pub(crate) fn shown_path(&self, path: &str) -> (String, String) {
        let whole = Path::new(path);
        let shown = self.arranged.solution_folder.as_deref().and_then(|folder| whole.strip_prefix(folder).ok()).unwrap_or(whole);
        let text = shown.to_string_lossy();
        let name = shown.file_name().map_or_else(|| text.clone(), |name| name.to_string_lossy()).into_owned();
        (text.strip_suffix(name.as_str()).unwrap_or_default().to_owned(), name)
    }

    /// Returns how many levels of headings the rows have.
    pub(crate) fn depth(&self) -> usize {
        if self.heading_rows.is_empty() {
            return 0;
        }
        self.arranged.arrangement.groups().iter().map(|group| group.level.saturating_add(1)).max().unwrap_or_default()
    }

    /// Returns the row of the heading of the group with the number `number`.
    fn heading_row(&self, number: usize) -> Option<usize> {
        self.heading_rows.get(number).copied().flatten()
    }

    /// Returns the segment that the row `row` is in.
    fn segment_of_row(&self, row: usize) -> Option<&RowsSegment> {
        self.segments.get(self.segments.partition_point(|segment| segment.first_row <= row).checked_sub(1)?)
    }
}

impl ListRows for SymbolResultsRows {
    type Key = SymbolResultKey;

    fn row_count(&self) -> usize {
        self.row_count
    }

    fn key_at(&self, position: usize) -> Option<Self::Key> {
        if position >= self.row_count {
            return None;
        }
        let segment = self.segment_of_row(position)?;
        let below = position.checked_sub(segment.first_row)?;
        let place = match segment.group {
            Some(group) if below == 0 => return self.arranged.group_numbers.get(group).copied().map(SymbolResultKey::Group),
            Some(_) => below.checked_sub(1)?,
            None => below,
        };
        self.arranged.arrangement.order().get(segment.first_place.saturating_add(place)).copied().map(SymbolResultKey::Location)
    }

    fn position(&self, key: Self::Key) -> Option<usize> {
        match key {
            SymbolResultKey::Group(number) => self.heading_row(number),
            SymbolResultKey::Location(index) => {
                let position = self.arranged.arrangement.position(index)?;
                // Of a group and the first one in it, which begin with the same place, the inner one holds it.
                let segment = self.segments.get(self.segments.partition_point(|segment| segment.first_place <= position).checked_sub(1)?)?;
                let place = position.checked_sub(segment.first_place).filter(|place| *place < segment.shown_places)?;
                Some(segment.first_row.saturating_add(usize::from(segment.group.is_some())).saturating_add(place))
            }
        }
    }

    fn widest_row(&self) -> Option<usize> {
        let widest = self.arranged.arrangement.widest()?;
        self.arranged.arrangement.order().get(widest).and_then(|index| self.position(SymbolResultKey::Location(*index)))
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_results_rows.rs"]
mod tests;
