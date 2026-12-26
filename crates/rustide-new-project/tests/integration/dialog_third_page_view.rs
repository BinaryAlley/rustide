//! Integration tests for the window of the dialog for new projects with its third page, and for the message over it (specs/shell/new-project.md, NEWPROJ-035 to
//! NEWPROJ-040, NEWPROJ-045, NEWPROJ-110 and NEWPROJ-111).

use gpui::{VisualTestContext, px, size};
use rustide_host_protocol::{ProjectKindOptionType, ProjectMessageLimits};
use serde_json::{Value, json};

use crate::{
    creation_shell::NEW,
    dialog_first_page_view::{click, opened_with, place_of},
    dialog_shell::{BACK, CHOOSE_OPTIONS, CREATE, DialogShell, NEXT, SELECT_KIND, SET_OPTION, offered},
};

/// Opens a main window and over it the dialog on its third page, for the first kind. The window of the dialog is returned.
///
/// # Errors
///
/// Returns what did not work.
fn third_page(dialog: &mut DialogShell) -> Result<VisualTestContext, String> {
    let window = opened_with(dialog, NEW)?;
    dialog.go_to_options()?;
    window.run_until_parked();
    Ok(window)
}

/// Lets a creation from the dialog fail, and returns the window of the message about it.
///
/// # Errors
///
/// Returns what did not work.
fn message(dialog: &DialogShell) -> Result<VisualTestContext, String> {
    dialog.creation.begin_gate(false, true)?;
    dialog.run(CREATE, &[]);
    let context = &dialog.creation.shell.context;
    context.run_until_parked();
    match context.windows().as_slice() {
        [_, _, window] => Ok(VisualTestContext::from_window(*window, context)),
        others => Err(format!("there are {} windows", others.len())),
    }
}

/// Covers NEWPROJ-035: the parts stand one below the other and inside the window, also in the smallest one, and each option has its sign.
#[test]
fn choose_options_when_the_window_is_open_should_place_the_options_one_below_the_other() {
    for (case, window_size) in [("as it opens", None), ("as small as it gets", Some(size(px(900.0), px(560.0))))] {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        let mut window = third_page(&mut dialog).expect("the third page opens");

        // Act
        if let Some(smallest) = window_size {
            window.simulate_resize(smallest);
        }
        let column = ["project-dialog-heading", "project-kind", "project-framework", "project-option-warm", "project-option-depth", "dialog-button-Create"];
        let column = column.map(|name| place_of(&mut window, name).expect("everything is drawn"));
        let signs = ["project-option-warm-sign", "project-option-depth-sign"].map(|name| place_of(&mut window, name).expect("each option has a sign"));

        // Assert
        let whole = window.update(|shown, _| shown.viewport_size());
        assert!(column.windows(2).all(|pair| pair[0].bottom() <= pair[1].top()), "case: {case}: {column:?}");
        assert!(column.iter().chain(&signs).all(|place| place.left() > px(0.0) && place.right() < whole.width), "case: {case}: {column:?} {signs:?}");
        assert!(column[3].right() <= signs[0].left(), "case: {case}: {column:?} {signs:?}");
        assert!(place_of(&mut window, "dialog-button-Back").is_some_and(|back| back.right() < column[5].left()), "case: {case}");
        assert_eq!(place_of(&mut window, "project-option-enable-docker"), None, "case: {case}");
    }
}

/// Covers NEWPROJ-036, NEWPROJ-037 and NEWPROJ-110: the framework has the focus, Tab leaves out what has no effect, and the keys open lists and press boxes.
#[test]
fn third_page_when_keys_are_pressed_should_change_the_options() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = third_page(&mut dialog).expect("the third page opens");
    let step = |pressed: &mut VisualTestContext, keys: &str| {
        pressed.simulate_keystrokes(keys);
        pressed.run_until_parked();
    };

    // Act
    step(&mut window, "down up enter");
    let framework = dialog.field("/options/framework");
    step(&mut window, "tab space");
    let warm = dialog.field("/options/options/0/value");
    step(&mut window, "tab space down enter");
    let depth = dialog.field("/options/options/1/value");
    step(&mut window, "down escape");
    let page = dialog.field("/page");
    step(&mut window, "tab enter");

    // Assert
    assert_eq!((framework, warm, depth), (json!("net10.0"), json!("true"), json!("high")));
    assert_eq!((page, dialog.field("/page")), (json!("options"), json!("place")), "Esc closes only the list, and Enter presses Back");
}

/// Covers NEWPROJ-036 and NEWPROJ-037: the mouse does the same. What has no effect cannot be opened.
#[test]
fn third_page_when_it_is_clicked_should_change_the_options() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = third_page(&mut dialog).expect("the third page opens");

    // Act
    click(&mut window, "project-option-depth", 1);
    let opened_without_effect = place_of(&mut window, "project-option-choice-0").is_some();
    let clicked = ["project-framework", "project-option-choice-0", "project-option-warm", "project-option-depth", "project-option-choice-1"]
        .map(|name| click(&mut window, name, 1));

    // Assert
    assert!(!opened_without_effect);
    assert_eq!(clicked, [true; 5]);
    let values = (dialog.field("/options/framework"), dialog.field("/options/options/0/value"), dialog.field("/options/options/1/value"));
    assert_eq!(values, (json!("net10.0"), json!("true"), json!("high")));
}

/// Opens the dialog on its third page for a kind that demands a text, and returns its window.
///
/// # Errors
///
/// Returns what did not work.
fn demanding_page(dialog: &mut DialogShell) -> Result<VisualTestContext, String> {
    let mut kinds = offered();
    for option in kinds.iter_mut().flat_map(|kind| &mut kind.editions).flat_map(|edition| &mut edition.options).filter(|option| option.name == "port") {
        (option.option_type, option.is_required, option.default_value) = (ProjectKindOptionType::Text, true, None);
    }
    dialog.creation.shell.open_window();
    dialog.run(NEW, &[]);
    dialog.tell(kinds)?;
    dialog.creation.shell.context.run_until_parked();
    let handle = *dialog.creation.shell.context.windows().last().ok_or("the dialog has no window")?;
    dialog.go_to_options()?;
    Ok(VisualTestContext::from_window(handle, &dialog.creation.shell.context))
}

/// Covers NEWPROJ-109: a text that is too long is not taken, and the box shows what counts and not what was typed.
#[test]
fn third_page_when_a_text_gets_too_long_should_show_the_one_before() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = demanding_page(&mut dialog).expect("the third page opens");
    let longest = "8".repeat(ProjectMessageLimits::TEXT_LENGTH);
    dialog.act(SET_OPTION, &[("name", "port"), ("value", &longest)]).expect("the text can be told");
    window.simulate_keystrokes("tab tab end");

    // Act
    window.simulate_input("99");
    window.run_until_parked();
    let refused = dialog.field("/options/options/2/value");
    window.simulate_keystrokes("backspace");
    window.run_until_parked();

    // Assert
    assert!(refused == longest.as_str(), "the text is as before");
    let length = dialog.field("/options/options/2/value").as_str().map(str::len);
    assert_eq!(length, Some(ProjectMessageLimits::TEXT_LENGTH - 1), "one is taken away from the text that counts");
}

/// Covers NEWPROJ-037 and NEWPROJ-109: a text that the kind demands has a box, below which a sentence stands until something is typed.
#[test]
fn third_page_when_a_text_is_demanded_should_have_a_box_for_it() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = demanding_page(&mut dialog).expect("the third page opens");

    // Act
    let before = place_of(&mut window, "project-option-port-problem").is_some();
    window.simulate_keystrokes("tab tab");
    window.simulate_input("80");
    window.run_until_parked();

    // Assert
    assert!(before);
    assert_eq!(place_of(&mut window, "project-option-port-problem"), None);
    assert_eq!((dialog.field("/options/options/2/value"), dialog.field("/canGoOn")), (json!("80"), json!(true)));
}

/// Covers NEWPROJ-040, NEWPROJ-110 and NEWPROJ-111: Enter creates, a line says so while the work goes on, and Esc gives it up and closes the dialog.
#[test]
fn enter_when_the_third_page_is_shown_should_create() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = third_page(&mut dialog).expect("the third page opens");
    let before = place_of(&mut window, "project-creating").is_some();

    // Act
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let is_creating = dialog.field("/isCreating");
    let line = place_of(&mut window, "project-creating").is_some();
    window.simulate_keystrokes("enter tab space");
    window.run_until_parked();
    let unchanged = (dialog.field("/page"), dialog.field("/options/options/0/value"));
    window.simulate_keystrokes("escape");
    window.run_until_parked();

    // Assert
    assert!(!before && line);
    assert_eq!((is_creating, unchanged), (json!(true), (json!("options"), json!("false"))));
    assert_eq!((dialog.state(), dialog.creation.ended()["result"].clone()), (Value::Null, json!("cancelled")));
}

/// Covers NEWPROJ-045 and NEWPROJ-111: the message comes in a window over the dialog, and its button and each of its keys close only that.
#[test]
fn message_when_a_creation_has_failed_should_close_with_its_button_and_keys() {
    for case in ["click", "enter", "space", "escape"] {
        // Arrange
        let mut dialog = DialogShell::new().expect("the shell can be set up");
        third_page(&mut dialog).expect("the third page opens");
        let mut window = message(&dialog).expect("the message has a window");
        let whole = window.update(|shown, _| shown.viewport_size());
        let text = place_of(&mut window, "project-failure").expect("the message is drawn");
        let button = place_of(&mut window, "dialog-button-OK").expect("the button is drawn");

        // Act
        if case == "click" {
            click(&mut window, "dialog-button-OK", 1);
        } else {
            window.simulate_keystrokes(case);
        }
        dialog.creation.shell.context.run_until_parked();

        // Assert
        assert!(text.bottom() <= button.top() && button.bottom() < whole.height && text.right() < whole.width, "case: {case}: {text:?} {button:?} {whole:?}");
        assert_eq!((dialog.field("/failure"), dialog.field("/page")), (Value::Null, json!("options")), "case: {case}");
        assert_eq!(dialog.creation.shell.context.windows().len(), 2, "case: {case}");
    }
}

/// Covers NEWPROJ-110: going back puts the focus into the project name, so that one can type at once.
#[test]
fn back_when_the_third_page_is_shown_should_focus_the_name() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = third_page(&mut dialog).expect("the third page opens");

    // Act
    dialog.act(BACK, &[]).expect("there is a page before");
    window.run_until_parked();
    window.simulate_input("River");
    window.run_until_parked();

    // Assert
    assert_eq!(dialog.field("/place/projectName"), json!("River"));
}

/// Covers NEWPROJ-109: another kind has its own options on the page.
#[test]
fn third_page_when_another_kind_is_chosen_should_draw_its_options() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    let mut window = third_page(&mut dialog).expect("the third page opens");

    // Act
    for (id, pairs) in [(BACK, vec![]), (BACK, vec![]), (SELECT_KIND, vec![("kind", "classlib"), ("language", "C#")]), (NEXT, vec![])] {
        dialog.act(id, &pairs).expect("the command can run");
    }
    dialog.looked().expect("the disk answers");
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");

    // Assert
    assert!(place_of(&mut window, "project-framework").is_some());
    assert_eq!(place_of(&mut window, "project-option-warm"), None);
}
