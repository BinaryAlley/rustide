//! Integration tests for the split editor (specs/editor/split-editor.md): first by command, as automation uses it, then with the pointer in a window.

use std::{path::Path, sync::Arc, time::Duration};

use gpui::{Bounds, Keystroke, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, ScrollDelta, ScrollEvent, point, px};
use rustide_commands::{CommandArguments, CommandAvailability, CommandId, CommandOutcome};
use rustide_editor::{NavigationOutline, ZoomLevel, fixtures::FakeNavigationProvider};
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, StateRegistry, TextSurfaceHandle};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    text_surface_shell::{SurfaceShell, line_range, numbered_lines},
};

/// Window > Split.
const SPLIT: &str = "window.split-editor";

/// The row above it.
const NEW_WINDOW: &str = "window.new-window";

/// Window > Remove Split.
const REMOVE_SPLIT: &str = "window.remove-split";

/// The command that moves the divider.
const MOVE_SPLIT: &str = "window.move-split";

/// The command that goes to the next pane.
const NEXT_PANE: &str = "window.next-split-pane";

/// The command that goes to the previous pane.
const PREVIOUS_PANE: &str = "window.previous-split-pane";

/// Every command of the split editor.
const COMMANDS: [&str; 5] = [SPLIT, REMOVE_SPLIT, MOVE_SPLIT, NEXT_PANE, PREVIOUS_PANE];

/// The upper pane in the state.
const UPPER: &str = "/panes/0";

/// The lower pane in the state.
const LOWER: &str = "/panes/1";

/// A case of removing the split: what it is, whether the focus goes to the upper pane first, the arguments, and the line of the caret that stays.
type RemoveSplitCase = (&'static str, bool, &'static [(&'static str, &'static str)], u64);

/// Returns what the state of the active document in `fixture` says at `pointer` of its split, or `null`. An empty pointer is the whole split.
fn split_at(fixture: &EditorFixture, pointer: &str) -> Value {
    fixture.state().get("split").and_then(|split| split.pointer(pointer)).cloned().unwrap_or(Value::Null)
}

/// Returns the number at `pointer` of the split, or `None` when there is none.
fn split_number(fixture: &EditorFixture, pointer: &str) -> Option<u64> {
    split_at(fixture, pointer).as_u64()
}

/// Returns the line of the caret and the first line in view of the pane at `pane`, counted from 1.
fn caret_and_top(fixture: &EditorFixture, pane: &str) -> (Option<u64>, Option<u64>) {
    (split_number(fixture, &format!("{pane}/caret/line")), split_number(fixture, &format!("{pane}/firstVisibleLine")))
}

/// Returns the line of the caret and the first line in view of the document, counted from 1.
fn document_caret_and_top(fixture: &EditorFixture) -> (Option<u64>, Option<u64>) {
    let state = fixture.state();
    (state.pointer("/caret/line").and_then(Value::as_u64), state.get("firstVisibleLine").and_then(Value::as_u64))
}

/// Returns the zoom of the upper pane, of the lower pane and of the document, in percent.
fn zooms(fixture: &EditorFixture) -> (Option<u64>, Option<u64>, Option<u64>) {
    let of_pane = |pane: &str| split_number(fixture, &format!("{pane}/zoomPercent"));
    (of_pane(UPPER), of_pane(LOWER), fixture.state().get("zoomPercent").and_then(Value::as_u64))
}

/// Puts the caret of the pane with the focus at the beginning of the line `line` of `text`, counted from 1.
fn put_caret_on_line(fixture: &EditorFixture, text: &str, line: usize) {
    let offset = line_range(text, line).start.to_string();
    fixture.run("editor.set-selection", &[("anchor", &offset), ("head", &offset)]);
}

/// Scrolls the pane with the focus down by `lines`.
fn scroll_down(fixture: &EditorFixture, lines: usize) {
    for _ in 0..lines {
        fixture.run("editor.scroll-line-down", &[]);
    }
}

/// Returns the commands of the rows of the Window menu above its first separator, top to bottom, as automation reads them.
fn window_menu(fixture: &EditorFixture) -> Vec<String> {
    let menus = fixture.context.read(|app| StateRegistry::read(app, "shell.menus")).unwrap_or_default();
    let window = menus.as_array().and_then(|all| all.iter().find(|menu| menu.get("label") == Some(&json!("Window")))).cloned().unwrap_or_default();
    let rows = window.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let first_group = rows.iter().take_while(|row| row.get("kind") != Some(&json!("separator")));
    first_group.filter_map(|row| row.get("command").and_then(Value::as_str).map(str::to_owned)).collect()
}

/// Returns whether the command `id` can run right now.
fn is_enabled(fixture: &EditorFixture, id: &'static str) -> bool {
    fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
}

/// Returns whether `path` is a C# file.
fn is_csharp(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "cs")
}

/// Opens a window with a C# file of 200 lines, which has a navigation bar, and draws it.
///
/// # Errors
///
/// Returns why the window or the file could not be opened.
pub(crate) fn shell_with_navigation_bar() -> Result<SurfaceShell, String> {
    let mut shell = SurfaceShell::new("notes.txt", "notes\n")?;
    let provider = FakeNavigationProvider::new(|snapshot| NavigationOutline::new(Vec::new(), snapshot));
    shell.fixture.register_structure_provider(is_csharp, Arc::new(provider));
    shell.fixture.open("Lines.cs", &numbered_lines(200))?;
    shell.fixture.wait_for_structure();
    shell.draw();
    shell.draw();
    Ok(shell)
}

/// Returns where the element `selector` of the window of `shell` is, or an empty place at the origin when it is not drawn, which fails the test that needs it.
pub(crate) fn bounds(shell: &mut SurfaceShell, selector: &'static str) -> Bounds<Pixels> {
    shell.window.debug_bounds(selector).unwrap_or_default()
}

/// Presses the left button at `from`, moves the pointer to each of `places` with the button held, drawing after each step, and releases it at the last one
/// when `releases` says so.
pub(crate) fn drag(shell: &mut SurfaceShell, from: Point<Pixels>, places: &[Point<Pixels>], releases: bool) {
    shell.window.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    shell.draw();
    for place in places {
        shell.window.simulate_mouse_move(*place, Some(MouseButton::Left), Modifiers::none());
        shell.draw();
    }
    if releases {
        shell.window.simulate_mouse_up(places.last().copied().unwrap_or(from), MouseButton::Left, Modifiers::none());
        shell.draw();
    }
}

/// Returns a place in the text of the zoom box of the pane `selector` in the window of `shell`: at the left end of the bottom bar that the pane ends with.
pub(crate) fn zoom_box_of(shell: &mut SurfaceShell, selector: &'static str) -> Point<Pixels> {
    let pane = bounds(shell, selector);
    point(pane.left() + px(8.0), pane.bottom() - px(Theme::dark().metrics.editor_bottom_bar_height.get() / 2.0))
}

/// Returns what the zoom box of the pane `selector` shows: presses in it, copies all of its text and leaves it with Esc, which changes nothing.
fn shown_in_zoom_box(shell: &mut SurfaceShell, selector: &'static str) -> Option<String> {
    let in_box = zoom_box_of(shell, selector);
    shell.window.simulate_click(in_box, Modifiers::none());
    shell.draw();
    shell.window.simulate_keystrokes("ctrl-a ctrl-c escape");
    shell.draw();
    shell.fixture.context.read_from_clipboard().and_then(|item| item.text())
}

/// Turns the wheel by `delta` with Ctrl held, with the pointer in the middle of the pane `selector`, and draws what came of it.
pub(crate) fn turn_wheel_with_ctrl(shell: &mut SurfaceShell, selector: &'static str, delta: ScrollDelta) {
    let position = bounds(shell, selector).center();
    shell.window.simulate_event(ScrollEvent { position, delta, modifiers: Modifiers::control(), ..ScrollEvent::default() });
    shell.draw();
}

/// Returns whether `painted`, a place in the pixels of the screen, is at `place` of the window, whose pixels are `scale` of those each.
fn is_at(painted: f32, place: Pixels, scale: f32) -> bool {
    (painted - f32::from(place) * scale).abs() < 0.5
}

/// Returns `place` moved down by `distance` pixels.
fn below(place: Point<Pixels>, distance: f32) -> Point<Pixels> {
    point(place.x, place.y + px(distance))
}

/// Covers SPLIT-004, SPLIT-014 and SPLIT-020: the commands are there, are called as the menu calls them, and have no shortcut.
#[test]
fn split_commands_when_registered_should_be_implemented_without_shortcuts() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");

    // Act
    let commands: Vec<_> = COMMANDS.into_iter().map(|id| fixture.command(id)).collect();

    // Assert
    let labels: Vec<Option<&str>> = commands.iter().map(|command| command.as_ref().map(|found| found.label)).collect();
    assert_eq!(labels, [Some("Split"), Some("Remove Split"), Some("Move Split"), Some("Next Split Pane"), Some("Previous Split Pane")]);
    for command in commands.into_iter().flatten() {
        assert_eq!(command.availability, CommandAvailability::Available, "{}", command.id);
        assert_eq!(command.shortcut, None, "{}", command.id);
        assert!(command.parameters.iter().any(|parameter| parameter.name == "path" && !parameter.is_required), "{}", command.id);
        assert!(fixture.context.read(|app| CommandDispatcher::is_implemented(app, command.id)), "{}", command.id);
    }
}

/// Covers SPLIT-004, SPLIT-005 and SPLIT-021.
#[test]
fn split_editor_when_a_document_is_open_should_add_an_upper_pane_at_the_lines_in_view_and_keep_the_editor_as_the_lower_one() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = numbered_lines(200);
    fixture.open("notes.txt", &text).expect("the file can be opened");
    put_caret_on_line(&fixture, &text, 8);
    scroll_down(&fixture, 3);
    let before = fixture.state();

    // Act
    let outcome = fixture.run(SPLIT, &[]);

    // Assert
    let state = fixture.state();
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before.get("split"), Some(&Value::Null), "an editor is one pane until it is split");
    assert_eq!(split_at(&fixture, "/upperShare"), json!(0.5));
    assert_eq!(split_at(&fixture, "/focusedPane"), json!("lower"));
    let upper = split_at(&fixture, UPPER);
    assert_eq!((&upper["pane"], &upper["isFocused"]), (&json!("upper"), &json!(false)), "{upper}");
    let top_line = &before["firstVisibleLine"];
    assert_eq!((&upper["firstVisibleLine"], &upper["caret"]), (top_line, &json!({ "line": top_line, "character": 1 })), "{upper}");
    let top_start = json!(line_range(&text, 4).start);
    assert_eq!((&upper["selections"][0]["anchor"], &upper["selections"][0]["head"], &upper["primarySelection"]), (&top_start, &top_start, &json!(0)));
    assert_eq!(upper["scrollLeft"], json!(0.0), "{upper}");
    let lower = split_at(&fixture, LOWER);
    assert_eq!((&lower["pane"], &lower["isFocused"]), (&json!("lower"), &json!(true)), "{lower}");
    assert_eq!((&lower["firstVisibleLine"], &lower["caret"]), (&before["firstVisibleLine"], &before["caret"]), "{lower}");
    assert_eq!(lower["selections"], before["selections"], "{lower}");
    assert!(before["firstVisibleLine"].as_u64().is_some_and(|line| line > 1), "the editor was scrolled: {}", before["firstVisibleLine"]);
    for field in ["selection", "selections", "caret", "firstVisibleLine", "text", "version", "isModified"] {
        assert_eq!(state.get(field), before.get(field), "the document's {field} is that of the pane with the focus");
    }
}

/// Covers SPLIT-020: a command that cannot run says so and changes nothing.
#[test]
fn split_commands_when_they_cannot_run_should_fail_and_change_nothing() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let fails = |id: &'static str, arguments: &[(&str, &str)]| matches!(fixture.run(id, arguments), CommandOutcome::Failed { .. });
    let without_document: Vec<bool> = COMMANDS.into_iter().map(|id| fails(id, &[("share", "0.5")])).collect();
    fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");

    // Act
    let in_one_pane: Vec<bool> = [REMOVE_SPLIT, MOVE_SPLIT, NEXT_PANE, PREVIOUS_PANE].into_iter().map(|id| fails(id, &[("share", "0.4")])).collect();
    let wrong_shares: Vec<bool> = ["0", "1", "1.5", "-0.2", "half", "NaN", "inf", ""].into_iter().map(|share| fails(SPLIT, &[("share", share)])).collect();
    let still_one_pane = split_at(&fixture, "");
    let split = fixture.run(SPLIT, &[("share", "0.25")]);
    let split_again = fails(SPLIT, &[]);
    let wrong_moves: Vec<bool> =
        [&[][..], &[("share", "0")], &[("share", "1")], &[("share", "far")]].into_iter().map(|share| fails(MOVE_SPLIT, share)).collect();
    let wrong_pane = fails(REMOVE_SPLIT, &[("keep", "middle")]);

    // Assert
    assert_eq!(without_document, [true; 5], "without a document");
    assert_eq!(in_one_pane, [true; 4], "an editor that is not split");
    assert_eq!(wrong_shares, [true; 8]);
    assert_eq!(still_one_pane, Value::Null);
    assert_eq!(split, CommandOutcome::Completed);
    assert!(split_again, "an editor that is split already");
    assert_eq!(wrong_moves, [true; 4]);
    assert!(wrong_pane);
    assert_eq!(split_at(&fixture, "/upperShare"), json!(0.25), "what failed changed nothing");
    assert_eq!(split_at(&fixture, "/focusedPane"), json!("lower"));
}

/// Covers SPLIT-010: both panes show one text, with one undo history.
#[test]
fn split_editor_when_text_is_typed_in_either_pane_should_change_the_one_text_and_undo_it_from_either() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = "one\ntwo\nthree\n";
    fixture.open("notes.txt", text).expect("the file can be opened");
    let end = text.len().to_string();
    fixture.run("editor.set-selection", &[("anchor", &end), ("head", &end)]);
    fixture.run(SPLIT, &[]);

    // Act
    fixture.run("editor.insert-text", &[("text", "lower")]);
    fixture.run(NEXT_PANE, &[]);
    fixture.run("editor.insert-text", &[("text", "upper ")]);
    let typed = fixture.state();
    fixture.run("edit.undo", &[]);
    fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!(typed["text"], json!("upper one\ntwo\nthree\nlower"));
    assert_eq!(typed["isModified"], json!(true));
    assert_eq!(fixture.text(), text, "the pane with the focus undoes what was typed in the other one too");
    assert_eq!(fixture.state()["isModified"], json!(false));
    assert_eq!(split_at(&fixture, "/focusedPane"), json!("upper"), "undoing leaves the split as it is");
}

/// Covers SPLIT-010: with one undo history, taking back in one pane what was typed in the other brings the caret of the pane with the focus to the change.
#[test]
fn undo_when_the_change_was_made_in_the_other_pane_should_bring_the_caret_of_the_pane_with_the_focus_to_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = numbered_lines(200);
    fixture.open("notes.txt", &text).expect("the file can be opened");
    put_caret_on_line(&fixture, &text, 120);
    fixture.run(SPLIT, &[]);
    fixture.run("editor.insert-text", &[("text", "typed ")]);
    fixture.run(NEXT_PANE, &[]);
    let upper_before = caret_and_top(&fixture, UPPER);

    // Act
    fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!(upper_before, (Some(1), Some(1)));
    assert_eq!(fixture.text(), text);
    assert_eq!(caret_and_top(&fixture, UPPER).0, Some(120), "the pane with the focus goes to what was taken back");
    assert_eq!(caret_and_top(&fixture, LOWER).0, Some(120), "the lower pane's caret is where it was before the typing");
}

/// Covers SPLIT-013: what is typed after the focus was in the other pane is a step of its own to undo.
#[test]
fn next_split_pane_when_typing_goes_on_after_coming_back_should_undo_the_later_typing_alone() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "").expect("the file can be opened");
    fixture.run(SPLIT, &[]);
    fixture.run("editor.insert-text", &[("text", "a")]);
    fixture.run("editor.insert-text", &[("text", "b")]);

    // Act
    fixture.run(NEXT_PANE, &[]);
    fixture.run(NEXT_PANE, &[]);
    fixture.run("editor.insert-text", &[("text", "c")]);
    fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!(fixture.text(), "ab");
}

/// Covers SPLIT-012: the other pane's caret moves along with the text, and the pane keeps showing the same lines.
#[test]
fn split_editor_when_lines_are_added_above_the_other_pane_should_keep_its_caret_and_its_lines() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = numbered_lines(200);
    fixture.open("notes.txt", &text).expect("the file can be opened");
    fixture.run(SPLIT, &[]);
    put_caret_on_line(&fixture, &text, 50);
    scroll_down(&fixture, 40);
    let (_, top_before) = document_caret_and_top(&fixture);
    fixture.run(NEXT_PANE, &[]);
    let offset_before = split_number(&fixture, &format!("{LOWER}/selections/0/head"));

    // Act
    fixture.run("editor.insert-text", &[("text", "first\nsecond\n")]);
    let after_typing = (caret_and_top(&fixture, LOWER), split_number(&fixture, &format!("{LOWER}/selections/0/head")));
    let upper_after_typing = caret_and_top(&fixture, UPPER);
    fixture.run("edit.undo", &[]);

    // Assert
    let top_before = top_before.expect("the state names the first line in view");
    assert!(top_before > 1, "the lower pane was scrolled: {top_before}");
    assert_eq!(after_typing.0, (Some(52), Some(top_before + 2)), "two lines were added above");
    assert_eq!(after_typing.1, offset_before.map(|offset| offset + 13));
    assert_eq!(upper_after_typing, (Some(3), Some(1)), "the pane that was typed in stays at its place");
    assert_eq!(caret_and_top(&fixture, LOWER), (Some(50), Some(top_before)), "and back when they are gone");
}

/// Covers SPLIT-012: the other pane's caret stays before text that is typed where it stands.
#[test]
fn split_editor_when_text_is_typed_where_the_other_caret_stands_should_leave_that_caret_before_the_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "one two").expect("the file can be opened");
    fixture.run(SPLIT, &[]);

    // Act
    fixture.run("editor.insert-text", &[("text", "zero ")]);

    // Assert
    assert_eq!(fixture.text(), "zero one two");
    assert_eq!(split_at(&fixture, &format!("{UPPER}/selections/0/head")), json!(0), "the upper pane's caret, which stood there too");
    assert_eq!(split_at(&fixture, &format!("{LOWER}/selections/0/head")), json!(5));
}

/// Covers SPLIT-011: each pane scrolls on its own.
#[test]
fn scroll_when_the_editor_is_split_should_scroll_only_the_pane_with_the_focus() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", &numbered_lines(200)).expect("the file can be opened");
    fixture.run(SPLIT, &[]);

    // Act
    scroll_down(&fixture, 4);
    let lower_scrolled = (caret_and_top(&fixture, UPPER).1, caret_and_top(&fixture, LOWER).1);
    fixture.run(NEXT_PANE, &[]);
    scroll_down(&fixture, 2);

    // Assert
    assert_eq!(lower_scrolled, (Some(1), Some(5)));
    assert_eq!((caret_and_top(&fixture, UPPER).1, caret_and_top(&fixture, LOWER).1), (Some(3), Some(5)));
    assert_eq!(document_caret_and_top(&fixture).1, Some(3), "the document's first line in view is that of the pane with the focus");
}

/// Covers SPLIT-013 and SPLIT-014: both commands go to the other pane, whose caret is then the document's.
#[test]
fn next_and_previous_split_pane_when_run_should_give_the_other_pane_the_focus() {
    for command in [NEXT_PANE, PREVIOUS_PANE] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let text = numbered_lines(200);
        fixture.open("notes.txt", &text).expect("the file can be opened");
        put_caret_on_line(&fixture, &text, 8);
        fixture.run(SPLIT, &[]);

        // Act
        let there = fixture.run(command, &[]);
        let in_upper = (split_at(&fixture, ""), document_caret_and_top(&fixture).0);
        let back = fixture.run(command, &[]);

        // Assert
        assert_eq!((there, back), (CommandOutcome::Completed, CommandOutcome::Completed), "{command}");
        assert_eq!(in_upper.0["focusedPane"], json!("upper"), "{command}");
        assert_eq!((&in_upper.0["panes"][0]["isFocused"], &in_upper.0["panes"][1]["isFocused"]), (&json!(true), &json!(false)), "{command}");
        assert_eq!(in_upper.1, Some(1), "{command}: the document's caret is the upper pane's");
        assert_eq!(in_upper.0["panes"][1]["caret"]["line"], json!(8), "{command}: the lower pane keeps its caret");
        assert_eq!(split_at(&fixture, "/focusedPane"), json!("lower"), "{command}");
        assert_eq!(document_caret_and_top(&fixture).0, Some(8), "{command}");
    }
}

/// Covers SPLIT-013: a command that goes somewhere moves the caret of the pane with the focus only.
#[test]
fn go_to_line_when_the_editor_is_split_should_move_only_the_caret_of_the_pane_with_the_focus() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let text = numbered_lines(200);
    fixture.open("notes.txt", &text).expect("the file can be opened");
    put_caret_on_line(&fixture, &text, 8);
    fixture.run(SPLIT, &[]);
    fixture.run(NEXT_PANE, &[]);
    let lower_before = caret_and_top(&fixture, LOWER);

    // Act
    let outcome = fixture.run("edit.go-to-line", &[("line", "150")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(caret_and_top(&fixture, UPPER).0, Some(150));
    assert_eq!(caret_and_top(&fixture, LOWER), lower_before);
    assert_eq!(lower_before.0, Some(8));
}

/// Covers SPLIT-018: the pane with the focus stays, or the one that is named.
#[test]
fn remove_split_when_run_should_keep_the_pane_with_the_focus_or_the_one_named() {
    let cases: [RemoveSplitCase; 4] = [
        ("the lower pane has the focus", false, &[], 8),
        ("the upper pane has the focus", true, &[], 4),
        ("the upper pane is named", false, &[("keep", "upper")], 4),
        ("the lower pane is named", true, &[("keep", "lower")], 8),
    ];

    for (case, goes_to_upper, arguments, expected_line) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let text = numbered_lines(200);
        fixture.open("notes.txt", &text).expect("the file can be opened");
        put_caret_on_line(&fixture, &text, 8);
        scroll_down(&fixture, 3);
        fixture.run(SPLIT, &[]);
        if goes_to_upper {
            fixture.run(NEXT_PANE, &[]);
        }
        let kept = caret_and_top(&fixture, if expected_line == 4 { UPPER } else { LOWER });

        // Act
        let outcome = fixture.run(REMOVE_SPLIT, arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!(split_at(&fixture, ""), Value::Null, "case: {case}");
        assert_eq!(document_caret_and_top(&fixture), kept, "case: {case}: the pane that stays keeps its caret and its place");
        assert_eq!(kept.0, Some(expected_line), "case: {case}");
        assert_eq!(fixture.text(), text, "case: {case}");
        assert_eq!(fixture.state()["isModified"], json!(false), "case: {case}");
    }
}

/// Covers SPLIT-016 and SPLIT-020: the divider is where the share says.
#[test]
fn move_split_when_given_a_share_should_give_the_upper_pane_that_part_of_the_height() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");
    fixture.run(SPLIT, &[("share", "0.75")]);
    let at_first = split_at(&fixture, "/upperShare");

    // Act
    let outcome = fixture.run(MOVE_SPLIT, &[("share", "0.125")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(at_first, json!(0.75));
    assert_eq!(split_at(&fixture, "/upperShare"), json!(0.125));
    assert_eq!(split_at(&fixture, "/focusedPane"), json!("lower"), "moving the divider leaves the focus where it is");
}

/// Covers SPLIT-022 and SPLIT-025: a zoom command changes the level of the pane with the focus, which is the document's, and leaves the other pane's.
#[test]
fn zoom_commands_when_the_editor_is_split_should_zoom_the_pane_with_the_focus_alone() {
    let commands = [("view.zoom-in", &[][..]), ("view.zoom-out", &[][..]), ("editor.zoom-200", &[][..]), ("editor.set-zoom", &[("percent", "135")][..])];

    for (command, arguments) in commands {
        for goes_to_upper in [false, true] {
            // Arrange
            let fixture = EditorFixture::new().expect("the shell can be set up");
            fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");
            fixture.run(SPLIT, &[]);
            if goes_to_upper {
                fixture.run(NEXT_PANE, &[]);
            }
            let before = zooms(&fixture);

            // Act
            let outcome = fixture.run(command, arguments);

            // Assert
            let after = zooms(&fixture);
            let (focused, other) = if goes_to_upper { ((before.0, after.0), (before.1, after.1)) } else { ((before.1, after.1), (before.0, after.0)) };
            let case = format!("{command} with the focus in the {} pane", if goes_to_upper { "upper" } else { "lower" });
            assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
            assert!(focused.1.is_some() && focused.1 != focused.0, "case: {case}: the pane with the focus is zoomed: {focused:?}");
            assert!(other.1.is_some() && other.1 == other.0, "case: {case}: the other pane stays as it is: {other:?}");
            assert_eq!(after.2, focused.1, "case: {case}: the document's zoom is that of the pane with the focus");
        }
    }
}

/// Covers SPLIT-025: the document's zoom is that of the pane with the focus, whichever that is, and going to the other pane zooms nothing.
#[test]
fn next_split_pane_when_the_panes_have_different_zooms_should_make_the_level_of_the_other_pane_the_documents() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");
    fixture.run(SPLIT, &[]);
    fixture.run("editor.set-zoom", &[("percent", "150")]);
    let in_lower = zooms(&fixture);

    // Act
    fixture.run(NEXT_PANE, &[]);

    // Assert
    assert_eq!(in_lower, (Some(100), Some(150), Some(150)), "the lower pane, which had the focus, was zoomed");
    assert_eq!(zooms(&fixture), (Some(100), Some(150), Some(100)), "the panes keep their levels, and the document has the upper pane's now");
}

/// Covers SPLIT-023: the new pane starts at the level of the pane it was split from, which keeps that level.
#[test]
fn split_editor_when_the_editor_is_zoomed_should_start_the_new_pane_at_the_level_of_the_editor() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");
    fixture.run("editor.set-zoom", &[("percent", "150")]);
    let before = fixture.state().get("zoomPercent").and_then(Value::as_u64);

    // Act
    let outcome = fixture.run(SPLIT, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(before, Some(150));
    assert_eq!(zooms(&fixture), (before, before, before), "both panes have the level that the editor had");
}

/// Covers SPLIT-024: the pane that stays keeps the level it had, whichever pane that is.
#[test]
fn remove_split_when_the_panes_have_different_zooms_should_keep_the_level_of_the_pane_that_stays() {
    let cases = [
        ("the lower pane has the focus", false, None, 150),
        ("the upper pane has the focus", true, None, 70),
        ("the upper pane is named", false, Some("upper"), 70),
        ("the lower pane is named", true, Some("lower"), 150),
    ];

    for (case, goes_to_upper, keep, expected) in cases {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");
        fixture.run(SPLIT, &[]);
        fixture.run("editor.set-zoom", &[("percent", "150")]);
        fixture.run(NEXT_PANE, &[]);
        fixture.run("editor.set-zoom", &[("percent", "70")]);
        if !goes_to_upper {
            fixture.run(NEXT_PANE, &[]);
        }
        let while_split = zooms(&fixture);
        let arguments: Vec<(&str, &str)> = keep.map(|pane| ("keep", pane)).into_iter().collect();

        // Act
        let outcome = fixture.run(REMOVE_SPLIT, &arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!((while_split.0, while_split.1), (Some(70), Some(150)), "case: {case}: each pane had a level of its own");
        assert_eq!(zooms(&fixture), (None, None, Some(expected)), "case: {case}: the editor is one pane at the level of the pane that stayed");
    }
}

/// Covers SPLIT-022 and EDITOR-042: a level that is refused changes the zoom of neither pane.
#[test]
fn set_zoom_when_the_level_is_refused_should_leave_both_panes_as_they_are() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", &numbered_lines(50)).expect("the file can be opened");
    fixture.run(SPLIT, &[]);
    fixture.run("editor.set-zoom", &[("percent", "150")]);
    let before = zooms(&fixture);

    // Act
    let outcome = fixture.run("editor.set-zoom", &[("percent", "401")]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "unexpected outcome: {outcome:?}");
    assert_eq!(before, (Some(100), Some(150), Some(150)));
    assert_eq!(zooms(&fixture), before, "what was refused zoomed nothing");
}

/// Covers SPLIT-019: each document is split on its own, and a closed document forgets its split.
#[test]
fn split_editor_when_another_document_is_shown_or_the_document_is_closed_should_belong_to_its_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let first = fixture.open("first.txt", "first\n").expect("the file can be opened");
    let first = first.to_string_lossy();
    fixture.run(SPLIT, &[]);

    // Act
    fixture.open("second.txt", "second\n").expect("the file can be opened");
    let in_second = split_at(&fixture, "");
    fixture.run("window.activate-document", &[("path", &first)]);
    let back_in_first = split_at(&fixture, "/focusedPane");
    fixture.run("window.close-document", &[]);
    fixture.run("file.open-file", &[("path", &first)]);

    // Assert
    assert_eq!(in_second, Value::Null, "the other document is one pane");
    assert_eq!(back_in_first, json!("lower"), "switching tabs keeps the split");
    assert_eq!(fixture.active_path().as_deref(), Some(&*first));
    assert_eq!(split_at(&fixture, ""), Value::Null, "a document opens as one pane");
}

/// Covers SPLIT-004, SPLIT-018, SPLIT-034 and DOCK-037: the Window menu begins with New Window and lists Split and Split Side by Side, which run one command,
/// below it while the editor is one pane, and Remove Split while it is split.
#[test]
fn window_menu_when_the_editor_is_split_or_not_should_list_split_or_remove_split() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let without_document = (window_menu(&fixture), is_enabled(&fixture, SPLIT));
    fixture.open("notes.txt", "one\ntwo\n").expect("the file can be opened");
    let in_one_pane = (window_menu(&fixture), is_enabled(&fixture, SPLIT), is_enabled(&fixture, REMOVE_SPLIT));

    // Act
    fixture.run(SPLIT, &[]);
    let while_split = (window_menu(&fixture), is_enabled(&fixture, SPLIT), is_enabled(&fixture, REMOVE_SPLIT));
    fixture.run(REMOVE_SPLIT, &[]);

    // Assert
    let one_pane_rows = [NEW_WINDOW, SPLIT, SPLIT].map(str::to_owned).to_vec();
    assert_eq!(without_document, (one_pane_rows.clone(), false), "without a document the rows are there and cannot be chosen");
    assert_eq!(in_one_pane, (one_pane_rows.clone(), true, false));
    assert_eq!(while_split, (vec![NEW_WINDOW.to_owned(), REMOVE_SPLIT.to_owned()], false, true));
    assert_eq!(window_menu(&fixture), one_pane_rows);
}

/// Covers SPLIT-006, SPLIT-007, SPLIT-008 and THEMEDARK-380: the panes are one above the other, each with its bottom bar, and the divider is between them.
#[test]
fn split_editor_when_drawn_should_put_the_panes_one_above_the_other_with_the_divider_between() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    let theme = Theme::dark();
    let (text_before, bar_before) = (bounds(&mut shell, "editor-text-area"), bounds(&mut shell, "editor-bottom-bar"));

    // Act
    shell.run(SPLIT, &[]);
    shell.draw();

    // Assert
    let (upper, divider, lower) =
        (bounds(&mut shell, "editor-pane-upper"), bounds(&mut shell, "editor-split-divider"), bounds(&mut shell, "editor-pane-lower"));
    assert_eq!((upper.top(), lower.bottom()), (text_before.top(), bar_before.bottom()), "the panes fill what the editor had");
    assert_eq!((upper.bottom(), divider.bottom()), (divider.top(), lower.top()), "{upper:?}, {divider:?}, {lower:?}");
    assert_eq!(f32::from(divider.size.height), theme.metrics.splitter_width.get());
    assert_eq!((upper.left(), upper.right(), lower.left(), lower.right()), (divider.left(), divider.right(), divider.left(), divider.right()));
    assert_eq!(divider.right(), bar_before.right(), "the divider goes across the scroll bars' column too");
    let half = f32::from(lower.bottom() - upper.top()) / 2.0;
    assert!((f32::from(lower.size.height) - half).abs() <= 1.0, "the lower pane has half of the editor, which has no navigation bar: {upper:?}, {lower:?}");
    let scale = shell.window.update(|window, _| window.scale_factor());
    let bars = shell.painted(|colors| colors.editor_bottom_bar);
    let whole_bars: Vec<f32> =
        bars.iter().filter(|bar| bar.bounds.size.width.as_f32() >= f32::from(upper.size.width) * scale - 1.0).map(|bar| bar.bounds.bottom().as_f32()).collect();
    assert_eq!(whole_bars, [f32::from(upper.bottom()) * scale, f32::from(lower.bottom()) * scale], "each pane ends with a whole bottom bar");
    let fills = shell.painted(|colors| colors.frame_background);
    let is_divider =
        |quad: &gpui::Quad| is_at(quad.bounds.top().as_f32(), divider.top(), scale) && is_at(quad.bounds.size.height.as_f32(), divider.size.height, scale);
    assert!(fills.iter().any(is_divider), "the divider is filled like the gaps between panes");
}

/// Covers SPLIT-013: the pane without the focus is drawn without a caret.
#[test]
fn split_editor_when_drawn_should_draw_the_caret_in_the_pane_with_the_focus_only() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let scale = shell.window.update(|window, _| window.scale_factor());
    let (upper, lower) = (bounds(&mut shell, "editor-pane-upper"), bounds(&mut shell, "editor-pane-lower"));
    // The caret's mark in the scroll bar has the caret's color too, and is there in both panes.
    let text_right = |pane: Bounds<Pixels>| (f32::from(pane.right()) - Theme::dark().metrics.editor_scroll_bar_width.get()) * scale;
    let carets_in = |drawn: &mut SurfaceShell, pane: Bounds<Pixels>| {
        let carets = drawn.painted(|colors| colors.caret);
        let rows = f32::from(pane.top()) * scale..f32::from(pane.bottom()) * scale;
        carets.iter().filter(|caret| rows.contains(&caret.bounds.top().as_f32()) && caret.bounds.right().as_f32() <= text_right(pane)).count()
    };
    let with_focus_below = (carets_in(&mut shell, upper), carets_in(&mut shell, lower));

    // Act
    shell.run(NEXT_PANE, &[]);
    shell.draw();

    // Assert
    assert_eq!(with_focus_below, (0, 1));
    assert_eq!((carets_in(&mut shell, upper), carets_in(&mut shell, lower)), (1, 0));
}

/// Covers SPLIT-011 and SPLIT-013: the wheel scrolls the pane under the pointer and leaves the focus, and a press in a pane gives it the focus.
#[test]
fn pane_when_the_wheel_turns_over_it_should_scroll_alone_and_when_pressed_should_get_the_focus() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let upper = bounds(&mut shell, "editor-pane-upper");
    let in_upper_text = point(upper.center().x, upper.top() + upper.size.height / 4.0);

    // Act
    shell.window.simulate_event(ScrollEvent { position: in_upper_text, delta: ScrollDelta::Lines(point(0.0, -3.0)), ..ScrollEvent::default() });
    shell.draw();
    let after_wheel = (split_at(&shell.fixture, "/focusedPane"), caret_and_top(&shell.fixture, UPPER), caret_and_top(&shell.fixture, LOWER));
    shell.window.simulate_click(in_upper_text, Modifiers::none());
    shell.draw();
    shell.window.simulate_input("typed ");
    shell.draw();

    // Assert
    let upper_top = after_wheel.1.1.expect("the state names the first line in view");
    assert_eq!(after_wheel.0, json!("lower"), "the wheel leaves the focus where it is");
    assert!(upper_top > 1, "the upper pane scrolled: {upper_top}");
    assert_eq!(after_wheel.2, (Some(1), Some(1)), "the lower pane stays");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("upper"));
    let (caret_line, top) = caret_and_top(&shell.fixture, UPPER);
    assert_eq!(top, Some(upper_top), "the press scrolls nothing");
    assert!(caret_line.is_some_and(|line| line >= upper_top), "the caret is where the press was, in the lines of the upper pane: {caret_line:?}");
    let typed_line = shell.fixture.text().lines().nth(usize::try_from(caret_line.unwrap_or(1)).unwrap_or(1).saturating_sub(1)).map(str::to_owned);
    assert!(typed_line.is_some_and(|line| line.contains("typed ")), "typing goes to the pane that was pressed");
    assert_eq!(caret_and_top(&shell.fixture, LOWER).0, Some(1), "the lower pane's caret stays");
}

/// Covers SPLIT-022: Ctrl with the wheel zooms the pane under the pointer, with the focus or without it, leaves the other pane and the focus as they are,
/// and scrolls neither.
#[test]
fn pane_when_the_wheel_turns_with_ctrl_over_it_should_zoom_that_pane_alone_and_scroll_neither() {
    for (case, selector, is_upper) in [("the pane without the focus", "editor-pane-upper", true), ("the pane with the focus", "editor-pane-lower", false)] {
        // Arrange
        let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
        shell.run(SPLIT, &[]);
        shell.draw();
        let before = zooms(&shell.fixture);

        // Act
        turn_wheel_with_ctrl(&mut shell, selector, ScrollDelta::Lines(point(0.0, 1.0)));

        // Assert
        let after = zooms(&shell.fixture);
        let (under_pointer, other) = if is_upper { ((before.0, after.0), (before.1, after.1)) } else { ((before.1, after.1), (before.0, after.0)) };
        assert!(under_pointer.0.is_some() && under_pointer.1 > under_pointer.0, "case: {case}: the zoom of the pane grew: {under_pointer:?}");
        assert!(other.1.is_some() && other.1 == other.0, "case: {case}: the other pane keeps its level: {other:?}");
        assert_eq!(after.2, after.1, "case: {case}: the document's zoom is that of the lower pane, which has the focus");
        assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"), "case: {case}");
        let places = (caret_and_top(&shell.fixture, UPPER), caret_and_top(&shell.fixture, LOWER));
        assert_eq!(places, ((Some(1), Some(1)), (Some(1), Some(1))), "case: {case}");
    }
}

/// Covers SPLIT-022 and EDITOR-044: movements of a touchpad that are less than a notch add up for the pane they are made over, not across the panes.
#[test]
fn pane_when_parts_of_a_notch_are_turned_with_ctrl_over_both_panes_should_add_them_up_for_each_pane_alone() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let two_rows = ScrollDelta::Pixels(point(px(0.0), px(Theme::dark().metrics.editor_line_height.get() * 2.0)));
    let before = zooms(&shell.fixture);

    // Act
    turn_wheel_with_ctrl(&mut shell, "editor-pane-upper", two_rows);
    turn_wheel_with_ctrl(&mut shell, "editor-pane-lower", two_rows);
    let after_a_part_over_each = zooms(&shell.fixture);
    turn_wheel_with_ctrl(&mut shell, "editor-pane-upper", two_rows);

    // Assert
    let after = zooms(&shell.fixture);
    assert_eq!(after_a_part_over_each, before, "two rows are less than a notch, and the parts of two panes make none together");
    assert!(before.0.is_some() && after.0 > before.0, "the second part over the upper pane makes its notch whole: {after:?}");
    assert_eq!(after.1, before.1, "the part over the lower pane still waits for the rest");
}

/// Covers SPLIT-022: each pane draws its rows at its own level, so a pane that is zoomed in shows fewer of them, and the other one as many as before.
#[test]
fn split_editor_when_one_pane_is_zoomed_in_should_draw_that_pane_alone_larger() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    let rows_in_view = |drawn: &SurfaceShell| drawn.fixture.state().get("visibleRowCount").and_then(Value::as_u64);
    shell.run(SPLIT, &[]);
    let lower_before = rows_in_view(&shell);
    shell.run(NEXT_PANE, &[]);
    let upper_before = rows_in_view(&shell);

    // Act
    shell.run("editor.set-zoom", &[("percent", "200")]);
    let upper = rows_in_view(&shell);
    shell.run(NEXT_PANE, &[]);

    // Assert
    assert!(upper.is_some() && upper < upper_before, "the upper pane shows fewer rows at twice their height: {upper:?} of {upper_before:?}");
    assert!(lower_before.is_some_and(|rows| rows > 1), "the lower pane showed rows: {lower_before:?}");
    assert_eq!(rows_in_view(&shell), lower_before, "the lower pane shows as many rows as before");
}

/// Covers SPLIT-022: the zoom box of each pane shows the level of that pane.
#[test]
fn zoom_box_when_the_panes_have_different_zooms_should_show_the_level_of_its_own_pane() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.run("editor.set-zoom", &[("percent", "150")]);

    // Act
    let shown = [shown_in_zoom_box(&mut shell, "editor-pane-upper"), shown_in_zoom_box(&mut shell, "editor-pane-lower")];

    // Assert
    assert_eq!(shown, [Some("100 %".to_owned()), Some("150 %".to_owned())]);
    let (upper, lower, _) = zooms(&shell.fixture);
    assert_eq!((upper, lower), (Some(100), Some(150)), "reading the boxes zoomed nothing");
}

/// Covers SPLIT-022 and SPLIT-013: a level typed into the zoom box of a pane is that pane's alone, and the press in the box gives the pane the focus.
#[test]
fn zoom_box_when_a_level_is_typed_into_it_should_zoom_its_own_pane_alone() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let in_box = zoom_box_of(&mut shell, "editor-pane-upper");
    let before = zooms(&shell.fixture);

    // Act
    shell.window.simulate_click(in_box, Modifiers::none());
    shell.draw();
    shell.window.simulate_input("135%");
    shell.window.simulate_keystrokes("enter");
    shell.draw();

    // Assert
    assert_eq!(before, (Some(100), Some(100), Some(100)));
    assert_eq!(zooms(&shell.fixture), (Some(135), Some(100), Some(135)), "the upper pane has the typed level, and the lower one the level it had");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("upper"));
    assert_eq!(shown_in_zoom_box(&mut shell, "editor-pane-lower"), Some("100 %".to_owned()), "the other box shows what it showed");
}

/// Covers SPLIT-022 and AGENTS.md rule 61: a level typed into the zoom box of a pane is that pane's also when an agent gives the other pane the focus in
/// the frame in which Enter is pressed, while the keyboard is still in the box.
#[test]
fn zoom_box_when_the_other_pane_gets_the_focus_in_the_frame_of_enter_should_zoom_its_own_pane_still() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let in_box = zoom_box_of(&mut shell, "editor-pane-lower");
    shell.window.simulate_click(in_box, Modifiers::none());
    shell.draw();
    shell.window.simulate_input("135");
    let enter = Keystroke::parse("enter").expect("enter is a key");

    // Act
    let outcome = shell.window.update(|window, app| {
        let outcome = CommandDispatcher::run(CommandId::new(NEXT_PANE), &CommandArguments::default(), app);
        window.dispatch_keystroke(enter, app);
        outcome
    });
    shell.draw();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("upper"));
    assert_eq!(zooms(&shell.fixture), (Some(100), Some(135), Some(100)), "the level went to the pane whose box it was typed into");
}

/// Covers SPLIT-022: a level chosen from the list of a pane's zoom box is that pane's alone.
#[test]
fn zoom_list_when_a_level_is_chosen_from_it_should_zoom_the_pane_of_its_box_alone() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let in_box = zoom_box_of(&mut shell, "editor-pane-upper");
    let arrow = point(bounds(&mut shell, "editor-pane-upper").left() + px(Theme::dark().metrics.zoom_box_width.get() - 4.0), in_box.y);

    // Act
    shell.window.simulate_click(arrow, Modifiers::none());
    shell.draw();
    let sixth_row = bounds(&mut shell, "menu-0-row-5");
    shell.window.simulate_click(sixth_row.center(), Modifiers::none());
    shell.draw();

    // Assert
    assert!(sixth_row.size.height > px(0.0), "the list opened and has a sixth row, which is 200 %");
    assert_eq!(zooms(&shell.fixture), (Some(200), Some(100), Some(200)), "the upper pane has the chosen level, and the focus with it");
}

/// Covers SPLIT-022: the list of a pane's zoom box closes when the other pane gets the focus, so that a level chosen from it goes to no other pane.
#[test]
fn zoom_list_when_the_other_pane_gets_the_focus_should_close() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let in_box = zoom_box_of(&mut shell, "editor-pane-lower");
    let arrow = point(bounds(&mut shell, "editor-pane-lower").left() + px(Theme::dark().metrics.zoom_box_width.get() - 4.0), in_box.y);
    shell.window.simulate_click(arrow, Modifiers::none());
    shell.draw();
    let was_open = shell.window.debug_bounds("menu-0").is_some();

    // Act
    shell.run(NEXT_PANE, &[]);

    // Assert
    assert!(was_open, "the list of the lower pane's box opened");
    assert_eq!(shell.window.debug_bounds("menu-0"), None, "the list closed with the focus of its pane");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("upper"));
}

/// Covers SPLIT-022 and SPLIT-018: when the split is removed and the pane whose zoom list is open is the one that goes, the list goes with it, and the
/// keyboard is in the text of the pane that stays.
#[test]
fn zoom_list_when_its_pane_goes_with_the_split_should_close_and_leave_the_keyboard_in_the_text() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let in_box = zoom_box_of(&mut shell, "editor-pane-lower");
    let arrow = point(bounds(&mut shell, "editor-pane-lower").left() + px(Theme::dark().metrics.zoom_box_width.get() - 4.0), in_box.y);
    shell.window.simulate_click(arrow, Modifiers::none());
    shell.draw();
    let was_open = shell.window.debug_bounds("menu-0").is_some();

    // Act
    shell.run(REMOVE_SPLIT, &[("keep", "upper")]);
    shell.window.simulate_input("typed ");
    shell.draw();

    // Assert
    assert!(was_open, "the list of the lower pane's box opened");
    assert_eq!(shell.window.debug_bounds("menu-0"), None, "the list went with its pane");
    assert!(shell.fixture.text().starts_with("typed line 1"), "typing goes to the text, at the caret of the pane that stayed");
}

/// Covers SPLIT-022: what lies over the text, as the box in the upper right corner does, has the zoom of the pane with the focus.
#[test]
fn zoom_when_the_panes_have_different_zooms_should_be_that_of_the_pane_with_the_focus() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.run("editor.set-zoom", &[("percent", "150")]);
    let in_lower = shell.read(TextSurfaceHandle::zoom).map(ZoomLevel::get);

    // Act
    shell.run(NEXT_PANE, &[]);

    // Assert
    let in_upper = shell.read(TextSurfaceHandle::zoom).map(ZoomLevel::get);
    assert_eq!((in_lower, in_upper), (Some(150), Some(100)));
}

/// Covers SPLIT-012 and SPLIT-013: a drag that begins in the text of one pane selects in that pane only, wherever the pointer goes.
#[test]
fn pane_when_a_drag_in_its_text_goes_over_the_other_pane_should_select_in_its_own_text_only() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let (upper, lower) = (bounds(&mut shell, "editor-pane-upper"), bounds(&mut shell, "editor-pane-lower"));
    let from = point(lower.center().x, lower.top() + lower.size.height / 2.0);
    let to = point(upper.center().x, upper.top() + upper.size.height / 2.0);

    // Act
    drag(&mut shell, from, &[below(from, -20.0), to], true);

    // Assert
    let selection_of = |pane: &str| {
        let end = |name: &str| split_number(&shell.fixture, &format!("{pane}/selections/0/{name}"));
        (end("anchor"), end("head"))
    };
    let (anchor, head) = selection_of(LOWER);
    assert!(anchor.is_some() && head < anchor, "the lower pane selected upwards from the press: {anchor:?} to {head:?}");
    assert_eq!(selection_of(UPPER), (Some(0), Some(0)), "the upper pane's caret stays");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"));
}

/// Covers SPLIT-001, SPLIT-002, SPLIT-003 and SPLIT-009: a click on the split button does nothing, a double click splits in half, and the scroll bar's
/// column takes the button's place.
#[test]
fn split_button_when_double_clicked_should_split_the_editor_in_half_and_give_its_place_to_the_scroll_bar() {
    // Arrange
    let mut shell = shell_with_navigation_bar().expect("the window can be opened");
    let theme = Theme::dark();
    let (button, bar) = (bounds(&mut shell, "navigation-split-button"), bounds(&mut shell, "navigation-bar"));
    let position = button.center();
    let modifiers = Modifiers::none();

    // Act
    shell.window.simulate_click(position, modifiers);
    shell.draw();
    let after_click = split_at(&shell.fixture, "");
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 2, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 2 });
    shell.draw();
    shell.draw();

    // Assert
    assert!(button.size.width > px(0.0), "the split button is drawn while the editor is one pane");
    assert_eq!(after_click, Value::Null, "a single click does nothing");
    let lower = bounds(&mut shell, "editor-pane-lower");
    let half = f32::from(lower.bottom() - bar.top()) / 2.0;
    assert!((f32::from(lower.size.height) - half).abs() <= 1.0, "the lower pane has half of the editor with its navigation bar: {lower:?}, {bar:?}");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"));
    assert_eq!(shell.window.debug_bounds("navigation-split-button"), None, "the button is not shown while the editor is split");
    let column = bounds(&mut shell, "navigation-split-scroll-bar");
    let metrics = &theme.metrics;
    let expected_width = metrics.navigation_split_gap.get() + metrics.navigation_split_button_width.get() - metrics.navigation_split_scroll_bar_gap.get();
    assert_eq!((column.right(), column.top(), column.bottom()), (button.right(), bar.top(), bar.bottom()), "{column:?} in {bar:?}");
    assert_eq!(f32::from(column.size.width), expected_width);
    let scale = shell.window.update(|window, _| window.scale_factor());
    let tracks = shell.painted(|colors| colors.scroll_bar_track);
    assert!(tracks.iter().any(|track| is_at(track.bounds.top().as_f32(), column.top(), scale)), "the column has the scroll bar's fill");
}

/// Covers SPLIT-005: the editor keeps the keyboard focus when the split button splits it, so that typing goes on in the lower pane.
#[test]
fn split_button_when_it_splits_the_editor_should_leave_the_keyboard_focus_in_the_text() {
    // Arrange
    let mut shell = shell_with_navigation_bar().expect("the window can be opened");
    let position = bounds(&mut shell, "navigation-split-button").center();
    let modifiers = Modifiers::none();
    shell.window.simulate_input("before ");
    shell.draw();

    // Act
    shell.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 2, first_mouse: false });
    shell.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 2 });
    shell.draw();
    shell.window.simulate_input("after ");
    shell.draw();

    // Assert
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"));
    assert!(shell.fixture.text().starts_with("before after line 1\n"), "typing goes on where it was: {:?}", shell.fixture.text().lines().next());
}

/// Covers SPLIT-001: the split button says what it does.
#[test]
fn split_button_when_the_pointer_rests_on_it_should_show_a_tooltip() {
    // Arrange
    let mut shell = shell_with_navigation_bar().expect("the window can be opened");
    let button = bounds(&mut shell, "navigation-split-button");

    // Act
    shell.window.simulate_mouse_move(button.center(), None, Modifiers::none());
    shell.fixture.context.executor().advance_clock(Duration::from_secs(2));
    shell.draw();

    // Assert
    assert!(shell.window.debug_bounds("tooltip").is_some(), "a tooltip shows over the button at {button:?}");
}

/// Covers SPLIT-003: dragging the split button down splits the editor, and the divider follows the pointer until it is let go.
#[test]
fn split_button_when_dragged_down_should_split_the_editor_where_the_pointer_is_let_go() {
    // Arrange
    let mut shell = shell_with_navigation_bar().expect("the window can be opened");
    let button = bounds(&mut shell, "navigation-split-button").center();

    // Act
    drag(&mut shell, button, &[below(button, 2.0)], false);
    let after_a_small_move = split_at(&shell.fixture, "");
    shell.window.simulate_mouse_move(below(button, 200.0), Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    let while_dragging = (split_at(&shell.fixture, "/focusedPane"), bounds(&mut shell, "editor-split-divider"));
    shell.window.simulate_mouse_move(below(button, 300.0), Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_up(below(button, 300.0), MouseButton::Left, Modifiers::none());
    shell.draw();

    // Assert
    let divider = bounds(&mut shell, "editor-split-divider");
    assert_eq!(after_a_small_move, Value::Null, "a press that hardly moves is no drag");
    assert_eq!(while_dragging.0, json!("lower"), "the editor is split while the button is still held");
    assert!(while_dragging.1.top() <= below(button, 200.0).y && below(button, 200.0).y <= while_dragging.1.bottom(), "{:?}", while_dragging.1);
    assert!(divider.top() <= below(button, 300.0).y && below(button, 300.0).y <= divider.bottom(), "the divider followed the pointer: {divider:?}");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"), "the split stays when the button is let go");
}

/// Covers SPLIT-003: a drag of the split button that ends where a pane has no height left leaves the editor as it was.
#[test]
fn split_button_when_the_drag_ends_at_an_edge_should_leave_the_editor_in_one_pane() {
    for distance in [12.0, 5_000.0] {
        // Arrange
        let mut shell = shell_with_navigation_bar().expect("the window can be opened");
        let button = bounds(&mut shell, "navigation-split-button").center();
        let text = numbered_lines(200);
        put_caret_on_line(&shell.fixture, &text, 8);
        shell.draw();

        // Act
        drag(&mut shell, button, &[below(button, 10.0), below(button, distance)], true);

        // Assert
        assert_eq!(split_at(&shell.fixture, ""), Value::Null, "distance: {distance}");
        assert_eq!(document_caret_and_top(&shell.fixture).0, Some(8), "distance: {distance}: the editor is as it was before the press");
    }
}

/// Covers SPLIT-016: the divider follows the pointer all the way, however low a pane gets while it is dragged.
#[test]
fn divider_when_dragged_should_follow_the_pointer_however_low_a_pane_gets() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let divider = bounds(&mut shell, "editor-split-divider");
    let lower_bottom = bounds(&mut shell, "editor-pane-lower").bottom();

    // Act
    drag(&mut shell, divider.center(), &[below(divider.center(), 100.0)], false);
    let moved = (bounds(&mut shell, "editor-split-divider"), split_at(&shell.fixture, "/upperShare").as_f64());
    shell.window.simulate_mouse_move(point(divider.center().x, lower_bottom - px(8.0)), Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    let at_the_edge = (bounds(&mut shell, "editor-pane-lower"), split_at(&shell.fixture, "/focusedPane"));
    shell.window.simulate_mouse_move(below(divider.center(), 50.0), Some(MouseButton::Left), Modifiers::none());
    shell.draw();
    shell.window.simulate_mouse_up(below(divider.center(), 50.0), MouseButton::Left, Modifiers::none());
    shell.draw();

    // Assert
    assert!(f32::from(moved.0.top() - divider.top() - px(100.0)).abs() <= 1.0, "the divider moved with the pointer: {:?} from {divider:?}", moved.0);
    assert!(moved.1.is_some_and(|share| share > 0.5), "{:?}", moved.1);
    assert!((f32::from(at_the_edge.0.size.height) - 5.0).abs() <= 1.0, "the lower pane has what the pointer leaves it: {:?}", at_the_edge.0);
    assert_eq!(at_the_edge.1, json!("lower"), "the editor stays split while the divider is held");
    let released = bounds(&mut shell, "editor-split-divider");
    assert!(f32::from(released.top() - divider.top() - px(50.0)).abs() <= 1.0, "a release between the edges leaves the divider there: {released:?}");
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"));
}

/// Covers SPLIT-016: the keyboard focus stays in the text while the divider is dragged, so that typing goes on in the pane that had the focus.
#[test]
fn divider_when_it_was_dragged_should_leave_the_keyboard_focus_in_the_text() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    shell.window.simulate_input("before ");
    shell.draw();
    let divider = bounds(&mut shell, "editor-split-divider").center();

    // Act
    drag(&mut shell, divider, &[below(divider, 60.0)], true);
    shell.window.simulate_input("after ");
    shell.draw();

    // Assert
    assert_eq!(split_at(&shell.fixture, "/focusedPane"), json!("lower"));
    assert!(shell.fixture.text().starts_with("before after line 1\n"), "typing goes on where it was: {:?}", shell.fixture.text().lines().next());
}

/// Covers SPLIT-017: a drag of the divider that ends at an edge removes the split, and the pane with the focus stays at either edge.
#[test]
fn divider_when_the_drag_ends_at_an_edge_should_remove_the_split_and_keep_the_pane_with_the_focus() {
    for (case, to_the_top, expected_line) in [("at the top", true, 8), ("at the bottom", false, 8)] {
        // Arrange
        let text = numbered_lines(200);
        let mut shell = SurfaceShell::new("notes.txt", &text).expect("the window can be opened");
        put_caret_on_line(&shell.fixture, &text, 8);
        shell.run(SPLIT, &[]);
        shell.draw();
        let divider = bounds(&mut shell, "editor-split-divider").center();
        let (top, bottom) = (bounds(&mut shell, "editor-pane-upper").top(), bounds(&mut shell, "editor-pane-lower").bottom());
        let edge = point(divider.x, if to_the_top { top + px(3.0) } else { bottom - px(3.0) });

        // Act
        drag(&mut shell, divider, &[below(divider, 30.0), edge], true);

        // Assert
        assert_eq!(split_at(&shell.fixture, ""), Value::Null, "case: {case}");
        assert_eq!(document_caret_and_top(&shell.fixture).0, Some(expected_line), "case: {case}: the lower pane, which has the focus, stays");
        assert_eq!(shell.window.debug_bounds("editor-split-divider"), None, "case: {case}");
    }
}

/// Covers SPLIT-016 and DOCK-059: Esc ends a drag of the divider as a release does.
#[test]
fn divider_when_escape_is_pressed_during_a_drag_should_stay_where_it_is() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", &numbered_lines(200)).expect("the window can be opened");
    shell.run(SPLIT, &[]);
    shell.draw();
    let divider = bounds(&mut shell, "editor-split-divider");
    drag(&mut shell, divider.center(), &[below(divider.center(), 80.0)], false);

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    shell.window.simulate_mouse_move(below(divider.center(), 200.0), Some(MouseButton::Left), Modifiers::none());
    shell.draw();

    // Assert
    let after = bounds(&mut shell, "editor-split-divider");
    assert!(f32::from(after.top() - divider.top() - px(80.0)).abs() <= 1.0, "the divider stays where Esc found it: {after:?} from {divider:?}");
}
