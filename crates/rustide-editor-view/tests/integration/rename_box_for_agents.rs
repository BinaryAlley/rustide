//! Tests of an open rename as agents read it and work with it (specs/editor/rename.md, RENAME-023, RENAME-034 and RENAME-035).

use std::{fs, path::Path};

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_language::{RenameConflict, Utf16Place};
use rustide_user_interface::{CHANGE_CLOSED_FILES, fixtures::switch_agent_permissions_on};
use serde_json::{Value, json};

use crate::{
    rename::{CART, SHELF},
    rename_box::RenameShell,
    rename_for_agents::{AGENT, end_of, let_agent_in},
};

/// Opens the box as the agent and lets the language find all places. Returns the shell and what the command answered.
///
/// # Panics
///
/// Panics when the file cannot be opened, which makes the test fail.
#[expect(clippy::expect_used, reason = "a file that does not open must fail the test that needs it")]
pub(crate) fn opened_by_agent() -> (RenameShell, CommandOutcome) {
    let mut shell = RenameShell::new().expect("the file opens");
    let_agent_in(&shell.renaming);
    let outcome = shell.run_for(AGENT, "edit.rename", &[]);
    shell.renaming.answer_all_places(0);
    shell.draw();
    (shell, outcome)
}

/// Covers RENAME-023 and RENAME-035: an agent opens the box, types, and renames with it; the keyboard stays where the person has it.
#[test]
fn rename_when_an_agent_uses_the_box_should_rename() {
    // Arrange
    let (mut shell, opened) = opened_by_agent();
    shell.renaming.fixture.context.update(|app| switch_agent_permissions_on(app, &[CHANGE_CLOSED_FILES.name]));

    // Act
    let typed = shell.run_for(AGENT, "edit.set-new-name", &[("name", "Hamper")]);
    let state = shell.state_for(AGENT);
    let applied = shell.run_for(AGENT, "edit.apply-rename", &[]);
    shell.answer(0, "Hamper", Vec::new());

    // Assert
    assert_eq!(end_of(&shell.renaming, &opened).1, "");
    assert_eq!((typed, state.get("newName")), (CommandOutcome::Completed, Some(&json!("Hamper"))));
    assert_eq!(end_of(&shell.renaming, &applied).1, "");
    assert_eq!(shell.renaming.cart_document(), Some((CART.replace("Cart", "Hamper"), true)));
}

/// Covers RENAME-035: a box that an agent opens leaves the keyboard in the text.
#[test]
fn rename_when_an_agent_opens_the_box_should_not_take_the_keyboard() {
    // Arrange
    let (mut shell, _) = opened_by_agent();

    // Act
    shell.type_text("x");

    // Assert
    assert_eq!(shell.renaming.fixture.text(), CART.replacen("Cart", "Caxrt", 1));
}

/// Covers RENAME-034: an agent does not rename in spite of a conflict, needs the permission for closed files, and cannot use a name that is not valid.
#[test]
fn apply_rename_when_an_agent_may_not_should_fail_and_change_nothing() {
    for (name, is_permitted, expected) in
        [("Hamper", true, "is already used"), ("Hamper", false, CHANGE_CLOSED_FILES.name), ("1a", true, "The new name is not a valid name.")]
    {
        // Arrange
        let (mut shell, _) = opened_by_agent();
        if is_permitted {
            shell.renaming.fixture.context.update(|app| switch_agent_permissions_on(app, &[CHANGE_CLOSED_FILES.name]));
        }
        shell.run_for(AGENT, "edit.set-new-name", &[("name", name)]);

        // Act
        let applied = shell.run_for(AGENT, "edit.apply-rename", &[]);
        let message = if let CommandOutcome::Failed { message } = applied {
            message
        } else {
            let conflict = RenameConflict { path: shell.renaming.cart.clone(), range: Utf16Place::new(0)..Utf16Place::new(1) };
            shell.answer(0, name, vec![conflict]);
            end_of(&shell.renaming, &applied).1
        };

        // Assert
        assert!(message.contains(expected), "{message}");
        assert!(shell.renaming.is_untouched());
        assert_eq!(shell.state().get("newName"), Some(&json!(name)), "the box stays");
    }
}

/// Covers RENAME-023 and RENAME-035: the agent reads each place with its file, line and column, and cancels.
#[test]
fn state_when_a_rename_is_open_should_have_the_places() {
    // Arrange
    let (mut shell, _) = opened_by_agent();

    // Act
    let state = shell.state_for(AGENT);
    let cancelled = shell.run_for(AGENT, "edit.cancel-rename", &[]);

    // Assert
    let place = |path: &Path, line: u32, column: u32| json!({ "path": path.to_string_lossy(), "line": line, "column": column });
    let (open, closed) = (shell.renaming.cart.clone(), shell.renaming.shelf.clone());
    assert_eq!(state.get("places"), Some(&json!([place(&open, 1, 7), place(&open, 3, 5), place(&closed, 1, 15)])));
    assert_eq!([state.get("placeCount"), state.get("hasOmittedPlaces")], [Some(&json!(3)), Some(&json!(false))]);
    assert_eq!((cancelled, shell.state()), (CommandOutcome::Completed, Value::Null));
}

/// Covers RENAME-034: places in files that the agent may not read are left out, and the state says so. A person's state has them.
#[test]
fn state_when_a_file_is_outside_the_folders_of_the_agent_should_leave_its_places_out() {
    // Arrange
    let mut shell = RenameShell::new().expect("the file opens");
    let_agent_in(&shell.renaming);
    let outside = tempfile::tempdir().expect("a folder is made");
    shell.renaming.shelf = outside.path().join("Shelf.cs");
    fs::write(&shell.renaming.shelf, SHELF).expect("the file is written");
    shell.press("f2");
    shell.renaming.answer_all_places(0);

    // Act
    let (of_agent, of_person) = (shell.state_for(AGENT), shell.state_for(CommandOrigin::User));

    // Assert
    let count = |state: &Value| state.get("places").and_then(Value::as_array).map(Vec::len);
    assert_eq!((count(&of_agent), count(&of_person)), (Some(2), Some(3)));
    assert_eq!((of_agent.get("hasOmittedPlaces"), of_person.get("hasOmittedPlaces")), (Some(&json!(true)), Some(&json!(false))));
    assert!(!of_agent.to_string().contains("Shelf.cs"));
}
