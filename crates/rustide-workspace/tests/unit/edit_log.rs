//! Unit tests for [`EditLog`].

use std::{ops::Range, path::Path, sync::Arc};

use proptest::prelude::*;
use rustide_platform::is_same_path;
use rustide_text::{ByteOffset, TextChange, TextSnapshot, TextVersion};

use crate::{EditedPlace, SourcePosition, document_edit::DocumentEdit, edit_log::EditLog};

/// Returns the edit that inserts `count` lines before the line `line`, counted from 0.
fn lines_inserted(line: u32, count: u32) -> DocumentEdit {
    DocumentEdit::replacing(start_of(line)..start_of(line), start_of(line + count))
}

/// Returns the start of the line `line`, counted from 0.
fn start_of(line: u32) -> SourcePosition {
    SourcePosition { line: line + 1, column: Some(1) }
}

/// Returns the position after `text`, which a file begins with, as a tool reports it: the column counts UTF-16 units.
fn position_after(text: &str) -> SourcePosition {
    let number = |index: usize| u32::try_from(index + 1).unwrap_or(u32::MAX);
    let line = text.rsplit('\n').next().unwrap_or_default();
    SourcePosition { line: number(text.matches('\n').count()), column: Some(number(line.encode_utf16().count())) }
}

/// Returns the edit that replaces `old` by `new` in a text that has `before` in front of it and `after` behind it.
fn replacement(before: &str, old: &str, new: &str, after: &str) -> DocumentEdit {
    let snapshot = |middle: &str| TextSnapshot::new(&[before, middle, after].concat(), TextVersion::default());
    let change = TextChange {
        start: ByteOffset::new(before.len()),
        old_end: ByteOffset::new(before.len() + old.len()),
        new_end: ByteOffset::new(before.len() + new.len()),
    };
    DocumentEdit::new(&snapshot(old), &snapshot(new), change)
}

#[test]
fn map_when_given_the_number_of_an_edit_should_follow_it_and_later_ones_of_the_document_only() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let mut log = EditLog::default();
    log.record(path, &[lines_inserted(0, 10)]);
    let first_number = log.next_number();
    log.record(path, &[lines_inserted(0, 1), lines_inserted(0, 2)]);
    log.record(Path::new("/shop/Other.cs"), &[lines_inserted(0, 100)]);

    // Act
    let mapped = log.map(path, SourcePosition { line: 5, column: None }, first_number);

    // Assert
    assert_eq!(mapped, SourcePosition { line: 8, column: None });
}

/// Covers RENAME-037: the edits of a document whose file was renamed are known by the new path only, in place of what was known of that.
#[test]
fn follow_rename_when_a_document_has_edits_should_have_them_by_the_new_path() {
    // Arrange
    let [old, new] = ["/shop/Customer.cs", "/shop/Client.cs"].map(Path::new);
    let mut log = EditLog::default();
    log.record(old, &[lines_inserted(0, 2)]);
    log.record(new, &[lines_inserted(0, 100)]);
    let position = SourcePosition { line: 5, column: None };

    // Act
    log.follow_rename(old, new);
    let mapped = [old, new].map(|path| log.map(path, position, 0).line);
    log.follow_rename(new, new);

    // Assert
    assert_eq!((mapped, log.map(new, position, 0).line), ([5, 7], 7));
}

/// Covers FILEOP-080: the edits of every document below a renamed folder are known by the new paths.
#[test]
fn follow_rename_when_a_folder_is_renamed_should_have_the_edits_below_it_by_the_new_paths() {
    // Arrange
    let [old, new] = ["/shop/data/deep/Customer.cs", "/shop/kept/deep/Customer.cs"].map(Path::new);
    let mut log = EditLog::default();
    log.record(old, &[lines_inserted(0, 2)]);
    let position = SourcePosition { line: 5, column: None };

    // Act
    log.follow_rename(Path::new("/shop/data"), Path::new("/shop/kept"));

    // Assert
    assert_eq!([old, new].map(|path| log.map(path, position, 0).line), [5, 7]);
}

#[test]
fn map_when_the_replaced_text_ends_before_it_starts_should_leave_the_position() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let position = SourcePosition { line: 5, column: Some(0) };
    let mut log = EditLog::default();
    let backwards = Range { start: start_of(9), end: start_of(1) };
    log.record(path, &[DocumentEdit::replacing(backwards, start_of(3))]);

    // Act
    let mapped = log.map(path, position, 0);

    // Assert
    assert_eq!(mapped, position);
}

#[test]
fn forget_when_called_should_drop_the_edits_of_that_document() {
    // Arrange
    let [path, other] = ["/shop/Customer.cs", "/shop/Other.cs"].map(Path::new);
    let mut log = EditLog::default();
    log.record(path, &[lines_inserted(0, 1)]);
    log.record(other, &[lines_inserted(0, 1)]);

    // Act
    log.forget(path);

    // Assert
    let lines = [path, other].map(|known| log.map(known, SourcePosition { line: 5, column: None }, 0).line);
    assert_eq!(lines, [5, 6]);
}

#[test]
fn forget_before_when_called_should_drop_earlier_edits_only() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let mut log = EditLog::default();
    log.record(path, &[lines_inserted(0, 10)]);
    let first_number = log.next_number();
    log.record(path, &[lines_inserted(0, 1)]);

    // Act
    log.forget_before(first_number);

    // Assert
    assert_eq!(log.map(path, SourcePosition { line: 5, column: None }, 0).line, 6);
}

#[test]
fn keep_from_when_called_should_forget_the_edits_of_each_document_before_its_own_number() {
    // Arrange
    let [path, other, unknown] = ["/shop/Customer.cs", "/shop/Other.cs", "/shop/Unknown.cs"].map(Path::new);
    let mut log = EditLog::default();
    log.record(path, &[lines_inserted(0, 10)]);
    log.record(other, &[lines_inserted(0, 100)]);
    log.record(unknown, &[lines_inserted(0, 100)]);
    let first_number = log.next_number();
    log.record(path, &[lines_inserted(0, 1)]);

    // Act
    log.keep_from(|known| if known == path { Some(first_number) } else { (known == other).then_some(0) });

    // Assert
    let lines = [path, other, unknown].map(|known| log.map(known, SourcePosition { line: 5, column: None }, 0).line);
    assert_eq!(lines, [6, 105, 5]);
    assert!(log.next_number() > first_number, "a number is not given twice");
}

#[test]
fn map_when_the_line_has_letters_beyond_ascii_should_count_columns_in_utf16_units() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    // The code is `Total`, in line 2 at column 6: one unit for the first letter, one for the second, two for the third, one for the space.
    let code = position_after("first\nä漢🦀 ");
    let cases = [
        ("a letter of two bytes before it", replacement("first\n", "", "ö", "ä漢🦀 Total"), (2, 7)),
        ("a letter of two units before it", replacement("first\nä", "", "🦀", "漢🦀 Total"), (2, 8)),
        ("plain letters between the others and it", replacement("first\nä漢🦀", "", "ab", " Total"), (2, 8)),
        ("a letter of two units deleted", replacement("first\nä漢", "🦀", "", " Total"), (2, 4)),
        ("a letter replaced by one with other numbers of bytes and units", replacement("first\nä", "漢", "🦀", "🦀 Total"), (2, 7)),
        ("the line split between the letters and the code", replacement("first\nä漢🦀", "", "\n", " Total"), (3, 2)),
        ("the line joined to the one above", replacement("first", "\n", "", "ä漢🦀 Total"), (1, 11)),
        ("a line above replaced by letters beyond ASCII", replacement("", "first\nä", "漢漢", "漢🦀 Total"), (1, 7)),
        ("letters behind it", replacement("first\nä漢🦀 Total", "", "漢漢", ""), (2, 6)),
        ("letters inside the code", replacement("first\nä漢🦀 T", "o", "ö", "tal"), (2, 6)),
    ];

    for (case, edit, (line, column)) in cases {
        let mut log = EditLog::default();
        log.record(path, &[edit]);

        // Act
        let mapped = log.map(path, code, 0);

        // Assert
        assert_eq!(mapped, SourcePosition { line, column: Some(column) }, "case: {case}");
    }
}

proptest! {
    #[test]
    fn map_when_anything_before_the_code_is_replaced_should_return_where_the_code_is_then(
        [before, old, new, between, code] in ["[aä漢🦀\n]{0,8}", "[aä漢🦀\n]{0,8}", "[aä漢🦀\n]{0,8}", "[aä漢🦀\n]{0,8}", "[aä漢🦀\n]{0,8}"],
    ) {
        // Arrange
        let path = Path::new("/shop/Customer.cs");
        let mut log = EditLog::default();
        log.record(path, &[replacement(&before, &old, &new, &format!("{between}{code}"))]);

        // Act
        let mapped = log.map(path, position_after(&[before.as_str(), &old, &between].concat()), 0);

        // Assert
        prop_assert_eq!(mapped, position_after(&[before.as_str(), &new, &between].concat()));
    }
}

/// Covers FINDFILES-039: what was saved is in the file, so closing the document takes back only what came after, for a place from any time before.
#[test]
fn take_back_unsaved_when_the_document_was_saved_should_lead_to_the_place_in_the_file() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    // How many of the four edits the last save left out, if there was one, and how far the edits that stay move the place.
    for (unsaved_count, saved_count) in [(None, 0), (Some(4), 0), (Some(1), 3), (Some(0), 4), (Some(9), 0)] {
        let mut log = EditLog::default();
        log.record(Path::new("/shop/Other.cs"), &[lines_inserted(0, 1)]);
        let first_number = log.next_number();
        log.record(path, &[lines_inserted(0, 1), lines_inserted(0, 1), lines_inserted(0, 1), lines_inserted(0, 1)]);
        if let Some(count) = unsaved_count {
            log.mark_saved(path, count);
        }

        // Act
        log.take_back_unsaved(path);

        // Assert
        for edit_count in 0..=4 {
            // The place moves with each edit, so in each of the texts it is in another line.
            let place = SourcePosition { line: 5 + edit_count, column: None };
            let mapped = log.map(path, place, first_number + u64::from(edit_count));
            assert_eq!(mapped.line, 5 + saved_count, "{unsaved_count:?} edits were not saved, and the place is from after {edit_count}");
        }
        assert_eq!(log.map(path, SourcePosition { line: 5, column: None }, log.next_number()).line, 5, "a place from after that stays");
    }
}

/// Covers FINDFILES-039: a place in text that was deleted is found again once the deletion is gone.
#[test]
fn take_back_unsaved_when_the_text_of_a_place_was_deleted_should_bring_the_place_back() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let start_of = |line| SourcePosition { line, column: Some(1) };
    let deletion = DocumentEdit::replacing(start_of(2)..start_of(9), start_of(2));
    let mut log = EditLog::default();
    log.record(path, &[deletion]);
    let place = SourcePosition { line: 5, column: Some(7) };
    let while_deleted = log.map(path, place, 0);

    // Act
    log.take_back_unsaved(path);

    // Assert
    assert_eq!(while_deleted, start_of(2));
    assert_eq!(log.map(path, place, 0), place);
}

/// Nothing is kept that cannot be asked for any more, and nothing is forgotten that closing a document can still take back.
#[test]
fn forget_saved_when_called_should_keep_the_edits_that_are_not_saved() {
    // Arrange
    let [path, other] = ["/shop/Customer.cs", "/shop/Other.cs"].map(Path::new);
    let log_with_saved = || {
        let mut log = EditLog::default();
        for known in [path, other] {
            log.record(known, &[lines_inserted(0, 1), lines_inserted(0, 1), lines_inserted(0, 1)]);
            log.mark_saved(known, 1);
        }
        log
    };
    let counts = |log: &EditLog| [path, other].map(|known| log.steps(known, 0..log.next_number()).count());
    let [mut everywhere, mut in_one, mut up_to_one] = [log_with_saved(), log_with_saved(), log_with_saved()];

    // Act
    everywhere.forget_saved();
    in_one.forget_saved_in(path, in_one.next_number());
    up_to_one.forget_saved_in(path, 1);

    // Assert
    assert_eq!([counts(&everywhere), counts(&in_one), counts(&up_to_one)], [[1, 1], [1, 3], [2, 3]]);
    assert_eq!((in_one.first_unsaved(path), in_one.first_unsaved(Path::new("/shop/Unknown.cs"))), (2, 0));
}

/// Covers ERRORLIST-033: an edit of several places is one edit when the document is saved, as it is one step to undo.
#[test]
fn mark_saved_when_the_last_edit_has_several_places_should_count_it_as_one() {
    // Arrange
    let path = Path::new("/shop/Customer.cs");
    let place = |line: u32, new_line: u32| EditedPlace { replaced: start_of(line)..start_of(line), new: start_of(new_line)..start_of(new_line + 1) };
    let several: DocumentEdit = [place(0, 0), place(2, 3), place(9, 11)].into_iter().collect();
    let mut log = EditLog::default();
    log.record(path, &[lines_inserted(0, 1), several]);
    let edited = log.map(path, start_of(4), 0);

    // Act
    log.mark_saved(path, 1);
    log.take_back_unsaved(path);

    // Assert
    assert_eq!((edited, log.map(path, start_of(4), 0)), (start_of(7), start_of(5)));
}

/// Covers TASKLIST-024: a clone shares the edits of a document until one of the two changes them, so that taking note of an edit while a clone is in use
/// copies only those of its document, and nothing is copied when every edit is kept. The clone stays as it was.
#[test]
fn clone_when_one_document_is_edited_afterwards_should_go_on_sharing_the_others() {
    // Arrange
    let (edited, other) = (Path::new("/shop/Customer.cs"), Path::new("/shop/Other.cs"));
    let mut log = EditLog::default();
    log.record(edited, &[lines_inserted(0, 10)]);
    log.record(other, &[lines_inserted(0, 100)]);
    let before = log.clone();

    // Act
    log.record(edited, &[lines_inserted(0, 1)]);
    log.keep_from(|_| Some(0));
    log.forget_before(0);

    // Assert
    let is_shared = |path: &Path| log.documents.get(path).zip(before.documents.get(path)).map(|(one, another)| Arc::ptr_eq(one, another));
    assert_eq!([edited, other].map(is_shared), [Some(false), Some(true)]);
    let lines = [&before, &log].map(|of| of.map(edited, start_of(0), 0).line);
    assert_eq!(lines, [11, 12]);
}

/// Covers FINDREF-016, ERRORLIST-033 and OUTPUT-052: a project can write the path of a file with other capitals than the open document has. Where both mean the
/// same file, a place follows the edits, and everything else that happened to the document counts for it too.
#[test]
fn map_when_the_path_is_written_with_other_capitals_should_follow_the_edits_of_the_same_file() {
    // Arrange
    let (opened, written) = (Path::new("/Shop/Customer.cs"), Path::new("/shop/CUSTOMER.cs"));
    let place = SourcePosition { line: 5, column: None };
    let is_same = is_same_path(opened, written);
    let line_of = |log: &EditLog| log.map(written, place, 0).line;
    let mut log = EditLog::default();

    // Act
    log.record(opened, &[lines_inserted(0, 1)]);
    log.mark_saved(written, 0);
    log.record(opened, &[lines_inserted(0, 10)]);
    let edited = line_of(&log);
    let first_unsaved = log.first_unsaved(written);
    let mut discarded = log.clone();
    discarded.take_back_unsaved(written);
    let mut forgotten = log.clone();
    forgotten.forget(written);

    // Assert
    assert_eq!((edited, first_unsaved), if is_same { (16, 1) } else { (5, 0) });
    assert_eq!(line_of(&discarded), if is_same { 6 } else { 5 });
    assert_eq!(forgotten.map(opened, place, 0).line, if is_same { 5 } else { 16 });
}
