//! Integration tests for the marks of a selected text: where they are, when they come and go, and their setting (specs/editor/symbol-highlights.md).

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, point, px};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{ColorOf, LOWER, SurfaceShell, lower_fill},
};

/// The setting of the marks.
const SHOW_MATCHES: &str = "editor.show-selection-matches";

/// A text with the word `cart` four times, in other capitals and in a longer word too.
const SAMPLE: &str = "cart Cart  x\ncarton // CART  y\n";

/// The color of the marks.
const MARK: ColorOf = |colors| colors.selected_text_match;

/// The color of the marks in the scroll bar.
const IN_SCROLL_BAR: ColorOf = |colors| colors.selected_text_match_scroll_bar;

/// Returns how many places are marked, as automation reads it.
fn marked(fixture: &EditorFixture) -> Option<u64> {
    fixture.state().pointer("/symbolHighlights/selection/count").and_then(Value::as_u64)
}

/// Selects the text from `anchor` to `head` and lets the search end.
fn select(fixture: &EditorFixture, anchor: usize, head: usize) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
    fixture.settle();
}

/// Covers SYMHIGH-010, SYMHIGH-012 and SYMHIGH-022: a text in one line counts, whatever its capitals and wherever in a word.
#[test]
fn set_selection_when_a_text_is_selected_should_mark_every_other_place_with_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shop.txt", SAMPLE).expect("the file opens");
    let cases = [
        ("a word", 0, 4, 3),
        ("from its end", 4, 0, 3),
        ("a part of a word", 1, 4, 3),
        ("several lines", 5, 17, 0),
        ("only white space", 9, 11, 0),
        ("a text that is nowhere else", 11, 12, 0),
        ("the word in capitals", 23, 27, 3),
        ("nothing", 2, 2, 0),
    ];

    for (case, anchor, head, expected) in cases {
        // Act
        select(&fixture, anchor, head);

        // Assert
        assert_eq!(marked(&fixture), Some(expected), "case: {case}");
    }
}

/// Covers SYMHIGH-010: characters are counted, not bytes.
#[test]
fn set_selection_when_the_text_is_long_should_mark_places_up_to_200_characters() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let line = format!("{}x\n", "é".repeat(200));
    fixture.open("Long.txt", &line.repeat(2)).expect("the file opens");

    // Act
    select(&fixture, 0, 400);
    let of_200 = marked(&fixture);
    select(&fixture, 0, 401);

    // Assert
    assert_eq!((of_200, marked(&fixture)), (Some(1), Some(0)));
}

/// Covers SYMHIGH-012: more places than the limit are not marked.
#[test]
fn set_selection_when_the_text_is_there_very_often_should_mark_100000_places() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Many.txt", &"e\n".repeat(100_010)).expect("the file opens");

    // Act
    select(&fixture, 0, 1);

    // Assert
    assert_eq!(marked(&fixture), Some(100_000));
}

/// Covers SYMHIGH-010: several carets and a rectangle have no such marks.
#[test]
fn run_when_there_are_several_carets_should_mark_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shop.txt", SAMPLE).expect("the file opens");
    select(&fixture, 0, 4);
    let before = marked(&fixture);

    // Act
    fixture.run("edit.insert-next-matching-caret", &[]);
    fixture.settle();
    let with_two_carets = marked(&fixture);
    let corners = [("anchorLine", "1"), ("anchorColumn", "1"), ("headLine", "1"), ("headColumn", "5")];
    fixture.run("editor.select-column-rectangle", &corners);
    fixture.settle();

    // Assert
    assert_eq!((before, with_two_carets, marked(&fixture)), (Some(3), Some(0), Some(0)));
}

/// Covers SYMHIGH-012: the marks follow the text, and all go when an edit ends the selection.
#[test]
fn insert_text_when_a_text_is_selected_should_take_the_marks_away() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shop.txt", SAMPLE).expect("the file opens");
    select(&fixture, 0, 4);

    // Act
    fixture.run("editor.insert-text", &[("text", "x")]);

    // Assert
    assert_eq!(marked(&fixture), Some(0));
    fixture.settle();
    assert_eq!(marked(&fixture), Some(0));
    select(&fixture, 2, 6);
    assert_eq!(marked(&fixture), Some(2), "the text as it is now is searched");
}

/// Covers SYMHIGH-021: the setting takes effect at once, both ways.
#[test]
fn set_setting_when_a_text_is_selected_should_take_the_marks_away_and_bring_them_back() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Shop.txt", SAMPLE).expect("the file opens");
    select(&fixture, 0, 4);
    let by_default = marked(&fixture);

    // Act
    fixture.choose_setting(SHOW_MATCHES, json!(false));
    fixture.settle();
    let when_off = marked(&fixture);
    select(&fixture, 5, 9);
    let selected_while_off = marked(&fixture);
    fixture.choose_setting(SHOW_MATCHES, json!(true));
    fixture.settle();

    // Assert
    assert_eq!((by_default, when_off, selected_while_off, marked(&fixture)), (Some(3), Some(0), Some(0), Some(3)));
}

/// Covers SYMHIGH-010 and SYMHIGH-011: a double click marks the other places, not the selected one, in the text and in the scroll bar.
#[test]
fn pointer_down_when_a_word_is_double_clicked_should_paint_the_other_places() {
    // Arrange
    let mut shell = SurfaceShell::new("Shop.txt", "cart hay\ncart\n\n\nCartons\n").expect("the document opens");
    shell.mark(&LOWER, &[0..4, 9..13, 16..20]);
    let places: Vec<_> = shell.painted(lower_fill).iter().map(|quad| quad.bounds).collect();
    shell.update(|surface, app| surface.set_marks(&LOWER, None, app));
    let scale = shell.window.update(|window, _| window.scale_factor());
    let middle = places[0].center();
    let position: Point<Pixels> = point(px(middle.x.as_f32() / scale), px(middle.y.as_f32() / scale));

    // Act
    for click_count in [1, 2] {
        let modifiers = Modifiers::none();
        shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
        shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
    }
    shell.draw();

    // Assert
    assert_eq!(shell.fixture.selection(), (0, 4));
    let painted: Vec<_> = shell.painted(MARK).iter().map(|quad| quad.bounds).collect();
    assert_eq!(painted, places[1..]);
    let in_scroll_bar = shell.painted(IN_SCROLL_BAR);
    assert!(!in_scroll_bar.is_empty(), "the scroll bar shows them");
    assert!(in_scroll_bar.iter().all(|mark| mark.bounds.left() > places[0].right()));
}

/// Covers SYMHIGH-013: the marks of a search lie over these, and take their place while the selected text is one of its matches.
#[test]
fn set_marks_when_a_text_is_selected_should_hide_the_marks_only_when_it_is_a_match() {
    // Arrange
    let mut shell = SurfaceShell::new("Shop.txt", SAMPLE).expect("the document opens");
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "4")]);

    // Act
    shell.mark(&LOWER, &[5..8, 14..16]);
    let with_others = shell.painted(MARK).len();
    let (below, above) = (shell.place_in_painting(MARK), shell.place_in_painting(lower_fill));
    shell.mark(&LOWER, &[0..4, 5..9]);
    let as_a_match = (shell.painted(MARK).len(), shell.painted(IN_SCROLL_BAR).len());
    shell.update(|surface, app| surface.set_marks(&LOWER, None, app));

    // Assert
    assert_eq!((with_others, as_a_match, shell.painted(MARK).len()), (3, (0, 0), 3));
    assert!(below.is_some() && below < above, "{below:?} {above:?}");
}
