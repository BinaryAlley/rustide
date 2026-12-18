//! Integration tests for [`OpeningBraceStyle`].

use std::sync::Arc;

use rustide_editor::{
    BraceIndentationProvider, BracketPair, EditorModel, EditorSettings, Indentation, IndentationProvider, OpeningBraceStyle, Selection, Selections,
};
use rustide_text::{ByteOffset, LineEnding};

/// The pairs C# registers (EDITOR-124's introduction).
const CSHARP_PAIRS: &[BracketPair] = &[
    BracketPair { open: '(', close: ')' },
    BracketPair { open: '[', close: ']' },
    BracketPair { open: '{', close: '}' },
    BracketPair { open: '"', close: '"' },
    BracketPair { open: '\'', close: '\'' },
];

/// A method body of our own whose statement line, `if (true) ` at column 8, waits for its `{`.
const STATEMENT_SAMPLE: &str = "class Shelf\n{\n    void Fill()\n    {\n        if (true) \n    }\n}\n";

/// Where the caret stands at the end of [`STATEMENT_SAMPLE`]'s statement line.
const STATEMENT_END: usize = 54;

/// [`STATEMENT_SAMPLE`] after typing `{` at the statement's end and Enter in the own-line style (EDITOR-127).
const OPENED_SAMPLE: &str = "class Shelf\n{\n    void Fill()\n    {\n        if (true)\n        {\n\n        }\n    }\n}\n";

/// The text of [`OPENED_SAMPLE`] up to the start of its empty line, where the caret goes.
const OPENED_BEFORE_EMPTY_LINE: &str = "class Shelf\n{\n    void Fill()\n    {\n        if (true)\n        {\n";

/// Covers EDITOR-124 and EDITOR-127.
#[test]
fn insert_newline_when_the_style_is_own_line_and_a_typed_brace_follows_a_statement_should_put_both_braces_on_lines_of_their_own() {
    // Arrange
    let mut editor = EditorModel::new(STATEMENT_SAMPLE, LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_opening_brace_style(OpeningBraceStyle::OwnLine);
    editor.set_selection(Selection::caret(ByteOffset::new(STATEMENT_END)));
    editor.insert_text("{").expect("the edit applies");

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), OPENED_SAMPLE, "`if (true)` keeps no trailing space; `{{` and `}}` stand at column 8");
    assert_eq!(editor.selection(), Selection::caret(ByteOffset::new(OPENED_BEFORE_EMPTY_LINE.len())));
    assert_eq!(editor.selections().primary_virtual_space().head, 12, "the caret stands one level deeper than the braces");
}

/// Covers EDITOR-127.
#[test]
fn insert_newline_when_the_style_is_own_line_should_remove_any_white_space_before_the_moved_brace() {
    // Arrange
    let cases = [
        ("no white space", "x{}", 2, "x\n{\n\n}"),
        ("one space", "x {}", 3, "x\n{\n\n}"),
        ("spaces and a tab", "x  \t{}", 5, "x\n{\n\n}"),
        ("an indented line", "    x {}", 7, "    x\n    {\n\n    }"),
    ];

    for (case, text, caret, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
        editor.set_indentation_provider(Some(provider));
        editor.set_opening_brace_style(OpeningBraceStyle::OwnLine);
        editor.set_selection(Selection::caret(ByteOffset::new(caret)));

        // Act
        editor.insert_newline().expect("the edit applies");

        // Assert
        assert_eq!(editor.snapshot().to_text(), expected, "case: {case}");
    }
}

/// Covers EDITOR-127 and EDITOR-131.
#[test]
fn insert_newline_when_the_style_is_own_line_and_the_file_is_indented_with_tabs_should_indent_both_braces_with_tabs() {
    // Arrange
    let settings = EditorSettings { indentation: Indentation::Tabs, ..EditorSettings::default() };
    let mut editor = EditorModel::new("\tif (ready) {}", LineEnding::LineFeed, settings);
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_opening_brace_style(OpeningBraceStyle::OwnLine);
    editor.set_selection(Selection::caret(ByteOffset::new(13)));

    // Act
    editor.insert_newline().expect("the edit applies");
    let opened = (editor.snapshot().to_text(), editor.selections().primary_virtual_space().head);
    editor.insert_text("x").expect("the edit applies");

    // Assert
    assert_eq!(opened, ("\tif (ready)\n\t{\n\n\t}".to_owned(), 8));
    assert_eq!(editor.snapshot().to_text(), "\tif (ready)\n\t{\n\t\tx\n\t}");
}

/// Covers EDITOR-127.
#[test]
fn insert_newline_when_the_style_is_own_line_and_the_brace_already_starts_its_line_should_leave_it_there() {
    // Arrange
    let cases = [("at the left edge", "{}", 1, "{\n\n}"), ("after white space", "    void Run()\n    {}", 20, "    void Run()\n    {\n\n    }")];

    for (case, text, caret, expected) in cases {
        let mut editor = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
        editor.set_indentation_provider(Some(provider));
        editor.set_opening_brace_style(OpeningBraceStyle::OwnLine);
        editor.set_selection(Selection::caret(ByteOffset::new(caret)));

        // Act
        editor.insert_newline().expect("the edit applies");

        // Assert
        assert_eq!(editor.snapshot().to_text(), expected, "case: {case}");
    }
}

/// Covers EDITOR-127.
#[test]
fn insert_newline_when_the_style_is_end_of_line_or_left_unset_should_keep_the_brace_after_the_statement() {
    // Arrange
    let cases = [("the style set to end of line", Some(OpeningBraceStyle::EndOfLine)), ("no style set", None)];

    for (case, style) in cases {
        let mut editor = EditorModel::new("if (ready) {}", LineEnding::LineFeed, EditorSettings::default());
        editor.set_bracket_pairs(CSHARP_PAIRS);
        let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
        editor.set_indentation_provider(Some(provider));
        if let Some(chosen) = style {
            editor.set_opening_brace_style(chosen);
        }
        editor.set_selection(Selection::caret(ByteOffset::new(12)));

        // Act
        editor.insert_newline().expect("the edit applies");

        // Assert
        assert_eq!((editor.snapshot().to_text(), editor.selection()), ("if (ready) {\n\n}".to_owned(), Selection::caret(ByteOffset::new(13))), "case: {case}");
    }
}

/// Covers EDITOR-127.
#[test]
fn insert_newline_when_the_style_is_own_line_and_several_carets_are_between_braces_should_lay_out_each_block() {
    // Arrange
    let mut editor = EditorModel::new("if (a) {}\nif (b) {}", LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_opening_brace_style(OpeningBraceStyle::OwnLine);
    editor.set_selections(&Selections::from_selections([Selection::caret(ByteOffset::new(8)), Selection::caret(ByteOffset::new(18))], 1));

    // Act
    editor.insert_newline().expect("the edit applies");

    // Assert
    assert_eq!(editor.snapshot().to_text(), "if (a)\n{\n\n}\nif (b)\n{\n\n}");
    assert_eq!(editor.selections().all().collect::<Vec<Selection>>(), [Selection::caret(ByteOffset::new(9)), Selection::caret(ByteOffset::new(21))]);
    assert_eq!(editor.selections().virtual_spaces().map(|space| space.head).collect::<Vec<usize>>(), [4, 4]);
}

/// Covers EDITOR-127 and EDITOR-128.
#[test]
fn undo_when_the_style_is_own_line_and_a_typed_brace_was_opened_should_take_four_steps_back_to_the_typed_line() {
    // Arrange
    let mut editor = EditorModel::new(STATEMENT_SAMPLE, LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_opening_brace_style(OpeningBraceStyle::OwnLine);
    editor.set_selection(Selection::caret(ByteOffset::new(STATEMENT_END)));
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
    let expected = [
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {\n        }\n    }\n}\n",
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {}\n    }\n}\n",
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {\n    }\n}\n",
        STATEMENT_SAMPLE,
    ];
    assert_eq!(texts, expected, "the brace layout, the line break, the closer, then the opening brace");
    assert!(!editor.can_undo());
}

/// Covers EDITOR-127 and EDITOR-128.
#[test]
fn redo_when_the_style_is_own_line_and_an_opened_block_was_undone_should_replay_the_four_steps_in_order() {
    // Arrange
    let mut editor = EditorModel::new(STATEMENT_SAMPLE, LineEnding::LineFeed, EditorSettings::default());
    editor.set_bracket_pairs(CSHARP_PAIRS);
    let provider: Arc<dyn IndentationProvider> = Arc::new(BraceIndentationProvider::default());
    editor.set_indentation_provider(Some(provider));
    editor.set_opening_brace_style(OpeningBraceStyle::OwnLine);
    editor.set_selection(Selection::caret(ByteOffset::new(STATEMENT_END)));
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
    let expected = [
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {\n    }\n}\n",
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {}\n    }\n}\n",
        "class Shelf\n{\n    void Fill()\n    {\n        if (true) {\n        }\n    }\n}\n",
        OPENED_SAMPLE,
    ];
    assert_eq!(texts, expected);
    assert!(!editor.can_redo());
}
