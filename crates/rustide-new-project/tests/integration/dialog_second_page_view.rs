//! Integration tests for the window of the dialog for new projects with its second page (specs/shell/new-project.md, NEWPROJ-020 to NEWPROJ-029, NEWPROJ-038
//! and NEWPROJ-107).

use gpui::{Bounds, Pixels, VisualTestContext, px, size};
use rustide_commands::CommandId;
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, NEW},
    dialog_first_page_view::{click, opened_with, place_of},
    dialog_shell::{DialogShell, SELECT_KIND, SET_LOCATION, SET_PROJECT_NAME, SET_SOLUTION_NAME},
};

/// Opens a main window and over it the dialog with the command `id`, on its second page. The window of the dialog is returned.
///
/// # Errors
///
/// Returns what did not work.
fn second_page(dialog: &mut DialogShell, id: &'static str) -> Result<VisualTestContext, String> {
    let window = opened_with(dialog, id)?;
    dialog.go_to_place()?;
    window.run_until_parked();
    Ok(window)
}

/// Returns where each of `names` was drawn.
///
/// # Errors
///
/// Returns the first one that was not.
fn places<const COUNT: usize>(window: &mut VisualTestContext, names: [&'static str; COUNT]) -> Result<Vec<Bounds<Pixels>>, &'static str> {
    names.into_iter().map(|name| place_of(window, name).ok_or(name)).collect()
}

/// Covers NEWPROJ-020 and NEWPROJ-024: the parts stand one below the other and inside the window, also in the smallest one, where the page scrolls.
#[test]
fn next_when_the_window_is_open_should_place_the_boxes_one_below_the_other() {
    for (case, window_size) in [("as it opens", None), ("as small as it gets", Some(size(px(900.0), px(560.0))))] {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = second_page(&mut dialog, NEW).expect("the second page opens");

        // Act
        if let Some(smallest) = window_size {
            window.simulate_resize(smallest);
        }
        let column = [
            "project-dialog-heading",
            "project-place-kind",
            "project-place-name",
            "project-place-location",
            "project-place-solution",
            "project-place-solution-name",
            "project-place-same-directory",
            "project-place-folder",
        ];
        let column = places(&mut window, column).expect("everything is drawn");
        let row = places(&mut window, ["project-place-browse", "dialog-button-Back", "dialog-button-Next"]).expect("everything is drawn");

        // Assert
        let whole = window.update(|shown, _| shown.viewport_size());
        assert!(column.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "case: {case}: {column:?}");
        assert!(column.iter().chain(&row).all(|place| place.left() > px(0.0) && place.right() < whole.width), "case: {case}: {column:?} {row:?}");
        assert!(column[3].right() < row[0].left() && row[1].right() < row[2].left(), "case: {case}: {row:?}");
        assert!(column[7].bottom() <= row[1].top() && row[2].bottom() < whole.height, "case: {case}: {column:?} {row:?}");
    }
}

/// Covers NEWPROJ-025: for the open solution there is nothing about solutions.
#[test]
fn next_when_the_dialog_adds_to_the_solution_should_draw_only_name_and_location() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");

    // Act
    let mut window = second_page(&mut dialog, ADD_NEW).expect("the second page opens");

    // Assert
    for name in ["project-place-name", "project-place-location", "project-place-browse", "project-place-folder"] {
        assert!(place_of(&mut window, name).is_some(), "case: {name}");
    }
    for name in ["project-place-solution", "project-place-solution-name", "project-place-same-directory"] {
        assert_eq!(place_of(&mut window, name), None, "case: {name}");
    }
}

/// Covers NEWPROJ-021, NEWPROJ-022 and NEWPROJ-107: what one types at once replaces the suggested name, and Tab goes through the boxes in their order.
#[test]
fn next_when_one_types_at_once_should_replace_the_name() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    dialog.creation.shell.files.write("Projects/ConsoleApp1/River.txt", "water");
    let mut window = second_page(&mut dialog, NEW).expect("the second page opens");
    let suggested = dialog.field("/place/projectName");

    // Act
    window.simulate_input("River");
    window.simulate_keystrokes("tab");
    window.simulate_input("x");
    window.simulate_keystrokes("tab tab tab");
    window.simulate_input("Water");
    window.simulate_keystrokes("tab space");
    window.run_until_parked();
    let checked = dialog.field("/place/isSameDirectory");
    window.simulate_keystrokes("space shift-tab");
    window.simulate_input("Lake");
    dialog.looked().expect("the disk answers");

    // Assert
    assert_eq!(suggested, json!("ConsoleApp2"));
    assert_eq!((dialog.field("/place/projectName"), checked), (json!("River"), json!(true)));
    let location = dialog.field("/place/location");
    assert!(location.as_str().is_some_and(|text| text.ends_with('x')), "{location}");
    let solution_name = dialog.field("/place/solutionName");
    assert!(solution_name.as_str().is_some_and(|text| text.ends_with("Lake")), "{solution_name}");
}

/// Covers NEWPROJ-024 and NEWPROJ-107: the list of the solution opens with a click and with a key, and Esc closes only the list.
#[test]
fn solution_list_when_it_is_open_should_take_a_choice() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = second_page(&mut dialog, NEW).expect("the second page opens");

    // Act
    let is_there = click(&mut window, "project-place-solution", 1);
    let is_chosen = click(&mut window, "project-place-choice-1", 1);
    let by_mouse = (dialog.field("/place/solution"), place_of(&mut window, "project-place-same-directory"));
    window.simulate_keystrokes("space up enter");
    window.run_until_parked();
    let by_keys = dialog.field("/place/solution");
    window.simulate_keystrokes("down escape");
    window.run_until_parked();

    // Assert
    assert!(is_there && is_chosen);
    assert_eq!(by_mouse, (json!("open"), None));
    assert_eq!((by_keys, dialog.field("/page")), (json!("new"), json!("place")));
}

/// Covers NEWPROJ-020, NEWPROJ-030 and NEWPROJ-107: the box of the location has a list of the places used before, which opens with Down and with its arrow.
/// Without any there is no arrow.
#[test]
fn location_list_when_a_place_was_used_should_offer_it() {
    // Arrange
    let mut unused = DialogShell::new().expect("the shell can be set up");
    let mut without_any = second_page(&mut unused, NEW).expect("the second page opens");
    let first_arrow = place_of(&mut without_any, "project-place-locations");
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let used = dialog.creation.path("Shop/New");
    dialog.creation.begin(false, NEW, &[("kind", "console"), ("name", "Gate"), ("location", &used)]).expect("the creation starts");
    dialog.creation.creating_host().expect("the host is asked to create").create();
    dialog.creation.ended();
    let mut window = second_page(&mut dialog, NEW).expect("the second page opens");
    let elsewhere = dialog.creation.path("Elsewhere");

    // Act
    dialog.act(SET_LOCATION, &[("text", &elsewhere)]).expect("the box is there");
    window.simulate_keystrokes("tab down down enter");
    window.run_until_parked();
    let by_keys = dialog.field("/place/location");
    dialog.act(SET_LOCATION, &[("text", &elsewhere)]).expect("the box is there");
    let is_open = click(&mut window, "project-place-locations", 1);
    let is_chosen = click(&mut window, "project-place-choice-0", 1);

    // Assert
    assert_eq!(first_arrow, None);
    assert!(is_open && is_chosen);
    assert_eq!((by_keys, dialog.field("/place/location")), (json!(used), json!(used)));
}

/// Covers NEWPROJ-107: Enter presses "..." and "Back" while they have the focus, and does not go on.
#[test]
fn enter_when_a_button_has_the_focus_should_press_it() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = second_page(&mut dialog, NEW).expect("the second page opens");

    // Act
    window.simulate_keystrokes("tab tab enter");
    window.run_until_parked();
    let is_asked = window.did_prompt_for_paths();
    window.simulate_path_prompt_response(|_| None);
    window.run_until_parked();
    let page = dialog.field("/page");
    window.simulate_keystrokes("tab tab tab tab enter");
    window.run_until_parked();

    // Assert
    assert!(is_asked);
    assert_eq!((page, dialog.field("/page")), (json!("place"), json!("kind")));
}

/// Covers NEWPROJ-027 and NEWPROJ-029: a sentence below a wrong box moves the rest down and takes the line with the folder away, and what is in the way is said
/// below that line.
#[test]
fn set_project_name_when_the_name_is_wrong_should_move_the_rest_down() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    dialog.creation.shell.files.write("Projects/Water/River/Bed.txt", "water");
    let mut window = second_page(&mut dialog, NEW).expect("the second page opens");
    dialog.act(SET_SOLUTION_NAME, &[("text", "Water")]).expect("the box is there");
    let before = place_of(&mut window, "project-place-location").expect("the box is drawn");

    // Act
    dialog.act(SET_PROJECT_NAME, &[("text", "a?b")]).expect("the box is there");
    let wrong = places(&mut window, ["project-place-name", "project-place-name-problem", "project-place-location"]).expect("everything is drawn");
    let line = place_of(&mut window, "project-place-folder");
    dialog.act(SET_PROJECT_NAME, &[("text", "River")]).expect("the box is there");
    let full = places(&mut window, ["project-place-folder", "project-place-folder-problem"]).expect("everything is drawn");

    // Assert
    assert!(wrong[0].bottom() <= wrong[1].top() && wrong[1].bottom() <= wrong[2].top(), "{wrong:?}");
    assert!(wrong[2].top() > before.top());
    assert_eq!(line, None);
    assert!(full[0].bottom() <= full[1].top(), "{full:?}");
    assert_eq!(place_of(&mut window, "project-place-name-problem"), None);
}

/// Covers NEWPROJ-003, NEWPROJ-038 and NEWPROJ-107: "Back" goes to the first page, where the arrow keys move in the list at once, and Esc closes the second
/// page.
#[test]
fn back_when_it_is_clicked_should_show_the_kinds_again() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = second_page(&mut dialog, NEW).expect("the second page opens");

    // Act
    let is_there = click(&mut window, "dialog-button-Back", 1);
    let page = dialog.field("/page");
    window.simulate_keystrokes("down");
    window.run_until_parked();
    let selected = dialog.selected();
    dialog.go_to_place().expect("the second page opens again");
    window.run_until_parked();
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert!(is_there);
    assert_eq!((page, selected.as_str()), (json!("kind"), "console F#"));
    assert_eq!(dialog.state(), Value::Null);
}

/// Covers NEWPROJ-017 and NEWPROJ-105: Enter, a double click and "Next" go on from the first page.
#[test]
fn first_page_when_one_goes_on_should_show_the_second() {
    for case in ["enter", "double click", "button"] {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = opened_with(&mut dialog, NEW).expect("the window opens");

        // Act
        let is_there = match case {
            "enter" => {
                window.simulate_keystrokes("enter");
                true
            }
            "button" => click(&mut window, "dialog-button-Next", 1),
            _ => click(&mut window, "project-kinds-row-1", 2),
        };
        window.run_until_parked();

        // Assert
        assert!(is_there, "case: {case}");
        assert_eq!(dialog.field("/page"), json!("place"), "case: {case}");
        assert!(place_of(&mut window, "project-place-name").is_some(), "case: {case}");
    }
}

/// Covers NEWPROJ-035: a kind without any option has "Create" in the place of "Next", and neither does anything yet, which their color says (AGENTS.md, rule
/// 30).
#[test]
fn second_page_when_the_kind_has_no_option_should_have_create() {
    for (kind, language, shown, hidden) in
        [("river", None, "dialog-button-Create", "dialog-button-Next"), ("console", Some("C#"), "dialog-button-Next", "dialog-button-Create")]
    {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
        let pairs: Vec<(&str, &str)> = [("kind", kind)].into_iter().chain(language.map(|name| ("language", name))).collect();
        dialog.act(SELECT_KIND, &pairs).expect("the kind is shown");

        // Act
        dialog.go_to_place().expect("the second page opens");

        // Assert
        assert!(place_of(&mut window, shown).is_some() && place_of(&mut window, hidden).is_none(), "case: {kind}");
        let are_implemented = ["new-project.choose-options", "new-project.create"]
            .map(|id| dialog.creation.shell.context.update(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))));
        assert_eq!(are_implemented, [false, false], "case: {kind}");
    }
}
