//! Tests of what an agent may rename, and what it reads of the end (specs/editor/rename.md, RENAME-034).

use std::{fs, path::PathBuf};

use rustide_commands::{AgentConnectionId, CommandOrigin, CommandOutcome};
use rustide_language::{RenameChanges, RenameConflict, Utf16Place};
use rustide_user_interface::{
    AgentFolders, CHANGE_CLOSED_FILES, FolderPlace,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::Value;

use crate::{
    agent_operations::operation_of,
    quick_action_menu::status_bar,
    rename::{CART, Renaming, SHELF, renamed},
};

/// The agent that renames.
pub(crate) const AGENT: CommandOrigin = CommandOrigin::Agent(Some(AgentConnectionId::new(1)));

/// Lets the agent use the folder of the files, with MCP on.
pub(crate) fn let_agent_in(renaming: &Renaming) {
    let folder = renaming.cart.with_file_name("");
    renaming.fixture.context.update(|app| {
        switch_mcp(app, true);
        AgentFolders::give(app, AgentConnectionId::new(1), vec![FolderPlace::new(&folder).follow()]);
    });
}

/// Starts to rename the class to `Hamper` as the agent, and lets the language find it.
fn start(renaming: &Renaming) -> CommandOutcome {
    let outcome = renaming.run_for(AGENT, &[("newName", "Hamper")]);
    renaming.answer_places(0);
    outcome
}

/// Returns how the operation of `outcome` has ended, with the message of a failure.
pub(crate) fn end_of(renaming: &Renaming, outcome: &CommandOutcome) -> (Option<String>, String) {
    let operation = operation_of(&renaming.fixture, AGENT, outcome);
    let text_of = |name: &str| operation.get(name).and_then(Value::as_str).map(str::to_owned);
    (text_of("status"), text_of("message").unwrap_or_default())
}

/// Returns a conflict at the start of the file at `path`.
fn conflict_in(path: PathBuf) -> RenameConflict {
    RenameConflict { path, range: Utf16Place::new(0)..Utf16Place::new(1) }
}

/// Covers RENAME-034: open documents alone need no permission, since Undo takes the change back.
#[test]
fn rename_when_an_agent_changes_only_open_documents_should_need_no_permission() {
    // Arrange
    let renaming = Renaming::new().expect("the file opens");
    let_agent_in(&renaming);

    // Act
    let outcome = start(&renaming);
    let while_waiting = operation_of(&renaming.fixture, AGENT, &outcome);
    renaming.answer_edits(0, renamed(vec![renaming.cart_edits(0, "Hamper")]));

    // Assert
    let ended = operation_of(&renaming.fixture, AGENT, &outcome);
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!(renaming.cart_document(), Some((CART.replace("Cart", "Hamper"), true)));
    assert_ne!(while_waiting, ended, "the operation ends with the change");
    assert_eq!(end_of(&renaming, &outcome).1, "");
}

/// Covers RENAME-034: a closed file needs the permission Change Closed Files, which is asked before anything about conflicts is told.
#[test]
fn rename_when_an_agent_would_write_a_closed_file_should_need_the_permission() {
    for is_permitted in [false, true] {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        let_agent_in(&renaming);
        if is_permitted {
            renaming.fixture.context.update(|app| switch_agent_permissions_on(app, &[CHANGE_CLOSED_FILES.name]));
        }
        let outcome = start(&renaming);
        let status = status_bar(&renaming.fixture);

        // Act
        let files = vec![renaming.cart_edits(0, "Hamper"), renaming.shelf_edits("Hamper")];
        let conflicts = if is_permitted { Vec::new() } else { vec![conflict_in(renaming.shelf.clone())] };
        renaming.answer_edits(0, RenameChanges::Renamed { files, conflicts, has_more_conflicts: false });

        // Assert
        let (_, message) = end_of(&renaming, &outcome);
        if is_permitted {
            assert_eq!(message, "");
            assert_eq!(fs::read_to_string(&renaming.shelf).ok(), Some(SHELF.replace("Cart", "Hamper")));
        } else {
            assert!(message.contains(CHANGE_CLOSED_FILES.name) && !message.contains("Shelf"), "{message}");
            assert!(renaming.is_untouched());
        }
        assert_eq!(status_bar(&renaming.fixture), status, "the status bar is the user's");
    }
}

/// Covers RENAME-034: a file outside the folders of the agent stops everything, before the permission and the conflicts are looked at. The answer says how
/// many such files there are and names none.
#[test]
fn rename_when_a_file_is_outside_the_folders_of_the_agent_should_only_say_how_many() {
    // Arrange
    let renaming = Renaming::new().expect("the file opens");
    let_agent_in(&renaming);
    let outside = tempfile::tempdir().expect("a folder is made");
    let secret = outside.path().join("Secret.cs");
    fs::write(&secret, SHELF).expect("the file is written");
    let outcome = start(&renaming);

    // Act
    let mut hidden = renaming.shelf_edits("Hamper");
    hidden.path.clone_from(&secret);
    let conflicts = vec![conflict_in(secret.clone()), conflict_in(renaming.cart.clone())];
    renaming.answer_edits(0, RenameChanges::Renamed { files: vec![renaming.cart_edits(0, "Hamper"), hidden], conflicts, has_more_conflicts: false });

    // Assert
    let (_, message) = end_of(&renaming, &outcome);
    assert!(message.contains("1 file "), "{message}");
    assert!(!message.contains("Secret") && !message.contains("Cart.cs") && !message.contains(CHANGE_CLOSED_FILES.name), "{message}");
    assert!(renaming.is_untouched());
    assert_eq!(fs::read_to_string(&secret).ok().as_deref(), Some(SHELF));
}

/// Covers RENAME-034: a conflict fails for an agent, which reads up to ten places inside its folders and nothing of those outside.
#[test]
fn rename_when_the_name_collides_should_tell_an_agent_only_places_in_its_folders() {
    // Arrange
    let renaming = Renaming::new().expect("the file opens");
    let_agent_in(&renaming);
    let outside = tempfile::tempdir().expect("a folder is made");
    let secret = outside.path().join("Secret.cs");
    fs::write(&secret, SHELF).expect("the file is written");
    let outcome = start(&renaming);

    // Act
    let mut conflicts = vec![conflict_in(secret)];
    conflicts.extend((0..11).map(|_| conflict_in(renaming.shelf.clone())));
    renaming.answer_edits(0, RenameChanges::Renamed { files: vec![renaming.cart_edits(0, "Hamper")], conflicts, has_more_conflicts: false });

    // Assert
    let (_, message) = end_of(&renaming, &outcome);
    assert_eq!(message.matches("'Shelf.cs' (line 1)").count(), 10, "{message}");
    assert!(message.contains("other places") && !message.contains("Secret"), "{message}");
    assert!(renaming.is_untouched());
}

/// Covers RENAME-034: the end of the operation tells an agent when somebody else gave its rename up.
#[test]
fn rename_when_it_is_given_up_should_end_the_operation_of_the_agent() {
    let by_another: fn(&Renaming) = |renaming| {
        renaming.run_for(CommandOrigin::User, &[("newName", "Basket")]);
    };
    let by_closing: fn(&Renaming) = |renaming| {
        renaming.fixture.run("file.close", &[]);
    };
    for (give_up, expected) in [(by_another, "Another rename was started."), (by_closing, "The document was closed.")] {
        // Arrange
        let renaming = Renaming::new().expect("the file opens");
        let_agent_in(&renaming);
        let outcome = start(&renaming);

        // Act
        give_up(&renaming);

        // Assert
        assert_eq!(end_of(&renaming, &outcome).1, expected);
        assert!(renaming.service.is_rename_cancelled(0));
    }
}
