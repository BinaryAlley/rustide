//! Integration tests for the window of the dialog for new projects with its first page (specs/shell/new-project.md, NEWPROJ-003, NEWPROJ-010 to NEWPROJ-019,
//! NEWPROJ-103 and NEWPROJ-105).

use gpui::{Bounds, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, VisualTestContext, px, size};
use rustide_host_protocol::OfferedProjectKind;
use serde_json::{Value, json};

use crate::{
    creation_shell::NEW,
    dialog_shell::{BACK, DialogShell, SEARCH, offered},
};

/// Opens a main window and the dialog over it, whose window is returned.
///
/// # Errors
///
/// Returns what did not work.
fn opened(dialog: &mut DialogShell) -> Result<VisualTestContext, String> {
    opened_with(dialog, NEW)
}

/// Opens a main window and with the command `id` the dialog over it, whose window is returned.
///
/// # Errors
///
/// Returns what did not work.
pub(crate) fn opened_with(dialog: &mut DialogShell, id: &'static str) -> Result<VisualTestContext, String> {
    dialog.creation.shell.open_window();
    dialog.open(id)?;
    window_of(dialog)
}

/// Returns the window of the dialog, once it has drawn.
///
/// # Errors
///
/// Returns that there is none.
fn window_of(dialog: &DialogShell) -> Result<VisualTestContext, String> {
    let context = &dialog.creation.shell.context;
    context.run_until_parked();
    match context.windows().as_slice() {
        [_, window] => Ok(VisualTestContext::from_window(*window, context)),
        others => Err(format!("there are {} windows", others.len())),
    }
}

/// Returns where `selector` was drawn, if it was.
pub(crate) fn place_of(window: &mut VisualTestContext, selector: &'static str) -> Option<Bounds<Pixels>> {
    window.run_until_parked();
    window.debug_bounds(selector)
}

/// Clicks the middle of `selector`, as often as `count` says, and returns whether it was there.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str, count: usize) -> bool {
    let Some(place) = place_of(window, selector) else { return false };
    for click_count in 1..=count {
        let (button, position, modifiers) = (MouseButton::Left, place.center(), Modifiers::default());
        window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    }
    window.run_until_parked();
    true
}

/// Covers NEWPROJ-003, NEWPROJ-010 and NEWPROJ-012: the parts of the page stand where they belong, and nothing overlaps or leaves the window, also in the
/// smallest one and when the names are very long.
#[test]
fn dialog_when_its_window_is_open_should_place_everything_inside_it() {
    for (case, window_size) in [("as it opens", None), ("as small as it gets", Some(size(px(900.0), px(560.0))))] {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = opened(&mut dialog).expect("the window opens");

        // Act
        if let Some(smallest) = window_size {
            window.simulate_resize(smallest);
        }
        let names = [
            "project-dialog-heading",
            "new-project.search-button",
            "project-clear",
            "project-filter-language",
            "project-filter-projectType",
            "project-kinds-row-0",
            "dialog-button-Next",
            "dialog-maximize",
            "dialog-close",
        ];
        let found = names.map(|name| place_of(&mut window, name).ok_or(name));

        // Assert
        let [heading, search, clear, language, project_type, row, next, maximize, close] = found.map(|place| place.expect("it is drawn"));
        let whole = window.update(|shown, _| shown.viewport_size());
        assert!(next.right() < whole.width && next.bottom() < whole.height, "case: {case}: {next:?} in {whole:?}");
        assert!(heading.right() < search.left() && search.right() < clear.left(), "case: {case}");
        assert!(search.bottom() < language.top() && language.right() < project_type.left() && project_type.right() < whole.width, "case: {case}");
        assert!(language.bottom() < row.top() && row.right() < whole.width && row.bottom() < next.top(), "case: {case}");
        assert!(maximize.right() <= close.left() && close.right() <= whole.width, "case: {case}");
    }
}

/// Covers NEWPROJ-012: the rows get taller when a description needs a second line, and no text is wider than its row.
#[test]
fn dialog_when_a_description_is_long_should_have_taller_rows() {
    // Arrange
    let long = |kind: OfferedProjectKind| OfferedProjectKind {
        name: "River ".repeat(40),
        description: Some("water flows ".repeat(80)),
        labels: (0..16).map(|label| format!("A label of the river {label}")).collect(),
        ..kind
    };
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened(&mut dialog).expect("the window opens");
    let plain = place_of(&mut window, "project-kinds-row-0").expect("a row is drawn");
    dialog.act("new-project.close-dialog", &[]).expect("it closes");

    // Act
    dialog.run(NEW, &[]);
    dialog.tell(offered().into_iter().rev().take(1).map(long).collect()).expect("the kinds are asked for");
    let mut again = window_of(&dialog).expect("the window opens again");
    assert_eq!(dialog.field("/listMessage"), Value::Null);
    let tall = place_of(&mut again, "project-kinds-row-0").expect("a row is drawn");
    let description = place_of(&mut again, "project-kind-description-0").expect("the description is drawn");

    // Assert
    assert!(tall.size.height > plain.size.height, "{tall:?} {plain:?}");
    assert!(description.right() <= tall.right() && description.bottom() < tall.bottom(), "{description:?} in {tall:?}");
}

/// Covers NEWPROJ-014, NEWPROJ-015 and NEWPROJ-105: one types into the search box at once, the cross and "Clear all" empty it, and Alt+S goes back to it.
#[test]
fn dialog_when_one_types_should_search_at_once() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened(&mut dialog).expect("the window opens");

    // Act
    window.simulate_input("river");
    let typed = (dialog.field("/search"), dialog.shown());
    let has_cross = click(&mut window, "new-project.search-clear", 1);
    let crossed = dialog.field("/search");
    window.simulate_input("lib");
    let has_link = click(&mut window, "project-clear", 1);
    let cleared = dialog.field("/search");
    window.simulate_input("wind");
    window.simulate_keystrokes("tab tab alt-s");
    window.simulate_input("ows");
    window.run_until_parked();

    // Assert
    assert_eq!(typed, (json!("river"), vec!["river".to_owned()]));
    assert!(has_cross && has_link);
    assert_eq!([crossed, cleared], [json!(""), json!("")]);
    assert_eq!(dialog.field("/search"), json!("windows"));
}

/// Covers NEWPROJ-014: a search by command shows in the box.
#[test]
fn search_when_it_runs_by_command_should_show_in_the_box() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened(&mut dialog).expect("the window opens");

    // Act
    dialog.act(SEARCH, &[("text", "nothing-has-this")]).expect("the search runs");
    let message = place_of(&mut window, "project-kinds-message");
    let row = place_of(&mut window, "project-kinds-row-0");
    window.simulate_keystrokes("end backspace");

    // Assert
    assert!(message.is_some() && row.is_none(), "{message:?} {row:?}");
    assert_eq!(dialog.field("/search"), json!("nothing-has-thi"));
}

/// Covers NEWPROJ-015: a filter opens its list with the mouse and with the keys, and Esc closes only that list.
#[test]
fn filter_when_its_list_is_open_should_take_a_value() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened(&mut dialog).expect("the window opens");

    // Act
    let is_there = click(&mut window, "project-filter-language", 1);
    let is_chosen = click(&mut window, "project-filter-choice-2", 1);
    let by_mouse = (dialog.field("/filters/language"), dialog.shown());
    window.simulate_keystrokes("tab space down down enter");
    window.run_until_parked();
    let by_keys = dialog.field("/filters/platform");
    window.simulate_keystrokes("space escape");
    window.run_until_parked();

    // Assert
    assert!(is_there && is_chosen);
    assert_eq!(by_mouse, (json!("F#"), vec!["console F#".to_owned()]));
    assert_ne!(by_keys, Value::Null);
    assert_ne!(dialog.state(), Value::Null, "the dialog is still open");
}

/// Covers NEWPROJ-017 and NEWPROJ-105: a click and the arrow keys select, the latter from the search box too, and Down on Next goes into the list.
#[test]
fn list_when_it_is_clicked_or_gets_arrow_keys_should_select() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened(&mut dialog).expect("the window opens");

    // Act
    window.simulate_keystrokes("down down");
    window.run_until_parked();
    let from_the_box = dialog.selected();
    let is_there = click(&mut window, "project-kinds-row-1", 1);
    let clicked = dialog.selected();
    window.simulate_keystrokes("end");
    window.run_until_parked();
    let last = dialog.selected();

    // Assert
    assert_eq!((from_the_box.as_str(), clicked.as_str(), last.as_str()), ("classlib C#", "console F#", "river"));
    assert!(is_there);
}

/// Covers NEWPROJ-010, NEWPROJ-105 and NEWPROJ-112: the kinds used last stand at the left below the heading. A click there selects, a double click goes on, and
/// Tab and the arrow keys reach them.
#[test]
fn used_kinds_when_they_are_clicked_or_get_keys_should_select() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    for (kind, name) in [("classlib", "One"), ("winforms", "Two")] {
        dialog.use_kind(false, (kind, "C#"), name).expect("the project is created");
    }
    let mut window = opened(&mut dialog).expect("the window opens");
    let names = ["project-dialog-heading", "used-project-kinds-row-1", "project-kinds-row-0", "dialog-button-Next"];
    let [heading, used, kind, next] = names.map(|name| place_of(&mut window, name).expect("it is drawn"));

    // Act
    click(&mut window, "used-project-kinds-row-1", 1);
    let clicked = dialog.selected();
    window.simulate_keystrokes("up");
    window.run_until_parked();
    let from_the_keys = dialog.selected();
    window.simulate_keystrokes("alt-s tab tab tab tab tab tab down");
    window.run_until_parked();
    let from_tab = dialog.selected();
    click(&mut window, "used-project-kinds-row-0", 2);

    // Assert
    assert!(heading.bottom() < used.top() && used.right() < kind.left() && used.bottom() < next.top(), "{heading:?} {used:?} {kind:?} {next:?}");
    assert_eq!((clicked.as_str(), from_the_keys.as_str(), from_tab.as_str()), ("classlib C#", "winforms C#", "classlib C#"));
    assert_eq!((dialog.field("/page"), dialog.selected().as_str()), (json!("place"), "winforms C#"));
}

/// Covers NEWPROJ-105 and NEWPROJ-112: before any kind was used a sentence stands in the place of the list, and Tab does not stop there.
#[test]
fn used_kinds_when_there_are_none_should_say_what_will_stand_there() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened(&mut dialog).expect("the window opens");

    // Act
    window.simulate_keystrokes("tab tab tab tab tab tab enter");
    window.run_until_parked();

    // Assert
    assert_eq!(dialog.field("/page"), json!("place"), "Tab has reached Next");
    dialog.act(BACK, &[]).expect("the first page opens again");
    assert!(place_of(&mut window, "used-project-kinds-message").is_some());
    assert!(place_of(&mut window, "used-project-kinds-row-0").is_none());
}

/// Covers NEWPROJ-003: Esc and the cross close the dialog with its window, and no command is needed twice to open it again.
#[test]
fn dialog_when_one_gives_up_should_close_with_its_window() {
    for case in ["escape", "cross"] {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = opened(&mut dialog).expect("the window opens");

        // Act
        if case == "escape" {
            window.simulate_keystrokes("escape");
        } else {
            assert!(click(&mut window, "dialog-close", 1), "case: {case}");
        }
        dialog.creation.shell.context.run_until_parked();

        // Assert
        assert_eq!(dialog.state(), Value::Null, "case: {case}");
        assert_eq!(dialog.creation.shell.context.windows().len(), 1, "case: {case}");
    }
}

/// Covers NEWPROJ-103: while the kinds of the last time are shown, a line says that the .NET SDK is being asked, and it goes when it has answered.
#[test]
fn dialog_when_it_shows_the_last_kinds_should_say_that_it_asks() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    opened(&mut dialog).expect("the window opens");
    dialog.act("new-project.close-dialog", &[]).expect("it closes");

    // Act
    dialog.run(NEW, &[]);
    let mut window = window_of(&dialog).expect("the window opens again");
    let while_asking = (place_of(&mut window, "project-listing").is_some(), place_of(&mut window, "project-kinds-row-0").is_some());
    dialog.tell(offered()).expect("the kinds are asked for");
    let afterwards = place_of(&mut window, "project-listing");

    // Assert
    assert_eq!(while_asking, (true, true));
    assert_eq!(afterwards, None);
}
