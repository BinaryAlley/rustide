//! Behavior tests for opening the repository's folder in the file manager or a terminal (specs/git/fetch-pull-push.md, GITREMOTE-022; GITBASE-087;
//! ADR 0006).

use std::sync::Arc;

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_git::fixtures::{FakeProgramStarter, StartedProgram};
use rustide_user_interface::CommandDispatcher;
use serde_json::Value;

use crate::{
    changes_window::{ChangesWindow, entries, snapshot_with},
    git_shell::{GitShell, work_folder},
};

/// Returns the opened window with the repository `Shop` empty and the stand-in `starter`.
///
/// # Panics
///
/// Panics when the service or the window cannot be created, which makes the test fail.
#[expect(clippy::panic, reason = "a test setup that fails must fail the test")]
fn window_with(starter: Arc<FakeProgramStarter>) -> ChangesWindow {
    let mut shell = GitShell::with_program_starter(starter).unwrap_or_else(|problem| panic!("the service is created: {problem}"));
    shell.open_solution(&work_folder());
    shell
        .answer_next(rustide_git::RepositoryReading::Ready(Box::new(snapshot_with(Vec::new()))))
        .unwrap_or_else(|problem| panic!("the repository is read: {problem}"));
    ChangesWindow::new(shell).unwrap_or_else(|problem| panic!("the window opens: {problem}"))
}

/// Runs a command as an agent, as `CommandDispatcher::run_for` does.
fn run_as_agent(app: &mut App, id: &'static str) -> CommandOutcome {
    CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), agent_app))
}

/// Covers GITREMOTE-022: rows 10 and 11 of the toolbar menu start the file manager and a terminal for the repository's top folder, and the menu rows work.
#[test]
fn toolbar_menu_when_the_open_commands_are_clicked_should_start_the_file_manager_and_a_terminal_for_the_top_folder() {
    // Arrange
    let starter = Arc::new(FakeProgramStarter::default());
    let mut changes = window_with(Arc::clone(&starter));

    // Act
    changes.click("git-additional-operations-button");
    let rows = entries(changes.field("/toolbar/4/dropDown/rows").as_ref());
    let file_manager = if cfg!(windows) { "Open in File Explorer" } else { "Open in File Manager" };
    let terminal = if cfg!(windows) { "Open in Command Prompt" } else { "Open in Terminal" };
    let is_file_manager_enabled = changes.field("/toolbar/4/dropDown/rows/11/isEnabled");
    changes.click("menu-0-row-11");
    changes.git.window.run_until_parked();
    changes.click("git-additional-operations-button");
    changes.click("menu-0-row-12");
    changes.git.window.run_until_parked();
    let launched = starter.started();

    // Assert
    assert!(rows.contains(&file_manager.to_owned()), "the menu lists the file manager: {rows:?}");
    assert!(rows.contains(&terminal.to_owned()), "the menu lists the terminal: {rows:?}");
    assert_eq!(is_file_manager_enabled, Some(serde_json::json!(true)));
    assert_eq!(
        launched,
        vec![StartedProgram { folder: work_folder(), is_file_manager: true }, StartedProgram { folder: work_folder(), is_file_manager: false },]
    );
}

/// Covers GITREMOTE-022 and GITBASE-087: the commands start the programs, need a usable repository, and an agent needs Run Programs.
#[test]
fn open_commands_when_run_should_start_the_program_and_refuse_an_agent_without_run_programs() {
    // Arrange
    let starter = Arc::new(FakeProgramStarter::default());
    let mut changes = window_with(Arc::clone(&starter));

    // Act
    let folder = changes.run("git.open-in-file-manager", &[]);
    changes.git.window.run_until_parked();
    let terminal = changes.run("git.open-in-terminal", &[]);
    changes.git.window.run_until_parked();
    let refused = changes.git.shell.context.update(|app| run_as_agent(app, "git.open-in-terminal"));
    let started_direct = starter.started();

    // Assert
    assert!(matches!(folder, CommandOutcome::Completed), "{folder:?}");
    assert!(matches!(terminal, CommandOutcome::Completed), "{terminal:?}");
    assert_eq!(started_direct.len(), 2, "both programs were started: {started_direct:?}");
    match refused {
        CommandOutcome::Failed { message } => assert!(message.contains("Run Programs"), "{message}"),
        other @ (CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown) => panic!("an agent without Run Programs is refused: {other:?}"),
    }
    assert_eq!(starter.started().len(), 2, "the refused command started nothing");

    // Arrange: without a usable repository
    let as_starter: Arc<dyn rustide_git::ProgramStarter> = Arc::<FakeProgramStarter>::clone(&starter);
    let mut empty = GitShell::with_program_starter(as_starter).unwrap_or_else(|problem| panic!("the service is created: {problem}"));

    // Act
    let is_enabled = empty.is_enabled("git.open-in-file-manager");
    let refused_without = empty.run("git.open-in-file-manager", &[]);

    // Assert
    assert!(!is_enabled, "it needs a usable repository");
    assert!(matches!(refused_without, CommandOutcome::Failed { .. }), "{refused_without:?}");
    assert_eq!(starter.started().len(), 2, "nothing was started without a repository");
}

/// Covers GITREMOTE-022: when the program cannot be started, the message bar says so as a warning.
#[test]
fn open_commands_when_the_program_cannot_be_started_should_say_so_in_the_message_bar() {
    // Arrange
    let starter = Arc::new(FakeProgramStarter::default());
    let mut changes = window_with(Arc::clone(&starter));
    starter.refuse_terminal("no terminal is installed");

    // Act
    changes.run("git.open-in-terminal", &[]);
    changes.git.shell.context.run_until_parked();
    let message = changes.git.shell.repository().pointer("/message").cloned().unwrap_or(Value::Null);

    // Assert
    assert_eq!(message.get("kind"), Some(&serde_json::json!("warning")), "{message}");
    let text = message.get("text").and_then(Value::as_str).unwrap_or_default();
    assert!(text.contains("could not be started") && text.contains("no terminal is installed"), "{text}");
    assert_eq!(starter.started().len(), 0, "nothing was started");
}
