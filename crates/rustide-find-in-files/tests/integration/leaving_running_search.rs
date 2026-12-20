//! Integration test for leaving the window with the results while their search still runs (DOCK-059).

use gpui::{Keystroke, VisualTestContext};
use serde_json::{Value, json};

use crate::{
    find_shell::{many_files, value_at},
    window_shell::WindowShell,
};

/// Returns whether the active document has the focus of the main window, and how the search is.
fn focus_and_status(windows: &WindowShell, main: &mut VisualTestContext) -> (bool, Value) {
    let documents = windows.shell.documents.clone();
    let is_in_the_document = main.update(|window, app| documents.read(app).active().is_some_and(|entry| entry.focus_handle().is_focused(window)));
    (is_in_the_document, value_at(&windows.shell.results(), "/search/status").clone())
}

/// Covers DOCK-059 and FINDFILES-021: Esc goes to the document and does not stop the search, which has a command of its own for that.
#[test]
fn escape_when_the_search_still_runs_should_go_to_the_document_and_let_it_run() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.open(&files.path("Shop/App/File000.txt"));
    windows.shell.start_finding("Total", &[]);
    windows.shell.run_until_something_is_found();
    windows.shell.start("find-in-files.show-results", &[("window", "1")]);
    let before = focus_and_status(&windows, &mut main);

    // Act
    let keystroke = Keystroke::parse("escape").expect("Esc is a key");
    main.update(|window, app| window.dispatch_keystroke(keystroke, app));

    // Assert
    let after = focus_and_status(&windows, &mut main);
    assert_eq!((before, after), ((false, json!("running")), (true, json!("running"))));
    windows.shell.settle();
    let results = windows.shell.results();
    assert_eq!((value_at(&results, "/search/status"), value_at(&results, "/resultCount")), (&json!("finished"), &json!(400)));
}
