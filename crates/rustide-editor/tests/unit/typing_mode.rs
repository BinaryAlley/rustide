//! Unit tests for [`TypingMode`] and for how an [`EditorModel`] types while it overwrites (specs/editor/overwrite-mode.md).

use rustide_text::{ByteOffset, LineEnding, LineIndex};

use crate::{BracketPair, EditorError, EditorModel, EditorSettings, Movement, Selection, SelectionMode, Selections, TypingMode};

/// A name, a text, the carets in it, what is typed, the text after that and where the carets are then.
type TypingCase<'a> = (&'a str, &'a str, &'a [(usize, usize)], &'a str, &'a str, &'a [usize]);

/// A name, an edit and the text after it.
type EditCase<'a> = (&'a str, fn(&mut EditorModel), &'a str);

/// A name, the anchor and the head of a selection, and the start and the end of what typing there would replace.
type OverwrittenCase<'a> = (&'a str, (usize, usize), Option<(usize, usize)>);

/// A name, the mode, a text, what was composed in it, what comes in the place of that, the text after it and where the carets are then.
type ComposedCase<'a> = (&'a str, TypingMode, &'a str, &'a [(usize, usize)], &'a str, &'a str, &'a [usize]);

/// The pairs that the tests about brackets type.
static PAIRS: [BracketPair; 1] = [BracketPair { open: '(', close: ')' }];

/// Returns a model of `text` that overwrites, with a caret or a selection for each anchor and head of `carets`.
fn overwriting(text: &str, carets: &[(usize, usize)]) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let selections = carets.iter().map(|(anchor, head)| Selection::new(ByteOffset::new(*anchor), ByteOffset::new(*head)));
    model.set_selections(&Selections::from_selections(selections, 0));
    model.set_typing_mode(TypingMode::Overwriting);
    model
}

/// Types each character of `text`, as the keyboard does.
///
/// # Panics
///
/// Panics when a character is refused, which makes the test fail.
fn type_each(model: &mut EditorModel, text: &str) {
    for character in text.chars() {
        model.insert_text(&character.to_string()).expect("the character can be typed");
    }
}

/// Returns the text and the caret of each selection of `model`.
fn result_of(model: &EditorModel) -> (String, Vec<usize>) {
    (model.snapshot().to_text(), model.selections().all().map(|selection| selection.head.get()).collect())
}

/// Covers OVERWRITE-002: a model inserts until it is told otherwise.
#[test]
fn typing_mode_when_a_model_is_new_should_be_inserting() {
    // Arrange
    let model = EditorModel::new("ab", LineEnding::LineFeed, EditorSettings::default());

    // Act
    let mode = model.typing_mode();

    // Assert
    assert_eq!((mode, mode.other(), mode.other().other()), (TypingMode::Inserting, TypingMode::Overwriting, TypingMode::Inserting));
}

/// Covers OVERWRITE-010 and OVERWRITE-011: what a typed character takes the place of.
#[test]
fn insert_text_when_overwriting_should_replace_the_character_behind_each_caret() {
    let cases: [TypingCase<'_>; 11] = [
        ("inside a word", "abcd", &[(1, 1)], "xy", "axyd", &[3]),
        ("at the end of a line", "ab\ncd", &[(1, 1)], "xyz", "axyz\ncd", &[4]),
        ("before a CRLF line break", "ab\r\ncd", &[(2, 2)], "x", "abx\r\ncd", &[3]),
        ("at the end of the text", "ab", &[(2, 2)], "x", "abx", &[3]),
        ("a tab", "\tab", &[(0, 0)], "x", "xab", &[1]),
        ("a character of several bytes", "a\u{e9}\u{1f600}b", &[(1, 1)], "xy", "axyb", &[3]),
        ("a typed character of several bytes", "abc", &[(1, 1)], "\u{e9}", "a\u{e9}c", &[3]),
        ("several carets", "abcd\nefgh", &[(1, 1), (6, 6)], "x", "axcd\nexgh", &[2, 7]),
        ("carets around one character", "abcd", &[(1, 1), (2, 2)], "x", "axxd", &[2, 3]),
        ("a selection", "abcdef", &[(1, 3)], "x", "axdef", &[2]),
        ("a selection and a caret", "abcdef", &[(0, 2), (4, 4)], "x", "xcdxf", &[1, 4]),
    ];
    for (case, text, carets, typed, expected, heads) in cases {
        // Arrange
        let mut model = overwriting(text, carets);

        // Act
        type_each(&mut model, typed);

        // Assert
        assert_eq!(result_of(&model), (expected.to_owned(), heads.to_vec()), "{case}");
    }
}

/// Covers OVERWRITE-011: each line of a rectangle has its own caret, and a line that is too short is filled up to it.
#[test]
fn insert_text_when_a_rectangle_is_selected_should_overwrite_in_each_line() {
    let cases = [("without width", 2, 2, "abXd\nefX\nghXj"), ("with width", 1, 3, "aXd\neX\ngXj")];
    for (case, anchor, head, expected) in cases {
        // Arrange
        let mut model = overwriting("abcd\nef\nghij", &[(0, 0)]);
        model.select_column_rectangle((LineIndex::new(0), anchor), (LineIndex::new(2), head));

        // Act
        type_each(&mut model, "X");

        // Assert
        assert_eq!(model.snapshot().to_text(), expected, "{case}");
    }
}

/// Covers OVERWRITE-011: a caret past the end of its line fills the line up to it and inserts.
#[test]
fn insert_text_when_the_caret_is_past_the_line_end_should_fill_the_line_and_insert() {
    // Arrange
    let mut model = overwriting("abcd\ne\nfghi", &[(0, 0)]);
    model.select_column_rectangle((LineIndex::new(0), 3), (LineIndex::new(2), 3));

    // Act
    type_each(&mut model, "X");

    // Assert
    assert_eq!(model.snapshot().to_text(), "abcX\ne  X\nfghX");
}

/// Covers OVERWRITE-012: more than one character at once, a line break, and what is pasted push the text behind them away.
#[test]
fn edits_when_overwriting_should_insert_what_is_not_typed() {
    let cases: [EditCase<'_>; 4] = [
        ("several characters", |model| model.insert_text("xy").unwrap_or_default(), "axybcd"),
        ("a line break as text", |model| model.insert_text("\n").unwrap_or_default(), "a\nbcd"),
        ("Enter", |model| model.insert_newline().unwrap_or_default(), "a\nbcd"),
        ("Tab", |model| model.indent().unwrap_or_default(), "a   bcd"),
    ];
    for (case, edit, expected) in cases {
        // Arrange
        let mut model = overwriting("abcd", &[(1, 1)]);

        // Act
        edit(&mut model);

        // Assert
        assert_eq!(model.snapshot().to_text(), expected, "{case}");
    }
}

/// Covers OVERWRITE-013: no closing character comes with an opening one, one from before is stepped over, and a selection is put between the two.
#[test]
fn insert_text_when_overwriting_with_bracket_pairs_should_add_no_closer_but_step_over_one() {
    // Arrange
    let mut opened = overwriting("a b", &[(1, 1)]);
    opened.set_bracket_pairs(&PAIRS);
    let mut closed = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    closed.set_bracket_pairs(&PAIRS);
    type_each(&mut closed, "(");
    closed.set_typing_mode(TypingMode::Overwriting);
    let mut surrounded = overwriting("ab", &[(0, 2)]);
    surrounded.set_bracket_pairs(&PAIRS);

    // Act
    type_each(&mut opened, "(");
    let before_closing = closed.snapshot().to_text();
    type_each(&mut closed, ")");
    type_each(&mut surrounded, "(");

    // Assert
    assert_eq!(result_of(&opened), ("a(b".to_owned(), vec![2]));
    assert_eq!((before_closing.as_str(), result_of(&closed)), ("()", ("()".to_owned(), vec![2])));
    assert_eq!(surrounded.snapshot().to_text(), "(ab)");
}

/// Covers OVERWRITE-014 and OVERWRITE-001: a run of typing is one step that brings everything back; switching is no step, but ends the run.
#[test]
fn undo_when_characters_were_overwritten_should_bring_them_back() {
    // Arrange
    let mut model = overwriting("abcdef", &[(1, 1)]);
    type_each(&mut model, "xyz");
    model.set_typing_mode(TypingMode::Inserting);
    type_each(&mut model, "123");
    let typed = model.snapshot().to_text();

    // Act
    let steps: Vec<String> = (0..2)
        .map(|_| {
            let _undone = model.undo();
            model.snapshot().to_text()
        })
        .collect();

    // Assert
    assert_eq!((typed.as_str(), steps), ("axyz123ef", vec!["axyzef".to_owned(), "abcdef".to_owned()]));
    assert!(!model.can_undo() && !model.is_modified(), "switching is no step");
}

/// Covers OVERWRITE-020: the wide caret is where typing would replace a character, and nowhere else.
#[test]
fn overwritten_by_typing_when_asked_should_be_the_character_behind_a_caret_without_a_selection() {
    let cases: [OverwrittenCase<'_>; 5] = [
        ("before a character", (0, 0), Some((0, 1))),
        ("before a character of two bytes", (1, 1), Some((1, 3))),
        ("at the end of a line", (3, 3), None),
        ("at the end of the text", (4, 4), None),
        ("with a selection", (0, 1), None),
    ];
    for (case, (anchor, head), expected) in cases {
        // Arrange
        let mut model = overwriting("a\u{e9}\n", &[(anchor, head)]);
        let selection = model.selection();

        // Act
        let overwritten = model.overwritten_by_typing(selection);
        model.set_typing_mode(TypingMode::Inserting);

        // Assert
        assert_eq!(overwritten.map(|range| (range.start.get(), range.end.get())), expected, "{case}");
        assert_eq!(model.overwritten_by_typing(selection), None, "{case}, while inserting");
    }
}

/// Covers OVERWRITE-015: a finished text takes the place of as many characters as it has, up to the end of the line.
#[test]
fn end_overwritten_by_when_a_text_is_put_in_should_go_over_as_many_characters() {
    let cases = [("ka", 1, 3), ("\u{304b}", 1, 2), ("", 1, 1), ("longer than the line", 1, 4), ("x", 4, 4)];
    for (text, from, expected) in cases {
        // Arrange
        let model = overwriting("abcd\nef", &[(0, 0)]);

        // Act
        let end = model.end_overwritten_by(ByteOffset::new(from), text);

        // Assert
        assert_eq!(end.get(), expected, "{text}");
    }
}

/// Covers OVERWRITE-010: the mode stays while the caret moves.
#[test]
fn move_caret_when_overwriting_should_keep_the_mode() {
    // Arrange
    let mut model = overwriting("abcd", &[(0, 0)]);

    // Act
    model.move_caret(Movement::Right, SelectionMode::Move);
    type_each(&mut model, "x");

    // Assert
    assert_eq!((result_of(&model), model.typing_mode()), (("axcd".to_owned(), vec![2]), TypingMode::Overwriting));
}

/// Covers OVERWRITE-011 and OVERWRITE-015: what was composed is replaced at every caret, in one step, and what is typed over never reaches the next caret.
#[test]
fn replace_composed_when_there_are_several_carets_should_put_the_text_at_each() {
    let cases: [ComposedCase<'_>; 5] = [
        ("inserting", TypingMode::Inserting, "kabkcd", &[(0, 1), (3, 4)], "xyz", "xyzabxyzcd", &[3, 8]),
        ("overwriting", TypingMode::Overwriting, "kabkcd", &[(0, 1), (3, 4)], "x", "xbxd", &[1, 3]),
        ("overwriting up to the next caret", TypingMode::Overwriting, "kakbcd", &[(0, 1), (2, 3)], "xy", "xyxyd", &[2, 4]),
        ("overwriting at the end", TypingMode::Overwriting, "kabk", &[(0, 1), (3, 4)], "x", "xbx", &[1, 3]),
        ("nothing in its place", TypingMode::Overwriting, "kabkcd", &[(0, 1), (3, 4)], "", "abcd", &[0, 2]),
    ];
    for (case, mode, text, composed, typed, expected, carets) in cases {
        // Arrange
        let mut model = overwriting(text, &[(0, 0)]);
        model.set_typing_mode(mode);
        let ranges = composed.iter().map(|(start, end)| Selection::new(ByteOffset::new(*start), ByteOffset::new(*end)));

        // Act
        let replaced = model.replace_composed(&Selections::from_selections(ranges, 1), typed);

        // Assert
        assert!(replaced.is_ok(), "{case}: {replaced:?}");
        assert_eq!(result_of(&model), (expected.to_owned(), carets.to_vec()), "{case}");
        assert_eq!(model.selections().primary_index(), 1, "{case}");
        assert!(model.undo().is_ok(), "{case}");
        assert_eq!((model.snapshot().to_text().as_str(), model.can_undo()), (text, false), "{case}: one step");
    }
}

/// Hostile input: what is said to be composed is not in the text.
#[test]
fn replace_composed_when_the_text_ends_before_should_fail_and_change_nothing() {
    // Arrange
    let mut model = overwriting("ab", &[(0, 0)]);
    let beyond = [Selection::new(ByteOffset::new(0), ByteOffset::new(1)), Selection::new(ByteOffset::new(7), ByteOffset::new(9))];

    // Act
    let replaced = model.replace_composed(&Selections::from_selections(beyond, 0), "x");

    // Assert
    assert!(matches!(replaced, Err(EditorError::EditRejected { .. })), "{replaced:?}");
    assert_eq!(model.snapshot().to_text(), "ab");
}
