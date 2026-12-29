//! Unit tests for [`BookmarkList`] (specs/editor/bookmarks.md).

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use rustide_workspace::{DocumentEdit, RememberedBookmark, RememberedBookmarks, SourcePosition};

use super::{BookmarkList, BookmarkMovement};
use crate::bookmark::{Bookmark, BookmarkId};

/// The file of the tests.
const FILE: &str = "Cart.cs";

/// Returns the position in `column` of `line`.
const fn at(line: u32, column: u32) -> SourcePosition {
    SourcePosition { line, column: Some(column) }
}

/// Returns a bookmark called `name` at `place` in the file at `path`.
fn bookmark(path: &str, place: SourcePosition, name: &str) -> Bookmark {
    Bookmark { path: Path::new(path).into(), place, name: name.into(), is_enabled: true, folder: None }
}

/// Returns a list with a bookmark in column 5 of each of `lines`, in this order, and their identifiers.
fn list_with(lines: &[u32]) -> (BookmarkList, Vec<BookmarkId>) {
    let mut list = BookmarkList::default();
    let ids = lines.iter().map(|line| list.add(bookmark(FILE, at(*line, 5), &line.to_string())).expect("the line is free")).collect();
    (list, ids)
}

/// Returns the lines of the bookmarks of `list` in the file, from top to bottom.
fn lines(list: &BookmarkList) -> Vec<u32> {
    list.in_file(Path::new(FILE)).map(|(_, bookmark)| bookmark.place.line).collect()
}

/// Returns the names of the bookmarks of `list` in the order of the window.
fn names(list: &BookmarkList) -> Vec<String> {
    list.in_order().into_iter().map(|(_, bookmark)| bookmark.name.to_string()).collect()
}

/// Covers BOOKMARK-011: a bookmark moves with the text above it, stays with what stands in its line, and goes with the whole line.
#[test]
fn follow_edits_when_text_changes_should_keep_the_bookmark_with_its_line() {
    // Arrange
    let cases = [
        ("a line above is typed", DocumentEdit::replacing(at(1, 1)..at(1, 1), at(2, 1)), vec![6]),
        ("a line below is typed", DocumentEdit::replacing(at(6, 1)..at(6, 1), at(7, 1)), vec![5]),
        ("Enter before the text of the line", DocumentEdit::replacing(at(5, 5)..at(5, 5), at(6, 5)), vec![6]),
        ("Enter at the start of the line", DocumentEdit::replacing(at(5, 1)..at(5, 1), at(6, 1)), vec![6]),
        ("Enter at the end of the line", DocumentEdit::replacing(at(5, 9)..at(5, 9), at(6, 1)), vec![5]),
        ("the text of the line goes", DocumentEdit::replacing(at(5, 1)..at(5, 9), at(5, 1)), vec![5]),
        ("the line is joined with the one above", DocumentEdit::replacing(at(4, 9)..at(5, 5), at(4, 10)), vec![4]),
        ("the whole line goes", DocumentEdit::replacing(at(5, 1)..at(6, 1), at(5, 1)), vec![]),
        ("the last line goes with the break before it", DocumentEdit::replacing(at(4, 9)..at(5, 9), at(4, 9)), vec![]),
        ("three lines around it go", DocumentEdit::replacing(at(4, 1)..at(7, 1), at(4, 1)), vec![]),
        ("the file is read again with as many lines", DocumentEdit::replacing(at(1, 1)..at(9, 1), at(9, 1)), vec![5]),
        ("the file is read again with fewer lines", DocumentEdit::replacing(at(1, 1)..at(9, 1), at(3, 1)), vec![3]),
    ];

    for (case, edit, expected) in cases {
        let (mut list, _) = list_with(&[5]);

        // Act
        let movement = list.follow_edits(Path::new(FILE), &[edit]);

        // Assert
        assert_eq!(lines(&list), expected, "case: {case}");
        assert_eq!(movement == BookmarkMovement::Nothing, expected == [5], "case: {case}");
    }
}

/// Covers BOOKMARK-011: a bookmark on an empty line stays with the start of the line, whatever is typed there.
#[test]
fn follow_edits_when_the_line_is_empty_should_stay_with_its_start() {
    // Arrange
    let mut list = BookmarkList::default();
    list.add(bookmark(FILE, SourcePosition { line: 5, column: None }, "empty"));
    let typed = [DocumentEdit::replacing(at(5, 1)..at(5, 1), at(5, 4)), DocumentEdit::replacing(at(5, 4)..at(5, 4), at(6, 1))];

    // Act
    list.follow_edits(Path::new(FILE), &typed);

    // Assert
    assert_eq!(lines(&list), [5]);
}

/// Covers BOOKMARK-011: two bookmarks that come together on a line become one, the upper one.
#[test]
fn follow_edits_when_two_lines_are_joined_should_keep_the_upper_bookmark() {
    // Arrange
    let (mut list, ids) = list_with(&[5, 4]);

    // Act
    let movement = list.follow_edits(Path::new(FILE), &[DocumentEdit::replacing(at(4, 9)..at(5, 5), at(4, 10))]);

    // Assert
    assert_eq!((movement, lines(&list)), (BookmarkMovement::Moved, vec![4]));
    assert_eq!(list.on_line(Path::new(FILE), 4), ids.last().copied());
}

/// Covers BOOKMARK-052: an edit of a document leaves the bookmarks of others alone.
#[test]
fn follow_edits_when_another_file_is_edited_should_change_nothing() {
    // Arrange
    let (mut list, _) = list_with(&[5]);

    // Act
    let movement = list.follow_edits(Path::new("Order.cs"), &[DocumentEdit::replacing(at(1, 1)..at(9, 1), at(1, 1))]);

    // Assert
    assert_eq!((movement, lines(&list)), (BookmarkMovement::Nothing, vec![5]));
}

/// Covers BOOKMARK-001 and BOOKMARK-042: a line has one bookmark, those of a file are found by line, and the window has them in the order they were set in.
#[test]
fn add_when_lines_are_given_should_take_each_once_and_keep_the_order() {
    // Arrange
    let (mut list, _) = list_with(&[7, 2, 5]);

    // Act
    let second = list.add(bookmark(FILE, at(5, 1), "second"));

    // Assert
    assert_eq!(second, None);
    assert_eq!(lines(&list), [2, 5, 7]);
    assert_eq!(names(&list), ["7", "2", "5"]);
}

/// Covers BOOKMARK-002: a new bookmark has one more than the highest number, of those only that whoever sets it may know of.
#[test]
fn new_name_when_some_have_numbers_should_count_on_from_the_highest() {
    // Arrange
    let mut list = BookmarkList::default();
    let empty = list.new_name(|_| true);
    for (line, name) in [(1, "Bookmark2"), (2, "Bookmark 9"), (3, "Bookmark x"), (4, "Bookmark4294967295")] {
        list.add(bookmark(FILE, at(line, 1), name));
    }

    // Act
    let without_the_highest = list.new_name(|known| known.place.line < 4);
    let known_in_part = list.new_name(|known| known.place.line == 1);

    // Assert
    assert_eq!((&*empty, &*without_the_highest, &*known_in_part), ("Bookmark1", "Bookmark10", "Bookmark3"));
}

/// Covers BOOKMARK-044: folders are numbered, and no two are called the same, whatever the capitals.
#[test]
fn add_folder_when_the_name_is_taken_or_unusable_should_refuse_it() {
    // Arrange
    let mut list = BookmarkList::default();
    let first = list.add_folder(None).expect("there is room");
    let later = list.add_folder(Some(" Later ")).expect("the name is free");
    let long = "a".repeat(101);

    // Act
    let refused = ["later", "folder1", "", "one\ntwo", &long].map(|name| list.add_folder(Some(name)).is_err());
    let renamed = (list.rename_folder(first, "LATER").is_err(), list.rename_folder(later, "LATER"));

    // Assert
    assert_eq!(refused, [true; 5]);
    assert_eq!(renamed, (true, Ok(())));
    assert_eq!(list.folders().iter().map(|folder| &*folder.name).collect::<Vec<_>>(), ["Folder1", "LATER"]);
}

/// Covers BOOKMARK-045: bookmarks are put behind another one, also when that one goes with them, or first.
#[test]
fn place_when_bookmarks_are_moved_should_put_them_behind_the_one_that_is_named() {
    // Arrange
    let cases = [
        ("behind the last", vec![0], Some(3), ["2", "3", "4", "1"]),
        ("first", vec![2, 3], None, ["3", "4", "1", "2"]),
        ("behind one that moves too", vec![0, 1], Some(1), ["1", "2", "3", "4"]),
    ];

    for (case, moved, after, expected) in cases {
        let (mut list, ids) = list_with(&[1, 2, 3, 4]);
        let id_at = |index: usize| ids.get(index).copied();

        // Act
        list.place(&moved.into_iter().filter_map(id_at).collect::<HashSet<_>>(), None, after.and_then(id_at));

        // Assert
        assert_eq!(names(&list), expected, "case: {case}");
    }
}

/// Covers BOOKMARK-042 and BOOKMARK-044: those in folders stand behind the others, and go with their folder, but no others.
#[test]
fn remove_folders_when_they_have_bookmarks_should_remove_those_too() {
    // Arrange
    let (mut list, ids) = list_with(&[1, 2, 3]);
    let [folder, other] = [(); 2].map(|()| list.add_folder(None).expect("there is room"));
    list.place(&ids.iter().take(1).copied().collect(), Some(folder), None);
    list.place(&ids.iter().skip(1).take(1).copied().collect(), Some(other), None);
    let inside = names(&list);

    // Act
    list.remove_folders(&HashSet::from([folder]));

    // Assert
    assert_eq!(inside, ["3", "1", "2"]);
    assert_eq!((names(&list), lines(&list)), (vec!["3".to_owned(), "2".to_owned()], vec![2, 3]));
    assert_eq!(list.folders().iter().map(|kept| kept.id).collect::<Vec<_>>(), [other]);
}

/// Covers BOOKMARK-045: a folder is put before another one, behind all, or stays before itself.
#[test]
fn place_folder_when_it_is_moved_should_stand_before_the_one_that_is_named() {
    // Arrange
    let cases = [(2, Some(0), ["3", "1", "2"]), (0, None, ["2", "3", "1"]), (0, Some(2), ["2", "1", "3"]), (1, Some(1), ["1", "2", "3"])];

    for (moved, before, expected) in cases {
        let mut list = BookmarkList::default();
        let ids = ["1", "2", "3"].map(|name| list.add_folder(Some(name)).expect("the name is free"));
        let id_at = |index: usize| ids.get(index).copied();

        // Act
        list.place_folder(id_at(moved).expect("there are three"), before.and_then(id_at));

        // Assert
        assert_eq!(list.folders().iter().map(|folder| &*folder.name).collect::<Vec<_>>(), expected, "{moved} before {before:?}");
    }
}

/// Covers BOOKMARK-012: the bookmarks of a renamed folder's files go along, and those of a file with another name that begins the same do not.
#[test]
fn rename_when_a_folder_is_renamed_should_move_the_bookmarks_inside() {
    // Arrange
    let mut list = BookmarkList::default();
    for path in ["Shop/Cart.cs", "Shop/Models/Order.cs", "Shopping/Cart.cs"] {
        list.add(bookmark(path, at(3, 1), path));
    }

    // Act
    let has_moved = (list.rename(Path::new("Shop"), Path::new("Store")), list.rename(Path::new("Nothing"), Path::new("Store")));

    // Assert
    assert_eq!(has_moved, (true, false));
    let mut paths: Vec<PathBuf> = list.files().map(Path::to_path_buf).collect();
    paths.sort();
    assert_eq!(paths, ["Shopping/Cart.cs", "Store/Cart.cs", "Store/Models/Order.cs"].map(PathBuf::from));
    assert!(list.on_line(Path::new("Store/Models/Order.cs"), 3).is_some());
}

/// Covers BOOKMARK-051: what the solution kept stands before what was set while it was read, and a line keeps the new one.
#[test]
fn add_remembered_when_some_were_set_meanwhile_should_put_the_kept_ones_first() {
    // Arrange
    let (mut list, _) = list_with(&[9, 1]);
    list.add_folder(Some("New")).expect("the name is free");
    let kept = |line: u32, name: &str, folder: Option<&str>| RememberedBookmark {
        path: PathBuf::from(FILE),
        place: at(line, 1),
        name: name.to_owned(),
        is_enabled: true,
        folder: folder.map(str::to_owned),
    };
    let remembered = RememberedBookmarks {
        folders: vec!["Old".to_owned(), "new".to_owned()],
        bookmarks: vec![kept(3, "kept", None), kept(9, "lost", None), kept(4, "in new", Some("new"))],
    };

    // Act
    list.add_remembered(remembered);

    // Assert
    assert_eq!(names(&list), ["kept", "9", "1", "in new"]);
    assert_eq!(list.folders().iter().map(|folder| &*folder.name).collect::<Vec<_>>(), ["Old", "New"]);
}

/// Covers BOOKMARK-051: a cleared list gives nobody the identifier of a bookmark that is gone.
#[test]
fn clear_when_bookmarks_follow_should_not_use_an_identifier_again() {
    // Arrange
    let (mut list, ids) = list_with(&[1, 2]);

    // Act
    list.clear();
    let next = list.add(bookmark(FILE, at(1, 1), "next"));

    // Assert
    assert!(next.is_some_and(|id| !ids.contains(&id)));
}
