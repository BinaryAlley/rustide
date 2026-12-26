//! Integration tests for the keys of the dialog for new projects when something happens beside them: a list that is open while the page changes, a list without
//! rows, and more options than the window has room for (specs/shell/new-project.md, NEWPROJ-003, NEWPROJ-014, NEWPROJ-035, NEWPROJ-105, NEWPROJ-108 and
//! NEWPROJ-110).

use gpui::{VisualTestContext, px, size};
use rustide_host_protocol::{OfferedProjectKind, ProjectKindOption, ProjectKindOptionType};
use serde_json::{Value, json};

use crate::{
    creation_shell::NEW,
    dialog_first_page_view::{click, opened_with, place_of},
    dialog_shell::{CHOOSE_OPTIONS, CLOSE, DialogShell, SEARCH, SET_SOLUTION, offered},
};

/// Opens a main window and over it the dialog for a new solution, whose window is returned before the SDK has told its kinds.
///
/// # Errors
///
/// Returns that there is no window of the dialog.
fn opened_unlisted(dialog: &mut DialogShell) -> Result<VisualTestContext, String> {
    dialog.creation.shell.open_window();
    dialog.run(NEW, &[]);
    last_window(dialog)
}

/// Returns the window that was opened last, once it has drawn.
///
/// # Errors
///
/// Returns that only the main window is there.
fn last_window(dialog: &DialogShell) -> Result<VisualTestContext, String> {
    let context = &dialog.creation.shell.context;
    context.run_until_parked();
    match context.windows().as_slice() {
        [_, .., window] => Ok(VisualTestContext::from_window(*window, context)),
        others => Err(format!("there are {} windows", others.len())),
    }
}

/// Returns the kinds of the tests, of which the first one has `count` options to check, each called `name` with its number behind it.
fn with_options(count: usize, name: &str) -> Vec<OfferedProjectKind> {
    let option = |number: usize| ProjectKindOption {
        name: format!("wave{number}"),
        display_name: format!("{name}{number}"),
        description: Some("What the wave does.".to_owned()),
        option_type: ProjectKindOptionType::YesNo,
        default_value: Some("false".to_owned()),
        is_required: false,
        usable_with: None,
    };
    let mut kinds = offered();
    if let Some(edition) = kinds.first_mut().and_then(|kind| kind.editions.first_mut()) {
        edition.options = (0..count).map(option).collect();
    }
    kinds
}

/// Covers NEWPROJ-003 and NEWPROJ-108: Esc closes the dialog after it went back to the first page by itself while a list of the second page was open. It does
/// not: the list is no longer drawn but still counts as open, so the dialog hears no key any more.
#[test]
fn escape_when_the_kinds_arrive_late_over_an_open_list_should_close_the_dialog() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    opened_with(&mut dialog, NEW).expect("the window opens");
    dialog.act(CLOSE, &[]).expect("the dialog closes");
    dialog.run(NEW, &[]);
    let mut window = last_window(&dialog).expect("the window opens again");
    dialog.go_to_place().expect("the kinds of the last time can be used");
    let is_open = click(&mut window, "project-place-solution", 1) && place_of(&mut window, "project-place-choice-1").is_some();

    // Act
    dialog.tell(offered().into_iter().skip(2).collect()).expect("the kinds are asked for again");
    window.run_until_parked();
    let page = dialog.field("/page");
    window.simulate_keystrokes("escape");
    dialog.creation.shell.context.run_until_parked();

    // Assert
    assert!(is_open);
    assert_eq!(page, json!("kind"), "the chosen kind is gone");
    assert_eq!(dialog.state(), Value::Null, "the dialog has not heard the key");
}

/// Covers NEWPROJ-003 and NEWPROJ-111: Esc closes the dialog after it went back to the second page by itself while a list of the third page was open. It does
/// not, for the same reason.
#[test]
fn escape_when_the_solution_closes_under_an_open_list_should_close_the_dialog() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
    dialog.go_to_place().expect("the second page opens");
    dialog.act(SET_SOLUTION, &[("solution", "open")]).expect("a solution is open");
    dialog.looked().expect("the disk answers");
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");
    let is_open = click(&mut window, "project-framework", 1) && place_of(&mut window, "project-option-choice-0").is_some();

    // Act
    dialog.creation.shell.run("file.close-solution", &[]);
    dialog.looked().expect("the disk answers");
    let page = dialog.field("/page");
    window.simulate_keystrokes("escape");
    dialog.creation.shell.context.run_until_parked();

    // Assert
    assert!(is_open);
    assert_eq!(page, json!("place"));
    assert_eq!(dialog.state(), Value::Null, "the dialog has not heard the key");
}

/// Covers NEWPROJ-014 and NEWPROJ-105: Alt+S goes from the open list of a filter to the search box, and Enter goes on from there. It does not: the list stays
/// open without the focus, so neither it nor the dialog hears the key.
#[test]
fn enter_when_alt_s_has_left_an_open_filter_should_go_on() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
    let is_open = click(&mut window, "project-filter-language", 1) && place_of(&mut window, "project-filter-choice-1").is_some();

    // Act
    window.simulate_keystrokes("alt-s");
    window.simulate_input("lib");
    window.run_until_parked();
    let searched = dialog.field("/search");
    window.simulate_keystrokes("enter");
    window.run_until_parked();

    // Assert
    assert!(is_open);
    assert_eq!(searched, json!("lib"), "the search box has the focus");
    assert_eq!(dialog.field("/page"), json!("place"), "the dialog has not heard the key");
}

/// Covers NEWPROJ-003, NEWPROJ-016 and NEWPROJ-105: with nothing found, Esc closes the dialog from every place that Tab goes to. It does not
/// from the place of the list: that is not drawn then, but Tab still gives it the focus, and the dialog hears no key any more.
#[test]
fn escape_when_nothing_is_found_should_close_the_dialog_from_every_control() {
    for tab_count in 0..=6 {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
        dialog.act(SEARCH, &[("text", "nothing-has-this")]).expect("the search runs");
        window.run_until_parked();

        // Act
        for _ in 0..tab_count {
            window.simulate_keystrokes("tab");
            window.run_until_parked();
        }
        window.simulate_keystrokes("escape");
        dialog.creation.shell.context.run_until_parked();

        // Assert
        assert_eq!(dialog.state(), Value::Null, "case: after {tab_count} times Tab");
    }
}

/// Covers NEWPROJ-016 and NEWPROJ-105: with nothing found, Tab goes around: from the search box over "Clear all" and the filters back to it.
/// It does not: it stays where the list would be, which hears no key.
#[test]
fn tab_when_nothing_is_found_should_come_back_to_the_search_box() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
    dialog.act(SEARCH, &[("text", "nothing-has-this")]).expect("the search runs");
    window.run_until_parked();

    // Act
    let mut typed_at = Vec::new();
    for tab_count in 1..=7 {
        window.simulate_keystrokes("tab");
        window.run_until_parked();
        let before = dialog.field("/search");
        window.simulate_input("x");
        window.run_until_parked();
        if dialog.field("/search") != before {
            typed_at.push(tab_count);
        }
    }

    // Assert
    assert!(!typed_at.is_empty(), "Tab never comes back to the search box: {}", dialog.field("/search"));
}
/// Covers NEWPROJ-110: the option that Tab goes to can be seen, also in a small window that has no room for all of them. It cannot: the page does not scroll to
/// the focus, as that of the options window does.
#[test]
fn tab_when_the_options_need_more_room_should_show_the_focused_one() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_unlisted(&mut dialog).expect("the window opens");
    dialog.tell(with_options(30, "Wave ")).expect("the kinds are asked for");
    dialog.go_to_options().expect("the third page opens");
    window.simulate_resize(size(px(900.0), px(560.0)));
    let before = place_of(&mut window, "project-option-wave29").expect("the last option is there");

    // Act
    window.simulate_keystrokes(&["tab"; 30].join(" "));
    window.simulate_keystrokes("space");
    window.run_until_parked();

    // Assert
    let button = place_of(&mut window, "dialog-button-Create").expect("the button is drawn");
    let after = place_of(&mut window, "project-option-wave29").expect("the last option is there");
    let options = dialog.field("/options/options");
    let value = options.as_array().and_then(|rows| rows.last()).and_then(|row| row.get("value")).cloned();
    assert!(before.top() > button.bottom(), "there is room for all of them: {before:?} {button:?}");
    assert_eq!(value, Some(json!("true")), "the last option has the focus");
    assert!(after.bottom() <= button.top(), "the focused option is out of sight: {after:?} {button:?}");
}

/// Covers NEWPROJ-035: the sign beside an option with a very long name is inside the window, so that its tooltip can be read. It is not beside a check box,
/// whose name is not cut.
#[test]
fn choose_options_when_the_name_of_an_option_is_long_should_keep_its_sign_inside() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_unlisted(&mut dialog).expect("the window opens");
    dialog.tell(with_options(1, &"river ".repeat(42))).expect("the kinds are asked for");

    // Act
    dialog.go_to_options().expect("the third page opens");
    window.simulate_resize(size(px(900.0), px(560.0)));

    // Assert
    let whole = window.update(|shown, _| shown.viewport_size());
    let sign = place_of(&mut window, "project-option-wave0-sign").expect("the sign is drawn");
    assert!(sign.right() < whole.width, "{sign:?} in {whole:?}");
}

/// Covers NEWPROJ-003 and NEWPROJ-111: Esc cancels the creation and closes the dialog, whatever has begun it and wherever the focus was.
#[test]
fn escape_when_a_project_is_being_created_should_close_the_dialog() {
    for (case, keys, is_clicked) in
        [("Enter in the first option", "enter", false), ("Space on Create", "shift-tab space", false), ("a click on Create", "", true)]
    {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
        dialog.go_to_options().expect("the third page opens");
        window.run_until_parked();
        if is_clicked {
            assert!(click(&mut window, "dialog-button-Create", 1), "case: {case}");
        } else {
            window.simulate_keystrokes(keys);
            window.run_until_parked();
        }
        let is_creating = dialog.field("/isCreating");

        // Act
        window.simulate_keystrokes("escape");
        dialog.creation.shell.context.run_until_parked();

        // Assert
        assert_eq!(is_creating, json!(true), "case: {case}");
        assert_eq!(dialog.state(), Value::Null, "case: {case}");
    }
}

/// Covers NEWPROJ-003, NEWPROJ-024 and NEWPROJ-108: Esc closes the dialog after the box that had the focus went away with the open solution.
/// It does not: the focus stays with what is not drawn, so the dialog hears no key.
#[test]
fn escape_when_the_focused_box_has_gone_should_close_the_dialog() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
    dialog.go_to_place().expect("the second page opens");
    window.run_until_parked();
    window.simulate_keystrokes("tab tab tab");
    window.run_until_parked();

    // Act
    dialog.creation.shell.run("file.close-solution", &[]);
    dialog.looked().expect("the disk answers");
    let box_place = place_of(&mut window, "project-place-solution");
    window.simulate_keystrokes("escape");
    dialog.creation.shell.context.run_until_parked();

    // Assert
    assert_eq!(box_place, None);
    assert_eq!(dialog.state(), Value::Null, "the dialog has not heard the key");
}
