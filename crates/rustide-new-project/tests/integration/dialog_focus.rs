//! Integration tests for the focus of the dialog for new projects when what had it goes away, and for the pages that scroll to it
//! (specs/shell/new-project.md, NEWPROJ-107, NEWPROJ-108 and NEWPROJ-116).

use gpui::{VisualTestContext, px, size};
use serde_json::{Value, json};

use crate::{
    creation_shell::NEW,
    dialog_first_page_view::{click, opened_with, place_of},
    dialog_shell::{BACK, CHOOSE_OPTIONS, CLOSE, DialogShell, offered},
};

/// Opens the dialog a second time, with the kinds of the last time, while the SDK is still asked. Returns its window.
///
/// # Errors
///
/// Returns what did not work.
fn opened_again(dialog: &mut DialogShell) -> Result<VisualTestContext, String> {
    opened_with(dialog, NEW)?;
    dialog.act(CLOSE, &[])?;
    dialog.run(NEW, &[]);
    let context = &dialog.creation.shell.context;
    context.run_until_parked();
    let window = context.windows().last().copied().ok_or("there is no window")?;
    Ok(VisualTestContext::from_window(window, context))
}

/// Covers NEWPROJ-108 and NEWPROJ-116: the open list of "Solution" closes when its box goes away with the open solution, and the first box of the page has the
/// focus then.
#[test]
fn close_solution_when_the_list_of_solutions_is_open_should_give_the_name_the_focus() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
    dialog.go_to_place().expect("the second page opens");
    let is_open = click(&mut window, "project-place-solution", 1) && place_of(&mut window, "project-place-choice-1").is_some();

    // Act
    dialog.creation.shell.run("file.close-solution", &[]);
    dialog.looked().expect("the disk answers");

    // Assert
    let list = place_of(&mut window, "project-place-choice-1");
    window.simulate_input("River");
    window.run_until_parked();
    assert!(is_open);
    assert_eq!(list, None, "the list is still there");
    assert!(dialog.field("/place/projectName").as_str().is_some_and(|name| name.contains("River")), "{}", dialog.state());
}

/// Covers NEWPROJ-108 and NEWPROJ-116: when the SDK tells no kinds any more, the first page has no list that could have the focus, so the search box has it.
#[test]
fn dialog_when_no_kinds_are_left_should_give_the_search_box_the_focus() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_again(&mut dialog).expect("the window opens again");
    dialog.go_to_place().expect("the kinds of the last time can be used");
    window.run_until_parked();

    // Act
    dialog.tell(Vec::new()).expect("the kinds are asked for again");
    window.run_until_parked();

    // Assert
    window.simulate_input("lake");
    window.run_until_parked();
    assert_eq!((dialog.field("/page"), dialog.field("/search")), (json!("kind"), json!("lake")));
}

/// Covers NEWPROJ-116: the open list of the frameworks closes when the kind has no frameworks any more, and Esc closes the dialog.
#[test]
fn dialog_when_the_box_of_an_open_list_goes_away_should_close_the_list() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_again(&mut dialog).expect("the window opens again");
    dialog.go_to_place().expect("the kinds of the last time can be used");
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");
    let is_open = click(&mut window, "project-framework", 1) && place_of(&mut window, "project-option-choice-0").is_some();
    let mut kinds = offered();
    for edition in kinds.iter_mut().flat_map(|kind| &mut kind.editions) {
        edition.frameworks.clear();
    }

    // Act
    dialog.tell(kinds).expect("the kinds are asked for again");

    // Assert
    let list = place_of(&mut window, "project-option-choice-0");
    let page = dialog.field("/page");
    window.simulate_keystrokes("escape");
    dialog.creation.shell.context.run_until_parked();
    assert!(is_open);
    assert_eq!((list, page), (None, json!("options")));
    assert_eq!(dialog.state(), Value::Null, "the dialog has not heard the key");
}

/// Covers NEWPROJ-107: the box that Tab goes to on the second page can be seen, also in a window that has no room for all of them.
#[test]
fn tab_when_the_second_page_needs_more_room_should_show_the_focused_box() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
    dialog.go_to_place().expect("the second page opens");
    window.simulate_resize(size(px(900.0), px(320.0)));
    let before = place_of(&mut window, "project-place-same-directory").expect("the check box is there");

    // Act
    window.simulate_keystrokes("tab tab tab tab tab space");
    window.run_until_parked();

    // Assert
    let button = place_of(&mut window, "dialog-button-Next").expect("the button is drawn");
    let after = place_of(&mut window, "project-place-same-directory").expect("the check box is there");
    assert!(before.bottom() > button.top(), "there is room for all of them: {before:?} {button:?}");
    assert_eq!(dialog.field("/place/isSameDirectory"), json!(true), "the check box has the focus");
    assert!(after.bottom() <= button.top(), "the focused box is out of sight: {after:?} {button:?}");
}

/// Covers NEWPROJ-107: a page that was scrolled and is shown again begins at its top, where the control with the focus is.
#[test]
fn next_when_the_page_was_scrolled_before_should_show_it_from_its_top() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
    dialog.go_to_place().expect("the second page opens");
    window.simulate_resize(size(px(900.0), px(320.0)));
    let before = place_of(&mut window, "project-place-name").expect("the box is there");
    window.simulate_keystrokes("tab tab tab tab tab");
    let scrolled = place_of(&mut window, "project-place-name").expect("the box is there");
    dialog.act(BACK, &[]).expect("there is a page before");
    window.run_until_parked();

    // Act
    dialog.go_to_place().expect("the second page opens");

    // Assert
    let after = place_of(&mut window, "project-place-name").expect("the box is there");
    assert!(scrolled.top() < before.top(), "nothing was scrolled: {scrolled:?} {before:?}");
    assert_eq!(after, before);
}

/// Covers SCROLLBAR-001 and SCROLLBAR-006: the second and the third page have a scroll bar with an arrow at each end in a window that is too low for them, and
/// none in a high one.
#[test]
fn page_when_the_window_is_too_low_should_have_a_scroll_bar_with_arrows() {
    let place = ["project-place-page-scroll-arrow-up", "project-place-page-scroll-thumb", "project-place-page-scroll-arrow-down"];
    let options = ["project-option-page-scroll-arrow-up", "project-option-page-scroll-thumb", "project-option-page-scroll-arrow-down"];
    for (page, parts) in [("place", place), ("options", options)] {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = opened_with(&mut dialog, NEW).expect("the window opens");
        if page == "place" { dialog.go_to_place() } else { dialog.go_to_options() }.expect("the page opens");
        let mut drawn_at = |height: f32| {
            window.simulate_resize(size(px(900.0), px(height)));
            window.run_until_parked();
            parts.map(|part| window.debug_bounds(part).is_some())
        };

        // Act
        let (high, low) = (drawn_at(1_600.0), drawn_at(240.0));

        // Assert
        assert_eq!((high, low), ([false; 3], [true; 3]), "{page}");
    }
}
