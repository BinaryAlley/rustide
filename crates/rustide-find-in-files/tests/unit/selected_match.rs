//! Unit tests for [`SelectedMatch`].

use std::{ops::Range, path::Path, sync::Arc};

use gpui::TestAppContext;
use rustide_text::{ByteOffset, TextEdit, TextSnapshot, TextVersion};
use rustide_text_search::{ReplacementText, TextPattern};
use rustide_user_interface::FileAccess;

use crate::{
    file_types::FileTypes,
    files_to_search::{FileListing, FilesToSearch},
    find_step::StepStart,
    path_key::PathKey,
    search_access::SearchAccess,
    selected_match::SelectedMatch,
};

/// What the case is, the text, the expression, the selection, the files that are searched, and whether the selection is replaced.
type Case = (&'static str, &'static str, &'static str, Range<usize>, &'static [&'static str], bool);

/// Replaces what is selected at `selection` in `text` when it matches `expression`, while the files `searched` are searched and `a.txt` is active.
fn replace(text: &str, expression: &str, selection: Range<usize>, searched: &[&str]) -> Option<TextEdit> {
    let path = Path::new("a.txt");
    let snapshot = TextSnapshot::new(text, TextVersion::default());
    let files = FilesToSearch {
        listing: FileListing::Files(searched.iter().map(Into::into).collect()),
        file_types: FileTypes::DEFAULT,
        solution_folder: None,
        documents: vec![(path.to_path_buf(), Some(snapshot.clone()))],
    };
    let selected = SelectedMatch {
        start: StepStart { key: PathKey::new(path), selection },
        path: path.to_path_buf(),
        text: snapshot,
        pattern: TextPattern { expression: expression.to_owned(), should_match_case: true },
        new_text: ReplacementText { text: "<$1>".to_owned(), should_use_expressions: true, should_preserve_case: false },
        files,
        access: Arc::new(SearchAccess::new(TestAppContext::single().read(FileAccess::now))),
    };
    selected.replace()
}

/// Covers FINDFILES-050: only a match that is selected as a whole, where it stands, in a file that is searched, is replaced.
#[test]
fn replace_when_something_is_selected_should_replace_exactly_a_match_that_is_searched() {
    // Arrange
    let cases: [Case; 9] = [
        ("a match", "x ab", "(ab)", 2..4, &["a.txt"], true),
        ("a match among others", "ab ab ab", "(ab)", 3..5, &["b.txt", "a.txt"], true),
        ("nothing", "x ab", "(ab)", 2..2, &["a.txt"], false),
        ("a part of a match", "x ab", "(ab)", 2..3, &["a.txt"], false),
        ("more than a match", "x ab", "(ab)", 1..4, &["a.txt"], false),
        ("the same letters where they are no word", "xab", "\\b(ab)", 1..3, &["a.txt"], false),
        ("a place behind the end", "x ab", "(ab)", 40..42, &["a.txt"], false),
        ("the inside of a character", "\u{e9}ab", "(ab)", 1..4, &["a.txt"], false),
        ("a match in a file that is not searched", "x ab", "(ab)", 2..4, &["b.txt"], false),
    ];

    for (case, text, expression, selection, searched, is_replaced) in cases {
        // Act
        let edit = replace(text, expression, selection.clone(), searched);

        // Assert
        let expected = is_replaced.then(|| TextEdit::new(ByteOffset::new(selection.start)..ByteOffset::new(selection.end), "<ab>"));
        assert_eq!(edit, expected, "selected: {case}");
    }
}
