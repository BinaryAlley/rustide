//! Integration tests for Undo and Redo in a text field of a tool window (UNDOREDO-010, UNDOREDO-012).

use gpui::ClipboardItem;
use rustide_commands::CommandOutcome;

use crate::undo_shell::{FIELD_TEXT, Place, REDO, REDO_STEPS, UNDO, UNDO_STEPS, UndoShell, click, click_glyph, names_in, texts};

/// Covers UNDOREDO-009 and UNDOREDO-012: every key and both buttons take one change back or make it again, with the selection that goes with it.
#[test]
fn simulate_keystrokes_when_undoing_and_redoing_in_a_text_field_should_restore_its_text_and_selection() {
    let cases = [("ctrl-z", "ctrl-y"), ("alt-backspace", "ctrl-shift-z"), ("ctrl-z", "shift-alt-backspace"), ("the button", "the button")];

    for (undo, redo) in cases {
        // Arrange
        let mut shell = UndoShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        let document = shell.open("beside.txt");
        shell.edit(&document, &["Typing"]);
        shell.focus(&mut window, Place::Field);
        window.simulate_keystrokes("home shift-right");
        window.simulate_input("b");
        let typed = shell.field();

        // Act
        if undo == "the button" {
            click_glyph(&mut window, "edit.undo-button");
        } else {
            window.simulate_keystrokes(undo);
        }
        let undone = (shell.field(), shell.enabled());
        if redo == "the button" {
            click_glyph(&mut window, "edit.redo-button");
        } else {
            window.simulate_keystrokes(redo);
        }

        // Assert
        let case = format!("{undo}, then {redo}");
        assert_eq!(typed, ("bld".to_owned(), 1..1), "case: {case}");
        assert_eq!(undone, ((FIELD_TEXT.to_owned(), 0..1), (Some(false), Some(true))), "case: {case}: the selection before the change is back");
        assert_eq!((shell.field(), shell.enabled()), (typed, (Some(true), Some(false))), "case: {case}");
        assert_eq!(shell.steps(&document), (texts(&["Typing"]), vec![]), "case: {case}: the document is left alone");
        assert_eq!(shell.focused(&mut window), Place::Field, "case: {case}");
    }
}

/// Covers UNDOREDO-013 in a text field: a change after undoing throws the undone ones away, and so does a text the owner sets.
#[test]
fn simulate_input_when_changes_were_undone_should_make_them_impossible_to_redo() {
    for case in ["typing", "a text the owner sets"] {
        // Arrange
        let mut shell = UndoShell::new().expect("the shell can be set up");
        let mut window = shell.open_window();
        shell.focus(&mut window, Place::Field);
        window.simulate_input("a");
        window.simulate_keystrokes("left right b ctrl-z");
        let before = shell.enabled();

        // Act
        if case == "typing" {
            window.simulate_input("c");
        } else {
            shell.set_field_text("new");
        }
        let after = shell.enabled();
        let text = shell.field().0;
        window.simulate_keystrokes("ctrl-y");

        // Assert
        assert_eq!(before, (Some(true), Some(true)), "case: {case}");
        assert_eq!(after, (Some(case == "typing"), Some(false)), "case: {case}");
        assert_eq!(shell.field().0, text, "case: {case}");
    }
}

/// Covers UNDOREDO-016 in a text field: what changes nothing adds no step and keeps the steps to redo.
#[test]
fn simulate_keystrokes_when_nothing_changes_in_a_text_field_should_add_no_step_and_keep_the_steps_to_redo() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.focus(&mut window, Place::Field);
    window.simulate_input("a");
    window.simulate_keystrokes("left right b ctrl-z");
    let before = (names_in(&shell.state("shell.undo-steps")), names_in(&shell.state("shell.redo-steps")));

    for (case, keys) in
        [("moving the caret", "left right"), ("Backspace at the start", "home backspace"), ("Delete at the end", "end delete"), ("copying", "ctrl-a ctrl-c")]
    {
        // Act
        window.simulate_keystrokes(keys);

        // Assert
        assert_eq!((names_in(&shell.state("shell.undo-steps")), names_in(&shell.state("shell.redo-steps"))), before, "case: {case}");
    }
    assert_eq!(before, (texts(&["Typing"]), texts(&["Typing"])));
}

/// Covers UNDOREDO-012, UNDOREDO-021 and UNDOREDO-030: the field's steps have the names that a document's steps of the same kind have.
#[test]
fn state_when_a_text_field_is_in_use_should_name_its_steps() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    window.write_to_clipboard(ClipboardItem::new_string("pasted".to_owned()));
    shell.focus(&mut window, Place::Field);
    window.simulate_input("x");
    window.simulate_keystrokes("backspace ctrl-v shift-home ctrl-x ctrl-v home delete");
    let in_order = ["Delete", "Paste", "Cut", "Paste", "Delete", "Typing"];

    // Act
    let all = names_in(&shell.state("shell.undo-steps"));
    shell.run(UNDO_STEPS, &[("count", "2")]);
    let left = (names_in(&shell.state("shell.undo-steps")), names_in(&shell.state("shell.redo-steps")));

    // Assert
    assert_eq!(all, texts(&in_order));
    assert_eq!(left, (texts(&in_order[2..]), texts(&["Paste", "Delete"])));
}

/// Covers UNDOREDO-012 and UNDOREDO-035: several changes of the field at once are the same as one by one, and choosing them in the list gives the focus back
/// to the field.
#[test]
fn simulate_click_when_rows_of_a_text_fields_list_are_chosen_should_take_those_changes_at_once() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.focus(&mut window, Place::Field);
    let mut fields = vec![shell.field()];
    for keys in ["a", "left right b", "shift-home", "c", "left right d"] {
        window.simulate_keystrokes(keys);
        fields.push(shell.field());
    }

    // Act
    click(&mut window, "edit.undo-list-drop-down");
    click(&mut window, "undo-list-row-2");
    let after_list = (shell.field(), shell.focused(&mut window));
    let redone = shell.run(REDO_STEPS, &[("count", "3")]);
    let after_redo = shell.field();
    let too_many = shell.run(UNDO_STEPS, &[("count", "5")]);

    // Assert
    assert_eq!(after_list, (("olda".to_owned(), 4..4), Place::Field), "\"d\", \"c\" with the selection it replaced, and \"b\" are taken back");
    assert_eq!((redone, Some(&after_redo)), (CommandOutcome::Completed, fields.last()));
    assert!(matches!(&too_many, CommandOutcome::Failed { message } if message.contains('4')), "there are only 4 steps: {too_many:?}");
    assert_eq!(shell.field(), after_redo);
}

/// Covers UNDOREDO-028 with UNDOREDO-012: a character that joins the newest step of the field changes the steps, though there are as many as before, so the
/// open list closes.
#[test]
fn simulate_input_when_the_list_of_a_text_field_is_open_and_typing_goes_on_should_close_it() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.focus(&mut window, Place::Field);
    window.simulate_input("a");
    shell.run("edit.undo-list", &[]);
    let while_open = shell.state("shell.undo-steps");

    // Act
    shell.type_in_field("b");

    // Assert
    let after = shell.state("shell.undo-steps");
    assert_eq!((&while_open["isListOpen"], &while_open["stepCount"]), (&true.into(), &1.into()), "{while_open}");
    assert_eq!((&after["isListOpen"], &after["stepCount"]), (&false.into(), &1.into()), "{after}");
}

/// Covers UNDOREDO-010: a text field that has no step to take leaves the document alone.
#[test]
fn run_when_the_text_field_in_use_has_no_steps_should_not_fall_back_to_the_document() {
    // Arrange
    let mut shell = UndoShell::new().expect("the shell can be set up");
    let mut window = shell.open_window();
    let document = shell.open("not-in-use.txt");
    shell.edit(&document, &["Typing", "Paste"]);
    shell.run(UNDO, &[]);
    let before = shell.steps(&document);
    shell.focus(&mut window, Place::Field);

    // Act
    let outcomes = [shell.run(UNDO, &[]), shell.run(REDO, &[])];
    window.simulate_keystrokes("ctrl-z ctrl-y");

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
    assert_eq!(shell.steps(&document), before);
}
