//! Integration tests for results that are added to those of an earlier search (FINDFILES-003, FINDFILES-037, FINDFILES-073). The commands take the choice as
//! `appendResults` and the number of the chosen window as `appendWindow`, which is the one used last when it was never chosen.

use std::fs;

use gpui::VisualTestContext;
use rustide_commands::CommandOutcome;
use rustide_find_in_files::FIND_WINDOW;
use rustide_user_interface::CLOSE_TOOL_WINDOW;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_ALL, FindShell, REFRESH, ids, items, places, refusal},
    results_window::{place, searched, three_lines},
    window_shell::{KEEP_RESULTS, SET_CHOICE, TEXT_BOX, WindowShell, bounds_of, button, check_box, click, list_row, press, type_text},
};

/// The debug selector of the box with the window that the results are added to.
const APPEND_BOX: &str = "find-window-append-window";

/// The arguments of a search whose results are added to those of the window used last.
const APPENDING: [(&str, &str); 1] = [("appendResults", "true")];

/// Returns the file and the line of each result, in their order.
fn lines(shell: &FindShell) -> Vec<(String, u64)> {
    places(&shell.results()).into_iter().map(|(file, line, _)| (file, line)).collect()
}

/// Returns `places` with the names as they come from [`lines`].
fn named(places: &[(&str, u64)]) -> Vec<(String, u64)> {
    places.iter().map(|(file, line)| ((*file).to_owned(), *line)).collect()
}

/// Returns whether the check box Append Results is enabled and whether it is on.
fn append_state(windows: &WindowShell) -> (Value, Value) {
    let control = windows.control("appendResults");
    (control.get("isEnabled").cloned().unwrap_or_default(), control.get("isChecked").cloned().unwrap_or_default())
}

/// Types `text` into the search box of `find_window` and clicks Find All.
fn find_with_the_window(windows: &WindowShell, find_window: &mut VisualTestContext, text: &str) {
    click(find_window, TEXT_BOX);
    press(find_window, "ctrl-a");
    type_text(find_window, text);
    click(find_window, button(FIND_ALL));
    windows.shell.settle();
}

/// Covers FINDFILES-037 and FINDFILES-073: the new results come behind those that are there, which stay as they are, and a line that is there already is not
/// listed twice. The last line counts what the window lists.
#[test]
fn find_all_when_appending_should_add_the_lines_that_are_not_there_yet() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let before = ids(&windows.shell.results());

    // Act
    // It is in lines 1 and 3 of the first file, of which the second was found already.
    windows.shell.find("class|int", &[("useRegularExpressions", "true"), APPENDING[0]]);

    // Assert
    assert_eq!(lines(&windows.shell), named(&[("Cart.cs", 3), ("Cart.cs", 4), ("Price.cs", 1), ("Cart.cs", 1)]));
    let after = ids(&windows.shell.results());
    assert!(after.starts_with(&before) && !before.contains(&after[3]), "{before:?}, {after:?}");
    assert_eq!(windows.results_windows().len(), 1);
    let summary = windows.results_window("summary");
    assert!(summary.as_str().is_some_and(|line| line.starts_with("Matching lines: 4  Matching files: 2 ")), "{summary}");
}

/// Covers FINDFILES-035 and FINDFILES-073: F8 goes on from the old results to the added ones.
#[test]
fn next_result_when_results_were_added_should_go_through_all_of_them() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.find("class", &APPENDING);
    let mut main = windows.main.clone();

    // Act
    let visited = [(); 5].map(|()| {
        press(&mut main, "f8");
        place(&windows)
    });

    // Assert
    assert_eq!(visited.map(|(file, line)| format!("{file}:{line}")), ["Cart.cs:3", "Cart.cs:4", "Price.cs:1", "Cart.cs:1", "Cart.cs:3"]);
}

/// Covers FINDFILES-039 and FINDFILES-073: a line counts as there already by where it is now, not by where it was found.
#[test]
fn find_all_when_a_line_moved_since_should_still_not_list_it_twice() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    let path = files.path("Shop/App/Cart.cs");
    windows.shell.open(&path);
    windows.shell.edit(&path, (0, 0), "int first;\nint second;\n");
    windows.shell.settle();

    // Act
    windows.shell.find("int", &APPENDING);

    // Assert
    assert_eq!(lines(&windows.shell), named(&[("Cart.cs", 5), ("Cart.cs", 6), ("Price.cs", 1), ("Cart.cs", 1), ("Cart.cs", 2)]));
}

/// Covers FINDFILES-038 and FINDFILES-073: Refresh runs all searches of the window again, so it finds what is new for each of them.
#[test]
fn refresh_when_results_were_added_should_run_all_searches_again() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    windows.shell.find("class", &APPENDING);
    fs::write(files.path("Shop/Library/Price.cs"), "Total\nclass Price\nint other;\nTotal\n").expect("the file can be written");

    // Act
    let outcome = windows.shell.run(REFRESH, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    let mut found = lines(&windows.shell);
    found.sort();
    assert_eq!(found, named(&[("Cart.cs", 1), ("Cart.cs", 3), ("Cart.cs", 4), ("Price.cs", 1), ("Price.cs", 2), ("Price.cs", 4)]));
}

/// Covers FINDFILES-073: the next search without Append Results begins anew, and Refresh then runs only that one.
#[test]
fn find_all_when_it_does_not_append_should_forget_the_searches_before() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.find("class", &APPENDING);

    // Act
    windows.shell.find("int", &[("appendResults", "false")]);
    let found = lines(&windows.shell);
    windows.shell.run(REFRESH, &[]);

    // Assert
    assert_eq!((found, lines(&windows.shell)), (named(&[("Cart.cs", 3)]), named(&[("Cart.cs", 3)])));
}

/// Covers FINDFILES-003 and FINDFILES-073: the check box can be used only while there is a window with results, and then Find All adds to it.
#[test]
fn append_results_when_clicked_should_make_find_all_add_to_the_results() {
    // Arrange
    let files = three_lines();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut find_window = windows.open_find_window();
    click(&mut find_window, check_box("appendResults"));
    let without_results = append_state(&windows);
    find_with_the_window(&windows, &mut find_window, "Total");
    let mut opened_again = windows.open_find_window();
    let with_results = append_state(&windows);

    // Act
    click(&mut opened_again, check_box("appendResults"));
    let chosen = append_state(&windows);
    find_with_the_window(&windows, &mut opened_again, "class");

    // Assert
    assert_eq!([without_results, with_results], [(json!(false), json!(false)), (json!(true), json!(false))]);
    assert_eq!(chosen, (json!(true), json!(true)));
    assert_eq!(lines(&windows.shell), named(&[("Cart.cs", 3), ("Cart.cs", 4), ("Price.cs", 1), ("Cart.cs", 1)]));
}

/// Covers FINDFILES-003 and FINDFILES-073: the list below the check box has the open windows, and the results are added to the one that is clicked, also when
/// it is kept. The other stays as it is.
#[test]
fn append_window_when_a_row_is_clicked_should_add_the_results_to_that_window() {
    // Arrange
    let (mut windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    let second = windows.shell.find("class", &[]);
    let mut find_window = windows.open_find_window();
    click(&mut find_window, check_box("appendResults"));
    let (append_check_box, append_box) = (bounds_of(&mut find_window, check_box("appendResults")), bounds_of(&mut find_window, APPEND_BOX));

    // Act
    click(&mut find_window, APPEND_BOX);
    let open_list = windows.find_window("openList");
    let is_listed = [0, 1, 2].map(|row| find_window.debug_bounds(list_row(row)).is_some());
    click(&mut find_window, list_row(0));
    find_with_the_window(&windows, &mut find_window, "{");

    // Assert
    assert_eq!((open_list, is_listed), (json!("appendWindow"), [true, true, false]));
    assert!(append_check_box.bottom() <= append_box.top(), "{append_check_box:?}, {append_box:?}");
    assert_eq!(lines(&windows.shell), named(&[("Cart.cs", 3), ("Cart.cs", 4), ("Price.cs", 1), ("Cart.cs", 2)]), "it is the window used last now");
    windows.show_results(2);
    assert_eq!(windows.shell.results(), second);
    assert_eq!(windows.results_windows().len(), 2);
}

/// Covers FINDFILES-073: once the window is closed there is nothing to add to. The choice is disabled, and a search shows only what it finds.
#[test]
fn append_results_when_the_last_window_is_closed_should_be_disabled() {
    // Arrange
    let (mut windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(SET_CHOICE, &[("choice", "appendResults"), ("value", "true")]);
    windows.open_find_window();
    let before = append_state(&windows);

    // Act
    let id = windows.results_tool_window(1);
    windows.shell.run(CLOSE_TOOL_WINDOW.as_str(), &[("toolWindow", id.as_str())]);

    // Assert
    assert_eq!((before.0, append_state(&windows).0), (json!(true), json!(false)));
    assert!(windows.is_open(FIND_WINDOW) && windows.results_windows().is_empty());
    windows.shell.find("class", &[]);
    assert_eq!((lines(&windows.shell), windows.results_windows().len()), (named(&[("Cart.cs", 1)]), 1));
}

/// Covers FINDFILES-073: a window that is not there, or a choice that makes no sense, is refused with the reason, and nothing is searched.
#[test]
fn find_all_when_it_cannot_append_there_should_refuse_and_change_nothing() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let before = windows.shell.results();

    for (append, window) in [("true", "2"), ("true", "0"), ("true", "first"), ("perhaps", "1")] {
        // Act
        let outcome = windows.shell.run(FIND_ALL, &[("text", "class"), ("appendResults", append), ("appendWindow", window)]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{append}, {window}: {outcome:?}");
        assert_eq!(windows.shell.results(), before, "{append}, {window}");
    }
    windows.shell.find("class", &[("appendResults", "true"), ("appendWindow", "1")]);
    assert_eq!(lines(&windows.shell).len(), 4, "the window that is there takes the results");
}

/// Covers FINDFILES-041 and FINDFILES-073: a window keeps at most 100,000 results, however many searches they come from, and says that some are left out.
#[test]
fn find_all_when_appending_would_make_too_many_results_should_leave_the_last_ones_out() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Long.txt", "Total\nPrice\n".repeat(60_000));
    files.add_project("App", &["Shop/App/Long.txt"]);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[]);

    // Act
    windows.shell.find("Price", &APPENDING);

    // Assert
    let results = windows.shell.results();
    assert_eq!((&results["resultCount"], &results["hasLeftOutResults"]), (&json!(100_000), &json!(true)));
    let summary = windows.results_window("summary");
    assert!(summary.as_str().is_some_and(|line| line.contains("120000") && line.contains("left out")), "{summary}");
}

/// Covers FINDFILES-073: only a line that is there already is left out. One that has another text since is shown with it, because nothing else says where the
/// new text was found.
#[test]
fn find_all_when_a_listed_line_has_another_text_since_should_show_the_new_text() {
    // Arrange: `Total` in line 3 becomes `Amount`.
    let (windows, files) = searched().expect("the shell can be set up");
    let path = files.path("Shop/App/Cart.cs");
    windows.shell.open(&path);
    windows.shell.edit(&path, (21, 26), "Amount");
    windows.shell.settle();

    // Act
    let results = windows.shell.find("Amount", &APPENDING);

    // Assert
    let texts: Vec<&str> = items(&results).iter().filter_map(|item| item["text"].as_str()).collect();
    assert!(texts.contains(&"int Amount;"), "{texts:?}");
}
