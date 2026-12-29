//! Integration tests for [`RememberedBookmarks`] (specs/shell/solution-folder-state.md, SOLSTATE-013; specs/editor/bookmarks.md, BOOKMARK-050, BOOKMARK-051).

use std::{fs, path::PathBuf};

use rustide_workspace::{MOST_BOOKMARK_FOLDERS, MOST_BOOKMARKS, RememberedBookmark, RememberedBookmarks, SourcePosition, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// Returns a bookmark called `name` on `line` of the file at `path`, in no folder.
fn bookmark(path: PathBuf, line: u32, name: &str) -> RememberedBookmark {
    RememberedBookmark { path, place: SourcePosition { line, column: Some(5) }, name: name.to_owned(), is_enabled: true, folder: None }
}

/// Returns the content of a file of remembered bookmarks with `entries`.
fn content(entries: &[Value]) -> Vec<u8> {
    json!({ "kind": "bookmarks", "format": 1, "bookmarks": entries }).to_string().into_bytes()
}

/// Covers BOOKMARK-050 and SOLSTATE-013: what was written is read again, in its order, with the folders, also those without a bookmark.
#[test]
fn read_when_bookmarks_were_written_should_return_them_in_their_order() {
    // Arrange
    let files = SolutionOnDisk::new();
    let inside = files.path("Shop/Cart.cs");
    let first = RememberedBookmark { folder: Some("Later".to_owned()), is_enabled: false, ..bookmark(inside.clone(), 9, "the end") };
    let second = RememberedBookmark { place: SourcePosition { line: 2, column: None }, ..bookmark(inside, 2, "the \u{fc}ber start") };
    let written = RememberedBookmarks { folders: vec!["Later".to_owned(), "Empty".to_owned()], bookmarks: vec![first, second] };

    // Act
    written.write(&files.state_folder()).expect("the folder is writable");
    let read = RememberedBookmarks::read(&files.state_folder());

    // Assert
    assert_eq!(read, Some(written));
}

/// Covers BOOKMARK-050: the path of a file inside the solution's folder is written relative to it, so that a moved solution keeps its bookmarks.
#[test]
fn write_when_the_file_is_inside_the_solution_should_not_name_the_folder() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    let kept = RememberedBookmarks { folders: Vec::new(), bookmarks: vec![bookmark(files.path("Shop/Models/Cart.cs"), 3, "here")] };

    // Act
    kept.write(&folder).expect("the folder is writable");
    let text = fs::read(folder.path().join("bookmarks.json")).expect("the file was written");

    // Assert
    let text = String::from_utf8_lossy(&text).into_owned();
    assert!(text.contains("\"Models/Cart.cs\""), "{text}");
}

/// Covers SOLSTATE-004: without a bookmark and a folder the file goes.
#[test]
fn write_when_there_is_nothing_should_forget_the_earlier_ones() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    let earlier = RememberedBookmarks { folders: vec!["Later".to_owned()], bookmarks: Vec::new() };
    earlier.write(&folder).expect("the folder is writable");

    // Act
    let written = RememberedBookmarks::default().write(&folder);

    // Assert
    assert_eq!((written, RememberedBookmarks::read(&folder)), (Ok(()), None));
}

/// Covers BOOKMARK-051: an entry that makes no sense is left out, and the others stay.
#[test]
fn read_when_entries_make_no_sense_should_leave_out_only_those() {
    // Arrange
    let files = SolutionOnDisk::new();
    let long = "a".repeat(101);
    let hostile = [
        json!(null),
        json!("Cart.cs"),
        json!({}),
        json!({ "folder": "" }),
        json!({ "folder": "one\ntwo" }),
        json!({ "folder": long }),
        json!({ "folder": 5 }),
        json!({ "folder": "Later" }),
        json!({ "folder": "LATER" }),
        json!({ "path": "Cart.cs", "name": "no line" }),
        json!({ "path": "Cart.cs", "line": 0, "name": "line zero" }),
        json!({ "path": "Cart.cs", "line": -1, "name": "below zero" }),
        json!({ "path": "Cart.cs", "line": 5_000_000_000_u64, "name": "too far" }),
        json!({ "path": "Cart.cs", "line": 1 }),
        json!({ "path": "Cart.cs", "line": 1, "name": "one\ntwo" }),
        json!({ "path": "Cart.cs", "line": 1, "name": long }),
        json!({ "path": "../Other/Cart.cs", "line": 1, "name": "outside" }),
        json!({ "path": "Cart.cs\0", "line": 1, "name": "no path" }),
        json!({ "path": "", "line": 1, "name": "nothing" }),
        json!({ "path": "Cart.cs", "line": 4, "name": "good", "column": 0, "inFolder": "Unknown", "isEnabled": "yes" }),
        json!({ "path": "Cart.cs", "line": 4, "name": "a second one on the line" }),
    ];
    files.remember("bookmarks.json", &content(&hostile));

    // Act
    let read = RememberedBookmarks::read(&files.state_folder());

    // Assert
    let good = RememberedBookmark { place: SourcePosition { line: 4, column: None }, ..bookmark(files.path("Shop/Cart.cs"), 4, "good") };
    assert_eq!(read, Some(RememberedBookmarks { folders: vec!["Later".to_owned()], bookmarks: vec![good] }));
}

/// Covers SOLSTATE-005: what is no list of bookmarks counts as not there.
#[test]
fn read_when_the_file_is_no_list_of_bookmarks_should_find_nothing() {
    // Arrange
    let cases = [
        ("empty", Vec::new()),
        ("no text", vec![0xFF, 0xFE]),
        ("another kind", json!({ "kind": "watches", "format": 1, "bookmarks": [] }).to_string().into_bytes()),
        ("a newer format", json!({ "kind": "bookmarks", "format": 2, "bookmarks": [] }).to_string().into_bytes()),
        ("no list", json!({ "kind": "bookmarks", "format": 1, "bookmarks": {} }).to_string().into_bytes()),
        ("very deep", "[".repeat(1_000_000).into_bytes()),
    ];

    for (case, bytes) in cases {
        let files = SolutionOnDisk::new();
        files.remember("bookmarks.json", &bytes);

        // Act
        let read = RememberedBookmarks::read(&files.state_folder());

        // Assert
        assert_eq!(read, None, "case: {case}");
    }
}

/// Covers BOOKMARK-051: there is a limit for bookmarks and one for folders, and the first ones stay.
#[test]
fn read_when_there_are_more_than_there_can_be_should_return_the_first() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folders = (0..MOST_BOOKMARK_FOLDERS.saturating_add(3)).map(|number| json!({ "folder": format!("Folder {number}") }));
    let bookmarks = (1..=MOST_BOOKMARKS.saturating_add(3)).map(|line| json!({ "path": "Cart.cs", "line": line, "name": "here" }));
    files.remember("bookmarks.json", &content(&folders.chain(bookmarks).collect::<Vec<Value>>()));

    // Act
    let read = RememberedBookmarks::read(&files.state_folder()).expect("the file makes sense");

    // Assert
    assert_eq!((read.folders.len(), read.bookmarks.len()), (MOST_BOOKMARK_FOLDERS, MOST_BOOKMARKS));
    assert_eq!(read.bookmarks.first().map(|first| first.place.line), Some(1));
}

/// Covers BOOKMARK-051: what is added goes behind what is there. A line keeps the bookmark that it has, and a folder the way in which it is written.
#[test]
fn append_when_some_are_there_already_should_add_only_the_others() {
    // Arrange
    let path = PathBuf::from("Cart.cs");
    let mut kept = RememberedBookmarks { folders: vec!["Later".to_owned()], bookmarks: vec![bookmark(path.clone(), 3, "first")] };
    let in_later = RememberedBookmark { folder: Some("LATER".to_owned()), ..bookmark(path.clone(), 1, "added") };
    let more = RememberedBookmarks { folders: vec!["LATER".to_owned(), "New".to_owned()], bookmarks: vec![bookmark(path.clone(), 3, "second"), in_later] };

    // Act
    kept.append(more);

    // Assert
    let added = RememberedBookmark { folder: Some("Later".to_owned()), ..bookmark(path.clone(), 1, "added") };
    assert_eq!(kept.folders, ["Later", "New"]);
    assert_eq!(kept.bookmarks, [bookmark(path, 3, "first"), added]);
}

/// Covers SOLSTATE-004: a folder alone is something to keep.
#[test]
fn is_empty_when_there_is_a_folder_should_be_false() {
    // Arrange
    let kept = RememberedBookmarks { folders: vec!["Later".to_owned()], bookmarks: Vec::new() };

    // Act
    let answers = (kept.is_empty(), RememberedBookmarks::default().is_empty());

    // Assert
    assert_eq!(answers, (false, true));
}
