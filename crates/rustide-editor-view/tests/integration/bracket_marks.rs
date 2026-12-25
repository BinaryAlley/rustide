//! Integration tests for the marks of the brackets at the carets: where they are, when they change, how they are drawn, and their setting
//! (specs/editor/brackets.md).

use std::{ops::Range, sync::Arc, time::Duration};

use rustide_language::fixtures::FakeLanguageService;
use rustide_syntax::{Classification, fixtures::FakeClassifier};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peeking_fixture_on, run_peek},
    text_surface_shell::{ColorOf, LOWER, SurfaceShell, lower_fill, surface_of},
};

/// The setting of the marks.
const MARK_BRACKETS: &str = "editor.automatic-delimiter-highlighting";

/// The fill of a mark.
const FILL: ColorOf = |colors| colors.matching_bracket;

/// A text with brackets at 1, 3, 5, 7, 8 and 10.
const SAMPLE: &str = "f(a)[{b}(\n)";

/// Lets C# files of `fixture` have brackets, as the coloring of C# would.
fn color_brackets(fixture: &EditorFixture) {
    let classifier = Arc::new(FakeClassifier::default());
    for bracket in ["(", ")", "[", "]", "{", "}"] {
        classifier.classify_word(bracket, Classification::PUNCTUATION);
    }
    fixture.classify_csharp_with(&classifier);
}

/// Returns the editor with the C# file `Shop.cs` open on `text`, whose brackets have their color.
///
/// # Errors
///
/// Returns why the shell could not be set up or the file not be opened.
fn editor_with(text: &str) -> Result<EditorFixture, String> {
    let fixture = EditorFixture::new()?;
    color_brackets(&fixture);
    fixture.open("Shop.cs", text)?;
    fixture.wait_for_classifications();
    Ok(fixture)
}

/// Returns the window with the C# file `Shop.cs` open on `text`, whose brackets have their color, and a language that knows `Cart` as a symbol.
///
/// # Errors
///
/// Returns why the window could not be set up or the file not be opened.
fn window_with(text: &str) -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("Other.txt", "x")?;
    let service = Arc::new(FakeLanguageService::default());
    service.highlight_name("Cart");
    shell.fixture.classify_csharp_semantically_with(&service);
    color_brackets(&shell.fixture);
    shell.fixture.open("Shop.cs", text)?;
    shell.fixture.wait_for_classifications();
    shell.surface = surface_of(&shell.fixture)?;
    shell.draw();
    Ok(shell)
}

/// Selects the text from `anchor` to `head`.
fn select(fixture: &EditorFixture, anchor: usize, head: usize) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
}

/// Returns the marked brackets, as automation reads them.
fn marked(fixture: &EditorFixture) -> Value {
    fixture.state().get("matchingBrackets").cloned().unwrap_or_default()
}

/// Returns what automation reads when the brackets at `offsets` are marked.
fn marks_at(offsets: &[usize]) -> Value {
    offsets.iter().map(|offset| json!({ "start": offset, "end": offset + 1 })).collect()
}

/// Covers BRACKET-010, BRACKET-011, BRACKET-012 and BRACKET-032.
#[test]
fn set_selection_when_the_caret_is_at_a_bracket_should_mark_it_and_its_partner() {
    // Arrange
    let fixture = editor_with(SAMPLE).expect("the file opens");
    let cases: [(&str, Range<usize>, &[usize]); 7] = [
        ("before an opening one", 1..1, &[1, 3]),
        ("behind a closing one, before one without a partner", 4..4, &[1, 3]),
        ("between a closing and an opening one", 8..8, &[5, 7]),
        ("behind the partner on the next line", 11..11, &[8, 10]),
        ("in the middle of a pair", 2..2, &[]),
        ("at no bracket", 0..0, &[]),
        ("with a selection that ends behind one", 0..4, &[]),
    ];

    for (case, selected, expected) in cases {
        // Act
        select(&fixture, selected.start, selected.end);

        // Assert
        assert_eq!(marked(&fixture), marks_at(expected), "case: {case}");
    }
}

/// Covers BRACKET-012: each caret has its marks, a pair at which two carets stand is marked once, and a caret past the end of its line is at no bracket.
#[test]
fn select_column_rectangle_when_there_are_several_carets_should_mark_the_brackets_of_each() {
    // Arrange
    let fixture = editor_with("(a)\n[b]\n{c\n}\n").expect("the file opens");
    let carets_in = |column: &str, last_line: &str| {
        let corners = [("anchorLine", "1"), ("anchorColumn", column), ("headLine", last_line), ("headColumn", column)];
        fixture.run("editor.select-column-rectangle", &corners);
        marked(&fixture)
    };

    // Act
    let before_the_opening = carets_in("1", "4");
    let past_the_end = carets_in("6", "4");

    // Assert
    assert_eq!(before_the_opening, marks_at(&[0, 2, 4, 6, 8, 11]));
    assert_eq!(past_the_end, marks_at(&[]));
    select(&fixture, 8, 8);
    assert_eq!(marked(&fixture), marks_at(&[8, 11]));
}

/// Covers BRACKET-015: the marks follow the text, and a bracket that was typed has them as soon as it has its color.
#[test]
fn insert_text_when_a_closing_bracket_is_typed_should_mark_the_pair() {
    // Arrange
    let fixture = editor_with("f(a\n(b)").expect("the file opens");
    select(&fixture, 3, 3);

    // Act
    fixture.run("editor.insert-text", &[("text", ")")]);
    fixture.wait_for_classifications();
    let typed = marked(&fixture);
    select(&fixture, 5, 5);
    fixture.run("editor.insert-text", &[("text", " ")]);

    // Assert
    assert_eq!(typed, marks_at(&[1, 3]));
    assert_eq!(marked(&fixture), marks_at(&[6, 8]), "moved along with the text at once");
}

/// Covers BRACKET-030: the marks are on by default, and the setting takes effect at once, in the documents in the background too.
#[test]
fn set_setting_when_the_caret_is_at_a_bracket_should_take_the_marks_away_and_bring_them_back() {
    // Arrange
    let fixture = editor_with(SAMPLE).expect("the file opens");
    select(&fixture, 1, 1);
    let first = fixture.active_path().expect("a document is active");
    fixture.open("Other.cs", "()").expect("the file opens");
    fixture.wait_for_classifications();
    let by_default = marked(&fixture);

    // Act
    fixture.choose_setting(MARK_BRACKETS, json!(false));
    let when_off = marked(&fixture);
    fixture.run("window.activate-document", &[("path", &first)]);
    let first_when_off = marked(&fixture);
    fixture.choose_setting(MARK_BRACKETS, json!(true));

    // Assert
    assert_eq!((by_default, when_off, first_when_off), (marks_at(&[0, 1]), json!([]), json!([])));
    assert_eq!(marked(&fixture), marks_at(&[1, 3]));
}

/// Covers BRACKET-013 and BRACKET-014: both brackets have the fill and the border, nothing is in the scroll bar, and the marks lie over those of a symbol and
/// under those of a search. Also covers BRACKET-030 for what is drawn.
#[test]
fn draw_when_the_caret_is_at_a_bracket_should_paint_both_between_the_other_marks() {
    // Arrange
    let mut shell = window_with("Cart(a)\n").expect("the window can be set up");
    let symbol: ColorOf = |colors| colors.symbol_definition;

    // Act
    shell.run("editor.set-selection", &[("anchor", "4"), ("head", "4")]);
    shell.fixture.context.executor().advance_clock(Duration::from_millis(200));
    shell.mark(&LOWER, &[4..5, 6..7]);

    // Assert
    let (fills, searched) = (shell.painted(FILL), shell.painted(lower_fill));
    let places = |quads: &[gpui::Quad]| quads.iter().map(|quad| quad.bounds).collect::<Vec<_>>();
    assert_eq!(fills.len(), 2);
    assert_eq!(places(&fills), places(&searched), "behind the characters, and nowhere else");
    assert_eq!(shell.painted(|colors| colors.matching_bracket_border).len(), 8, "a strip along each edge");
    let order = [symbol, FILL, lower_fill].map(|color| shell.place_in_painting(color));
    assert!(order[0].is_some() && order[0] < order[1] && order[1] < order[2], "{order:?}");
    shell.fixture.choose_setting(MARK_BRACKETS, json!(false));
    shell.draw();
    assert!(shell.painted(FILL).is_empty());
}

/// Covers BRACKET-015: both panes of a split editor show the marks of the caret in the pane with the focus.
#[test]
fn split_editor_when_the_caret_is_at_a_bracket_should_paint_the_marks_in_both_panes() {
    // Arrange
    let mut shell = window_with("(a)\n[b]\n").expect("the window can be set up");
    shell.run("window.split-editor", &[]);

    // Act
    shell.run("editor.set-selection", &[("anchor", "3"), ("head", "3")]);
    let lower = (marked(&shell.fixture), shell.painted(FILL).len());
    shell.run("window.next-split-pane", &[]);
    shell.run("editor.set-selection", &[("anchor", "4"), ("head", "4")]);

    // Assert
    assert_eq!(lower, (marks_at(&[0, 2]), 4));
    assert_eq!((marked(&shell.fixture), shell.painted(FILL).len()), (marks_at(&[4, 6]), 4));
}

/// Covers BRACKET-015 and BRACKET-032: the editor inside the peek view has marks for its own caret, and the document keeps those of its caret.
#[test]
fn peek_definition_when_the_caret_inside_is_at_a_bracket_should_mark_the_pair_there() {
    // Arrange
    let text = "class Use { Target target; }\n";
    let (fixture, _service, _target) = peeking_fixture_on(text).expect("the fixture can be set up");
    color_brackets(&fixture);
    fixture.open("Again.cs", text).expect("the file opens");
    fixture.wait_for_classifications();
    select(&fixture, 12, 12);
    run_peek(&fixture);
    fixture.wait_for_classifications();

    // Act
    select(&fixture, 32, 32);

    // Assert
    assert_eq!(fixture.state().pointer("/peekDefinition/editor/matchingBrackets"), Some(&marks_at(&[32, 53])));
    assert_eq!(marked(&fixture), marks_at(&[]), "the document's own caret is in a name");
}
