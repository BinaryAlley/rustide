//! Integration tests for the commands of the window Processes, which work without the window (specs/debugger/processes-window.md).

use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{READ_PROGRAM_OUTPUT, RUN_PROGRAMS};
use serde_json::json;

use crate::processes_shell::{NORTH, ProcessesShell, SOUTH};

/// Covers PROCESSES-002, PROCESSES-012 and PROCESSES-013: what acts on rows is disabled while none is selected.
#[test]
fn commands_for_rows_when_none_is_selected_should_be_disabled() {
    // Arrange
    let (shell, _programs) = ProcessesShell::with_two_programs().expect("both programs run");
    let ids = ["processes.copy", "processes.detach", "processes.terminate"];

    // Act
    let before = ids.map(|id| shell.is_enabled(id));
    shell.run("processes.select-row", &[("processId", &NORTH.to_string())]);
    let after = ids.map(|id| shell.is_enabled(id));

    // Assert
    assert_eq!((before, after), ([false; 3], [true; 3]));
}

/// Covers PROCESSES-013: each selected row is a line, in the order of the list, with its texts separated by tabs.
#[test]
fn copy_when_rows_are_selected_should_write_a_line_for_each() {
    // Arrange
    let (shell, _programs) = ProcessesShell::with_two_programs().expect("both programs run");
    shell.run("processes.select-all", &[]);

    // Act
    let outcome = shell.run("processes.copy", &[]);

    // Assert
    let text = shell.clipboard();
    let lines: Vec<Vec<&str>> = text.lines().map(|line| line.split('\t').skip(1).collect()).collect();
    let line = |process_id: &'static str, path: &'static str| vec![process_id, path, "Running", ".NET", "Default"];
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(lines, [line("40", "North.dll"), line("300", "South.dll")]);
}

/// Covers PROCESSES-014 with DEBUGRUN-161: a terminated program and a detached one leave the session, and the other stays debugged.
#[test]
fn detach_and_terminate_when_a_row_is_selected_should_leave_the_other_program_debugged() {
    for command in ["processes.detach", "processes.terminate"] {
        // Arrange
        let (shell, _programs) = ProcessesShell::with_two_programs().expect("both programs run");
        shell.run("processes.select-row", &[("processId", &NORTH.to_string())]);

        // Act
        let outcome = shell.run(command, &[]);
        let is_alone = shell.wait_until(|waiting| waiting.programs() == [(SOUTH, "running".to_owned())]);

        // Assert
        assert_eq!((outcome, is_alone), (CommandOutcome::Completed, true), "{command}");
    }
}

/// Covers PROCESSES-014: with every row selected, all programs are ended.
#[test]
fn terminate_when_all_rows_are_selected_should_end_every_program() {
    // Arrange
    let (shell, _programs) = ProcessesShell::with_two_programs().expect("both programs run");
    shell.run("processes.select-all", &[]);

    // Act
    shell.run("processes.terminate", &[]);

    // Assert
    assert!(shell.wait_until(|waiting| waiting.programs().is_empty()), "{:?}", shell.programs());
}

/// Covers PROCESSES-006 and PROCESSES-031: the rows are sorted by a column and in a direction, and what does not exist is refused and changes nothing.
#[test]
fn sort_when_run_should_change_the_sorting_and_refuse_what_there_is_not() {
    // Arrange
    let shell = ProcessesShell::new().expect("the shell can be set up");
    let sorting = || shell.window_state().get("sorting").cloned().unwrap_or_default();

    // Act
    shell.run("processes.sort", &[("column", "id"), ("direction", "down")]);
    let by_id = sorting();
    let refused = [("column", "color"), ("direction", "sideways")].map(|argument| shell.run("processes.sort", &[argument]));
    let after_refusal = sorting();
    shell.run("processes.sort", &[("direction", "none")]);

    // Assert
    assert_eq!(by_id, json!({"column": "id", "direction": "down"}));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!((after_refusal, sorting()), (by_id, json!(null)));
}

/// Covers PROCESSES-031: a process that no debugged program has, and a text that is no number, are refused, and nothing is selected.
#[test]
fn select_row_when_there_is_no_such_process_should_fail_and_select_nothing() {
    // Arrange
    let (shell, _programs) = ProcessesShell::with_two_programs().expect("both programs run");

    // Act
    let outcomes = ["41", "North", ""].map(|text| shell.run("processes.select-row", &[("processId", text)]));

    // Assert
    assert!(outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{outcomes:?}");
    assert!(!shell.is_enabled("processes.copy"), "a row is selected");
}

/// Covers PROCESSES-020 with AGENTS.md rule 63: an agent ends and copies programs only with the permission for it, and selects rows without one.
#[test]
fn commands_when_an_agent_runs_them_should_need_their_permission() {
    // Arrange
    let (shell, _programs) = ProcessesShell::with_two_programs().expect("both programs run");
    let agent = CommandOrigin::Agent(None);
    let selected = shell.run_for(agent, &[], "processes.select-row", &[("processId", &NORTH.to_string())]);

    // Act
    let refused = ["processes.copy", "processes.detach", "processes.terminate"].map(|id| shell.run_for(agent, &[], id, &[]));
    let programs_then = shell.programs().len();
    let copied = shell.run_for(agent, &[READ_PROGRAM_OUTPUT.name], "processes.copy", &[]);
    let terminated = shell.run_for(agent, &[RUN_PROGRAMS.name], "processes.terminate", &[]);

    // Assert
    assert!(refused.iter().all(|outcome| *outcome != CommandOutcome::Completed), "{refused:?}");
    assert_eq!((selected, programs_then), (CommandOutcome::Completed, 2));
    assert_eq!((copied, terminated), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(shell.wait_until(|waiting| waiting.programs().len() == 1), "the program did not end");
}
