//! Integration tests for Undo and Redo: what they act on, when they are enabled, and their toolbar buttons, Edit menu rows and keys
//! (specs/shell/undo-redo.md).

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, UndoDirection};
use serde_json::{Value, json};

use crate::undo_shell::{FIELD_TEXT, Place, REDO, REDO_STEPS, UNDO, UNDO_STEPS, UndoShell, bounds_of, click, click_glyph, texts};

/// A status bar message no command shows, so that a test sees whether a command changed the status bar.
const UNTOUCHED: &str = "nothing has changed this message";

/// Returns the message of an outcome that says the command did not run, or `None` for any other outcome.
fn refusal(outcome: CommandOutcome) -> Option<String> {
    match outcome {
        CommandOutcome::Failed { message } => Some(message),
        CommandOutcome::Completed
        | CommandOutcome::Asked { .. }
        | CommandOutcome::Started { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => None,
    }
}

/// Covers UNDOREDO-001, UNDOREDO-005, UNDOREDO-064 and MAINWIN-045: the third group follows the save buttons, between two separators.
#[test]
fn toolbar_state_when_nothing_is_open_should_list_undo_and_redo_after_the_save_buttons() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");

    // Act
    let toolbar = shell.state("shell.toolbar");

    // Assert
    let entries = toolbar.as_array().cloned().unwrap_or_default();
    let after_save_all = entries.iter().position(|entry| entry.get("command") == Some(&json!("file.save-all"))).map_or(0, |index| index + 1);
    let group: Vec<Value> = entries
        .iter()
        .skip(after_save_all)
        .take(4)
        .map(|entry| ["kind", "command", "tooltip", "isImplemented", "isEnabled"].iter().map(|name| entry.get(*name).cloned().unwrap_or_default()).collect())
        .collect();
    assert_eq!(
        group,
        [
            json!(["separator", null, null, null, null]),
            json!(["button", UNDO, "Undo (Ctrl+Z)", true, false]),
            json!(["button", REDO, "Redo (Ctrl+Y)", true, false]),
            json!(["separator", null, null, null, null]),
        ],
        "toolbar: {toolbar}"
    );
}

/// Covers UNDOREDO-001 and MAINWIN-045: the buttons are drawn in that order, as split buttons as wide and as tall as New Project, touching each other.
#[test]
fn render_when_the_window_opens_should_draw_undo_and_redo_as_split_buttons_that_touch() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");

    // Act
    let mut window = shell.open_window();

    // Assert
    let [save_all, undo, redo, new_project] =
        ["file.save-all-button", "edit.undo-button", "edit.redo-button", "file.new-project-button"].map(|selector| bounds_of(&mut window, selector));
    assert!(save_all.right() < undo.left(), "{save_all:?} {undo:?}");
    assert_eq!(undo.right(), redo.left());
    assert_eq!([undo.size, redo.size], [new_project.size; 2]);
    for (button, drop_down) in [(undo, "edit.undo-list-drop-down"), (redo, "edit.redo-list-drop-down")] {
        let part = bounds_of(&mut window, drop_down);
        assert!(part.left() > button.center().x && part.right() <= button.right(), "{drop_down}: {part:?} in {button:?}");
    }
}

/// Covers UNDOREDO-009, UNDOREDO-060 and MENUBAR-028: the shortcuts work everywhere, and the first of each is the one shown.
#[test]
fn register_shell_commands_when_called_should_register_the_undo_commands_with_their_global_shortcuts() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let cases: [(&'static str, &str, Option<&str>, &[&str]); 8] = [
        (UNDO, "Undo", Some("Ctrl+Z"), &["Alt+Backspace"]),
        (REDO, "Redo", Some("Ctrl+Y"), &["Ctrl+Shift+Z", "Shift+Alt+Backspace"]),
        (UNDO_STEPS, "Undo Steps", None, &[]),
        (REDO_STEPS, "Redo Steps", None, &[]),
        ("edit.undo-list", "Undo List", None, &[]),
        ("edit.redo-list", "Redo List", None, &[]),
        ("edit.close-undo-list", "Close Undo List", None, &[]),
        ("edit.close-redo-list", "Close Redo List", None, &[]),
    ];

    for (id, label, shortcut, more_shortcuts) in cases {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        let command = command.unwrap_or_else(|| panic!("case: {id}: it is registered"));
        assert_eq!((command.label, command.shortcut, command.more_shortcuts), (label, shortcut, more_shortcuts), "case: {id}");
        assert_eq!(command.shortcut_context, None, "case: {id}");
        assert!(shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))), "case: {id}");
    }
}

/// Covers UNDOREDO-054, UNDOREDO-055 and UNDOREDO-071: the global commands work. Without a global action they have their plain names, are disabled, and change
/// nothing, also when there is an ordinary step.
#[test]
fn run_when_there_is_no_global_action_should_do_nothing_with_a_disabled_row() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let document = shell.open("global.txt");
    shell.edit(&document, &["Typing"]);
    let cases = [("edit.undo-last-global-action", "Undo Last Global Action"), ("edit.redo-last-global-action", "Redo Last Global Action")];

    for (id, label) in cases {
        // Act
        let outcome = shell.run(id, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "case: {id}: {outcome:?}");
        let row = shell.edit_menu_row(id);
        assert_eq!((row.get("label"), row.get("isImplemented"), row.get("shortcut")), (Some(&json!(label)), Some(&json!(true)), Some(&Value::Null)), "{row}");
        assert_eq!(row.get("isEnabled"), Some(&json!(false)), "{row}");
        assert_eq!(shell.steps(&document), (texts(&["Typing"]), vec![]), "case: {id}");
    }
}

/// Covers every row of the table of UNDOREDO-013 that needs no text field, UNDOREDO-003 and UNDOREDO-008: the button, the row and the command always agree.
#[test]
fn is_enabled_when_what_can_be_undone_changes_should_follow_at_once_in_the_button_the_row_and_the_command() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let (yes, no) = (Some(true), Some(false));
    let mut seen = vec![("nothing open", shell.enabled(), (no, no))];

    // Act
    let first = shell.open("first.txt");
    seen.push(("a file is opened", shell.enabled(), (no, no)));
    shell.edit(&first, &["Typing"]);
    seen.push(("the first edit", shell.enabled(), (yes, no)));
    shell.edit(&first, &["Paste"]);
    shell.run(UNDO, &[]);
    seen.push(("undo with a step left", shell.enabled(), (yes, yes)));
    shell.run(UNDO, &[]);
    seen.push(("undo of the last step", shell.enabled(), (no, yes)));
    shell.run(REDO, &[]);
    seen.push(("redo with a step left", shell.enabled(), (yes, yes)));
    shell.run(REDO, &[]);
    seen.push(("redo of the last step", shell.enabled(), (yes, no)));
    shell.run(UNDO, &[]);
    shell.edit(&first, &["Cut"]);
    seen.push(("a new edit after undo", shell.enabled(), (yes, no)));
    shell.run("file.save", &[]);
    seen.push(("the document is saved", shell.enabled(), (yes, no)));
    let second = shell.open("second.txt");
    seen.push(("another document is opened", shell.enabled(), (no, no)));
    shell.edit(&second, &["Typing"]);
    shell.run(UNDO, &[]);
    seen.push(("undo in the other document", shell.enabled(), (no, yes)));
    shell.run("window.activate-document", &[("path", &first)]);
    seen.push(("the first tab is activated", shell.enabled(), (yes, no)));
    shell.run("window.close-document", &[("path", &first)]);
    seen.push(("the active document is closed", shell.enabled(), (no, yes)));
    shell.run("window.close-document", &[("path", &second)]);
    seen.push(("the last document is closed", shell.enabled(), (no, no)));

    // Assert
    for (case, enabled, expected) in seen {
        assert_eq!(enabled, expected, "case: {case}");
    }
}

/// Covers UNDOREDO-008 and UNDOREDO-009: every key, the button and the menu row take one step of the same document, in it and elsewhere in a tool window.
#[test]
fn simulate_keystrokes_when_undo_and_redo_keys_are_pressed_should_take_one_step_wherever_the_focus_is() {
    // Arrange
    let cases = [
        ("ctrl-z", true),
        ("alt-backspace", true),
        ("ctrl-y", false),
        ("ctrl-shift-z", false),
        ("shift-alt-backspace", false),
        ("button", true),
        ("button", false),
    ];
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let document = shell.open("keys.txt");

    for place in [Place::Document, Place::ToolWindow] {
        for (how, is_undo) in cases {
            shell.focus(&mut window, place);
            shell.edit(&document, &["Typing", "New Line", "Paste"]);
            shell.run(UNDO, &[]);
            let before = shell.steps(&document);

            // Act
            match (how, is_undo) {
                ("button", true) => click_glyph(&mut window, "edit.undo-button"),
                ("button", false) => click_glyph(&mut window, "edit.redo-button"),
                (keys, _) => window.simulate_keystrokes(keys),
            }

            // Assert
            let after = shell.steps(&document);
            let case = format!("{how}, undo: {is_undo}, focus: {place:?}");
            let expected = if is_undo { (before.0.len() - 1, 2) } else { (before.0.len() + 1, 0) };
            assert_eq!((after.0.len(), after.1.len()), expected, "case: {case}");
            assert_eq!(shell.focused(&mut window), place, "case: {case}: UNDOREDO-006: the focus stays");
        }
    }
}

/// Covers UNDOREDO-010, UNDOREDO-011 and UNDOREDO-013: every row of the table of where the focus is.
#[test]
fn run_when_the_focus_is_in_different_places_should_act_on_the_history_in_use_there() {
    let cases = [
        ("in a document", vec![Place::Document], true),
        ("in a text field", vec![Place::Field], false),
        ("elsewhere in a tool window", vec![Place::ToolWindow], true),
        ("elsewhere in the tool window after its text field", vec![Place::Field, Place::ToolWindow], true),
        ("nowhere, after a document", vec![Place::Document, Place::Nowhere], true),
        ("nowhere, after a text field", vec![Place::Field, Place::Nowhere], false),
        ("nowhere, after the rest of a tool window", vec![Place::ToolWindow, Place::Nowhere], true),
        ("back in the document after a text field", vec![Place::Field, Place::Document], true),
    ];

    for (case, places, is_document) in cases {
        // Arrange
        let mut shell = UndoShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        let other = shell.open("other.txt");
        shell.edit(&other, &["Cut"]);
        let active = shell.open("active.txt");
        shell.focus(&mut window, Place::Field);
        window.simulate_input("x");
        shell.edit(&active, &["Typing"]);
        for place in places {
            shell.focus(&mut window, place);
        }
        let enabled_before = shell.enabled();

        // Act
        let outcome = shell.run(UNDO, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        let expected = if is_document { (vec![], format!("{FIELD_TEXT}x")) } else { (texts(&["Typing"]), FIELD_TEXT.to_owned()) };
        assert_eq!((shell.steps(&active).0, shell.field().0), expected, "case: {case}");
        assert_eq!(shell.steps(&other), (texts(&["Cut"]), vec![]), "case: {case}: a document that is not active is never touched");
        assert_eq!((enabled_before, shell.enabled()), ((Some(true), Some(false)), (Some(false), Some(true))), "case: {case}");
    }
}

/// Covers UNDOREDO-010 and UNDOREDO-013: the buttons and rows follow the focus into and out of a text field.
#[test]
fn is_enabled_when_the_focus_enters_or_leaves_a_text_field_should_follow_the_history_in_use() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let without_document = shell.enabled();
    let document = shell.open("focus.txt");
    shell.edit(&document, &["Typing"]);
    let (yes, no) = (Some(true), Some(false));
    let cases =
        [(Place::Document, (yes, no)), (Place::Field, (no, no)), (Place::ToolWindow, (yes, no)), (Place::Field, (no, no)), (Place::Document, (yes, no))];

    for (place, expected) in cases {
        // Act
        shell.focus(&mut window, place);

        // Assert
        assert_eq!(shell.enabled(), expected, "case: {place:?}");
    }
    assert_eq!(without_document, (no, no));
}

/// Covers UNDOREDO-010 and MENUBAR-030: opening a menu does not move the focus as far as Undo is concerned, so its row acts where the user was.
#[test]
fn simulate_click_when_undo_is_chosen_on_the_edit_menu_should_act_where_the_focus_was() {
    for place in [Place::Document, Place::Field, Place::ToolWindow] {
        // Arrange
        let mut shell = UndoShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        let document = shell.open("menu.txt");
        shell.edit(&document, &["Typing"]);
        shell.focus(&mut window, Place::Field);
        window.simulate_input("x");
        shell.focus(&mut window, place);

        // Act
        click(&mut window, "menu-strip-Edit");
        let enabled_while_open = shell.enabled();
        click(&mut window, "menu-0-row-4");

        // Assert
        let expected = if place == Place::Field { (texts(&["Typing"]), FIELD_TEXT.to_owned()) } else { (vec![], format!("{FIELD_TEXT}x")) };
        assert_eq!((shell.steps(&document).0, shell.field().0), expected, "case: {place:?}");
        assert_eq!(enabled_while_open, (Some(true), Some(false)), "case: {place:?}");
        assert_eq!(shell.focused(&mut window), place, "case: {place:?}");
    }
}

/// Covers UNDOREDO-003, UNDOREDO-013 and UNDOREDO-014: with nothing to take, no key and neither part of a button does anything or says anything; only the
/// outcome does.
#[test]
fn run_when_there_is_nothing_to_undo_or_redo_should_do_nothing_and_show_no_message() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let document = shell.open("nothing.txt");
    shell.set_status(UNTOUCHED);

    // Act
    let outcomes = [UNDO, REDO, "edit.undo-list", "edit.redo-list"].map(|id| refusal(shell.run(id, &[])));
    window.simulate_keystrokes("ctrl-z alt-backspace ctrl-y ctrl-shift-z shift-alt-backspace");
    click_glyph(&mut window, "edit.undo-button");
    click_glyph(&mut window, "edit.redo-button");
    click(&mut window, "edit.undo-list-drop-down");
    click(&mut window, "edit.redo-list-drop-down");

    // Assert
    assert!(outcomes.iter().all(Option::is_some), "an agent is told that they did not run: {outcomes:?}");
    assert_eq!(shell.status(), UNTOUCHED);
    assert_eq!(shell.taken(&document), []);
    assert_eq!((window.debug_bounds("undo-list"), window.debug_bounds("redo-list")), (None, None));
}

/// Covers UNDOREDO-060: several steps are taken at once, not one after the other.
#[test]
fn run_when_undo_steps_or_redo_steps_gets_a_count_should_take_that_many_at_once() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let document = shell.open("several.txt");
    shell.edit(&document, &["Typing", "New Line", "Paste", "Cut"]);

    // Act
    let undone = shell.run(UNDO_STEPS, &[("count", "3")]);
    let after_undo = shell.steps(&document);
    let redone = shell.run(REDO_STEPS, &[("count", "2")]);

    // Assert
    assert_eq!((undone, redone), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(after_undo, (texts(&["Typing"]), texts(&["New Line", "Paste", "Cut"])));
    assert_eq!(shell.steps(&document), (texts(&["Paste", "New Line", "Typing"]), texts(&["Cut"])));
    assert_eq!(shell.taken(&document), [(UndoDirection::Undo, 3), (UndoDirection::Redo, 2)]);
}

/// Covers UNDOREDO-062: a wrong count takes nothing, and a count that is too large is answered with how many steps there are.
#[test]
fn run_when_undo_steps_or_redo_steps_gets_a_wrong_count_should_refuse_it_and_take_nothing() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let document = shell.open("counts.txt");
    shell.edit(&document, &["Typing"; 34]);
    shell.run(UNDO_STEPS, &[("count", "17")]);
    let before = (shell.steps(&document), shell.taken(&document));
    let wrong = ["", "0", "-1", "1.5", "two", " 2", "99999999999999999999999999"];

    for id in [UNDO_STEPS, REDO_STEPS] {
        // Act
        let missing = refusal(shell.run(id, &[]));
        let refused = wrong.map(|count| refusal(shell.run(id, &[("count", count)])));
        let too_many = refusal(shell.run(id, &[("count", "18")]));

        // Assert
        assert!(missing.is_some_and(|message| message.contains("count")), "case: {id}, no count");
        for (count, message) in wrong.iter().zip(refused) {
            assert!(message.is_some(), "case: {id}, count: {count:?}");
        }
        assert!(too_many.as_ref().is_some_and(|message| message.contains("17")), "case: {id}: it says how many there are: {too_many:?}");
        assert_eq!((shell.steps(&document), shell.taken(&document)), before, "case: {id}: nothing was taken");
    }
}

/// Covers UNDOREDO-061 and MENUBAR-030: with a path, the commands act on that document, whatever is active or focused and whether or not the active document
/// has such a step.
#[test]
fn run_when_a_path_is_given_should_act_on_that_document_wherever_the_focus_is() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let named = shell.open("named.txt");
    shell.edit(&named, &["Typing", "New Line", "Paste"]);
    let active = shell.open("active-without-steps.txt");
    let cases = [
        (UNDO, None, UndoDirection::Undo, 1),
        (REDO, None, UndoDirection::Redo, 1),
        (UNDO_STEPS, Some("2"), UndoDirection::Undo, 2),
        (REDO_STEPS, Some("2"), UndoDirection::Redo, 2),
    ];

    for place in [Place::Document, Place::Field, Place::ToolWindow] {
        shell.focus(&mut window, place);
        for (id, count, direction, expected) in cases {
            let pairs: Vec<(&str, &str)> = [("path", named.as_str())].into_iter().chain(count.map(|count| ("count", count))).collect();

            // Act
            let outcome = shell.run(id, &pairs);

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "case: {id}, focus: {place:?}");
            assert_eq!(shell.taken(&named).last(), Some(&(direction, expected)), "case: {id}, focus: {place:?}");
        }
    }
    assert_eq!((shell.taken(&active), shell.field().0), (vec![], FIELD_TEXT.to_owned()));
}

/// Covers UNDOREDO-061: with a path, the commands are refused when that document has no such step or is not open, even when the active one has steps.
#[test]
fn run_when_the_path_names_a_document_without_such_a_step_should_refuse_it() {
    // Arrange
    let shell = UndoShell::new().expect("the shell can be set up");
    let named = shell.open("without-steps.txt");
    let active = shell.open("active-with-steps.txt");
    shell.edit(&active, &["Typing", "Paste"]);
    shell.run(UNDO, &[]);
    let before = shell.steps(&active);

    for path in [named.as_str(), "C:/not/open.txt"] {
        for (id, count) in [(UNDO, None), (REDO, None), (UNDO_STEPS, Some("1")), (REDO_STEPS, Some("1"))] {
            let pairs: Vec<(&str, &str)> = [("path", path)].into_iter().chain(count.map(|count| ("count", count))).collect();

            // Act
            let outcome = shell.run(id, &pairs);

            // Assert
            assert!(refusal(outcome).is_some(), "case: {id}, path: {path}");
        }
    }
    assert_eq!(shell.steps(&active), before);
    assert_eq!(shell.taken(&named), []);
}
