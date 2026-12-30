//! Integration tests for [`RememberedTabs`] (specs/shell/solution-folder-state.md, SOLSTATE-035).

use std::fs;

use rustide_text::{ByteOffset, LineIndex, TextPosition};
use rustide_workspace::{DocumentPlace, PlacedSelection, RememberedTab, RememberedTabs, SolutionStateFolder, TabWords, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// Returns a tab with `words` at `index`, which was used after as many others.
fn tab(words: TabWords, index: usize) -> RememberedTab {
    RememberedTab { words, index, is_pinned: index == 0, recency: index, floating: None }
}

/// Returns the content of a file of remembered tabs with the words in `words`, as JSON.
fn content(words: &[Value]) -> Vec<u8> {
    let tabs: Vec<Value> = words.iter().map(|value| json!({ "words": value })).collect();
    json!({ "kind": "open-tabs", "format": 1, "tabs": tabs }).to_string().into_bytes()
}

/// Covers SOLSTATE-035: what was written is read again, and paths inside the solution's folder, or that folder itself, are found where it is by then.
#[test]
fn read_when_the_solution_folder_was_moved_should_return_the_tabs_with_the_paths_there() {
    // Arrange
    let files = SolutionOnDisk::new();
    let caret = TextPosition::new(LineIndex::new(4), ByteOffset::new(2));
    let place = DocumentPlace { selections: vec![PlacedSelection { anchor: caret, head: caret }], main: 0, first_line: LineIndex::new(3), first_column: 1 };
    let words = |folder: &str| {
        let compared = TabWords::new("compared").with_path("left", files.path(&format!("{folder}/App/a.cs"))).with_path("right", files.path("Outside/b.cs"));
        let commit = TabWords::new("commit").with_path("repository", files.path(folder)).with_name("commit", "1a2b3c");
        vec![tab(compared.at_place(Some(place.clone())), 0), tab(commit, 3)]
    };
    let remembered = RememberedTabs { tabs: words("Shop") };

    // Act
    remembered.write(&files.state_folder()).expect("the folder is writable");
    let read = RememberedTabs::read(&files.state_folder());
    fs::rename(files.solution_folder(), files.path("Moved")).expect("the folder can be renamed");
    let read_after = RememberedTabs::read(&SolutionStateFolder::new(&files.path("Moved/Shop.slnx"), &files.key_folder()));

    // Assert
    assert_eq!(read, Some(remembered));
    assert_eq!(read_after, Some(RememberedTabs { tabs: words("Moved") }));
}

/// Covers SOLSTATE-035: words of which one makes no sense are left out as a whole, and the others stay.
#[test]
fn read_when_words_make_no_sense_should_leave_out_that_tab() {
    // Arrange
    let files = SolutionOnDisk::new();
    let many: Value = (0..9).map(|number| (number.to_string(), json!("a"))).collect::<serde_json::Map<_, _>>().into();
    let hostile = [
        json!(null),
        json!("commit"),
        json!({ "kind": "commit" }),
        json!({ "kind": 7, "paths": {}, "names": {} }),
        json!({ "kind": "a\nb", "paths": {}, "names": {} }),
        json!({ "kind": "commit", "paths": [], "names": {} }),
        json!({ "kind": "commit", "paths": { "left": "../a.cs" }, "names": {} }),
        json!({ "kind": "commit", "paths": { "left": "a\u{0}.cs" }, "names": {} }),
        json!({ "kind": "commit", "paths": { "left": 1 }, "names": {} }),
        json!({ "kind": "commit", "paths": {}, "names": { "commit": ["a"] } }),
        json!({ "kind": "commit", "paths": {}, "names": { "commit": "a\u{0}" } }),
        json!({ "kind": "commit", "paths": {}, "names": { "commit": "a".repeat(1_001) } }),
        json!({ "kind": "commit", "paths": {}, "names": many }),
        json!({ "kind": "good", "paths": {}, "names": { "commit": "ü" }, "place": 7 }),
    ];
    files.remember("tabs.json", &content(&hostile));

    // Act
    let read = RememberedTabs::read(&files.state_folder()).unwrap_or_default().tabs;

    // Assert
    let good = TabWords::new("good").with_name("commit", "ü");
    assert_eq!(read, vec![RememberedTab { words: good, index: usize::MAX, is_pinned: false, recency: usize::MAX, floating: None }]);
}

/// Covers SOLSTATE-005 and SOLSTATE-035: what is no list of tabs counts as not there.
#[test]
fn read_when_the_file_is_no_list_of_tabs_should_find_nothing() {
    // Arrange
    let cases = [
        ("empty", Vec::new()),
        ("no text", vec![0xFF, 0xFE]),
        ("another kind", json!({ "kind": "open-documents", "format": 1, "tabs": [] }).to_string().into_bytes()),
        ("a newer format", json!({ "kind": "open-tabs", "format": 2, "tabs": [] }).to_string().into_bytes()),
        ("tabs that are no list", json!({ "kind": "open-tabs", "format": 1, "tabs": {} }).to_string().into_bytes()),
        ("very deep", "[".repeat(1_000_000).into_bytes()),
    ];

    for (case, bytes) in cases {
        let files = SolutionOnDisk::new();
        files.remember("tabs.json", &bytes);

        // Act
        let read = RememberedTabs::read(&files.state_folder());

        // Assert
        assert_eq!(read, None, "case: {case}");
    }
}

/// Covers SOLSTATE-035: there is a limit to how many tabs come back, and no more are written.
#[test]
fn read_when_there_are_very_many_tabs_should_return_those_in_front() {
    // Arrange
    let files = SolutionOnDisk::new();
    let words: Vec<Value> = (0..300).map(|number| json!({ "kind": "commit", "paths": {}, "names": { "number": number.to_string() } })).collect();
    files.remember("tabs.json", &content(&words));

    // Act
    let read = RememberedTabs::read(&files.state_folder()).unwrap_or_default().tabs;

    // Assert
    assert_eq!(read.len(), 200);
    assert_eq!(read.last().and_then(|last| last.words.name("number")), Some("199"));
}

/// Covers SOLSTATE-004 and SOLSTATE-035: without tabs nothing is created, and words that could not be read again are not written.
#[test]
fn write_when_no_tab_can_be_remembered_should_forget_the_earlier_ones() {
    // Arrange
    let files = SolutionOnDisk::new();
    let folder = files.state_folder();
    RememberedTabs { tabs: vec![tab(TabWords::new("commit"), 0)] }.write(&folder).expect("the folder is writable");

    // Act
    let written = RememberedTabs { tabs: vec![tab(TabWords::new("commit").with_name("commit", "a\nb"), 0)] }.write(&folder);

    // Assert
    assert_eq!((written, RememberedTabs::read(&folder)), (Ok(()), None));
}
