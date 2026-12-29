//! Integration tests for [`RememberedWatches`] (specs/shell/solution-folder-state.md, SOLSTATE-011; specs/debugger/variables.md, VARIABLES-119).

use rustide_workspace::{LONGEST_WATCH, MOST_WATCHES, RememberedWatches, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// Returns lists whose windows have `first` and `third` as their expressions, the others none.
fn lists(first: &[&str], third: &[&str]) -> RememberedWatches {
    let owned = |expressions: &[&str]| expressions.iter().map(|expression| (*expression).to_owned()).collect();
    RememberedWatches { windows: [owned(first), Vec::new(), owned(third), Vec::new()] }
}

/// Returns the content of a file of remembered watches with `watches`.
fn content(watches: &[Value]) -> Vec<u8> {
    json!({ "kind": "watches", "format": 1, "watches": watches }).to_string().into_bytes()
}

/// Covers SOLSTATE-011 and VARIABLES-090: what was written is read again, each window with its expressions in their order, twice where it is there twice.
#[test]
fn read_when_watches_were_written_should_return_them_in_their_order() {
    // Arrange
    let files = SolutionOnDisk::new();
    let written = lists(&["total", "weight * 2", "total"], &["basket[\"ü\"].Label"]);

    // Act
    written.write(&files.state_folder()).expect("the folder is writable");
    let read = RememberedWatches::read(&files.state_folder());

    // Assert
    assert_eq!(read, Some(written));
}

/// Covers SOLSTATE-004: without a watch the file goes, and nothing is created.
#[test]
fn write_when_there_is_no_watch_should_forget_the_earlier_ones() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    lists(&["total"], &[]).write(&folder).expect("the folder is writable");

    // Act
    let written = RememberedWatches::default().write(&folder);

    // Assert
    assert_eq!((written, RememberedWatches::read(&folder)), (Ok(()), None));
}

/// Covers SOLSTATE-011 and VARIABLES-119: an entry that makes no sense is left out, and the others stay.
#[test]
fn read_when_entries_make_no_sense_should_leave_out_only_those() {
    // Arrange
    let files = SolutionOnDisk::new();
    let long = "a".repeat(LONGEST_WATCH.saturating_add(1));
    let longest = "a".repeat(LONGEST_WATCH);
    let hostile = [
        json!(null),
        json!("total"),
        json!({ "window": 1 }),
        json!({ "expression": "total" }),
        json!({ "window": 0, "expression": "total" }),
        json!({ "window": 5, "expression": "total" }),
        json!({ "window": -1, "expression": "total" }),
        json!({ "window": "1", "expression": "total" }),
        json!({ "window": 1, "expression": ["total"] }),
        json!({ "window": 1, "expression": "" }),
        json!({ "window": 1, "expression": "  " }),
        json!({ "window": 1, "expression": "one\ntwo" }),
        json!({ "window": 1, "expression": "one\u{0}" }),
        json!({ "window": 1, "expression": long }),
        json!({ "window": 1, "expression": longest }),
        json!({ "window": 3, "expression": "good" }),
    ];
    files.remember("watches.json", &content(&hostile));

    // Act
    let read = RememberedWatches::read(&files.state_folder());

    // Assert
    assert_eq!(read, Some(lists(&[&longest], &["good"])));
}

/// Covers SOLSTATE-005: what is no list of watches counts as not there.
#[test]
fn read_when_the_file_is_no_list_of_watches_should_find_nothing() {
    // Arrange
    let cases = [
        ("empty", Vec::new()),
        ("no text", vec![0xFF, 0xFE]),
        ("another kind", json!({ "kind": "open-tabs", "format": 1, "watches": [] }).to_string().into_bytes()),
        ("a newer format", json!({ "kind": "watches", "format": 2, "watches": [] }).to_string().into_bytes()),
        ("no list", json!({ "kind": "watches", "format": 1, "watches": {} }).to_string().into_bytes()),
        ("very deep", "[".repeat(1_000_000).into_bytes()),
        ("too large", vec![b' '; 65 * 1_048_576]),
    ];

    for (case, bytes) in cases {
        let files = SolutionOnDisk::new();
        files.remember("watches.json", &bytes);

        // Act
        let read = RememberedWatches::read(&files.state_folder());

        // Assert
        assert_eq!(read, None, "case: {case}");
    }
}

/// Covers VARIABLES-119: each window has a limit of its own, and the first ones stay. As many of the longest as there can be are read again.
#[test]
fn read_when_there_are_as_many_and_more_than_a_window_can_have_should_return_the_first() {
    // Arrange
    let files = SolutionOnDisk::new();
    let numbered = |count: usize| (0..count).map(|number| number.to_string()).collect::<Vec<String>>();
    let watches: Vec<Value> = numbered(MOST_WATCHES.saturating_add(5)).iter().map(|expression| json!({ "window": 2, "expression": expression })).collect();
    files.remember("watches.json", &content(&watches));
    let longest = vec!["ü".repeat(LONGEST_WATCH); MOST_WATCHES];
    let full = RememberedWatches { windows: [longest.clone(), longest.clone(), longest.clone(), longest] };

    // Act
    let read = RememberedWatches::read(&files.state_folder());
    full.write(&files.state_folder()).expect("the folder is writable");
    let read_full = RememberedWatches::read(&files.state_folder());

    // Assert
    assert_eq!(read, Some(RememberedWatches { windows: [Vec::new(), numbered(MOST_WATCHES), Vec::new(), Vec::new()] }));
    assert!(read_full == Some(full), "the longest lists do not come back");
}
