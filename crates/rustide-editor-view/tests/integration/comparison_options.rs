//! Integration tests for the options of a comparison (COMPARE-004, COMPARE-025, COMPARE-043, COMPARE-061, COMPARE-090, COMPARE-093).

use gpui::Entity;
use rustide_commands::CommandOutcome;
use rustide_editor_view::ComparisonDocument;
use rustide_text::ComparedSide;
use rustide_user_interface::StateRegistry;
use serde_json::Value;

use crate::{
    comparison_document::{compare, compare_three, open_main_window, place, side},
    editor_fixture::EditorFixture,
};

/// The command that switches whether white space at the ends of lines counts.
const TOGGLE_IGNORE_TRIM_WHITESPACE: &str = "comparison.toggle-ignore-trim-whitespace";

/// The command that switches whether both sides scroll together.
const TOGGLE_SYNCHRONIZED_VIEWS: &str = "comparison.toggle-synchronized-views";

/// Returns what the state of the active comparison says under `field`.
fn told(fixture: &EditorFixture, field: &str) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "comparison.active")).and_then(|state| state.get(field).cloned()).unwrap_or_default()
}

/// Covers COMPARE-004, COMPARE-025, COMPARE-090 and COMPARE-101: at first white space at both ends of a line is ignored, and what is hidden is told.
#[test]
fn open_when_lines_differ_only_in_white_space_at_their_ends_should_tell_how_many() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let comparison = compare(&fixture, "start\nend\nin side\nother", "\tstart\nend  \nin  side\nother").expect("the comparison opens").1;

    // Assert
    let state = ["ignoresTrimWhitespace", "differenceCount", "hiddenLineCount", "message"].map(|field| told(&fixture, field));
    assert_eq!(state, [Value::from(true), 1.into(), 2.into(), Value::Null], "white space within a line counts");
    let tooltip = fixture.context.read(|app| comparison.read(app).counts_tooltip(app));
    assert_eq!(tooltip.as_deref(), Some("2 more lines differ only in white space at their start or end"));
}

/// Covers COMPARE-004, COMPARE-056 and COMPARE-093: the option takes effect at once, and the caret and the unsaved text stay.
#[test]
fn toggle_ignore_trim_whitespace_when_run_should_compare_anew() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare(&fixture, "one\ntwo\nthree\nfour", "\tone\ntwo\nthree\nother").expect("the comparison opens").1;
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "3")]), CommandOutcome::Completed);
    assert_eq!(fixture.run("editor.insert-text", &[("text", " ")]), CommandOutcome::Completed);
    fixture.wait_for_structure();
    let kept = || (place(&fixture, &comparison), side(&fixture, &comparison, ComparedSide::Right).map(|(text, _, _)| text));
    let before = kept();
    let counts = || ["ignoresTrimWhitespace", "differenceCount", "hiddenLineCount"].map(|field| told(&fixture, field));
    let hidden = counts();

    // Act
    let shown = [1, 2].map(|_| {
        let outcome = fixture.run(TOGGLE_IGNORE_TRIM_WHITESPACE, &[]);
        fixture.wait_for_structure();
        (outcome, counts(), kept())
    });

    // Assert
    assert_eq!(hidden, [Value::from(true), 1.into(), 2.into()]);
    let [(first, counted, first_kept), (second, ignored, second_kept)] = shown;
    assert_eq!((first, second), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(ignored, hidden);
    assert_eq!(counted, [Value::from(false), 2.into(), 0.into()]);
    assert_eq!([first_kept, second_kept], [before.clone(), before]);
}

/// Covers COMPARE-025 and COMPARE-061: texts that are equal but for such white space say so in the open, with the way to show it.
#[test]
fn message_when_only_white_space_at_the_ends_of_lines_differs_should_say_so() {
    // Arrange
    let cases = [
        ("one\ntwo", "one \ntwo", "The texts are the same. Only white space at the start or end of 1 line differs."),
        ("one\ntwo", " one\n two", "The texts are the same. Only white space at the start or end of 2 lines differs."),
        (
            "one\r\ntwo\r\n",
            "one\n two\n",
            "The texts are the same. Only the line endings, CRLF and LF, and white space at the start or end of 1 line differ.",
        ),
    ];

    for (earlier, now, expected) in cases {
        let mut fixture = EditorFixture::new().expect("the shell can be set up");
        let comparison = compare(&fixture, earlier, now).expect("the comparison opens").1;
        let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");

        // Act
        let message = told(&fixture, "message");

        // Assert
        assert_eq!((message, told(&fixture, "differenceCount")), (expected.into(), 0.into()));
        let show_them = window.debug_bounds("comparison-show-white-space").expect("the link is drawn");
        window.simulate_click(show_them.center(), gpui::Modifiers::none());
        fixture.wait_for_structure();
        assert!(told(&fixture, "differenceCount") != 0, "the link shows what was hidden");
    }
}

/// Returns how far the left and the right text are scrolled, in rows, and their zoom.
fn seen(fixture: &EditorFixture, comparison: &Entity<ComparisonDocument>) -> [(f32, Option<u16>); 2] {
    fixture.context.read(|app| comparison.read(app).scrolled(app)).map(|(top, _, zoom)| (top, zoom))
}

/// Covers COMPARE-043, COMPARE-044 and COMPARE-101: each side scrolls by itself, with one zoom, until both are brought together to the side with the keyboard.
#[test]
fn toggle_synchronized_views_when_run_should_let_each_side_scroll_by_itself() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let lines = "line\n".repeat(300);
    let comparison = compare(&fixture, &format!("old\n{lines}gone\n{lines}"), &format!("new\n{lines}{lines}")).expect("the comparison opens").1;
    let window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    let scroll = |rows: usize| {
        for _ in 0..rows {
            assert_eq!(fixture.run("editor.scroll-line-down", &[]), CommandOutcome::Completed);
        }
        seen(&fixture, &comparison)
    };
    let together = scroll(20);

    // Act
    let outcome = fixture.run(TOGGLE_SYNCHRONIZED_VIEWS, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(told(&fixture, "synchronizesViews"), false);
    let [(left_before, _), (right_before, _)] = together;
    assert!(left_before > 0.0 && left_before.to_bits() == right_before.to_bits());
    let [(left, _), (right, _)] = scroll(50);
    assert!(left.to_bits() == left_before.to_bits() && right > right_before, "only the side with the keyboard moved: {left} and {right}");
    assert_eq!(fixture.run("editor.set-zoom", &[("percent", "120")]), CommandOutcome::Completed);
    let [(_, left_zoom), (_, right_zoom)] = seen(&fixture, &comparison);
    assert_eq!((left_zoom, right_zoom), (Some(120), Some(120)), "the zoom is one for both");

    assert_eq!(fixture.run("comparison.next-difference", &[]), CommandOutcome::Completed);
    window.run_until_parked();
    let [(left_there, _), (right_there, _)] = seen(&fixture, &comparison);
    assert!(left_there > left && left_there.to_bits() == right_there.to_bits(), "a step to a difference brings both there: {left_there} and {right_there}");

    let apart = scroll(10);
    assert_eq!(fixture.run(TOGGLE_SYNCHRONIZED_VIEWS, &[]), CommandOutcome::Completed);
    let with_keyboard = match fixture.context.read(|app| comparison.read(app).keyboard_side()) {
        ComparedSide::Left => apart[0],
        ComparedSide::Right => apart[1],
    };
    assert_ne!(apart[0], apart[1]);
    assert_eq!(seen(&fixture, &comparison), [with_keyboard; 2]);
}

/// Covers COMPARE-053: both texts in one editor are always scrolled as one.
#[test]
fn toggle_synchronized_views_when_both_texts_are_in_one_editor_should_change_nothing() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let lines = "line\n".repeat(300);
    let comparison = compare(&fixture, &format!("old\n{lines}"), &format!("new\n{lines}")).expect("the comparison opens").1;
    let _window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    assert_eq!(fixture.run("comparison.show-inline", &[]), CommandOutcome::Completed);
    assert_eq!(fixture.run(TOGGLE_SYNCHRONIZED_VIEWS, &[]), CommandOutcome::Completed);

    // Act
    let outcome = fixture.run("editor.scroll-line-down", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let [left, right] = seen(&fixture, &comparison);
    assert!(left.0 > 0.0);
    assert_eq!(left, right);
}

/// Covers COMPARE-021: the options have keys.
#[test]
fn keys_when_pressed_in_a_comparison_should_switch_the_option() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let comparison = compare_three(&fixture).expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");

    for (keys, option) in [("ctrl-\\ ctrl-space", "ignoresTrimWhitespace"), ("ctrl-\\ ctrl-down", "synchronizesViews")] {
        // Act
        window.simulate_keystrokes(keys);
        window.run_until_parked();

        // Assert
        assert_eq!(told(&fixture, option), false, "{option}");
    }
}