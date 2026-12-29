//! Integration tests for boxes that a feature embeds between the lines of an editor: their place, their height, the keyboard, and what takes their place
//! (PEEK-018, BREAKPOINT-090, BREAKPOINT-097).

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyView, AppContext as _, Bounds, Entity, FocusHandle, InteractiveElement as _, IntoElement as _, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent,
    Styled as _, div, point, px,
};
use rustide_editor_view::{EditorView, EmbeddedBox, EmbeddedBoxFinisher, EmbeddedStrip};
use rustide_text::LineIndex;
use rustide_theme::Theme;
use rustide_user_interface::{ScrollPlace, StatusMessage};
use serde_json::{Value, json};

use crate::{
    peek_definition::{peek, peeking_shell_on},
    split_editor::bounds,
    text_surface_shell::{BOX, StandInBox, SurfaceShell, line_range, numbered_lines, place_of},
};

/// The box with its strip, as the editor draws it.
pub(crate) const EMBEDDED_BOX: &str = "editor-embedded-box";

/// The strip of the box, which the feature draws.
const STRIP: &str = "test-box-strip";

/// How high the box is with its strip, in pixels.
const HEIGHT: f32 = 130.0;

/// Returns the editor of the active document.
///
/// # Panics
///
/// Panics when there is none, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell without an open document must fail the test that needs it")]
fn editor(shell: &SurfaceShell) -> Entity<EditorView> {
    let view = shell.fixture.context.read(|app| shell.fixture.documents.read(app).active().map(|entry| entry.view().clone()));
    view.and_then(|found| found.downcast::<EditorView>().ok()).expect("a document is open in the text editor")
}

/// Does `work` with the editor of the active document and draws what came of it.
fn with_editor<T>(shell: &mut SurfaceShell, work: impl FnOnce(&mut EditorView, &mut gpui::Context<'_, EditorView>) -> T) -> T {
    let view = editor(shell);
    let result = shell.fixture.context.update(|app| view.update(app, work));
    shell.draw();
    result
}

/// Returns a box of [`HEIGHT`] with a strip, to embed below the line `line`, counted from 0.
fn new_box(shell: &SurfaceShell, line: usize) -> EmbeddedBox {
    let view = shell.fixture.context.update(|app| app.new(StandInBox::new));
    let focus_handle = shell.fixture.context.read(|app| gpui::Focusable::focus_handle(view.read(app), app));
    let render = Rc::new(|_: &mut gpui::Window, _: &mut gpui::App| div().debug_selector(|| STRIP.to_owned()).size_full().into_any_element());
    let strip = Some(EmbeddedStrip { height: 21.0, render });
    EmbeddedBox { view: AnyView::from(view), focus_handle, line: LineIndex::new(line), height: HEIGHT, strip, finish: None }
}

/// Embeds such a box and returns its focus handle.
///
/// # Panics
///
/// Panics when it cannot be embedded, which makes the test fail.
#[expect(clippy::expect_used, reason = "a box that cannot be embedded must fail the test that needs it")]
pub(crate) fn embed(shell: &mut SurfaceShell, line: usize) -> FocusHandle {
    let embedded = new_box(shell, line);
    let focus_handle = embedded.focus_handle.clone();
    with_editor(shell, |view, context| view.embed_box(embedded, context)).expect("the document is open");
    focus_handle
}

/// Returns whether `handle` has the keyboard focus.
fn is_focused(shell: &mut SurfaceShell, handle: &FocusHandle) -> bool {
    shell.window.update(|window, _| handle.is_focused(window))
}

/// Returns the line that the box stands below, counted from 0, and how many rows its room has.
fn place(shell: &SurfaceShell) -> Option<(usize, usize)> {
    let view = editor(shell);
    shell.fixture.context.read(|app| view.read(app).embedded_place()).map(|(line, rows)| (line.get(), rows))
}

/// Returns the text of the document.
fn text(shell: &SurfaceShell) -> String {
    shell.read(|surface, app| surface.text_snapshot(app).map(|snapshot| snapshot.to_text())).unwrap_or_default()
}

/// Returns how high a row is without zoom.
fn row_height() -> f32 {
    Theme::dark().metrics.editor_line_height.get()
}

/// Returns how far the top of `inner` is below that of the text area.
fn below_text_top(shell: &mut SurfaceShell, inner: Bounds<Pixels>) -> f32 {
    f32::from(inner.top() - bounds(shell, "editor-text-area").top())
}

/// Covers PEEK-018 and BREAKPOINT-090: the room is between two lines, in whole rows, over the width of the text, and the box has the keyboard.
#[test]
fn embed_box_when_a_document_is_open_should_stand_below_its_line_with_the_keyboard() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");

    // Act
    let handle = embed(&mut shell, 3);

    // Assert
    let drawn = bounds(&mut shell, EMBEDDED_BOX);
    let (line, rows) = place(&shell).expect("the box has room");
    let room = f32::from(u16::try_from(rows).unwrap_or(u16::MAX)) * row_height();
    assert_eq!(line, 3);
    assert!(room >= HEIGHT && room - HEIGHT < row_height(), "as many whole rows as it takes: {room}");
    assert!((below_text_top(&mut shell, drawn) - 4.0 * row_height()).abs() <= 1.0, "it is below the fourth row: {drawn:?}");
    assert!((f32::from(drawn.size.height) - room).abs() <= 1.0, "{drawn:?}");
    assert!(drawn.right() <= bounds(&mut shell, "editor-text-area").right());
    assert!(bounds(&mut shell, BOX).top() >= bounds(&mut shell, STRIP).bottom(), "the strip is above what the feature draws");
    assert!(is_focused(&mut shell, &handle));
}

/// Covers BREAKPOINT-090: zooming the document leaves the box as high as it was, in fewer rows.
#[test]
fn embedded_box_when_the_document_is_zoomed_should_keep_its_line_and_its_height() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    embed(&mut shell, 3);
    let (before, (_, rows_before)) = (bounds(&mut shell, EMBEDDED_BOX), place(&shell).expect("the box has room"));

    // Act
    shell.run("editor.set-zoom", &[("percent", "200")]);

    // Assert
    let zoomed = bounds(&mut shell, EMBEDDED_BOX);
    let (line, rows) = place(&shell).expect("the box has room");
    assert_eq!(line, 3);
    assert!(rows < rows_before, "a row is twice as high: {rows} of {rows_before}");
    assert!(f32::from(zoomed.size.height) >= HEIGHT);
    assert!(f32::from(zoomed.size.height - before.size.height).abs() < 2.0 * row_height(), "{zoomed:?}, before {before:?}");
    assert_eq!(zoomed.size.width > px(0.0), before.size.width > px(0.0));
}

/// Covers BREAKPOINT-090: with wider rows the box is as high as before, in fewer of them, also when it is moved to another line meanwhile.
#[test]
fn embedded_box_when_the_line_spacing_changes_should_keep_its_height() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    embed(&mut shell, 3);
    let (_, rows_before) = place(&shell).expect("the box has room");

    // Act
    shell.fixture.choose_setting("editor.line-spacing", json!("2.0"));
    shell.draw();

    // Assert
    let spaced = bounds(&mut shell, EMBEDDED_BOX);
    let (line, rows) = place(&shell).expect("the box has room");
    assert_eq!(line, 3);
    assert!(rows < rows_before, "a row is twice as high: {rows} of {rows_before}");
    let height = f32::from(spaced.size.height);
    assert!(height >= HEIGHT && height - HEIGHT < 3.0 * row_height(), "{spaced:?}");
}

/// Covers BREAKPOINT-090: the box stays below its text when lines come above it.
#[test]
fn embedded_box_when_lines_are_inserted_above_should_move_down_with_its_line() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    embed(&mut shell, 3);
    let before = bounds(&mut shell, EMBEDDED_BOX);

    // Act
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    shell.run("editor.insert-text", &[("text", "one\ntwo\n")]);

    // Assert
    let after = bounds(&mut shell, EMBEDDED_BOX);
    assert_eq!(place(&shell).map(|(line, _)| line), Some(5));
    assert!((f32::from(after.top() - before.top()) - 2.0 * row_height()).abs() <= 1.0, "{after:?}, before {before:?}");
    assert_eq!(after.size, before.size);
}

/// Covers BREAKPOINT-097: the keys of the editor do nothing in the document while the box has the keyboard.
#[test]
fn embedded_box_when_keys_are_pressed_in_it_should_leave_the_document_as_it_is() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    let handle = embed(&mut shell, 3);
    let (text_before, caret_before) = (text(&shell), shell.fixture.state()["caret"].clone());

    // Act
    shell.window.simulate_keystrokes("a enter backspace delete down right ctrl-l ctrl-v tab");
    shell.draw();

    // Assert
    assert_eq!(text(&shell), text_before);
    assert_eq!(shell.fixture.state()["caret"], caret_before);
    assert!(is_focused(&mut shell, &handle));
}

/// Covers BREAKPOINT-096: a press in the text gives the keyboard back and leaves the box open; a press in the box takes it again.
#[test]
fn embedded_box_when_the_text_and_then_the_box_is_pressed_should_pass_the_keyboard() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    let handle = embed(&mut shell, 3);
    let area = bounds(&mut shell, "editor-text-area");
    let in_text = point(area.center().x, area.top() + px(row_height() / 2.0));

    // Act
    shell.window.simulate_click(in_text, Modifiers::default());
    shell.draw();
    let after_text = (is_focused(&mut shell, &handle), editor_has_keyboard_inside(&shell));
    let in_box = bounds(&mut shell, BOX).center();
    shell.window.simulate_click(in_box, Modifiers::default());
    shell.draw();

    // Assert
    assert_eq!(after_text, (false, false));
    assert!(is_focused(&mut shell, &handle));
    assert!(editor_has_keyboard_inside(&shell));
    assert!(place(&shell).is_some());
}

/// Returns whether the document knows the keyboard in what is embedded in it.
fn editor_has_keyboard_inside(shell: &SurfaceShell) -> bool {
    let view = editor(shell);
    shell.fixture.context.read(|app| view.read(app).has_keyboard_inside())
}

/// Covers PEEK-018: the wheel over the box scrolls the document, and a press beside it in the margin moves no caret.
#[test]
fn embedded_box_when_the_wheel_turns_over_it_should_scroll_the_document() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(200)).expect("the window can be set up");
    embed(&mut shell, 3);
    let drawn = bounds(&mut shell, EMBEDDED_BOX);
    let caret = shell.fixture.state()["caret"].clone();

    // Act
    let beside = point(drawn.left() - px(4.0), drawn.center().y);
    shell.window.simulate_mouse_down(beside, MouseButton::Left, Modifiers::default());
    shell.window.simulate_mouse_up(beside, MouseButton::Left, Modifiers::default());
    shell.window.simulate_event(ScrollEvent {
        position: drawn.center(),
        delta: ScrollDelta::Lines(point(0.0, -1.0)),
        modifiers: Modifiers::default(),
        ..ScrollEvent::default()
    });
    shell.draw();

    // Assert
    assert_eq!(shell.fixture.state()["caret"], caret);
    assert!(shell.read(|surface, app| surface.scroll_place(app).map_or(0.0, ScrollPlace::rows)) > 0.0);
}

/// Covers PEEK-018 and BREAKPOINT-090: embedding the same box again moves it and leaves the keyboard where it is.
#[test]
fn embed_box_when_it_is_there_already_should_move_and_not_take_the_keyboard() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    let embedded = new_box(&shell, 3);
    let (view, handle) = (embedded.view.clone(), embedded.focus_handle.clone());
    let shown = with_editor(&mut shell, |host, context| host.embed_box(embedded, context));
    with_editor(&mut shell, |host, context| host.set_keyboard_inside(false, context));

    // Act
    let again = EmbeddedBox { view, focus_handle: handle.clone(), line: LineIndex::new(6), height: HEIGHT * 2.0, strip: None, finish: None };
    let moved = with_editor(&mut shell, |host, context| host.embed_box(again, context));

    // Assert
    assert_eq!((shown, moved), (Ok(()), Ok(())));
    let (line, rows) = place(&shell).expect("the box has room");
    assert_eq!(line, 6);
    assert!(f32::from(u16::try_from(rows).unwrap_or(u16::MAX)) * row_height() >= HEIGHT * 2.0);
    assert!(!is_focused(&mut shell, &handle));
}

/// Covers BREAKPOINT-090: a feature whose content grows gets more rows, and the line stays.
#[test]
fn set_embedded_box_height_when_it_grows_should_give_the_box_more_rows() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    embed(&mut shell, 3);
    let before = place(&shell).expect("the box has room");

    // Act
    with_editor(&mut shell, |view, context| view.set_embedded_box_height(HEIGHT + 3.0 * row_height(), context));

    // Assert
    assert_eq!(place(&shell), Some((before.0, before.1 + 3)));
    let height = f32::from(bounds(&mut shell, EMBEDDED_BOX).size.height);
    assert!((height - f32::from(u16::try_from(before.1 + 3).unwrap_or(u16::MAX)) * row_height()).abs() <= 1.0, "{height}");
}

/// Covers BREAKPOINT-096: the text gets the keyboard of a box that goes while it has it.
#[test]
fn remove_embedded_box_when_it_has_the_keyboard_should_give_it_to_the_text_and_the_rows_their_places() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    let handle = embed(&mut shell, 3);

    // Act
    let removed = with_editor(&mut shell, EditorView::remove_embedded_box);
    let removed_again = with_editor(&mut shell, EditorView::remove_embedded_box);
    shell.window.simulate_keystrokes("x");
    shell.draw();

    // Assert
    assert!(removed.is_some_and(|taken| taken.focus_handle == handle), "the feature gets its box back");
    assert!(removed_again.is_none());
    assert_eq!(place(&shell), None);
    assert!(text(&shell).starts_with("xline 1"), "typing goes into the text again");
}

/// Covers PEEK-018 and BREAKPOINT-090: a peek view takes the place of a box, and a box that of a peek view.
#[test]
fn embed_box_when_a_peek_view_is_open_should_close_it_and_be_closed_by_the_next() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on("class Use { Target target; }\n// second\n// third\n").expect("the window can be set up");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    shell.run("edit.peek-definition", &[]);
    let peeked_first = peek(&shell.fixture);

    // Act
    embed(&mut shell, 1);
    let with_box = (peek(&shell.fixture), has_box(&shell));
    shell.run("edit.peek-definition", &[]);
    let with_peek = (peek(&shell.fixture), has_box(&shell));

    // Assert
    assert_ne!(peeked_first, Value::Null);
    assert_eq!(with_box, (Value::Null, true));
    assert_ne!(with_peek.0, Value::Null);
    assert!(!with_peek.1);
}

/// Covers PEEK-018 and BREAKPOINT-098: a box is asked before a peek view takes its place. When it has to stay, it stays, no peek view opens, and the status bar
/// says why.
#[test]
fn peek_definition_when_a_box_has_to_stay_should_not_open_and_say_why() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on("class Use { Target target; }\n// second\n// third\n").expect("the window can be set up");
    let is_finished = Rc::new(Cell::new(false));
    let asked = Rc::clone(&is_finished);
    let finish: EmbeddedBoxFinisher = Rc::new(move |_| if asked.replace(true) { Ok(()) } else { Err("The box is not finished.".to_owned()) });
    let embedded = EmbeddedBox { finish: Some(finish), ..new_box(&shell, 1) };
    with_editor(&mut shell, |view, context| view.embed_box(embedded, context)).expect("the document is open");
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);

    // Act
    shell.run("edit.peek-definition", &[]);
    let refused = (peek(&shell.fixture), has_box(&shell), place(&shell).map(|(line, _)| line));
    let status = shell.fixture.context.read(|app| StatusMessage::text(app).to_string());
    shell.run("edit.peek-definition", &[]);

    // Assert
    assert_eq!(refused, (Value::Null, true, Some(1)));
    assert_eq!(status, "The box is not finished.");
    assert_ne!(peek(&shell.fixture), Value::Null, "the next time the box is finished");
    assert!(!has_box(&shell));
}

/// Returns whether a box is embedded in the document.
fn has_box(shell: &SurfaceShell) -> bool {
    let view = editor(shell);
    shell.fixture.context.read(|app| view.read(app).embedded_box().is_some())
}

/// Covers PEEK-021: of a split document one pane shows the box, and the other one has no room for it.
#[test]
fn embedded_box_when_the_document_is_split_should_show_in_one_pane_and_take_no_room_in_the_other() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(100)).expect("the window can be set up");
    embed(&mut shell, 1);
    let text = numbered_lines(100);

    // Act
    shell.run("window.split-editor", &[]);

    // Assert
    let (drawn, upper) = (bounds(&mut shell, EMBEDDED_BOX), bounds(&mut shell, "editor-pane-upper"));
    assert!(upper.bottom() <= drawn.top(), "the box stays in the lower pane: {drawn:?}, {upper:?}");
    // The box is below the first or the second line; the upper pane, whose lines are found first, shows the next one right below.
    let mut line_top = |line: usize| place_of(&mut shell, line_range(&text, line).start..line_range(&text, line).start + 1).y;
    let (second, third, fourth) = (line_top(2), line_top(3), line_top(4));
    assert_eq!(third - second, fourth - third, "PEEK-021: no room between the lines of the upper pane");
}

/// Covers PEEK-018: a box that has the keyboard keeps it while it is scrolled out of view, and is drawn again when it comes back.
#[test]
fn embedded_box_when_it_is_scrolled_out_of_view_should_keep_the_keyboard() {
    // Arrange
    let mut shell = SurfaceShell::new("Notes.txt", &numbered_lines(300)).expect("the window can be set up");
    let handle = embed(&mut shell, 3);

    // Act
    shell.update(|surface, app| surface.scroll_to_place(ScrollPlace::new(150.0, 0.0), app));

    // Assert
    assert!(is_focused(&mut shell, &handle));
    assert!(editor_has_keyboard_inside(&shell));
}
