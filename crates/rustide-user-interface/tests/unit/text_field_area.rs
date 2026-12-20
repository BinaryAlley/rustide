//! Unit tests for how a text field is laid out and scrolled.

use gpui::{Entity, Focusable as _, TestAppContext, VisualTestContext, hsla, px, size};

use crate::{TextField, TextFieldStyle, list_scroll_bar::ListScrollBar, text_rows::TextRows};

/// Opens a small window that a field with several lines showing `text` fills, with the focus in it.
fn open(text: &str) -> (Entity<TextField>, VisualTestContext) {
    let (field, mut window) = open_large(text);
    window.simulate_resize(size(px(200.0), px(100.0)));
    window.update(|shown, app| shown.focus(&field.focus_handle(app), app));
    window.run_until_parked();
    (field, window)
}

/// Opens a window of the usual size that a field with several lines showing `text` fills.
fn open_large(text: &str) -> (Entity<TextField>, VisualTestContext) {
    let black = hsla(0.0, 0.0, 0.0, 1.0);
    let style = TextFieldStyle { caret: black, caret_width: px(1.0), selection: black };
    let mut context = TestAppContext::single();
    let (field, window) = context.add_window_view(|_, field_context| TextField::with_several_lines(text, style, field_context));
    (field, window.clone())
}

/// Covers TEXTFIELD-025: a new field shows its caret, which is at the end of the text, as it does when it gets another text.
#[test]
fn render_area_when_the_field_is_new_should_show_the_end_of_the_text() {
    // Act
    let (field, window) = open_large(&"line\n".repeat(1_000));

    // Assert
    let (scrolled, furthest) = field.read_with(&window, |shown, _| (shown.scrolling.handle.offset().y, shown.scrolling.handle.max_offset().y));
    assert!(furthest > px(0.0) && scrolled == -furthest, "scrolled {scrolled:?} of {furthest:?}");
}

/// Covers TEXTFIELD-020: another width wraps the lines anew, and the room of the scroll bar is not used for text.
#[test]
fn render_area_when_the_field_gets_wider_should_wrap_the_lines_anew() {
    // Arrange
    let (field, window) = open(&"word ".repeat(200));
    let rows = |read: &VisualTestContext| field.read_with(read, |shown, _| shown.rows.count());
    let narrow = rows(&window);

    // Act
    window.simulate_resize(size(px(400.0), px(100.0)));
    window.run_until_parked();

    // Assert
    assert!(rows(&window) < narrow && rows(&window) > 1, "{narrow} rows, then {}", rows(&window));
    let width = field.read_with(&window, |shown, _| shown.wrapping.as_ref().map(|wrapping| wrapping.width));
    assert_eq!(width, Some(px(400.0 - ListScrollBar::WIDTH - 1.0)), "the rest is for the scroll bar and the caret");
}

/// Covers TEXTFIELD-026: in a long line without spaces, a key moves every row after it. Those far away follow in later frames, and in the end all are right.
#[test]
fn render_area_when_a_change_moves_many_rows_should_work_them_out_in_later_frames() {
    // Arrange
    let (field, mut window) = open(&"x".repeat(100_000));
    window.simulate_keystrokes("ctrl-home");

    // Act
    window.simulate_input("y");
    let mut frames = 0;
    while frames < 100 && field.read_with(&window, |shown, _| !shown.rows.is_checked()) {
        window.update(|shown, app| {
            shown.refresh();
            shown.draw(app).clear(app);
        });
        frames += 1;
    }

    // Assert
    assert!((2..100).contains(&frames), "{frames} frames");
    let (rows, expected) = field.read_with(&window, |shown, app| {
        let wrapping = shown.wrapping.as_ref().expect("the field was drawn");
        (shown.rows.clone(), TextRows::of(shown.text(), wrapping.row_length(app)))
    });
    assert_eq!(rows, expected);
}
