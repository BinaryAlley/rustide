//! Hostile-input tests for `rustide-editor`: texts and positions that no well-behaved caller produces.

use rustide_editor::{
    BraceIndentationProvider, BraceStructureProvider, CompletionHistory, CompletionMode, CompletionOpening, CompletionSelection, CompletionSession, DisplayMap,
    DisplayRow, EditorModel, EditorSettings, IndentationProvider, Movement, Selection, SelectionMode, StructureProvider,
    fixtures::{CompletionListFixture, CompletionListOverrides},
};
use rustide_language::fixtures::{CompletionItemFixture, CompletionItemOverrides};
use rustide_testkit::Override;
use rustide_text::{ByteOffset, LineEnding, LineIndex, TextSnapshot, TextVersion};

#[test]
fn regions_when_braces_nest_very_deeply_should_find_every_pair() {
    // Arrange
    let depth = 5_000;
    let text = format!("{}{}", "{\n".repeat(depth), "}\n".repeat(depth));
    let snapshot = TextSnapshot::new(&text, TextVersion::default());

    // Act
    let regions = BraceStructureProvider.regions(&snapshot);

    // Assert
    assert_eq!(regions.len(), depth);
}

#[test]
fn regions_when_text_is_unterminated_or_unbalanced_should_not_fail() {
    // Arrange
    let cases = ["/* {\n\n", "\"{\n\n}", "'", "@\"", "}}}}{{{{\n", "\u{0}{\u{0}\n}\u{feff}", "'\\", "/", "//"];

    for text in cases {
        // Act
        let regions = BraceStructureProvider.regions(&TextSnapshot::new(text, TextVersion::default()));

        // Assert
        assert!(regions.len() <= 1, "text: {text:?} gave {regions:?}");
    }
}

#[test]
fn display_map_when_ranges_lie_past_the_end_or_are_inverted_should_stay_consistent() {
    // Arrange
    let hidden =
        [LineIndex::new(usize::MAX)..=LineIndex::new(usize::MAX), LineIndex::new(5)..=LineIndex::new(2), LineIndex::new(1)..=LineIndex::new(usize::MAX)];

    // Act
    let display = DisplayMap::new(4, hidden);

    // Assert
    assert_eq!(display.row_count(), 1);
    assert_eq!(display.line_of_row(DisplayRow::new(usize::MAX)), LineIndex::new(0));
    assert_eq!(display.row_of_line(LineIndex::new(usize::MAX)), DisplayRow::new(0));
}

#[test]
fn editor_model_when_selections_and_pages_are_out_of_range_should_stay_inside_the_text() {
    // Arrange
    let mut editor = EditorModel::new("a\nb\u{1f600}", LineEnding::LineFeed, EditorSettings { tab_size: 0, indent_size: 0, ..EditorSettings::default() });

    // Act
    editor.set_selection(Selection::new(ByteOffset::new(usize::MAX), ByteOffset::new(5)));
    let clamped = editor.selection();
    editor.move_caret(Movement::PageDown(usize::MAX), SelectionMode::Move);
    editor.move_caret(Movement::PageUp(usize::MAX), SelectionMode::Extend);
    let indented = editor.indent();

    // Assert
    assert_eq!(clamped, Selection::new(ByteOffset::new(7), ByteOffset::new(3)));
    assert_eq!(indented, Ok(()));
    assert!(editor.snapshot().is_character_boundary(editor.selection().head));
}

#[test]
fn editor_model_when_a_line_is_one_megabyte_long_should_edit_at_its_end() {
    // Arrange
    let text = "x".repeat(1_000_000);
    let mut editor = EditorModel::new(&text, LineEnding::LineFeed, EditorSettings::default());
    editor.move_caret(Movement::DocumentEnd, SelectionMode::Move);

    // Act
    let typed = editor.insert_text("y");
    editor.move_caret(Movement::WordLeft, SelectionMode::Move);

    // Assert
    assert_eq!(typed, Ok(()));
    assert_eq!(editor.selection(), Selection::caret(ByteOffset::new(0)));
    assert_eq!(editor.caret_character_column(), 0);
}

/// Covers COMPLETION-043 for typed or pasted text that no name contains.
#[test]
fn set_filter_text_when_the_word_holds_characters_no_name_has_should_keep_the_previous_matches_with_nothing_bold() {
    // Arrange
    let mut item_fixture = CompletionItemFixture::default();
    let items = ["Plant", "plot", "Action"].map(|name| {
        item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        })
    });
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides {
        items: Override::Fixed(items.into()),
        is_suggestion_mode_required: Override::Fixed(false),
        ..CompletionListOverrides::default()
    });
    let history = CompletionHistory::new();
    let opened = CompletionSession::open(list, "pl", CompletionOpening::Typed, CompletionMode::Completion, &history);
    let cases = [
        ("a NUL character", "pl\0".to_owned()),
        ("a four-byte character", "pl\u{1F980}".to_owned()),
        ("a combining character", "ple\u{301}".to_owned()),
        ("a byte-order mark", "pl\u{FEFF}".to_owned()),
        ("a line break", "pl\r\n".to_owned()),
        ("one megabyte of letters", format!("pl{}", "x".repeat(1_000_000))),
    ];

    for (case, filter_text) in cases {
        let mut session = opened.clone();

        // Act
        session.set_filter_text(&filter_text, &history);

        // Assert
        let names: Vec<&str> = session.shown_items().iter().filter_map(|shown| session.item(shown)).map(|item| item.display_text.as_str()).collect();
        assert_eq!(names, ["plot", "Plant"], "case: {case}");
        assert!(session.shown_items().iter().all(|shown| shown.matched_ranges.is_empty()), "case: {case}");
        assert_eq!(session.selection(), Some(CompletionSelection::Soft(0)), "case: {case}");
    }
}

/// Covers COMPLETION-041 for names whose letters change length with their case.
#[test]
fn open_when_a_name_changes_length_with_its_case_should_report_ranges_on_its_character_boundaries() {
    // Arrange
    let cases = [
        ("a dotted capital I", "\u{130}s", "\u{130}stanbul", 0..3),
        ("a sharp s", "Stra\u{DF}", "Stra\u{DF}e", 0..6),
        ("a title-case digraph", "\u{1C5}e", "\u{1C5}emal", 0..3),
    ];
    let mut item_fixture = CompletionItemFixture::default();
    let mut list_fixture = CompletionListFixture::default();

    for (case, filter_text, name, expected) in cases {
        let item = item_fixture.create_with(CompletionItemOverrides {
            display_text: Override::Fixed(name.to_owned()),
            is_from_unimported_namespace: Override::Fixed(false),
            is_preselected: Override::Fixed(false),
            ..CompletionItemOverrides::default()
        });
        let list = list_fixture.create_with(CompletionListOverrides {
            items: Override::Fixed(vec![item]),
            is_suggestion_mode_required: Override::Fixed(false),
            ..CompletionListOverrides::default()
        });

        // Act
        let session = CompletionSession::open(list, filter_text, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

        // Assert
        assert_eq!(session.shown_items().first().map(|shown| shown.matched_ranges.clone()), Some(vec![expected]), "case: {case}");
    }
}

/// Covers COMPLETION-033 and COMPLETION-043 for a word of one megabyte.
#[test]
fn open_when_filter_text_is_a_megabyte_long_should_select_only_a_shown_item() {
    // Arrange
    let mut list_fixture = CompletionListFixture::default();
    let list = list_fixture.create_with(CompletionListOverrides { is_suggestion_mode_required: Override::Fixed(false), ..CompletionListOverrides::default() });
    let filter_text = "a".repeat(1_000_000);

    // Act
    let session = CompletionSession::open(list, &filter_text, CompletionOpening::Typed, CompletionMode::Completion, &CompletionHistory::new());

    // Assert
    let position = session.selection().map(|selection| match selection {
        CompletionSelection::Full(position) | CompletionSelection::Soft(position) => position,
    });
    assert!(
        position.is_none_or(|position| position < session.shown_items().len()),
        "selection {:?} of {} shown items",
        session.selection(),
        session.shown_items().len()
    );
}

/// Covers EDITOR-129.
#[test]
fn indentation_when_braces_nest_very_deeply_should_be_one_level_deeper_than_the_innermost_brace_line() {
    // Arrange
    let depth = 5_000;
    let text = format!("{}\n{}", "{\n".repeat(depth), "}\n".repeat(depth));
    let snapshot = TextSnapshot::new(&text, TextVersion::default());
    let settings = EditorSettings::default();

    // Act
    let indentation = BraceIndentationProvider::default().indentation(&snapshot, LineIndex::new(depth), &settings);

    // Assert
    assert_eq!(indentation, 4);
}

/// Covers EDITOR-129.
#[test]
fn indentation_when_text_is_unterminated_or_unbalanced_should_give_the_left_edge_or_one_level() {
    // Arrange
    let provider = BraceIndentationProvider::default();
    let settings = EditorSettings::default();
    let cases = ["/* {\n\n", "\"{\n\n}", "'", "@\"", "}}}}{{{{\n", "\u{0}{\u{0}\n}\u{feff}", "'\\", "/", "//", "", "{", "}\n\n"];

    for text in cases {
        let snapshot = TextSnapshot::new(text, TextVersion::default());
        for line in 0..snapshot.line_count() {
            // Act
            let indentation = provider.indentation(&snapshot, LineIndex::new(line), &settings);

            // Assert
            assert!(indentation == 0 || indentation == settings.indent_size, "text: {text:?}, line {line} gave {indentation}");
        }
    }
}
