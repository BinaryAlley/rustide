//! Integration tests for the rows of the results that are no results, for rows that join others, and for agents that use the windows (FINDFILES-034,
//! FINDFILES-035, FINDFILES-064).

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_find_in_files::FIND_WINDOW;
use rustide_user_interface::CommandDispatcher;
use serde_json::Value;

use crate::{
    find_shell::{GO_TO_RESULT, NEXT_RESULT, PREVIOUS_RESULT, ids, shop, value_at},
    window_shell::{MODIFY, SHOW, WindowShell},
};

/// Returns the ids of the rows on the screen that are a `kind`.
fn rows_of_kind(windows: &WindowShell, kind: &str) -> Vec<String> {
    let rows = windows.rows();
    rows.iter().filter(|row| value_at(row, "/kind") == kind).filter_map(|row| Some(value_at(row, "/id").as_str()?.to_owned())).collect()
}

/// Returns the ids of the selected rows on the screen.
fn selected(windows: &WindowShell) -> Vec<String> {
    let rows = windows.rows();
    rows.iter().filter(|row| value_at(row, "/isSelected") == true).filter_map(|row| Some(value_at(row, "/id").as_str()?.to_owned())).collect()
}

/// Covers FINDFILES-034 and FINDFILES-035: a group is selected without opening anything, and the next result after it is the first one in it.
#[test]
fn go_to_result_when_the_row_is_a_group_should_select_it_and_go_on_from_there() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let results = ids(&windows.shell.find("Total", &[]));
    let groups = rows_of_kind(&windows, "group");
    let group = groups.first().expect("there is a group");

    for (command, expected) in [(NEXT_RESULT, results.first()), (PREVIOUS_RESULT, results.last())] {
        // Act
        let outcome = windows.shell.run(GO_TO_RESULT, &[("result", group)]);
        let at_group = (selected(&windows), outcome);
        windows.shell.run(command, &[]);

        // Assert
        assert_eq!(at_group, (vec![group.clone()], CommandOutcome::Completed), "{command}");
        assert_eq!(selected(&windows), expected.cloned().into_iter().collect::<Vec<_>>(), "{command}");
    }
}

/// Covers FINDFILES-034: a row that joins others opens nothing, because the document shows one place.
#[test]
fn go_to_result_when_the_row_joins_others_should_open_nothing() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    let results = rows_of_kind(&windows, "result");

    // Act
    for id in results.iter().take(2) {
        windows.shell.run(GO_TO_RESULT, &[("result", id), ("selection", "toggle")]);
    }

    // Assert
    assert_eq!(selected(&windows), results[..2]);
    assert_eq!(windows.shell.active_document(), Value::Null);
}

/// Covers FINDFILES-064: an agent that opens the window leaves the user's text in it alone, and does not put another search into it.
#[test]
fn show_when_an_agent_opens_the_window_should_leave_the_choices_of_the_user() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    windows.shell.run("find-in-files.set-choice", &[("choice", "text"), ("value", "typed")]);
    let run = |id: &'static str| {
        let outcome = windows.shell.context.update(|app| {
            let command = |agent_app: &mut _| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), agent_app);
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), command)
        });
        windows.shell.settle();
        outcome
    };

    // Act
    let modified = run(MODIFY);
    let is_open_after_refusal = windows.is_open(FIND_WINDOW);
    let shown = run(SHOW);

    // Assert
    assert!(matches!(modified, CommandOutcome::Failed { .. }), "{modified:?}");
    assert!(!is_open_after_refusal);
    assert_eq!((shown, windows.is_open(FIND_WINDOW)), (CommandOutcome::Completed, true));
    assert_eq!(windows.find_window("text"), "typed");
}
