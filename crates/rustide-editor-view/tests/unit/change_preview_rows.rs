//! Unit tests for the tree of the dialog Preview Changes.

use std::sync::atomic::AtomicBool;

use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_text::{EncodingDetection, TextSnapshot, TextVersion};
use rustide_user_interface::{RowExpansion, StatePart};
use serde_json::{Value, json};

use crate::{change_preview::PreviewedFile, change_preview_rows::ChangePreviewRows, quick_action_preview::FileToPreview};

/// The rows that are ticked one after the other, each with the wish.
type Steps = &'static [(usize, Option<bool>)];

/// What is ticked first, `isTicked` of every row then, and the ticks of the places of each file.
type TickCase = (Steps, Vec<Option<Value>>, [&'static [bool]; 2]);

/// Returns the rows for [`files`]: numbers 0 to 5.
fn rows() -> ChangePreviewRows {
    ChangePreviewRows::new(files())
}

/// Returns `isTicked` of every row, which is empty for a row without a check box.
fn ticks(rows: &ChangePreviewRows) -> Vec<Option<Value>> {
    rows.state(StatePart::new(None, None)).iter().map(|row| row.get("isTicked").cloned()).collect()
}

/// Returns two files, of which the first has two changed places and the second one.
fn files() -> Vec<PreviewedFile> {
    let folder = tempfile::tempdir().expect("a folder can be made");
    let file = |name: &str, before: &str, after: &str| {
        let end = Utf16Offset::new(before.len().try_into().unwrap_or_default());
        let edits = vec![DocumentChange { start: Utf16Offset::new(0), end, text: after.to_owned() }];
        let path = folder.path().join(name).to_string_lossy().into_owned();
        let edits = FileEdits { path, version: Some(0), text_hash: None, edits };
        FileToPreview { edits, open_text: Some(TextSnapshot::new(before, TextVersion::new(0))), classifier: None }
    };
    let files = vec![file("Cart.cs", "a\nb\nc\n", "1\nb\n3\n"), file("Shelf.cs", "a\n", "9\n")];
    let files = PreviewedFile::try_new_all(files, EncodingDetection::default(), &AtomicBool::new(false));
    files.expect("the change fits").unwrap_or_default()
}

/// Covers RENAME-020 and RENAME-038: ticking a row ticks what is below it, a row above only some is neither, and without a wish a row is ticked unless it is
/// already as a whole.
#[test]
fn tick_when_rows_have_check_boxes_should_set_everything_below() {
    let yes = || Some(json!(true));
    let no = || Some(json!(false));
    let partly = || Some(Value::Null);
    let cases: [TickCase; 6] = [
        (&[], vec![yes(); 6], [&[true, true], &[true]]),
        (&[(0, None)], vec![no(); 6], [&[false, false], &[false]]),
        (&[(2, None)], vec![partly(), partly(), no(), yes(), yes(), yes()], [&[false, true], &[true]]),
        (&[(2, None), (1, None)], vec![yes(); 6], [&[true, true], &[true]]),
        (&[(1, Some(false)), (1, Some(false))], vec![partly(), no(), no(), no(), yes(), yes()], [&[false, false], &[true]]),
        (&[(0, Some(false)), (5, Some(true))], vec![partly(), no(), no(), no(), yes(), yes()], [&[false, false], &[true]]),
    ];
    for (steps, expected, ticked) in cases {
        // Arrange
        let mut rows = ChangePreviewRows::with_check_boxes(files(), "Cart", "rename");

        // Act
        let are_known = steps.iter().all(|(number, wanted)| rows.tick(*number, *wanted));

        // Assert
        assert!(are_known, "{steps:?}");
        assert_eq!(ticks(&rows), expected, "{steps:?}");
        assert_eq!(rows.ticked().map(|files| files.iter().map(Vec::as_slice).collect::<Vec<_>>()), Some(ticked.to_vec()), "{steps:?}");
    }
}

/// Covers QUICKACT-011 and RENAME-038: a row that is not there cannot be ticked, and none can in a tree without check boxes.
#[test]
fn tick_when_there_is_no_check_box_should_do_nothing() {
    // Arrange
    let (mut without, mut with) = (rows(), ChangePreviewRows::with_check_boxes(files(), "Cart", "rename"));

    // Act
    let are_ticked = [without.tick(0, None), with.tick(6, None)];

    // Assert
    assert_eq!(are_ticked, [false, false]);
    assert_eq!((ticks(&without), without.ticked()), (vec![None; 6], None));
}

/// Returns the texts of the rows that show, each behind two spaces for every step of its depth.
fn texts(rows: &ChangePreviewRows) -> Vec<String> {
    rows.tree_rows(0..rows.shown_count()).iter().map(|row| format!("{}{}", "  ".repeat(row.depth), row.text)).collect()
}

/// Covers QUICKACT-011: the tree has all files below one row, and the places of each below it, unfolded at first.
#[test]
fn new_when_files_change_should_show_all_rows() {
    // Act
    let rows = rows();

    // Assert
    assert_eq!(texts(&rows), ["Changes", "  Cart.cs", "    1", "    3", "  Shelf.cs", "    9"]);
    let expansions: Vec<_> = rows.tree_rows(0..3).iter().map(|row| row.expansion).collect();
    assert_eq!(expansions, [RowExpansion::Expanded, RowExpansion::Expanded, RowExpansion::None]);
}

/// Covers QUICKACT-011: a place leads to itself, a file to its first place and the first row to the first place of all.
#[test]
fn target_of_when_a_row_is_given_should_return_its_place() {
    // Arrange
    let rows = rows();
    let cases = [(0, Some((0, "1"))), (1, Some((0, "1"))), (2, Some((0, "1"))), (3, Some((0, "3"))), (4, Some((1, "9"))), (5, Some((1, "9"))), (6, None)];

    for (number, expected) in cases {
        // Act
        let target = rows.target_of(number);

        // Assert
        assert_eq!(target.map(|(file, place)| (file, place.label.as_str())), expected, "row {number}");
    }
}

/// Covers QUICKACT-011: folding hides what is below a row, the numbers stay, and a place cannot be folded.
#[test]
fn toggle_when_a_row_has_others_below_it_should_fold_and_unfold_them() {
    // Arrange
    let mut rows = rows();

    // Act
    let is_folded = rows.toggle(1);
    let without_cart = texts(&rows);
    let places = [rows.index_of(3), rows.index_of(5), rows.number_at(2)];
    let of_place = rows.toggle(5);
    let of_nothing = rows.toggle(6);
    rows.toggle(0);
    let without_all = texts(&rows);

    // Assert
    assert!(is_folded && !of_place && !of_nothing);
    assert_eq!(without_cart, ["Changes", "  Cart.cs", "  Shelf.cs", "    9"]);
    assert_eq!(places, [None, Some(3), Some(4)]);
    assert_eq!(without_all, ["Changes"]);
    rows.toggle(0);
    rows.toggle(1);
    assert_eq!(rows.shown_count(), 6);
}

/// Covers QUICKACT-011: a row that is selected by its number comes out of what is folded, and nothing else does.
#[test]
fn reveal_when_a_row_is_folded_away_should_unfold_what_hides_it() {
    for (number, expected) in [(3, 5), (1, 3), (5, 4), (0, 1)] {
        // Arrange
        let mut rows = rows();
        for folded in [1, 4, 0] {
            rows.toggle(folded);
        }

        // Act
        rows.reveal(number);

        // Assert
        assert!(rows.index_of(number).is_some(), "row {number}");
        assert_eq!(rows.shown_count(), expected, "row {number}");
    }
}

/// Covers QUICKACT-011: automation reads the rows that show, a part of them when it asks for one, and the lines of a place from 1.
#[test]
fn state_when_a_part_is_read_should_have_its_rows() {
    // Arrange
    let mut rows = rows();
    rows.toggle(1);

    // Act
    let state = rows.state(StatePart::new(Some(2), Some(2)));

    // Assert
    let field = |index: usize, name: &str| state.get(index).and_then(|row| row.get(name)).cloned().unwrap_or(Value::Null);
    assert_eq!(state.len(), 2);
    assert_eq!((field(0, "row"), field(0, "kind"), field(0, "isFolded")), (4.into(), "file".into(), false.into()));
    assert_eq!((field(1, "row"), field(1, "text"), field(1, "firstLine"), field(1, "lastLine")), (5.into(), "9".into(), 1.into(), 1.into()));
}
