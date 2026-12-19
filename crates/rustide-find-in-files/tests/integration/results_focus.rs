//! Integration tests for the focus of the results' window: after a search, and when the window is not pinned (FINDFILES-034, FINDFILES-077).

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_find_in_files::{FIND_RESULTS_WINDOW, FIND_WINDOW};
use rustide_user_interface::{AUTO_HIDE, CommandDispatcher, DOCK};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_ALL, many_files, shop, value_at},
    window_shell::{TEXT_BOX, WindowShell, button, click, double_click, press, type_text},
};

/// A way to search for every match of the text that is in the window already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// The button Find All in the floating window, which closes then.
    Button,
    /// Enter in the docked window, which stays open.
    EnterWhileDocked,
    /// The command, as Quick Find runs it.
    Command,
}

/// Returns the shell with the document `Cart.cs` open, which has the focus, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn with_a_document() -> Result<(WindowShell, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    if windows.is_document_focused() { Ok((windows, files)) } else { Err("the document does not have the focus".to_owned()) }
}

/// Searches for `text` in `windows` by `way`, to the end.
fn search(windows: &mut WindowShell, way: Way, text: &str) {
    if way == Way::Command {
        windows.shell.find(text, &[]);
    } else {
        let mut find_window = windows.open_find_window();
        if way == Way::EnterWhileDocked {
            windows.shell.run(DOCK.as_str(), &[("toolWindow", FIND_WINDOW.as_str())]);
            find_window = windows.main.clone();
            find_window.run_until_parked();
        }
        click(&mut find_window, TEXT_BOX);
        press(&mut find_window, "ctrl-a");
        type_text(&mut find_window, text);
        if way == Way::Button {
            click(&mut find_window, button(FIND_ALL));
        } else {
            press(&mut find_window, "enter");
        }
        windows.shell.settle();
    }
    windows.main.update(|window, _| window.activate_window());
    windows.main.run_until_parked();
}

/// Returns how many results in the window are selected.
fn selected_count(windows: &WindowShell) -> usize {
    windows.rows().iter().filter(|row| value_at(row, "/isSelected") == true).count()
}

/// Returns the window that is slid out over the edge to which it is hidden, or null when none is.
fn slid_out(windows: &WindowShell) -> Value {
    value_at(&windows.shell.state("shell.docking"), "/slidOut").clone()
}

/// Covers FINDFILES-031 and FINDFILES-077: the keys go to the list at once, where nothing is selected yet, and Down selects its first row.
#[test]
fn find_all_when_it_has_ended_should_leave_the_focus_in_the_list() {
    for way in [Way::Button, Way::EnterWhileDocked, Way::Command] {
        // Arrange
        let (mut windows, _files) = with_a_document().expect("the shell can be set up");

        // Act
        search(&mut windows, way, "Total");
        let (before, document_has_focus) = (selected_count(&windows), windows.is_document_focused());
        let mut main = windows.main.clone();
        press(&mut main, "down");

        // Assert
        assert_eq!((before, document_has_focus), (0, false), "{way:?}");
        assert_eq!((selected_count(&windows), &windows.rows()[0]["isSelected"]), (1, &json!(true)), "{way:?}");
        assert!(!windows.is_document_focused(), "{way:?}: the focus stays in the list");
    }
}

/// Covers FINDFILES-077: an empty list has the focus too, so that what is typed next does not go into the document.
#[test]
fn find_all_when_nothing_was_found_should_leave_the_focus_in_the_empty_list() {
    for way in [Way::Button, Way::EnterWhileDocked, Way::Command] {
        // Arrange
        let (mut windows, _files) = with_a_document().expect("the shell can be set up");
        search(&mut windows, way, "nowhere");
        let mut main = windows.main.clone();

        // Act
        press(&mut main, "down");
        type_text(&mut main, "x");

        // Assert
        assert!(!windows.is_document_focused(), "{way:?}");
        assert_eq!(value_at(&windows.shell.active_document(), "/text"), "one Total here\n", "{way:?}");
        assert_eq!(windows.find_window("text"), "nowhere", "{way:?}");
    }
}

/// Covers FINDFILES-077: an agent that searches does not take the focus from the user who types.
#[test]
fn find_all_when_an_agent_runs_it_should_leave_the_focus_where_it_is() {
    // Arrange
    let (mut windows, _files) = with_a_document().expect("the shell can be set up");
    let arguments = CommandArguments::default().with("text", "Total").with("lookIn", "entire-solution");

    // Act
    let outcome = windows.shell.context.update(|app| {
        CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(FIND_ALL), &arguments, agent_app))
    });
    windows.shell.settle();
    windows.main.run_until_parked();

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(windows.is_open(FIND_RESULTS_WINDOW) && windows.is_document_focused());
}

/// Covers FINDFILES-034: a window that is not pinned slides out with the results, stays while the user clicks through them, and slides in when the focus goes
/// into the document.
#[test]
fn row_when_the_window_is_not_pinned_should_slide_it_in_only_with_a_double_click_or_enter() {
    for uses_enter in [false, true] {
        // Arrange
        // Few rows, because a window that slides out is low.
        let files = many_files(1);
        let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        windows.shell.find("Total", &[]);
        windows.shell.run(AUTO_HIDE.as_str(), &[("toolWindow", FIND_RESULTS_WINDOW.as_str())]);
        windows.shell.find("Total", &[]);
        windows.main.run_until_parked();
        let after_searching = slid_out(&windows);
        let mut main = windows.main.clone();

        // Act
        click(&mut main, windows.result_row(0));
        let name = json!(FIND_RESULTS_WINDOW.as_str());
        assert_eq!((after_searching, slid_out(&windows), windows.is_document_focused()), (name.clone(), name, false), "{uses_enter}, after a click");
        if uses_enter {
            press(&mut main, "enter");
        } else {
            double_click(&mut main, windows.result_row(1));
        }

        // Assert
        assert_eq!((slid_out(&windows), windows.is_document_focused()), (Value::Null, true), "{uses_enter}");
        assert!(windows.is_open(FIND_RESULTS_WINDOW), "{uses_enter}: its tab at the edge stays");
    }
}

/// Covers FINDFILES-034: a pinned window stays where it is.
#[test]
fn row_when_the_window_is_pinned_should_leave_it_on_the_screen() {
    // Arrange
    let (mut windows, _files) = with_a_document().expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    windows.main.run_until_parked();
    let mut main = windows.main.clone();
    let row = windows.result_row(1);

    // Act
    double_click(&mut main, row);

    // Assert
    assert!(windows.is_document_focused() && main.debug_bounds(row).is_some());
}
