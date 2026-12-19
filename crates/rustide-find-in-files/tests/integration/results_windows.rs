//! Integration tests for the windows with results beside each other and beside the rest of the shell (FINDFILES-073), which the tests of keeping and appending
//! leave open.

use rustide_commands::CommandOutcome;
use rustide_find_in_files::FIND_RESULTS_WINDOW;
use rustide_user_interface::{CLOSE_TOOL_WINDOW, FLOAT, NAVIGATE_BACKWARD, RESET_WINDOW_LAYOUT, ToolWindowInUse};
use serde_json::{Value, json};

use crate::{
    agents::run_as_agent,
    find_shell::{GO_TO_RESULT, NEXT_RESULT, REFRESH, STOP, ids, many_files, refusal, value_at},
    results_window::{place, searched},
    window_shell::{KEEP_RESULTS, SHOW_RESULTS, WindowShell, button, click},
};

/// Returns the number of the window that was used last, or null when there is none.
fn used_last(windows: &WindowShell) -> Value {
    windows.results_windows().iter().find(|window| value_at(window, "/isUsedLast") == true).map_or(Value::Null, |window| value_at(window, "/window").clone())
}

/// Covers FINDFILES-073: Reset Window Layout closes the windows but gives nothing up, and they can be shown again.
#[test]
fn reset_window_layout_when_results_are_kept_should_leave_the_results() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    let first = windows.shell.results();
    let second = windows.shell.find("class", &[]);
    let titles = windows.titles();

    // Act
    windows.shell.run(RESET_WINDOW_LAYOUT.as_str(), &[]);

    // Assert
    assert!(!windows.is_open(FIND_RESULTS_WINDOW) && !windows.is_open(windows.results_tool_window(2)));
    assert_eq!((windows.titles(), windows.shell.results()), (titles, second));
    assert_eq!(windows.show_results(1), CommandOutcome::Completed);
    assert_eq!((windows.is_open(FIND_RESULTS_WINDOW), windows.shell.results()), (true, first));
}

/// Covers FINDFILES-064 and FINDFILES-073: an agent brings a window forward, and the user goes on typing where they are.
#[test]
fn show_results_when_an_agent_runs_it_should_leave_the_focus_in_the_document() {
    // Arrange
    let (mut windows, files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    windows.main.run_until_parked();
    let was_focused = windows.is_document_focused();

    // Act
    let outcome = run_as_agent(&windows.shell, SHOW_RESULTS, &[("window", "1")]);

    // Assert
    windows.main.run_until_parked();
    assert_eq!((outcome, used_last(&windows), windows.shown().len()), (CommandOutcome::Completed, json!(1), 3));
    assert!(was_focused && windows.is_document_focused());
}

/// Covers FINDFILES-073: what the user presses in a window acts on that window, although an agent went to another one since, which is in view beside it.
#[test]
fn button_when_pressed_in_another_window_should_act_on_the_window_that_it_is_in() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    let second = windows.results_tool_window(2);
    windows.shell.run(FLOAT.as_str(), &[("toolWindow", second.as_str())]);
    windows.show_results(1);
    run_as_agent(&windows.shell, SHOW_RESULTS, &[("window", "2")]);
    let before = (used_last(&windows), windows.shell.context.read(ToolWindowInUse::current));

    // Act
    click(&mut windows.main.clone(), button(NEXT_RESULT));
    windows.shell.settle();

    // Assert
    assert_eq!(before, (json!(2), Some(FIND_RESULTS_WINDOW)));
    assert_eq!((used_last(&windows), place(&windows)), (json!(1), ("Cart.cs".to_owned(), json!(3))));
}

/// Covers FINDFILES-073: the navigation history shows a closed window again. It is empty, but it is there, and the next search can use it.
#[test]
fn navigate_backward_when_it_leads_to_a_closed_window_should_show_it_without_results() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    windows.shell.run(CLOSE_TOOL_WINDOW.as_str(), &[("toolWindow", FIND_RESULTS_WINDOW.as_str())]);
    let while_closed = windows.results_windows().len();

    // Act
    windows.shell.run(NAVIGATE_BACKWARD.as_str(), &[]);

    // Assert
    assert_eq!((while_closed, windows.is_open(FIND_RESULTS_WINDOW), windows.results_windows().len()), (0, true, 1));
    assert_eq!((&windows.shell.results()["resultCount"], windows.titles()), (&json!(0), vec![("Find Results".to_owned(), false)]));
}

/// Covers FINDFILES-062 and FINDFILES-073: no two windows have results with the same id, so one of another window is refused instead of taken for one here.
#[test]
fn go_to_result_when_the_result_is_in_another_window_should_refuse() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let first = ids(&windows.shell.results());
    windows.shell.run(KEEP_RESULTS, &[]);
    let second = ids(&windows.shell.find("class", &[]));

    // Act
    let outcome = windows.shell.run(GO_TO_RESULT, &[("result", &first[0])]);

    // Assert
    assert!(second.iter().all(|id| !first.contains(id)), "{first:?}, {second:?}");
    assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{outcome:?}");
}

/// Covers FINDFILES-021 and FINDFILES-073: Stop ends Refresh as a whole, with the searches that have not begun.
#[test]
fn stop_when_refresh_runs_several_searches_should_run_no_further_one() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    let all = windows.shell.find("Price", &[("appendResults", "true")])["resultCount"].clone();
    windows.shell.start(REFRESH, &[]);

    // Act
    windows.shell.run_until_something_is_found();
    let outcome = windows.shell.start(STOP, &[]);
    windows.shell.settle();

    // Assert
    let results = windows.shell.results();
    assert_eq!((outcome, &results["search"]["status"]), (CommandOutcome::Completed, &json!("stopped")));
    assert!(results["resultCount"].as_u64() < all.as_u64(), "{} of {all}", results["resultCount"]);
    windows.shell.run(REFRESH, &[]);
    assert_eq!(windows.shell.results()["resultCount"], all, "Refresh still knows both searches");
}
