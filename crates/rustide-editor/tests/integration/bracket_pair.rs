//! Integration tests for [`BracketPair`].

use std::sync::Arc;

use rustide_editor::{
    BraceIndentationProvider, BracketPair, EditorModel, EditorSettings, Indentation, IndentationProvider, Movement, Selection, SelectionMode, Selections,
    TypingOverSelection,
};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan};
use rustide_text::{ByteOffset, LineEnding};

/// The pairs C# registers (EDITOR-124's introduction).
const CSHARP_PAIRS: &[BracketPair] = &[
    BracketPair { open: '(', close: ')' },
    BracketPair { open: '[', close: ']' },
    BracketPair { open: '{', close: '}' },
    BracketPair { open: '"', close: '"' },
    BracketPair { open: '\'', close: '\'' },
];

/// Covers EDITOR-124.
#[test]
fn insert_text_when_an_opening_character_is_typed_with_an_empty_selection_should_insert_its_closer_and_put_the_caret_between() {
    // Arrange
    let cases = [('(', "()"), ('[', "[]"), ('{', "{}"), ('"', "\"\""), ('\'', "''")];

    for (opening, expected) in cases {
        let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);

        // Act
        editor.insert_text(&opening.to_string()).expect("the edit applies");

        // Assert
        assert_eq!((editor.snapshot().to_text(), editor.selection()), (expected.to_owned(), Selection::caret(ByteOffset::new(1))), "opening: {opening}");
    }
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_no_pairs_are_set_should_insert_only_the_opening_character() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());

    // Act
    editor.insert_text("(").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "(");
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_white_space_a_line_end_or_a_closing_character_follows_the_caret_should_insert_the_closer() {
    // Arrange
    let cases = [
        ("before a space", "a b", 1, "a() b"),
        ("before a tab", "a\tb", 1, "a()\tb"),
        ("at the end of a line", "a\nb", 1, "a()\nb"),
        ("at the end of a line ending with a carriage return and a line feed", "a\r\nb", 1, "a()\r\nb"),
        ("at the end of the text", "a", 1, "a()"),
        ("before a closing parenthesis", "f(a)", 3, "f(a())"),
        ("before a closing bracket", "[a]", 2, "[a()]"),
        ("before a closing brace", "{a}", 2, "{a()}"),
        ("before a semicolon", "a;", 1, "a();"),
        ("before a comma", "a,b", 1, "a(),b"),
    ];

    for (case, text, caret, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        editor.set_selection(Selection::caret(ByteOffset::new(caret)));

        // Act
        editor.insert_text("(").expect("the edit applies");

        // Assert
        assert_eq!((editor.snapshot().to_text(), editor.selection()), (expected.to_owned(), Selection::caret(ByteOffset::new(caret + 1))), "case: {case}");
    }
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_another_character_follows_the_caret_should_insert_only_the_opening_character() {
    // Arrange
    let cases = [
        ("before a letter", "word", "(word"),
        ("before a letter of two bytes", "\u{e9}t\u{e9}", "(\u{e9}t\u{e9}"),
        ("before a digit", "1", "(1"),
        ("before a dot", ".x", "(.x"),
        ("before an opening parenthesis", "(a)", "((a)"),
    ];

    for (case, text, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);

        // Act
        editor.insert_text("(").expect("the edit applies");

        // Assert
        assert_eq!((editor.snapshot().to_text(), editor.selection()), (expected.to_owned(), Selection::caret(ByteOffset::new(1))), "case: {case}");
    }
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_the_caret_is_in_a_comment_a_string_or_inactive_code_should_insert_only_the_typed_character() {
    // Arrange
    let cases = [
        ("a comment, typing a parenthesis", Classification::COMMENT, "// x, y", 5, "(", "// x,( y"),
        ("a comment, typing a quote", Classification::COMMENT, "// x, y", 5, "\"", "// x,\" y"),
        ("a documentation comment", Classification::COMMENT_DOCUMENTATION, "/// x, y", 6, "(", "/// x,( y"),
        ("a string, typing a parenthesis", Classification::STRING, "\"x, y\"", 3, "(", "\"x,( y\""),
        ("a string, typing a quote", Classification::STRING, "\"x, y\"", 3, "\"", "\"x,\" y\""),
        ("a character literal, typing a quote", Classification::STRING, "', '", 2, "'", "',' '"),
        ("a verbatim string", Classification::STRING_VERBATIM, "@\"x, y\"", 4, "(", "@\"x,( y\""),
        ("inactive code", Classification::INACTIVE, "x, y", 2, "(", "x,( y"),
    ];

    for (case, classification, text, caret, typed, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        let update = ClassificationUpdate {
            range: ByteOffset::new(0)..editor.snapshot().length(),
            spans: vec![ClassifiedSpan { range: ByteOffset::new(0)..editor.snapshot().length(), classification }],
        };
        editor.apply_classification_update(update, editor.version());
        editor.set_selection(Selection::caret(ByteOffset::new(caret)));

        // Act
        editor.insert_text(typed).expect("the edit applies");

        // Assert
        assert_eq!(editor.snapshot().to_text(), expected, "case: {case}");
    }
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_the_caret_is_in_code_of_another_classification_should_insert_the_closer() {
    // Arrange
    let mut editor = EditorModel::new("x, y", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let update = ClassificationUpdate {
        range: ByteOffset::new(0)..editor.snapshot().length(),
        spans: vec![ClassifiedSpan { range: ByteOffset::new(0)..editor.snapshot().length(), classification: Classification::KEYWORD }],
    };
    editor.apply_classification_update(update, editor.version());
    editor.set_selection(Selection::caret(ByteOffset::new(2)));

    // Act
    editor.insert_text("(").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "x,() y");
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_no_classification_has_arrived_should_insert_the_closer() {
    // Arrange
    let mut editor = EditorModel::new("// x, y", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_selection(Selection::caret(ByteOffset::new(5)));

    // Act
    editor.insert_text("(").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "// x,() y");
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_a_quote_follows_a_letter_or_a_digit_should_insert_only_the_quote() {
    // Arrange
    let cases = [
        ("an apostrophe after a letter", "don", "'", "don'"),
        ("an apostrophe after a digit", "1", "'", "1'"),
        ("a double quote after a letter", "a", "\"", "a\""),
    ];

    for (case, text, typed, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        editor.set_selection(Selection::caret(editor.snapshot().length()));

        // Act
        editor.insert_text(typed).expect("the edit applies");

        // Assert
        assert_eq!(editor.snapshot().to_text(), expected, "case: {case}");
    }
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_a_bracket_or_a_quote_follows_a_space_or_a_bracket_follows_a_letter_should_insert_the_closer() {
    // Arrange
    let cases = [
        ("a double quote after a space", "a ", "\"", "a \"\""),
        ("an apostrophe after a space", "a ", "'", "a ''"),
        ("a parenthesis after a letter", "f", "(", "f()"),
    ];

    for (case, text, typed, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        let text_end = editor.snapshot().length();
        editor.set_selection(Selection::caret(text_end));

        // Act
        editor.insert_text(typed).expect("the edit applies");

        // Assert
        assert_eq!(
            (editor.snapshot().to_text(), editor.selection()),
            (expected.to_owned(), Selection::caret(ByteOffset::new(text_end.get() + 1))),
            "case: {case}"
        );
    }
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_text_is_selected_should_wrap_it_in_the_pair_and_keep_it_selected() {
    // Arrange
    let cases = [('(', "(word)"), ('[', "[word]"), ('{', "{word}"), ('"', "\"word\""), ('\'', "'word'")];

    for (opening, expected) in cases {
        let mut editor = EditorModel::new("word", LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        editor.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(4)));

        // Act
        editor.insert_text(&opening.to_string()).expect("the edit applies");

        // Assert
        assert_eq!(
            (editor.snapshot().to_text(), editor.selection()),
            (expected.to_owned(), Selection::new(ByteOffset::new(1), ByteOffset::new(5))),
            "opening: {opening}"
        );
    }
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_the_selection_starts_or_ends_where_no_closer_would_be_inserted_should_still_wrap_it() {
    // Arrange
    let cases = [
        ("a parenthesis with a letter after the selection", "xwordy", (1, 5), "(", "x(word)y", 2..6),
        ("an apostrophe right after a letter", "xwordy", (1, 5), "'", "x'word'y", 2..6),
        ("a double quote right after a digit", "1word", (1, 5), "\"", "1\"word\"", 2..6),
        ("a brace over a selection of several lines", "ab\ncd", (1, 4), "{", "a{b\nc}d", 2..5),
        ("a bracket over a selection made backwards", "word", (4, 0), "[", "[word]", 1..5),
    ];

    for (case, text, (anchor, head), typed, expected, wrapped) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        editor.set_selection(Selection::new(ByteOffset::new(anchor), ByteOffset::new(head)));

        // Act
        editor.insert_text(typed).expect("the edit applies");

        // Assert
        assert_eq!(
            (editor.snapshot().to_text(), editor.selection().range()),
            (expected.to_owned(), ByteOffset::new(wrapped.start)..ByteOffset::new(wrapped.end)),
            "case: {case}"
        );
    }
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_several_selections_are_made_should_wrap_each_and_keep_each_selected() {
    // Arrange
    let mut editor = EditorModel::new("x y", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_selections(&Selections::from_selections(
        [Selection::new(ByteOffset::new(0), ByteOffset::new(1)), Selection::new(ByteOffset::new(2), ByteOffset::new(3))],
        1,
    ));

    // Act
    editor.insert_text("(").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "(x) (y)");
    assert_eq!(
        editor.selections().all().collect::<Vec<Selection>>(),
        [Selection::new(ByteOffset::new(1), ByteOffset::new(2)), Selection::new(ByteOffset::new(5), ByteOffset::new(6))]
    );
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_the_selection_is_in_a_comment_a_string_or_inactive_code_should_replace_it_with_the_typed_character() {
    // Arrange
    let cases = [
        ("a comment, typing a parenthesis", Classification::COMMENT, "// x, y", 3..4, "(", "// (, y"),
        ("a string, typing a quote", Classification::STRING, "\"x, y\"", 1..2, "\"", "\"\", y\""),
        ("inactive code, typing a bracket", Classification::INACTIVE, "x, y, z", 3..4, "[", "x, [, z"),
    ];

    for (case, classification, text, selected, typed, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        let update = ClassificationUpdate {
            range: ByteOffset::new(0)..editor.snapshot().length(),
            spans: vec![ClassifiedSpan { range: ByteOffset::new(0)..editor.snapshot().length(), classification }],
        };
        editor.apply_classification_update(update, editor.version());
        editor.set_selection(Selection::new(ByteOffset::new(selected.start), ByteOffset::new(selected.end)));

        // Act
        editor.insert_text(typed).expect("the edit applies");

        // Assert
        assert_eq!(
            (editor.snapshot().to_text(), editor.selection()),
            (expected.to_owned(), Selection::caret(ByteOffset::new(selected.start + 1))),
            "case: {case}"
        );
    }
}

/// Covers EDITOR-124: a selection that is not to be surrounded is replaced, each of several too, while an empty one still gets the pair.
#[test]
fn insert_text_when_selections_are_not_to_be_surrounded_should_replace_them_and_still_pair_at_a_caret() {
    // Arrange
    let mut editor = EditorModel::new("one two ", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_typing_over_selection(TypingOverSelection::Replaces);
    let selections = [(0, 3), (4, 7), (8, 8)].map(|(anchor, head)| Selection::new(ByteOffset::new(anchor), ByteOffset::new(head)));
    editor.set_selections(&Selections::from_selections(selections, 0));

    // Act
    editor.insert_text("(").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "( ( ()");
}

/// Covers EDITOR-124 and EDITOR-128.
#[test]
fn undo_when_a_selection_was_wrapped_should_take_back_both_characters_in_one_step_and_restore_the_selection() {
    // Arrange
    let mut editor = EditorModel::new("word", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(4)));
    editor.insert_text("(").expect("the edit applies");
    let wrapped = editor.snapshot().to_text();

    // Act
    let undone = editor.undo();

    // Assert
    assert_eq!(wrapped, "(word)");
    assert_eq!(undone, Ok(true));
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("word".to_owned(), Selection::new(ByteOffset::new(0), ByteOffset::new(4))));
    assert!(!editor.can_undo());
}

/// Covers EDITOR-124 and EDITOR-128.
#[test]
fn insert_text_when_there_are_several_carets_should_insert_a_pair_at_each_and_undo_the_closers_first() {
    // Arrange
    let mut editor = EditorModel::new("x\ny", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_selections(&Selections::from_selections([Selection::caret(ByteOffset::new(1)), Selection::caret(ByteOffset::new(3))], 1));

    // Act
    editor.insert_text("(").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "x()\ny()");
    assert_eq!(editor.selections().all().collect::<Vec<Selection>>(), [Selection::caret(ByteOffset::new(2)), Selection::caret(ByteOffset::new(6))]);
    assert_eq!(editor.undo(), Ok(true));
    assert_eq!(editor.snapshot().to_text(), "x(\ny(", "the first undo takes back the closer at every caret");
    assert_eq!(editor.undo(), Ok(true));
    assert_eq!(editor.snapshot().to_text(), "x\ny", "the second undo takes back the opening character at every caret");
}

/// Covers EDITOR-128.
#[test]
fn undo_when_a_pair_was_inserted_should_take_back_the_closer_then_the_opening_character() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");

    // Act
    let first = editor.undo();
    let after_first = (editor.snapshot().to_text(), editor.selection());
    let second = editor.undo();

    // Assert
    assert_eq!((first, after_first), (Ok(true), ("(".to_owned(), Selection::caret(ByteOffset::new(1)))), "the first undo takes back only the closer");
    assert_eq!((second, editor.snapshot().to_text()), (Ok(true), String::new()), "the second undo takes back the opening character");
    assert!(!editor.can_undo());
}

/// Covers EDITOR-128.
#[test]
fn redo_when_a_pair_insertion_was_undone_should_replay_the_opening_character_then_the_closer() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.undo().expect("the undo applies");
    editor.undo().expect("the undo applies");

    // Act
    let first = editor.redo();
    let after_first = editor.snapshot().to_text();
    let second = editor.redo();

    // Assert
    assert_eq!((first, after_first), (Ok(true), "(".to_owned()));
    assert_eq!((second, editor.snapshot().to_text()), (Ok(true), "()".to_owned()));
    assert!(!editor.can_redo());
}

/// Covers EDITOR-128 and EDITOR-069.
#[test]
fn undo_when_a_paired_opening_character_follows_typed_text_should_not_take_back_that_text_with_it() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    for typed in ["w", "o", "r", "d", "("] {
        editor.insert_text(typed).expect("the edit applies");
    }

    // Act
    let texts: Vec<String> = (0..3)
        .map(|_| {
            editor.undo().expect("the undo applies");
            editor.snapshot().to_text()
        })
        .collect();

    // Assert
    assert_eq!(texts, ["word(", "word", ""], "the closer, the opening character and the word are three steps");
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_the_inserted_closer_is_typed_should_step_over_it() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("()".to_owned(), Selection::caret(ByteOffset::new(2))));
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_the_inserted_closing_quote_is_typed_should_step_over_it() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("\"").expect("the edit applies");

    // Act
    editor.insert_text("\"").expect("the edit applies");

    // Assert
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("\"\"".to_owned(), Selection::caret(ByteOffset::new(2))));
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_text_was_typed_inside_the_pair_should_still_step_over_the_closer() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.insert_text("a").expect("the edit applies");

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("(a)".to_owned(), Selection::caret(ByteOffset::new(3))));
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_a_line_break_was_typed_inside_the_pair_should_still_step_over_the_closer() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.insert_newline().expect("the edit applies");

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("(\n)".to_owned(), Selection::caret(ByteOffset::new(3))));
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_the_closer_was_already_in_the_file_should_insert_another() {
    // Arrange
    let mut editor = EditorModel::new("()", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_selection(Selection::caret(ByteOffset::new(1)));

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("())".to_owned(), Selection::caret(ByteOffset::new(2))));
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_the_closer_was_already_stepped_over_should_insert_another() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.insert_text(")").expect("the edit applies");

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("())".to_owned(), Selection::caret(ByteOffset::new(3))));
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_the_caret_left_the_pair_by_a_movement_should_insert_another_closer() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.move_caret(Movement::Left, SelectionMode::Move);
    editor.move_caret(Movement::Right, SelectionMode::Move);

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "())");
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_the_caret_left_the_pair_by_a_click_should_insert_another_closer() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.set_selection(Selection::caret(ByteOffset::new(0)));
    editor.set_selection(Selection::caret(ByteOffset::new(1)));

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "())");
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_pairs_are_nested_should_step_over_each_closer_innermost_first() {
    // Arrange
    let cases = [("different kinds", "(", "[", "]", ")", "([])"), ("the same kind", "(", "(", ")", ")", "(())")];

    for (case, outer, inner, inner_closer, outer_closer, expected) in cases {
        let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        editor.insert_text(outer).expect("the edit applies");
        editor.insert_text(inner).expect("the edit applies");

        // Act
        editor.insert_text(inner_closer).expect("the edit applies");
        let after_inner = editor.selection();
        editor.insert_text(outer_closer).expect("the edit applies");

        // Assert
        assert_eq!(after_inner, Selection::caret(ByteOffset::new(3)), "case: {case}");
        assert_eq!((editor.snapshot().to_text(), editor.selection()), (expected.to_owned(), Selection::caret(ByteOffset::new(4))), "case: {case}");
    }
}

/// Covers EDITOR-125.
#[test]
fn insert_text_when_several_carets_are_inside_inserted_pairs_should_step_over_each_closer() {
    // Arrange
    let mut editor = EditorModel::new("x\ny", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_selections(&Selections::from_selections([Selection::caret(ByteOffset::new(1)), Selection::caret(ByteOffset::new(3))], 1));
    editor.insert_text("(").expect("the edit applies");

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "x()\ny()");
    assert_eq!(editor.selections().all().collect::<Vec<Selection>>(), [Selection::caret(ByteOffset::new(3)), Selection::caret(ByteOffset::new(7))]);
}

/// Covers EDITOR-128.
#[test]
fn insert_text_when_stepping_over_a_closer_should_change_no_text_and_add_nothing_to_undo() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    let version = editor.version();

    // Act
    editor.insert_text(")").expect("the edit applies");

    // Assert
    assert_eq!(editor.version(), version);
    assert_eq!(editor.undo(), Ok(true));
    assert_eq!(editor.snapshot().to_text(), "(", "the first undo step left is the closer's insertion");
    assert_eq!(editor.undo(), Ok(true));
    assert_eq!(editor.snapshot().to_text(), "", "the second undo step left is the opening character's insertion");
    assert!(!editor.can_undo());
}

/// Covers EDITOR-126.
#[test]
fn delete_backward_when_the_caret_is_inside_an_empty_inserted_pair_should_delete_both_characters() {
    // Arrange
    let cases = ["(", "[", "{", "\"", "'"];

    for opening in cases {
        let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        editor.insert_text(opening).expect("the edit applies");

        // Act
        editor.delete_backward().expect("the edit applies");

        // Assert
        assert_eq!((editor.snapshot().to_text(), editor.selection()), (String::new(), Selection::caret(ByteOffset::new(0))), "opening: {opening}");
    }
}

/// Covers EDITOR-126.
#[test]
fn delete_backward_when_the_pair_was_already_in_the_file_should_delete_only_the_opening_character() {
    // Arrange
    let mut editor = EditorModel::new("()", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_selection(Selection::caret(ByteOffset::new(1)));

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), ")");
}

/// Covers EDITOR-126.
#[test]
fn delete_backward_when_the_caret_left_and_returned_to_the_pair_should_delete_only_the_opening_character() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.move_caret(Movement::Left, SelectionMode::Move);
    editor.move_caret(Movement::Right, SelectionMode::Move);

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), ")");
}

/// Covers EDITOR-126.
#[test]
fn delete_backward_when_text_was_typed_inside_the_pair_should_delete_one_character() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.insert_text("a").expect("the edit applies");

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("()".to_owned(), Selection::caret(ByteOffset::new(1))));
}

/// Covers EDITOR-126.
#[test]
fn delete_backward_when_several_carets_are_inside_empty_inserted_pairs_should_delete_each_pair() {
    // Arrange
    let mut editor = EditorModel::new("x\ny", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.set_selections(&Selections::from_selections([Selection::caret(ByteOffset::new(1)), Selection::caret(ByteOffset::new(3))], 1));
    editor.insert_text("(").expect("the edit applies");

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "x\ny");
    assert_eq!(editor.selections().all().collect::<Vec<Selection>>(), [Selection::caret(ByteOffset::new(1)), Selection::caret(ByteOffset::new(3))]);
}

/// Covers EDITOR-127.
#[test]
fn insert_newline_when_the_caret_is_between_braces_already_in_the_file_should_open_the_block() {
    // Arrange
    let mut editor = EditorModel::new("    void Run()\n    {}", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selection(Selection::caret(ByteOffset::new(20)));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "    void Run()\n    {\n\n    }");
    assert_eq!(editor.selection(), Selection::caret(ByteOffset::new(21)));
    assert_eq!(editor.selections().primary_virtual_space().head, 8);
}

/// Covers EDITOR-127: blanks between the caret and the braces do not count and go away; anything else counts.
#[test]
fn insert_newline_when_blanks_are_between_the_caret_and_the_braces_should_open_the_block_without_them() {
    // Arrange
    let cases = [
        ("a space on both sides", "{ ¦ }", "{\n¦\n}"),
        ("as formatting leaves it", "{ ¦}", "{\n¦\n}"),
        ("blanks behind the caret only", "{¦ \t}", "{\n¦\n}"),
        ("tabs before the caret", "{\t\t¦}", "{\n¦\n}"),
        ("code before the caret", "{ a; ¦}", "{ a; \n¦}"),
        ("code behind the caret", "{ ¦a; }", "{ \n¦a; }"),
        ("a line break before the caret", "{\n¦ }", "{\n\n¦}"),
    ];

    for (case, marked, expected) in cases {
        let mut editor = EditorModel::new(&marked.replace('¦', ""), LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        editor.set_selection(Selection::caret(ByteOffset::new(marked.find('¦').unwrap_or_default())));

        // Act
        editor.insert_newline().expect("the edit applies");

        // Assert
        let mut text = editor.snapshot().to_text();
        text.insert(editor.selection().head.get(), '¦');
        assert_eq!(text, expected, "case: {case}");
    }
}

/// Covers EDITOR-124 and EDITOR-127.
#[test]
fn insert_newline_when_the_caret_is_between_an_inserted_brace_pair_should_open_the_block() {
    // Arrange
    let mut editor = EditorModel::new("if (ready) ", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selection(Selection::caret(ByteOffset::new(11)));
    editor.insert_text("{").expect("the edit applies");

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "if (ready) {\n\n}");
    assert_eq!(editor.selection(), Selection::caret(ByteOffset::new(13)));
    assert_eq!(editor.selections().primary_virtual_space().head, 4);
}

/// Covers EDITOR-127 and EDITOR-128.
#[test]
fn undo_when_a_block_was_opened_between_braces_should_take_back_the_empty_line_then_the_line_break() {
    // Arrange
    let mut editor = EditorModel::new("    void Run()\n    {}", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selection(Selection::caret(ByteOffset::new(20)));
    editor.insert_newline().expect("the edit applies");

    // Act
    let first = editor.undo();
    let after_first = editor.snapshot().to_text();
    let second = editor.undo();

    // Assert
    assert_eq!((first, after_first), (Ok(true), "    void Run()\n    {\n    }".to_owned()), "the closing brace is directly under the opening one");
    assert_eq!(second, Ok(true));
    assert_eq!((editor.snapshot().to_text(), editor.selection()), ("    void Run()\n    {}".to_owned(), Selection::caret(ByteOffset::new(20))));
    assert!(!editor.can_undo());
}

/// Covers EDITOR-127 and EDITOR-128.
#[test]
fn undo_when_a_brace_was_typed_and_enter_pressed_between_the_pair_should_take_four_steps_back_to_the_typed_line() {
    // Arrange
    let mut editor = EditorModel::new("if (ready) ", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selection(Selection::caret(ByteOffset::new(11)));
    editor.insert_text("{").expect("the edit applies");
    editor.insert_newline().expect("the edit applies");

    // Act
    let texts: Vec<String> = (0..4)
        .map(|_| {
            editor.undo().expect("the undo applies");
            editor.snapshot().to_text()
        })
        .collect();

    // Assert
    assert_eq!(texts, ["if (ready) {\n}", "if (ready) {}", "if (ready) {", "if (ready) "], "the empty line, the line break, the closer, the opening brace");
    assert!(!editor.can_undo());
}

/// Covers EDITOR-127 and EDITOR-128.
#[test]
fn redo_when_a_typed_and_opened_block_was_undone_should_replay_the_four_steps_in_order() {
    // Arrange
    let mut editor = EditorModel::new("if (ready) ", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selection(Selection::caret(ByteOffset::new(11)));
    editor.insert_text("{").expect("the edit applies");
    editor.insert_newline().expect("the edit applies");
    while editor.undo().expect("the undo applies") {}

    // Act
    let texts: Vec<String> = (0..4)
        .map(|_| {
            editor.redo().expect("the redo applies");
            editor.snapshot().to_text()
        })
        .collect();

    // Assert
    assert_eq!(texts, ["if (ready) {", "if (ready) {}", "if (ready) {\n}", "if (ready) {\n\n}"]);
    assert!(!editor.can_redo());
}

/// Covers EDITOR-127 and EDITOR-131.
#[test]
fn insert_newline_when_the_file_is_indented_with_tabs_should_indent_the_closing_brace_with_tabs_and_fill_the_caret_line_on_typing() {
    // Arrange
    let settings = EditorSettings { indentation: Indentation::Tabs, ..EditorSettings::default() };
    let mut editor = EditorModel::new("\t{}", LineEnding::LineFeed, settings);
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selection(Selection::caret(ByteOffset::new(2)));

    // Act
    editor.insert_newline().expect("the edit applies");
    let opened = (editor.snapshot().to_text(), editor.selections().primary_virtual_space().head);
    editor.insert_text("x").expect("the edit applies");

    // Assert
    assert_eq!(opened, ("\t{\n\n\t}".to_owned(), 8));
    assert_eq!(editor.snapshot().to_text(), "\t{\n\t\tx\n\t}");
}

/// Covers EDITOR-127.
#[test]
fn insert_newline_when_several_carets_are_between_braces_should_open_each_block() {
    // Arrange
    let mut editor = EditorModel::new("{}\n{}", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selections(&Selections::from_selections([Selection::caret(ByteOffset::new(1)), Selection::caret(ByteOffset::new(4))], 1));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "{\n\n}\n{\n\n}");
    assert_eq!(editor.selections().all().collect::<Vec<Selection>>(), [Selection::caret(ByteOffset::new(2)), Selection::caret(ByteOffset::new(7))]);
    assert_eq!(editor.selections().virtual_spaces().map(|space| space.head).collect::<Vec<usize>>(), [4, 4]);
}

/// Covers EDITOR-127.
#[test]
fn insert_newline_when_the_caret_is_after_a_closed_brace_pair_should_break_the_line_once() {
    // Arrange
    let mut editor = EditorModel::new("{}", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_selection(Selection::caret(ByteOffset::new(2)));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "{}\n");
}

/// Covers EDITOR-124.
#[test]
fn insert_text_when_the_caret_is_at_the_edge_of_a_comment_a_string_or_inactive_code_should_pair_only_outside_it() {
    // Arrange
    let cases = [
        ("right after a string's closing quote", Classification::STRING, "\"a\" b", 0..3, 3, "\"a\"() b"),
        ("right after a block comment's end", Classification::COMMENT, "/* a */ b", 0..7, 7, "/* a */() b"),
        ("at the end of a line comment", Classification::COMMENT, "// a\nb", 0..4, 4, "// a(\nb"),
        ("at the end of a line of inactive code", Classification::INACTIVE, "x\ny", 0..1, 1, "x(\ny"),
        ("at the end of a line holding a string without its closing quote", Classification::STRING, "\"a\nb", 0..2, 2, "\"a()\nb"),
    ];

    for (case, classification, text, span, caret, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        let update = ClassificationUpdate {
            range: ByteOffset::new(0)..editor.snapshot().length(),
            spans: vec![ClassifiedSpan { range: ByteOffset::new(span.start)..ByteOffset::new(span.end), classification }],
        };
        editor.apply_classification_update(update, editor.version());
        editor.set_selection(Selection::caret(ByteOffset::new(caret)));

        // Act
        editor.insert_text("(").expect("the edit applies");

        // Assert
        assert_eq!(editor.snapshot().to_text(), expected, "case: {case}");
    }
}

/// Covers EDITOR-126.
#[test]
fn delete_backward_when_text_typed_inside_the_pair_was_deleted_again_should_delete_both_characters() {
    // Arrange
    let mut editor = EditorModel::new("", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    editor.insert_text("(").expect("the edit applies");
    editor.insert_text("a").expect("the edit applies");
    editor.delete_backward().expect("the edit applies");

    // Act
    editor.delete_backward().expect("the edit applies");

    // Assert
    assert_eq!((editor.snapshot().to_text(), editor.selection()), (String::new(), Selection::caret(ByteOffset::new(0))));
}

/// Covers EDITOR-127.
#[test]
fn insert_newline_when_the_languages_pairs_do_not_include_braces_should_break_between_braces_once() {
    // Arrange
    let no_pairs: &'static [BracketPair] = &[];
    let parentheses_only: &'static [BracketPair] = &[BracketPair { open: '(', close: ')' }];
    let cases = [("no pairs", no_pairs), ("pairs without braces", parentheses_only)];

    for (case, pairs) in cases {
        let mut editor = EditorModel::new("    {}", LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(pairs);
        let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
        editor.set_indentation_provider(Some(provider));
        editor.set_selection(Selection::caret(ByteOffset::new(5)));

        // Act
        editor.insert_newline().expect("the edit applies");

        // Assert
        assert_eq!((editor.snapshot().to_text(), editor.selection()), ("    {\n    }".to_owned(), Selection::caret(ByteOffset::new(10))), "case: {case}");
    }
}
