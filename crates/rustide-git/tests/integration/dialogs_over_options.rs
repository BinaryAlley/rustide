//! Integration tests for the dialogs of Git while the options window is open (specs/options/options-window.md, OPTIONS-005): a command of an AI agent
//! opens none of them over that window.

use std::collections::BTreeSet;

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::Value;

use crate::{
    branches_support::branch_dialog,
    repository_window::{RepositoryWindow, example_repository},
};

/// Runs the command `id` with `arguments` as an AI agent that may commit, and lets what it opens appear.
fn run_as_an_agent(window: &mut RepositoryWindow, id: &'static str, arguments: &[(&str, &str)]) -> CommandOutcome {
    window.git.shell.switch_on(&["Commit"]);
    let arguments = arguments.iter().fold(CommandArguments::default(), |given, (name, value)| given.with(*name, *value));
    let outcome = window.git.shell.context.update(|app| {
        let permissions: BTreeSet<&'static str> = ["Commit"].into_iter().collect();
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), permissions, |agent_app| {
            CommandDispatcher::run(CommandId::new(id), &arguments, agent_app)
        })
    });
    window.git.window.run_until_parked();
    window.git.shell.context.run_until_parked();
    outcome
}

/// Returns what there is of dialogs: how many windows are open, and the states of the New Tag, Squash Commits and branch dialogs.
fn dialogs_of(window: &RepositoryWindow) -> (usize, [Value; 3]) {
    let history = window.state();
    let part = |name: &str| history.get(name).cloned().unwrap_or_default();
    (window.git.shell.context.windows().len(), [part("newTag"), part("squash"), branch_dialog(&window.git.shell)])
}

/// Covers OPTIONS-005: New Tag, Squash Commits, New Branch and Rename Branch of an agent open their dialogs while the options window is closed, and
/// neither a window nor a state of one while it is open.
#[test]
fn show_dialog_when_an_agent_asks_while_the_options_window_is_open_should_open_none() {
    // Arrange
    let repo = example_repository();
    let newer = repo.git(["rev-parse", "HEAD"]).expect("the newest commit");
    let older = repo.git(["rev-parse", "HEAD~1"]).expect("the commit before it");
    let commits = format!("{newer},{older}");
    let mut window = RepositoryWindow::open(repo).expect("the window opens");
    drop(window.settle());
    let commands = [
        ("git.show-new-tag-dialog", vec![("commit", newer.as_str())], "git.cancel-new-tag"),
        ("git.show-squash-commits-dialog", vec![("commits", commits.as_str())], "git.cancel-squash-commits"),
        ("git.new-branch", Vec::new(), "git.cancel-branch-dialog"),
        ("git.rename-branch", vec![("branch", "main")], "git.cancel-branch-dialog"),
    ];
    let closed = dialogs_of(&window);
    let mut while_closed = Vec::new();
    for (command, arguments, cancel) in commands.clone() {
        let outcome = run_as_an_agent(&mut window, command, arguments.as_slice());
        while_closed.push((command, outcome, dialogs_of(&window)));
        drop(window.run(cancel, &[]));
        window.git.window.run_until_parked();
    }
    let options = window.run("tools.options", &[]);
    window.git.window.run_until_parked();
    let before = dialogs_of(&window);

    // Act
    let mut while_open = Vec::new();
    for (command, arguments, _) in commands {
        let outcome = run_as_an_agent(&mut window, command, arguments.as_slice());
        while_open.push((command, outcome, dialogs_of(&window)));
    }

    // Assert
    for (command, outcome, seen) in while_closed {
        assert!(matches!(outcome, CommandOutcome::Completed), "{command} while the options window is closed: {outcome:?}");
        assert!(seen.0 > closed.0 && seen.1 != closed.1, "{command} opens a dialog while the options window is closed: {seen:?}");
    }
    assert_eq!(options, CommandOutcome::Completed);
    assert_eq!((before.0, &before.1), (closed.0 + 1, &closed.1), "only the options window is open besides the main window");
    for (command, outcome, seen) in while_open {
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Options")), "{command}: {outcome:?}");
        assert_eq!(seen, before, "{command}");
    }
}
