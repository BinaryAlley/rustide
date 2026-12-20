//! Integration tests for the marks of the symbol at the caret: when they are asked for, when they go, and their setting (specs/editor/symbol-highlights.md).

use std::{sync::Arc, time::Duration};

use gpui::Quad;
use rustide_language::{LanguageServiceError, SymbolHighlight, SymbolHighlightKind, fixtures::FakeLanguageService};
use rustide_user_interface::LanguageKnowledge;
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{ColorOf, SurfaceShell, offsets, surface_of},
};

/// The setting of the marks.
const HIGHLIGHT_SYMBOL: &str = "editor.highlight-symbol-references";

/// A file of our own with the type `Cart` at 7, 18 and 33, and other names at 23 and 38. The caret is in no name when it opens.
const SAMPLE: &str = "\nclass Cart\n{\n    Cart cart;\n    Cart other;\n}\n";

/// Returns the editor with [`SAMPLE`] open and a language that knows `Cart` as a symbol.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn editor_with_symbols() -> Result<(EditorFixture, Arc<FakeLanguageService>), String> {
    let fixture = EditorFixture::new()?;
    let service = Arc::new(FakeLanguageService::default());
    service.highlight_name("Cart");
    fixture.classify_csharp_semantically_with(&service);
    fixture.open("Cart.cs", SAMPLE)?;
    Ok((fixture, service))
}

/// Selects the text from `anchor` to `head`.
fn select(fixture: &EditorFixture, anchor: usize, head: usize) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    fixture.settle();
}

/// Lets the clock go on by `milliseconds`.
fn wait(fixture: &EditorFixture, milliseconds: u64) {
    fixture.context.executor().advance_clock(Duration::from_millis(milliseconds));
    fixture.context.run_until_parked();
}

/// Returns the marks in view, as automation reads them.
fn marks(fixture: &EditorFixture) -> Value {
    fixture.state().pointer("/symbolHighlights/symbol").cloned().unwrap_or_default()
}

/// Returns the marks of `Cart` in [`SAMPLE`].
fn marks_of_cart() -> Value {
    json!([
        { "start": 7, "end": 11, "kind": "definition" },
        { "start": 18, "end": 22, "kind": "reference" },
        { "start": 33, "end": 37, "kind": "reference" },
    ])
}

/// Covers SYMHIGH-001, SYMHIGH-003 and SYMHIGH-022.
#[test]
fn set_selection_when_the_caret_rests_in_a_name_should_mark_the_symbol_after_200_milliseconds() {
    let cases = [("in the name", 20), ("before it", 18), ("behind it", 22), ("in the declaration", 8)];
    for (case, caret) in cases {
        // Arrange
        let (fixture, service) = editor_with_symbols().expect("the file opens");

        // Act
        select(&fixture, caret, caret);
        wait(&fixture, 199);
        let too_early = (marks(&fixture), service.highlight_calls().len());
        wait(&fixture, 1);

        // Assert
        assert_eq!(too_early, (json!([]), 0), "case: {case}");
        assert_eq!(marks(&fixture), marks_of_cart(), "case: {case}");
        let calls = service.highlight_calls();
        assert_eq!(calls.iter().map(|(document, _, position)| (*document, position.get())).collect::<Vec<_>>(), [(0, caret)], "case: {case}");
    }
}

/// Covers SYMHIGH-001 and SYMHIGH-003: what changes nothing, and what takes the marks away at once.
#[test]
fn set_selection_when_a_symbol_is_marked_should_keep_the_marks_only_in_its_places() {
    let cases = [
        ("another marked place", 34, 34, true),
        ("the whole name, as by a double click", 18, 22, true),
        ("a part of another place", 35, 34, true),
        ("another name", 24, 24, false),
        ("no name", 13, 13, false),
        ("more than the name", 18, 23, false),
        ("several lines", 18, 34, false),
    ];
    for (case, anchor, head, is_kept) in cases {
        // Arrange
        let (fixture, service) = editor_with_symbols().expect("the file opens");
        select(&fixture, 20, 20);
        wait(&fixture, 200);

        // Act
        select(&fixture, anchor, head);

        // Assert
        assert_eq!(marks(&fixture), if is_kept { marks_of_cart() } else { json!([]) }, "case: {case}");
        wait(&fixture, 1_000);
        assert_eq!(marks(&fixture), if is_kept { marks_of_cart() } else { json!([]) }, "case: {case}, later");
        assert!(!is_kept || service.highlight_calls().len() == 1, "case: {case}: what is marked is not asked for again");
    }
}

/// Covers SYMHIGH-001: a double click on a name that is not marked yet asks for it too.
#[test]
fn set_selection_when_a_name_is_selected_should_mark_its_symbol() {
    // Arrange
    let (fixture, _service) = editor_with_symbols().expect("the file opens");

    // Act
    select(&fixture, 18, 22);
    wait(&fixture, 200);

    // Assert
    assert_eq!(marks(&fixture), marks_of_cart());
    assert_eq!(fixture.state().pointer("/symbolHighlights/selection/count"), Some(&json!(3)), "the variable is written alike");
}

/// Covers SYMHIGH-003: an edit takes the marks away, and the new text is asked about.
#[test]
fn insert_text_when_a_symbol_is_marked_should_take_the_marks_away_and_ask_again() {
    // Arrange
    let (fixture, service) = editor_with_symbols().expect("the file opens");
    select(&fixture, 7, 7);
    wait(&fixture, 200);

    // Act
    fixture.run("editor.insert-text", &[("text", " ")]);
    let after_the_edit = marks(&fixture);
    wait(&fixture, 200);

    // Assert
    assert_eq!(after_the_edit, json!([]));
    assert_eq!(marks(&fixture).pointer("/0"), Some(&json!({ "start": 8, "end": 12, "kind": "definition" })));
    let asked: Vec<String> = service.highlight_calls().into_iter().map(|(_, snapshot, _)| snapshot.to_text()).collect();
    assert_eq!(asked, [SAMPLE.to_owned(), SAMPLE.replace("class ", "class  ")]);
}

/// Covers SYMHIGH-005 and AGENTS.md rule 25: what nobody needs is cancelled, and its late answer marks nothing.
#[test]
fn answer_when_the_caret_has_left_or_the_text_has_changed_should_mark_nothing() {
    type Leaving = fn(&EditorFixture);
    let cases: [(&str, Leaving); 4] = [
        ("the caret left", |fixture| select(fixture, 13, 13)),
        ("the text was edited", |fixture| {
            fixture.run("editor.insert-text", &[("text", "x")]);
        }),
        ("the marks were switched off", |fixture| fixture.choose_setting(HIGHLIGHT_SYMBOL, json!(false))),
        ("another document is shown", |fixture| {
            fixture.open("Other.txt", "nothing\n").expect("the file opens");
        }),
    ];
    for (case, leave) in cases {
        // Arrange
        let (fixture, service) = editor_with_symbols().expect("the file opens");
        service.hold_highlights();
        select(&fixture, 20, 20);
        wait(&fixture, 200);
        let was_waiting = service.highlight_calls().len() == 1 && !service.is_highlight_cancelled(0);

        // Act
        leave(&fixture);
        fixture.settle();
        let is_cancelled = service.is_highlight_cancelled(0);
        service.answer_highlights(0);
        fixture.settle();

        // Assert
        assert!(was_waiting && is_cancelled, "case: {case}");
        assert!(marks(&fixture).as_array().is_none_or(Vec::is_empty), "case: {case}");
    }
}

/// Covers SYMHIGH-003: a document that is shown again gets the marks it was waiting for.
#[test]
fn open_when_a_document_is_shown_again_should_ask_for_its_symbol() {
    // Arrange
    let (fixture, service) = editor_with_symbols().expect("the file opens");
    select(&fixture, 20, 20);
    fixture.open("Other.txt", "nothing\n").expect("the file opens");
    wait(&fixture, 1_000);
    let while_hidden = service.highlight_calls().len();

    // Act
    fixture.open("Cart.cs", SAMPLE).expect("the file opens");
    wait(&fixture, 200);

    // Assert
    assert_eq!((while_hidden, marks(&fixture)), (0, marks_of_cart()));
}

/// Covers SYMHIGH-005: a failure and an answer that makes no sense mark nothing and leave the document as it is.
#[test]
fn answer_when_it_is_of_no_use_should_mark_nothing() {
    let at = |range| SymbolHighlight { range: offsets(range), kind: SymbolHighlightKind::Reference };
    let cases = [
        ("failed", Err(LanguageServiceError::Failed { message: "no answer".to_owned() })),
        ("past the end", Ok(vec![at(18..4_000)])),
        ("over each other", Ok(vec![at(18..22), at(20..24)])),
        ("no symbol", Ok(Vec::new())),
    ];
    for (case, answer) in cases {
        // Arrange
        let (fixture, service) = editor_with_symbols().expect("the file opens");
        service.hold_highlights();
        select(&fixture, 20, 20);
        wait(&fixture, 200);

        // Act
        service.answer_highlights_with(0, answer);
        fixture.settle();

        // Assert
        assert_eq!((marks(&fixture), fixture.text()), (json!([]), SAMPLE.to_owned()), "case: {case}");
        wait(&fixture, 5_000);
        assert_eq!(service.highlight_calls().len(), 1, "case: {case}");
    }
}

/// Covers SYMHIGH-003 and SYMHIGH-005: with new knowledge the symbol is asked for again, and the marks stay until the answer.
#[test]
fn change_when_the_language_knows_more_should_ask_again_and_keep_the_marks_meanwhile() {
    // Arrange
    let (fixture, service) = editor_with_symbols().expect("the file opens");
    select(&fixture, 20, 20);
    wait(&fixture, 200);
    service.hold_highlights();

    // Act
    fixture.context.update(LanguageKnowledge::mark_changed);
    wait(&fixture, 200);
    let meanwhile = marks(&fixture);
    service.answer_highlights_with(1, Ok(vec![SymbolHighlight { range: offsets(18..22), kind: SymbolHighlightKind::Reference }]));
    fixture.settle();

    // Assert
    assert_eq!(meanwhile, marks_of_cart());
    assert_eq!(marks(&fixture), json!([{ "start": 18, "end": 22, "kind": "reference" }]));
}

/// With several carets there is no one symbol.
#[test]
fn run_when_there_are_several_carets_should_mark_no_symbol() {
    // Arrange
    let (fixture, service) = editor_with_symbols().expect("the file opens");
    select(&fixture, 18, 22);

    // Act
    fixture.run("edit.insert-next-matching-caret", &[]);
    wait(&fixture, 1_000);

    // Assert
    assert_eq!((marks(&fixture), service.highlight_calls().len()), (json!([]), 0));
}

/// Covers SYMHIGH-021: the setting takes effect at once, both ways, and says nothing about the marks of a selected text.
#[test]
fn set_setting_when_a_symbol_is_marked_should_take_the_marks_away_and_bring_them_back() {
    // Arrange
    let (fixture, service) = editor_with_symbols().expect("the file opens");
    select(&fixture, 18, 22);
    wait(&fixture, 200);

    // Act
    fixture.choose_setting(HIGHLIGHT_SYMBOL, json!(false));
    wait(&fixture, 1_000);
    let when_off = (marks(&fixture), service.highlight_calls().len());
    let selected = fixture.state().pointer("/symbolHighlights/selection/count").cloned();
    fixture.choose_setting(HIGHLIGHT_SYMBOL, json!(true));
    wait(&fixture, 200);

    // Assert
    assert_eq!((when_off, selected), ((json!([]), 1), Some(json!(3))));
    assert_eq!(marks(&fixture), marks_of_cart());
}

/// Covers SYMHIGH-002, SYMHIGH-004 and SYMHIGH-011: the kinds have their fills and borders, none is in the scroll bar, and the marks of a selected text lie
/// over them.
#[test]
fn set_selection_when_a_name_is_selected_should_paint_the_symbol_under_the_selected_text() {
    // Arrange
    let mut shell = SurfaceShell::new("Other.txt", "nothing\n").expect("the document opens");
    let service = Arc::new(FakeLanguageService::default());
    service.highlight_name("Cart");
    shell.fixture.classify_csharp_semantically_with(&service);
    shell.fixture.open("Cart.cs", SAMPLE).expect("the file opens");
    shell.surface = surface_of(&shell.fixture).expect("the document shows a text");
    shell.draw();
    let (definition, reference): (ColorOf, ColorOf) = (|colors| colors.symbol_definition, |colors| colors.symbol_reference);
    let selected: ColorOf = |colors| colors.selected_text_match;

    // Act
    shell.run("editor.set-selection", &[("anchor", "18"), ("head", "22")]);
    wait(&shell.fixture, 200);
    shell.draw();

    // Assert
    let (definitions, references, over) = (shell.painted(definition), shell.painted(reference), shell.painted(selected));
    assert_eq!((definitions.len(), references.len(), over.len()), (1, 2, 3));
    // A border is painted as a strip along each edge, and the fill is cut off there.
    let is_at_the_same_place = |quad: &Quad| quad.bounds == over[0].bounds;
    let strips = shell.painted(|colors| colors.symbol_definition_border);
    assert!(strips.len() == 4 && strips.iter().chain(&definitions).all(is_at_the_same_place), "{strips:?}");
    let (fill, whole) = (definitions[0].content_mask.bounds, over[0].bounds);
    assert!(whole.left() < fill.left() && fill.right() < whole.right() && whole.top() < fill.top() && fill.bottom() < whole.bottom(), "{fill:?}");
    assert_eq!(shell.painted(|colors| colors.symbol_reference_border).len(), 8);
    let places = [definition, reference, selected].map(|color| shell.place_in_painting(color));
    assert!(places[0].max(places[1]) < places[2], "{places:?}");
}
