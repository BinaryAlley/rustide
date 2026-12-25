//! Unit tests for carrying the edits of a committed item forward to the text as it is now (COMPLETION-183 and COMPLETION-185 in
//! specs/editor/completion-list.md).

use rustide_editor::{EditorModel, EditorSettings, Selection};
use rustide_language::CompletionCommit;
use rustide_text::{ByteOffset, LineEnding, TextEdit, TextVersion};

use super::{CommittedEdits, CommittedWords, ListOrigin, MovedPlaces};

/// The text that the lists of these tests were asked for, with the word `Eq` in it.
const ASKED: &str = "class A { override Eq }";

/// Where the word starts.
const WORD: usize = 19;

/// Returns an edit that puts `text` in the place of what is from `start` to `end`.
fn edit(start: usize, end: usize, text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text)
}

/// Commits `edits` with the caret `caret` for a list of [`ASKED`], after `typed` was typed behind the word, and returns the text with a `¦` at the caret, which
/// was behind what was typed. Returns `None` when the edits do not fit.
fn committed(edits: Vec<TextEdit>, caret: Option<usize>, version: Option<u64>, typed: &str) -> Option<String> {
    let mut model = EditorModel::new(ASKED, LineEnding::LineFeed, EditorSettings::default());
    let asked = model.snapshot();
    let word = ByteOffset::new(WORD)..ByteOffset::new(WORD + 2);
    let words = CommittedWords { version: asked.version(), ranges: vec![word.clone()], text: "Eq".to_owned() };
    model.set_selection(Selection::caret(word.end));
    if !typed.is_empty() {
        model.insert_text(typed).ok()?;
    }
    let commit = CompletionCommit { version: version.map_or_else(|| asked.version(), TextVersion::new), edits, caret: caret.map(ByteOffset::new) };
    let places = words.places_in(&model);
    let mut change = CommittedEdits::new(&commit, &ListOrigin { text: asked, span: word }, places, true, &model)?;
    let made = change.take_edits();
    model.replace_text_around_carets(made, false, |offset| change.place(offset)).ok()?;
    let mut text = model.snapshot().to_text();
    text.insert(model.selection().head.get(), '¦');
    Some(text)
}

/// Covers COMPLETION-183: the language may give an item in one edit or in several, over the word or over more than that.
#[test]
fn new_when_the_item_comes_in_several_edits_should_put_them_together() {
    let cases = [
        ("one edit over more than the word", vec![edit(10, 21, "bool Equals()")], Some(22), "", "class A { bool Equals(¦) }"),
        ("the same, with more typed", vec![edit(10, 21, "bool Equals()")], Some(22), "x", "class A { bool Equals(x¦) }"),
        ("over what is behind the word too", vec![edit(19, 23, "Equals;")], None, "x", "class A { override Equals;x¦"),
        ("around the word", vec![edit(10, 19, "bool "), edit(21, 21, "uals()")], None, "", "class A { bool Equals()¦ }"),
        ("with a caret in a later edit", vec![edit(19, 21, "Equals"), edit(22, 22, "{  }")], Some(28), "x", "class A { override Equals { x¦ }}"),
        ("beside it only", vec![edit(0, 0, "using A;\n")], None, "", "using A;\nclass A { override Eq¦ }"),
        ("replacing something elsewhere", vec![edit(0, 5, "struct"), edit(19, 21, "Equals")], None, "", "struct A { override Equals¦ }"),
    ];
    for (case, edits, caret, typed, expected) in cases {
        // Act
        let text = committed(edits, caret, None, typed);

        // Assert
        assert_eq!(text.as_deref(), Some(expected), "{case}");
    }
}

/// Covers COMPLETION-183 and AGENTS.md rule 25: edits for another text, or that are not edits of it, are refused as a whole.
#[test]
fn new_when_the_edits_do_not_fit_should_be_none() {
    let cases = [
        ("another version", vec![edit(19, 21, "Equals")], Some(77)),
        ("out of order", vec![edit(19, 21, "Equals"), edit(0, 0, "using A;\n")], None),
        ("past the end", vec![edit(19, 99, "Equals")], None),
    ];
    for (case, edits, version) in cases {
        // Act
        let text = committed(edits, None, version, "");

        // Assert
        assert_eq!(text, None, "{case}");
    }
}

/// Covers COMPLETION-183 and AGENTS.md rule 25: when the language replaces more than the word, and that is not as it was, nothing is changed.
#[test]
fn new_when_the_text_behind_the_word_has_changed_should_be_none() {
    // Arrange
    let edits = vec![edit(19, 23, "Equals;")];

    // Act
    let text = committed_after_a_change_behind(edits);

    // Assert
    assert_eq!(text, None);
}
/// Commits `edits` after the closing brace of [`ASKED`] was taken away.
fn committed_after_a_change_behind(edits: Vec<TextEdit>) -> Option<String> {
    let mut model = EditorModel::new(ASKED, LineEnding::LineFeed, EditorSettings::default());
    let asked = model.snapshot();
    let word = ByteOffset::new(WORD)..ByteOffset::new(WORD + 2);
    let words = CommittedWords { version: asked.version(), ranges: vec![word.clone()], text: "Eq".to_owned() };
    model.set_selection(Selection::new(ByteOffset::new(22), ByteOffset::new(23)));
    model.insert_text("!").ok()?;
    let commit = CompletionCommit { version: asked.version(), edits, caret: None };
    let places = words.places_in(&model);
    CommittedEdits::new(&commit, &ListOrigin { text: asked, span: word }, places, true, &model).map(|_| model.snapshot().to_text())
}

/// Covers EDITOR-100: what is beside an edit stays beside its text, and what is at the end of one goes behind it.
#[test]
fn after_when_edits_are_made_should_keep_places_beside_their_text() {
    // Arrange
    let moved = MovedPlaces::new(&[edit(2, 2, "abc"), edit(4, 6, "x"), edit(6, 6, "yz")]);

    // Act
    let places = [0, 1, 2, 3, 4, 5, 6, 7].map(|offset| moved.after(ByteOffset::new(offset)).get());

    // Assert
    assert_eq!(places, [0, 1, 5, 6, 7, 8, 10, 11]);
}
