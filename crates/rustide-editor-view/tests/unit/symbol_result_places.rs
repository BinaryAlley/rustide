//! Unit tests for [`SymbolResultPlaces`].

use std::{path::Path, slice, sync::Arc};

use parking_lot::Mutex;
use rustide_language::{DescriptionPart, SymbolLocation};
use rustide_text::{ByteOffset, TextChange, TextSnapshot, TextVersion};
use rustide_workspace::{DocumentEdit, EditLog};

use crate::{symbol_result_files::SymbolResultFile, symbol_result_places::SymbolResultPlaces, symbol_results_rows::SymbolResultEntry};

/// Returns the entry of the name at the beginning of the line `line` of `file`, which follows the edits from the one with the number `first_edit` on.
fn entry(file: &Arc<SymbolResultFile>, line: u32, first_edit: u64) -> SymbolResultEntry {
    let code = vec![DescriptionPart { text: format!("line {line}"), classification: None }];
    let location = SymbolLocation { path: file.path.to_path_buf(), start_line: line, start_column: 1, end_line: line, end_column: 5, code };
    SymbolResultEntry { first_edit: Some(first_edit), ..SymbolResultEntry::new(&location, Arc::clone(file), "Orchard.App".to_owned()) }
}

/// Returns the file number `number`.
fn file(number: usize, path: &str) -> Arc<SymbolResultFile> {
    Arc::new(SymbolResultFile::new(number, Path::new(path)))
}

/// Records in `edits` that a line is written before the first one of `file`.
fn insert_line(edits: &Mutex<EditLog>, file: &SymbolResultFile) {
    let snapshot = |text: &str| TextSnapshot::new(text, TextVersion::default());
    let change = TextChange { start: ByteOffset::new(0), old_end: ByteOffset::new(0), new_end: ByteOffset::new(1) };
    edits.lock().record(&file.path, slice::from_ref(&DocumentEdit::new(&snapshot("one"), &snapshot("\none"), change)));
}

/// Returns the lines of the places from the position `start` on, with their positions.
fn lines_from(places: &SymbolResultPlaces, start: usize) -> Vec<(usize, u32)> {
    places.iter_from(start).map(|(index, entry)| (index, places.span(entry).start.line)).collect()
}

/// Covers FINDREF-004: places that come in several parts keep their positions, and can be read from any of them on.
#[test]
fn iter_from_when_places_came_in_parts_should_return_those_from_the_position_on() {
    // Arrange
    let shown = file(0, "One.cs");
    let mut places = SymbolResultPlaces::default();
    for lines in [vec![1, 2], Vec::new(), vec![3], vec![4, 5]] {
        places.push(lines.into_iter().map(|line| entry(&shown, line, 0)).collect());
    }

    // Act
    let from = [0, 1, 2, 3, 5, 9].map(|start| lines_from(&places, start));

    // Assert
    let all = [(0, 1), (1, 2), (2, 3), (3, 4), (4, 5)];
    assert_eq!(from, [0, 1, 2, 3, 5, 5].map(|first| all.iter().copied().skip(first).collect::<Vec<_>>()));
    assert_eq!(places.count(), 5);
    let single: Vec<Option<u32>> = (0..6).map(|index| places.get(index).map(|found| found.start_line)).collect();
    assert_eq!(single, [Some(1), Some(2), Some(3), Some(4), Some(5), None]);
}

/// Covers FINDREF-016: a place follows the edits of its own file that came after it was found.
#[test]
fn span_when_a_line_is_inserted_should_follow_it_in_that_file_only() {
    // Arrange
    let (edited, other) = (file(0, "One.cs"), file(1, "Two.cs"));
    let edits = Arc::new(Mutex::new(EditLog::default()));
    let mut places = SymbolResultPlaces::following(Arc::clone(&edits));
    places.push(Arc::from([entry(&edited, 3, places.next_edit()), entry(&other, 3, places.next_edit())]));

    // Act
    insert_line(&edits, &edited);
    places.push(Arc::from([entry(&edited, 9, places.next_edit())]));

    // Assert
    assert_eq!(lines_from(&places, 0), [(0, 4), (1, 3), (2, 9)]);
}

/// Covers FINDREF-016: moving the places for good changes nothing of where they are, also for places that came meanwhile and for later edits.
#[test]
fn take_moved_when_more_places_came_should_leave_all_where_they_are() {
    // Arrange
    let edited = file(0, "One.cs");
    let edits = Arc::new(Mutex::new(EditLog::default()));
    let mut places = SymbolResultPlaces::following(Arc::clone(&edits));
    places.push(Arc::from([entry(&edited, 3, places.next_edit())]));
    insert_line(&edits, &edited);
    let end = places.next_edit();
    let moved = places.moved_to(end, &edited, &places.edits());
    places.push(Arc::from([entry(&edited, 9, places.next_edit())]));
    insert_line(&edits, &edited);
    let before = lines_from(&places, 0);

    // Act
    places.take_moved(&moved);

    // Assert
    assert_eq!(before, [(0, 5), (1, 10)]);
    assert_eq!(lines_from(&places, 0), before);
    assert_eq!(places.get(0).map(|place| (place.start_line, place.first_edit)), Some((4, Some(end))));
}
