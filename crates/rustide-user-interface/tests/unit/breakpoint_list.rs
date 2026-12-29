//! Unit tests for [`BreakpointList`].

use std::{
    collections::HashSet,
    ops::Range,
    path::{Path, PathBuf},
    slice,
};

use rustide_workspace::{Breakpoint, BreakpointId, DocumentEdit, SourcePosition};

use super::{BreakpointList, BreakpointMovement};
use crate::ListedBreakpoint;

/// Returns the place before the character `column` of `line`.
const fn place(line: u32, column: u32) -> SourcePosition {
    SourcePosition { line, column: Some(column) }
}

/// Returns the edit that puts `new_end` in the place of what ended at `old_end`, both from `start` on.
fn edit(start: SourcePosition, old_end: SourcePosition, new_end: SourcePosition) -> DocumentEdit {
    DocumentEdit::replacing(start..old_end, new_end)
}

/// Returns a statement on `line`.
const fn statement(line: u32) -> Range<SourcePosition> {
    place(line, 9)..place(line, 20)
}

/// Returns the path of the file `name`.
fn path(name: &str) -> PathBuf {
    Path::new(if cfg!(windows) { r"C:\shop" } else { "/shop" }).join(name)
}

/// Returns the list of a breakpoint on each line of `lines` in the file of that name, numbered from one in that order.
fn list(lines: &[(&str, u32)]) -> BreakpointList {
    let listed =
        |(id, (name, line)): (u64, &(&str, u32))| ListedBreakpoint { id: BreakpointId::new(id), breakpoint: Breakpoint::new(path(name), statement(*line)) };
    BreakpointList::new((1..).zip(lines).map(listed).collect())
}

/// Returns the number and the line of each of `listed`.
fn numbers<'listed>(listed: impl IntoIterator<Item = &'listed ListedBreakpoint>) -> Vec<(BreakpointId, u32)> {
    listed.into_iter().map(|one| (one.id, one.breakpoint.line())).collect()
}

/// Returns `pairs` of a number and a line with the number as an identifier.
fn expected(pairs: &[(u64, u32)]) -> Vec<(BreakpointId, u32)> {
    pairs.iter().map(|(id, line)| (BreakpointId::new(*id), *line)).collect()
}

/// Covers BREAKPOINT-070: the list is by file and place whatever the order of what it is made of and of what is added, and finds a file and an identifier.
#[test]
fn add_when_breakpoints_come_in_any_order_should_keep_the_list_in_order() {
    // Arrange
    let mut breakpoints = list(&[("Till.cs", 9), ("Cart.cs", 7), ("Till.cs", 3)]);

    // Act
    breakpoints.add(vec![ListedBreakpoint { id: BreakpointId::new(4), breakpoint: Breakpoint::new(path("Cart.cs"), statement(5)) }]);

    // Assert
    assert_eq!(numbers(breakpoints.all()), expected(&[(4, 5), (2, 7), (3, 3), (1, 9)]));
    assert_eq!(breakpoints.files().collect::<Vec<_>>(), [path("Cart.cs"), path("Till.cs")]);
    assert_eq!(numbers(breakpoints.in_file(&path("Till.cs"))), expected(&[(3, 3), (1, 9)]));
    assert_eq!(numbers(breakpoints.in_file(&path("Bill.cs"))), []);
    assert_eq!(numbers(breakpoints.get(BreakpointId::new(1))), expected(&[(1, 9)]));
    assert_eq!(breakpoints.get(BreakpointId::new(5)), None);
    assert!(!breakpoints.is_empty() && BreakpointList::default().is_empty());
}

/// Covers BREAKPOINT-004: a file has its breakpoints however its path is written, where the system does not tell the ways apart.
#[test]
fn in_file_when_the_path_is_written_otherwise_should_find_the_breakpoints() {
    // Arrange
    let breakpoints = list(&[("Cart.cs", 7), ("Till.cs", 3)]);

    // Act
    let found = numbers(breakpoints.in_file(&path("CART.cs")));

    // Assert
    assert_eq!(found, if cfg!(any(windows, target_os = "macos")) { expected(&[(1, 7)]) } else { Vec::new() });
}

/// Covers BREAKPOINT-018: an edit moves the breakpoints of its file alone, and says whether one has moved or is gone.
#[test]
fn follow_edits_when_a_document_changes_should_move_those_of_its_file_alone() {
    let new_line = edit(place(1, 1), place(1, 1), place(2, 1));
    let below = edit(place(30, 1), place(30, 1), place(31, 1));
    let removed_line = edit(place(5, 1), place(6, 1), place(5, 1));
    let cases = [
        ("above", "Cart.cs", new_line.clone(), BreakpointMovement::Moved, vec![(1, 6), (2, 8), (3, 5)]),
        ("below", "Cart.cs", below, BreakpointMovement::Nothing, vec![(1, 5), (2, 7), (3, 5)]),
        ("over one", "Cart.cs", removed_line, BreakpointMovement::SomeGone, vec![(2, 6), (3, 5)]),
        ("another file", "Bill.cs", new_line, BreakpointMovement::Nothing, vec![(1, 5), (2, 7), (3, 5)]),
    ];
    for (case, name, change, movement, lines) in cases {
        // Arrange
        let mut breakpoints = list(&[("Cart.cs", 5), ("Cart.cs", 7), ("Till.cs", 5)]);

        // Act
        let told = breakpoints.follow_edits(&path(name), slice::from_ref(&change));

        // Assert
        assert_eq!((told, numbers(breakpoints.all())), (movement, expected(&lines)), "{case}");
        let is_found = |id: BreakpointId, line: u32| breakpoints.get(id).is_some_and(|listed| listed.breakpoint.line() == line);
        assert!(expected(&lines).into_iter().all(|(id, line)| is_found(id, line)), "{case}");
    }
}

/// Covers BREAKPOINT-018: two breakpoints that an edit brings together at one place become one.
#[test]
fn follow_edits_when_two_come_together_should_keep_the_first() {
    // Arrange
    let at = |id, name, statement| ListedBreakpoint { id: BreakpointId::new(id), breakpoint: Breakpoint::new(path(name), statement) };
    let inside = place(6, 3)..place(6, 8);
    let mut breakpoints = BreakpointList::new(vec![at(1, "Cart.cs", place(5, 9)..place(7, 20)), at(2, "Cart.cs", inside), at(3, "Till.cs", statement(5))]);
    let joined = [edit(place(5, 9), place(6, 3), place(5, 9))];

    // Act
    let told = breakpoints.follow_edits(&path("Cart.cs"), &joined);

    // Assert
    assert_eq!(told, BreakpointMovement::SomeGone);
    assert_eq!(numbers(breakpoints.all()), expected(&[(1, 5), (3, 5)]));
}

/// Covers BREAKPOINT-018 and GITCHANGES-066: what is removed is gone from the list and from its file, and a renamed file keeps its breakpoints in their new
/// place in the order.
#[test]
fn remove_and_rename_when_called_should_say_whether_anything_changed() {
    // Arrange
    let mut breakpoints = list(&[("Cart.cs", 5), ("Cart.cs", 7), ("Till.cs", 5)]);
    let first = HashSet::from([BreakpointId::new(1)]);

    // Act
    let is_removed = [breakpoints.remove(&first), breakpoints.remove(&first)];
    let is_renamed = [breakpoints.rename(&path("Cart.cs"), &path("Zoo.cs")), breakpoints.rename(&path("Cart.cs"), &path("Zoo.cs"))];

    // Assert
    assert_eq!((is_removed, is_renamed), ([true, false], [true, false]));
    assert_eq!(numbers(breakpoints.all()), expected(&[(3, 5), (2, 7)]));
    assert_eq!(numbers(breakpoints.in_file(&path("Zoo.cs"))), expected(&[(2, 7)]));
    assert_eq!(numbers(breakpoints.in_file(&path("Cart.cs"))), []);
}

/// Covers FILEOP-078 and FILEOP-080: the breakpoints of every file below a renamed folder go along, and those beside it stay.
#[test]
fn rename_when_a_folder_is_renamed_should_take_the_breakpoints_below_it_along() {
    // Arrange
    let mut breakpoints = list(&[("data/Cart.cs", 5), ("data/deep/Till.cs", 7), ("database.cs", 9)]);

    // Act
    let is_renamed = breakpoints.rename(&path("data"), &path("kept"));

    // Assert
    assert!(is_renamed);
    assert_eq!(numbers(breakpoints.in_file(&path("kept/Cart.cs"))), expected(&[(1, 5)]));
    assert_eq!(numbers(breakpoints.in_file(&path("kept/deep/Till.cs"))), expected(&[(2, 7)]));
    assert_eq!(numbers(breakpoints.in_file(&path("database.cs"))), expected(&[(3, 9)]));
    assert_eq!(numbers(breakpoints.in_file(&path("data/Cart.cs"))), []);
}
