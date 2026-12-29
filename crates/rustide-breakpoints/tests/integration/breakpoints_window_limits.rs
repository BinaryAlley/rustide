//! Integration tests for what an agent finds and may do in the Breakpoints window (BREAKPOINT-076 and BREAKPOINT-077).

use std::path::Path;

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::breakpoints_shell::{BreakpointsShell, CART};

/// An agent that was given no folders of its own.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// Returns the shell with a breakpoint in the solution and one outside it. The first is in the group `Both` and the second in `Both` or `Theirs`.
fn shell_with_one_outside(group: &str) -> Result<BreakpointsShell, String> {
    let shell = BreakpointsShell::new()?;
    let outside = shell.files.write("Outside/Safe.cs", CART);
    for (path, name) in [(shell.cart(), "Both"), (outside, group)] {
        shell.run_at("debug.set-breakpoint", &path, 5);
        shell.run_at("debug.add-to-new-breakpoint-group", &path, 5);
        shell.run("breakpoints.set-dialog-text", &[("text", name)]);
        shell.run("breakpoints.confirm-dialog", &[]);
    }
    Ok(shell)
}

/// Returns the state of the window as an agent reads it.
fn agent_state(shell: &BreakpointsShell) -> Value {
    let read = shell.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| StateRegistry::read(agent_app, "breakpoints.window")));
    read.unwrap_or_default()
}

/// Covers BREAKPOINT-076: the state tells an agent nothing of a breakpoint outside its folders, nor of a group that holds only such ones, nor how many there
/// are.
#[test]
fn state_when_an_agent_reads_it_should_say_nothing_of_other_files() {
    // Arrange
    let shell = shell_with_one_outside("Theirs").expect("the shell can be set up");
    let all = shell.rows().len();
    shell.run("breakpoints.select-all", &[]);

    // Act
    let state = agent_state(&shell);

    // Assert
    let text = state.to_string();
    assert_eq!((all, state.get("rowCount")), (4, Some(&json!(2))), "{text}");
    assert!(text.contains("Both") && !text.contains("Theirs") && !text.contains("Safe.cs"), "{text}");
}

/// Covers BREAKPOINT-069 and BREAKPOINT-076: the list of labels tells an agent nothing of a label that only breakpoints outside its folders have, while a
/// person sees it, and the agent cannot check it. Adding the same label in the dialog is no different from adding a new one.
#[test]
fn edit_labels_when_an_agent_asks_should_say_nothing_of_the_labels_of_other_files() {
    // Arrange
    let shell = shell_with_one_outside("Theirs").expect("the shell can be set up");
    let outside = shell.files.path("Outside/Safe.cs");
    for (path, label) in [(shell.cart(), "ours"), (outside, "secret")] {
        shell.run_at("debug.edit-breakpoint-labels", &path, 5);
        shell.run("breakpoints.set-dialog-text", &[("text", label)]);
        shell.run("breakpoints.confirm-dialog", &[]);
    }
    shell.run_at("debug.edit-breakpoint-labels", &shell.cart(), 5);
    let labels = |state: &Value| state.pointer("/dialog/labels").cloned().unwrap_or_default();

    // Act
    let (told, seen) = (agent_state(&shell), shell.state("breakpoints.window"));
    let toggled = ["secret", "missing"].map(|label| shell.run_for(AGENT, "breakpoints.toggle-dialog-label", &[("label", label)]));
    shell.run_for(AGENT, "breakpoints.set-dialog-text", &[("text", "secret")]);
    let added = shell.run_for(AGENT, "breakpoints.add-dialog-label", &[]);

    // Assert
    assert_eq!((labels(&told), told.pointer("/dialog/labelCount")), (json!([{ "label": "ours", "check": "on" }]), Some(&json!(1))));
    assert_eq!(labels(&seen).as_array().map(Vec::len), Some(2));
    assert!(matches!(&toggled[0], CommandOutcome::Failed { .. }) && toggled[0] == toggled[1], "{toggled:?}");
    assert_eq!(added, CommandOutcome::Completed);
    assert_eq!(labels(&agent_state(&shell)).as_array().map(Vec::len), Some(2));
}

/// Covers BREAKPOINT-076: a breakpoint and a group that an agent is not given are refused in the words for ones that do not exist.
#[test]
fn commands_when_an_agent_names_what_it_is_not_given_should_refuse_as_if_there_were_none() {
    // Arrange
    let shell = shell_with_one_outside("Theirs").expect("the shell can be set up");
    let (outside, missing) = (shell.files.path("Outside/Safe.cs"), shell.files.path("Outside/Missing.cs"));
    let by_place = |id, path: &Path| shell.run_for(AGENT, id, &[("file", &path.to_string_lossy()), ("line", "5"), ("on", "false")]);
    let by_group = |id, group| shell.run_for(AGENT, id, &[("group", group), ("on", "false")]);

    for id in ["breakpoints.select-row", "breakpoints.set-enabled"] {
        // Act
        let (places, groups) = ([by_place(id, &outside), by_place(id, &missing)], [by_group(id, "Theirs"), by_group(id, "Missing")]);

        // Assert
        assert!(matches!(&places[0], CommandOutcome::Failed { .. }) && matches!(&groups[0], CommandOutcome::Failed { .. }), "{id}: {places:?} {groups:?}");
        assert_eq!((&places[0], &groups[0]), (&places[1], &groups[1]), "{id}");
    }
    assert_eq!(shell.lines(), [(5, true), (5, true)]);
}

/// Covers BREAKPOINT-076 and BREAKPOINT-077: an agent that switches and deletes a group reaches only its own breakpoints, and the group stays for the others.
#[test]
fn delete_when_an_agent_deletes_a_shared_group_should_leave_what_it_is_not_given() {
    // Arrange
    let shell = shell_with_one_outside("Both").expect("the shell can be set up");

    // Act
    shell.run_for(AGENT, "breakpoints.set-enabled", &[("group", "Both"), ("on", "false")]);
    let switched = shell.breakpoints();
    shell.run_for(AGENT, "breakpoints.select-row", &[("group", "Both")]);
    let deleted = shell.run_for(AGENT, "breakpoints.delete", &[]);

    // Assert
    let enabled = |entries: &[Value]| entries.iter().filter(|entry| entry.get("isEnabled") == Some(&json!(true))).count();
    let grouped = |entries: &[Value]| entries.iter().filter(|entry| entry.get("group").is_some()).count();
    assert_eq!((enabled(&switched), grouped(&switched)), (1, 2));
    assert_eq!(deleted, CommandOutcome::Completed);
    assert_eq!((shell.breakpoints().len(), grouped(&shell.breakpoints())), (2, 1), "the user's breakpoint is still in its group");
    assert_eq!(shell.rows().iter().filter(|row| *row == "Both").count(), 1);
}

/// Covers BREAKPOINT-042 and BREAKPOINT-076: an agent opens the source of a breakpoint that it is given, and not that of another, in the words for none.
#[test]
fn go_to_source_when_an_agent_runs_it_should_open_only_files_in_its_folders() {
    // Arrange
    let shell = shell_with_one_outside("Theirs").expect("the shell can be set up");
    let go = |path: &Path| shell.run_for(AGENT, "breakpoints.go-to-source", &[("file", &path.to_string_lossy()), ("line", "5")]);

    // Act
    let refused = [go(&shell.files.path("Outside/Safe.cs")), go(&shell.files.path("Outside/Missing.cs"))];
    let before = shell.state("shell.documents").to_string();
    let allowed = go(&shell.cart());
    let after = shell.state("shell.documents").to_string();

    // Assert
    assert!(matches!(&refused[0], CommandOutcome::Failed { .. }), "{refused:?}");
    assert_eq!(refused[0], refused[1]);
    assert!(!before.contains("Safe.cs") && !before.contains("Cart.cs"), "{before}");
    assert_eq!(allowed, CommandOutcome::Completed);
    assert!(after.contains("Cart.cs"), "{after}");
}

/// Covers BREAKPOINT-077: what changes all rows is refused to an agent without Run Programs, before anything happens.
#[test]
fn changing_shown_when_an_agent_has_no_permission_should_be_refused() {
    // Arrange
    let shell = shell_with_one_outside("Both").expect("the shell can be set up");

    for command in ["breakpoints.delete-shown", "breakpoints.disable-shown", "breakpoints.enable-shown"] {
        // Act
        let outcome = shell.run_for(AGENT, command, &[]);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("Run Programs")), "{command}: {outcome:?}");
        assert_eq!(shell.lines(), [(5, true), (5, true)], "{command}");
    }
}

/// Covers BREAKPOINT-077: with the permission an agent switches only the breakpoints that it is given and is told that others stay, and deleting always asks
/// the user, whose Yes deletes only those.
#[test]
fn changing_shown_when_an_agent_has_the_permission_should_leave_other_files() {
    // Arrange
    let shell = shell_with_one_outside("Both").expect("the shell can be set up");
    shell.choose_setting("debug.confirm-delete-all-breakpoints", json!(false));
    let run = |id| shell.run_permitted(AGENT, id);

    // Act
    let disabled = run("breakpoints.disable-shown");
    let (said, enabled_left) = (shell.status(), shell.lines().iter().filter(|(_, is_on)| *is_on).count());
    let asked = run("breakpoints.delete-shown");
    let while_asking = shell.lines().len();
    let CommandOutcome::Asked { question } = &asked else { panic!("{asked:?}") };
    shell.run("window.answer-question", &[("question", &question.to_string()), ("answer", "yes")]);

    // Assert
    assert_eq!((disabled, enabled_left), (CommandOutcome::Completed, 1));
    assert!(said.contains("stay as they are"), "{said:?}");
    assert_eq!((while_asking, shell.lines().len()), (2, 1));
}
