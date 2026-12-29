//! Tests of the box of rename at a name that a quick action has just made (specs/editor/quick-actions.md, QUICKACT-028).

use std::{path::PathBuf, sync::Arc};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin};
use rustide_language::{NewName, QuickActionChanges, Utf16Place, fixtures::FakeLanguageService};
use rustide_user_interface::{CommandDispatcher, LanguageKnowledge, StateRegistry};
use serde_json::{Value, json};

use crate::{
    quick_action_menu::{ADDED, AgentInFolder, actions, active_file, change_at_start, text_of_call},
    quick_actions::{SAMPLE, shell_with_actions},
    text_surface_shell::SurfaceShell,
};

/// The command that applies an action.
const APPLY: &str = "edit.apply-quick-action";

/// Where the name of the class is in [`SAMPLE`] below [`ADDED`].
const NAME: u32 = 15;

/// Returns the shell with a language that offers actions and renames.
fn shell() -> Result<(SurfaceShell, Arc<FakeLanguageService>), String> {
    let (shell, service) = shell_with_actions(actions())?;
    service.offer_rename();
    Ok((shell, service))
}

/// Runs the command `id` for the first action on behalf of `origin`, and lets the language answer with a change that makes the name in the file at `path`, if
/// there is one.
fn choose(shell: &mut SurfaceShell, service: &FakeLanguageService, origin: CommandOrigin, id: &'static str, path: Option<PathBuf>) {
    let arguments = CommandArguments::default().with("list", "0").with("action", "1");
    let run = |app: &mut gpui::App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
    shell.fixture.context.update(|app| CommandDispatcher::run_for(app, origin, run));
    shell.draw();
    let files = vec![change_at_start(&active_file(&shell.fixture), text_of_call(service, 0))];
    let changes = match path {
        Some(path) => QuickActionChanges::FilesWithNewName { files, new_name: NewName { path, position: Utf16Place::new(NAME) } },
        None => QuickActionChanges::Files(files),
    };
    service.answer_quick_action_changes_with(0, Ok(changes));
    shell.draw();
}

/// Returns the name in the box of rename, or null without one.
fn old_name(shell: &SurfaceShell) -> Value {
    let state = shell.fixture.context.read(|app| StateRegistry::read(app, "editor.rename")).unwrap_or_default();
    state.get("oldName").cloned().unwrap_or_default()
}

/// Covers QUICKACT-028 and RENAME-025: after an action that makes a name the box is at it with the keyboard, chosen in the menu or in the dialog Preview
/// Changes, and Esc keeps the name.
#[test]
fn apply_when_a_person_makes_a_name_should_open_the_box_at_it() {
    for by_dialog in [false, true] {
        // Arrange
        let (mut shell, service) = shell().expect("the file opens");
        let path = active_file(&shell.fixture);

        // Act
        if by_dialog {
            choose(&mut shell, &service, CommandOrigin::User, "edit.preview-quick-action-changes", Some(path));
            shell.fixture.run("edit.apply-previewed-changes", &[]);
            shell.window.update(|window, _| window.activate_window());
            shell.draw();
        } else {
            choose(&mut shell, &service, CommandOrigin::User, APPLY, Some(path));
        }
        let (opened, caret) = (old_name(&shell), shell.fixture.selection());
        shell.window.simulate_keystrokes("escape");
        shell.draw();

        // Assert
        assert_eq!((opened, caret), (json!("Cart"), (15, 15)), "by dialog: {by_dialog}");
        assert_eq!(service.rename_places_calls().len(), 1, "by dialog: {by_dialog}");
        assert_eq!((old_name(&shell), shell.fixture.text()), (Value::Null, format!("{ADDED}{SAMPLE}")), "by dialog: {by_dialog}");
    }
}

/// Covers QUICKACT-028: no box opens for an agent, for a name in another file, without a name, and while the solution is loading; the change is made all the
/// same, and the caret stays at its code.
#[test]
fn apply_when_no_box_can_open_should_only_make_the_change() {
    for case in ["an agent", "another file", "no name", "a solution that loads"] {
        // Arrange
        let (mut shell, service) = shell().expect("the file opens");
        let own = active_file(&shell.fixture);
        let origin = if case == "an agent" { AgentInFolder::new(&shell.fixture).origin } else { CommandOrigin::User };
        let path = match case {
            "another file" => Some(own.with_file_name("Shelf.cs")),
            "no name" => None,
            _ => Some(own),
        };
        if case == "a solution that loads" {
            shell.fixture.context.update(|app| LanguageKnowledge::set_loading(app, true));
        }

        // Act
        choose(&mut shell, &service, origin, APPLY, path);

        // Assert
        assert_eq!(shell.fixture.text(), format!("{ADDED}{SAMPLE}"), "{case}");
        assert_eq!((old_name(&shell), shell.fixture.selection()), (Value::Null, (11, 11)), "{case}");
        assert_eq!(service.rename_places_calls().len(), 0, "{case}");
    }
}
