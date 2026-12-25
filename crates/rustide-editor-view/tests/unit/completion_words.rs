//! Unit tests for the words at the carets (COMPLETION-184 in specs/editor/completion-list.md).

use rustide_editor::{EditorModel, EditorSettings, Selection, Selections};
use rustide_text::{ByteOffset, LineEnding, TextEdit};

use super::{CompletedWords, WordStart, is_joined_before};

/// Returns a model of `marked` without its `¦`, with a caret at each of them, the main one at the first.
fn model_of(marked: &str) -> EditorModel {
    let mut model = EditorModel::new(&marked.replace('¦', ""), LineEnding::LineFeed, EditorSettings::default());
    let marks = marked.match_indices('¦').enumerate().map(|(index, (place, mark))| place - index * mark.len());
    model.set_selections(&Selections::from_selections(marks.map(|place| Selection::caret(ByteOffset::new(place))), 0));
    model
}

/// Covers COMPLETION-184: every caret has to be in the same word, wherever in it.
#[test]
fn at_carets_when_the_words_are_the_same_should_give_all_of_them() {
    let cases: [(&str, &str, usize, Option<&[&str]>); 7] = [
        ("one caret", "pl¦ot", 0, Some(&["plot"])),
        ("at several places of the same word", "plot¦\npl¦ot\n¦plot", 0, Some(&["plot", "plot", "plot"])),
        ("empty words", "a.¦ b.¦", 2, Some(&["", ""])),
        ("other words", "plot¦\nplots¦", 0, None),
        ("one is a part of the other", "pl¦\npl¦ot", 0, None),
        ("two carets in one word", "pl¦o¦t", 0, None),
        ("the caret is not in the word", "plot ¦", 0, None),
    ];
    for (case, marked, start, expected) in cases {
        // Arrange
        let model = model_of(marked);

        // Act
        let words = CompletedWords::at_carets(&model, WordStart { offset: ByteOffset::new(start), version: model.version() });

        // Assert
        let snapshot = model.snapshot();
        let texts: Option<Vec<String>> =
            words.as_ref().map(|words| words.ranges.iter().map(|range| snapshot.text_in(range.clone()).unwrap_or_default().into_owned()).collect());
        assert_eq!(texts, expected.map(|expected| expected.iter().map(|text| (*text).to_owned()).collect()), "{case}");
        assert_eq!(words.map(|words| words.main.start), expected.map(|_| ByteOffset::new(start)), "{case}");
    }
}

/// Covers COMPLETION-070: a word is joined to what is before it only by an edit that reaches over the place where it begins.
#[test]
fn is_joined_before_when_edits_are_beside_the_place_should_be_false() {
    let edit = |start: usize, end: usize| TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), "x");
    let cases = [
        ("no edit", vec![], false),
        ("before and behind", vec![edit(0, 3), edit(7, 9)], false),
        ("right behind", vec![edit(5, 6)], false),
        ("inserted at it", vec![edit(5, 5)], false),
        ("up to it", vec![edit(4, 5)], true),
        ("over it", vec![edit(0, 1), edit(4, 6)], true),
    ];
    for (case, edits, expected) in cases {
        // Act
        let is_joined = is_joined_before(&edits, ByteOffset::new(5));

        // Assert
        assert_eq!(is_joined, expected, "{case}");
    }
}
