//! Integration tests for results that the user keeps, and for the windows that searches show theirs in (FINDFILES-022, FINDFILES-030, FINDFILES-037,
//! FINDFILES-073, FINDFILES-078).

use std::fs;

use rustide_commands::CommandOutcome;
use rustide_find_in_files::FIND_RESULTS_WINDOW;
use rustide_user_interface::{CLOSE_TOOL_WINDOW, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    find_shell::{NEXT_RESULT, REFRESH, STOP, ids, many_files, refusal, value_at},
    results_window::{place, searched, selected, three_lines, toolbar_control},
    window_shell::{GROUP_BY, KEEP_RESULTS, SEARCH_RESULTS, SHOW_RESULTS, WindowShell, button, click, press, selector},
};

/// The setting that keeps the results of every search at once (FINDFILES-078).
const KEEP_BY_DEFAULT: &str = "find-in-files.keep-results-by-default";

/// Returns the title of the window with the results of a search for `text`, and whether it `is_kept`.
fn titled(text: &str, is_kept: bool) -> (String, bool) {
    (format!("Find \"{text}\""), is_kept)
}

/// Returns the number of the window that was used last, or null when there is none.
fn used_last(windows: &WindowShell) -> Value {
    windows.results_windows().iter().find(|window| value_at(window, "/isUsedLast") == true).map_or(Value::Null, |window| value_at(window, "/window").clone())
}

/// Returns whether the button Keep Results is enabled and whether it is pressed.
fn button_state(windows: &WindowShell) -> (Value, Value) {
    let control = toolbar_control(windows, KEEP_RESULTS);
    (value_at(&control, "/isEnabled").clone(), value_at(&control, "/isChecked").clone())
}

/// Closes the window with results that has the number `window`.
fn close(windows: &WindowShell, window: u64) {
    let id = windows.results_tool_window(window);
    assert_eq!(windows.shell.run(CLOSE_TOOL_WINDOW.as_str(), &[("toolWindow", id.as_str())]), CommandOutcome::Completed);
}

/// Covers FINDFILES-030, FINDFILES-037 and FINDFILES-073: after a click on Keep Results the next search has a window of its own beside the first one, which
/// stays as it is.
#[test]
fn find_all_when_the_results_are_kept_should_show_the_new_ones_in_another_window() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let before = (windows.shell.results(), windows.results_window("summary"), windows.results_window("description"));
    let at_first = button_state(&windows);

    // Act
    click(&mut main, button(KEEP_RESULTS));
    let while_kept = button_state(&windows);
    let found = windows.shell.find("class", &[]);

    // Assert
    assert_eq!([at_first, while_kept], [(json!(true), json!(false)), (json!(true), json!(true))]);
    assert_eq!(windows.titles(), [titled("Total", true), titled("class", false)]);
    assert_eq!((used_last(&windows), &found["resultCount"], windows.shown()), (json!(2), &json!(1), vec!["Cart.cs:1".to_owned()]));
    assert_eq!(button_state(&windows), (json!(true), json!(false)), "the button belongs to each window");
    let names = [1, 2].map(|window| windows.results_tool_window(window));
    assert_eq!(windows.tabs_beside(FIND_RESULTS_WINDOW), names.map(|name| name.to_string()));
    assert_eq!(windows.show_results(1), CommandOutcome::Completed);
    assert_eq!((windows.shell.results(), windows.results_window("summary"), windows.results_window("description")), before);
    assert_eq!((used_last(&windows), windows.shown().len()), (json!(1), 3));
}

/// Covers FINDFILES-030 and FINDFILES-073: as long as a window is not kept, the next search uses it, also when a kept one was used last.
#[test]
fn find_all_when_a_window_is_not_kept_should_use_it_again() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);

    // Act
    windows.shell.find("int", &[]);
    let after_the_second = windows.titles();
    windows.show_results(1);
    windows.shell.find("Cart", &[]);

    // Assert
    assert_eq!(after_the_second, [titled("Total", true), titled("int", false)]);
    assert_eq!((windows.titles(), used_last(&windows)), (vec![titled("Total", true), titled("Cart", false)], json!(2)));
}

/// Covers FINDFILES-073: a second click gives the window free again, and the next search uses it when it was used last.
#[test]
fn keep_results_when_clicked_twice_should_let_the_next_search_use_the_window() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    windows.show_results(1);

    // Act
    click(&mut windows.main.clone(), button(KEEP_RESULTS));
    windows.shell.find("int", &[]);

    // Assert
    assert_eq!((windows.titles(), used_last(&windows)), (vec![titled("int", false), titled("class", false)], json!(1)));
}

/// Covers FINDFILES-037 and FINDFILES-073: five windows can be kept. The sixth cannot, and each further search uses it, until one of the others is given free.
#[test]
fn keep_results_when_five_windows_are_kept_should_be_disabled_in_the_sixth() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let texts = ["Total", "class", "int", "Cart", "1"];
    for text in texts {
        windows.shell.find(text, &[]);
        assert!(windows.shell.is_enabled(KEEP_RESULTS), "{text}");
        windows.shell.run(KEEP_RESULTS, &[]);
    }
    let kept = texts.map(|text| titled(text, true)).to_vec();

    // Act
    windows.shell.find("{", &[]);
    let in_the_sixth = (windows.shell.is_enabled(KEEP_RESULTS), refusal(&windows.shell.run(KEEP_RESULTS, &[])).is_some());
    windows.shell.find("}", &[]);
    let after_the_seventh = windows.titles();
    windows.show_results(3);
    let in_a_kept_one = windows.shell.is_enabled(KEEP_RESULTS);
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.show_results(6);

    // Assert
    assert_eq!((in_the_sixth, in_a_kept_one), ((false, true), true));
    assert_eq!(after_the_seventh, [kept, vec![titled("}", false)]].concat());
    assert!(windows.shell.is_enabled(KEEP_RESULTS), "only four are kept");
}

/// Covers FINDFILES-073: a kept window can always be given up, also while there are five and no sixth one yet. The next search uses it then.
#[test]
fn keep_results_when_five_windows_are_kept_should_still_give_one_up() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    for text in ["Total", "class", "int", "Cart", "1"] {
        windows.shell.find(text, &[]);
        windows.shell.run(KEEP_RESULTS, &[]);
    }
    let mut main = windows.main.clone();

    for window in [5, 2] {
        windows.show_results(window);
        main.run_until_parked();
        let while_kept = button_state(&windows);

        // Act
        click(&mut main, button(KEEP_RESULTS));
        let after_the_click = button_state(&windows);
        windows.shell.find("{", &[]);

        // Assert
        assert_eq!([while_kept, after_the_click], [(json!(true), json!(true)), (json!(true), json!(false))], "window {window}");
        assert_eq!((used_last(&windows), windows.titles().len()), (json!(window), 5), "window {window}");
        windows.shell.run(KEEP_RESULTS, &[]);
    }
}

/// Covers FINDFILES-051 and FINDFILES-073: Replace All uses another window too when the results are kept, and what is kept stays as it is.
#[test]
fn replace_all_when_the_results_are_kept_should_show_its_own_in_another_window() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    let (kept, summary) = (windows.shell.results(), windows.results_window("summary"));

    // Act
    let replaced = windows.shell.replace("class", "record", &[]);

    // Assert
    let titles = windows.titles();
    assert_eq!((titles.len(), titles.first(), used_last(&windows)), (2, Some(&titled("Total", true)), json!(2)));
    assert_eq!((&replaced["search"]["newText"], &replaced["counts"]["replacements"]), (&json!("record"), &json!(1)));
    windows.show_results(1);
    assert_eq!((windows.shell.results(), windows.results_window("summary")), (kept, summary));
}

/// Covers FINDFILES-038 and FINDFILES-073: Refresh in a kept window searches again for that window, which stays kept, and leaves the other one alone.
#[test]
fn refresh_when_the_window_is_kept_should_renew_that_window() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    let other = ids(&windows.shell.find("class", &[]));
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.show_results(1);
    fs::write(files.path("Shop/Library/Price.cs"), "Total\nTotal\n").expect("the file can be written");

    // Act
    windows.shell.run(REFRESH, &[]);

    // Assert
    assert_eq!(windows.shown(), ["Cart.cs:3", "Cart.cs:4", "Price.cs:1", "Price.cs:2"]);
    assert_eq!((windows.titles(), used_last(&windows)), (vec![titled("Total", true), titled("class", false)], json!(1)));
    windows.show_results(2);
    assert_eq!(ids(&windows.shell.results()), other);
}

/// Covers FINDFILES-073: closing the window of kept results gives them up, the other windows stay, and its place can be used again.
#[test]
fn close_when_the_window_is_kept_should_give_its_results_up() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    windows.shell.run(KEEP_RESULTS, &[]);

    // Act
    close(&windows, 1);

    // Assert
    assert_eq!((windows.titles(), used_last(&windows)), (vec![titled("class", true)], json!(2)));
    let shown = windows.show_results(1);
    assert!(refusal(&shown).is_some_and(|reason| !reason.is_empty()), "{shown:?}");
    windows.shell.find("int", &[]);
    let mut titles = windows.titles();
    titles.sort();
    assert_eq!(titles, [titled("class", true), titled("int", false)]);
}

/// Covers FINDFILES-073: when the window that was used last is closed, the commands act on another one.
#[test]
fn close_when_the_window_was_used_last_should_leave_the_commands_to_another_one() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let kept = windows.shell.results();
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    windows.shell.run(KEEP_RESULTS, &[]);

    // Act
    close(&windows, 2);

    // Assert
    assert_eq!((used_last(&windows), windows.shell.results()), (json!(1), kept));
    windows.shell.run(NEXT_RESULT, &[]);
    assert_eq!(place(&windows), ("Cart.cs".to_owned(), json!(3)));
}

/// Covers FINDFILES-035, FINDFILES-072 and FINDFILES-073: filters and the selected rows belong to each window, and F8 goes through the one that was used last.
#[test]
fn next_result_when_there_are_two_windows_should_go_through_the_one_used_last() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.run(SEARCH_RESULTS, &[("text", "Cart.cs")]);
    press(&mut main, "f8");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    let in_the_second = (windows.results_window("searchText"), selected(&windows));
    press(&mut main, "f8");
    let from_the_second = place(&windows);

    // Act
    windows.show_results(1);
    let in_the_first = (windows.results_window("searchText"), selected(&windows), windows.shown().len());
    press(&mut main, "f8");

    // Assert
    assert_eq!((in_the_second, from_the_second), ((json!(""), Vec::new()), ("Cart.cs".to_owned(), json!(1))));
    assert_eq!(in_the_first, (json!("Cart.cs"), vec![0], 2));
    assert_eq!((place(&windows), selected(&windows)), (("Cart.cs".to_owned(), json!(4)), vec![1]));
}

/// Covers FINDFILES-073: the window that the user goes to by its tab is the one used last.
#[test]
fn tab_when_clicked_should_make_its_window_the_one_used_last() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    let before = used_last(&windows);

    // Act
    click(&mut windows.main.clone(), selector(format!("tool-window-tab-{}", windows.results_tool_window(1))));
    windows.shell.settle();

    // Assert
    assert_eq!((before, used_last(&windows)), (json!(2), json!(1)));
    assert_eq!((&windows.shell.results()["search"]["text"], windows.shown().len()), (&json!("Total"), 3));
}

/// Covers FINDFILES-022 and FINDFILES-073: a search whose window is kept goes on beside the next one, which would stop it otherwise.
#[test]
fn find_all_when_a_kept_search_still_runs_should_let_it_go_on() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.start_finding("Total", &[]);
    windows.shell.run_until_something_is_found();
    windows.shell.start(KEEP_RESULTS, &[]);

    // Act
    windows.shell.start_finding("Price", &[]);
    windows.shell.settle();

    // Assert
    for (window, text, count) in [(1, "Total", 400), (2, "Price", 200)] {
        windows.show_results(window);
        let results = windows.shell.results();
        assert_eq!(
            [&results["search"]["text"], &results["search"]["status"], &results["resultCount"]],
            [&json!(text), &json!("finished"), &json!(count)],
            "window {window}"
        );
    }
}

/// Covers FINDFILES-021 and FINDFILES-073: Stop ends the search in the window that was used last, and no other.
#[test]
fn stop_when_two_searches_run_should_end_the_one_in_the_window_used_last() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.start_finding("Total", &[]);
    windows.shell.start(KEEP_RESULTS, &[]);
    windows.shell.start_finding("Price", &[]);

    // Act
    let outcome = windows.shell.start(STOP, &[]);
    windows.shell.settle();

    // Assert
    let status = |window: u64| {
        windows.show_results(window);
        windows.shell.results()["search"]["status"].clone()
    };
    assert_eq!((outcome, status(1), status(2)), (CommandOutcome::Completed, json!("finished"), json!("stopped")));
}

/// Covers FINDFILES-039 and FINDFILES-073: the rows of every window follow the edits of a document.
#[test]
fn list_when_a_document_is_edited_should_follow_in_every_window() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    let path = files.path("Shop/App/Cart.cs");
    windows.shell.open(&path);

    // Act
    windows.shell.edit(&path, (0, 0), "new\nnew\n");
    windows.shell.settle();

    // Assert
    assert_eq!(windows.shown(), ["Cart.cs:3"]);
    windows.show_results(1);
    assert_eq!(windows.shown(), ["Cart.cs:5", "Cart.cs:6", "Price.cs:1"]);
}

/// Covers FINDFILES-041 and FINDFILES-073: closing the solution empties kept results too.
#[test]
fn list_when_the_solution_is_closed_should_be_empty_in_every_window() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    let before = windows.titles().len();

    // Act
    windows.shell.close_solution();
    windows.shell.settle();

    // Assert
    assert_eq!(before, 2);
    for window in [2, 1] {
        // Whether its window is still there is left open.
        windows.show_results(window);
        let results = windows.shell.results();
        assert_eq!((&results["resultCount"], &results["search"]), (&json!(0), &Value::Null), "window {window}");
    }
}

/// Covers FINDFILES-078 and AGENTS.md rule 57: with the setting on, every search keeps its results at once, up to five, and the sixth window is used again and
/// again. It is off at first.
#[test]
fn find_all_when_results_are_kept_by_default_should_keep_the_first_five() {
    // Arrange
    let files = three_lines();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let registered = windows.shell.context.read(SettingsRegistry::settings);
    windows.shell.find("Total", &[]);
    windows.shell.find("class", &[]);
    let while_off = windows.titles();

    // Act
    windows.shell.choose_setting(KEEP_BY_DEFAULT, json!(true));
    for text in ["1", "2", "3", "4", "5", "6", "7"] {
        windows.shell.find(text, &[]);
    }

    // Assert
    assert!(registered.iter().any(|(name, description)| *name == KEEP_BY_DEFAULT && !description.trim().is_empty()));
    assert_eq!(while_off, [titled("class", false)]);
    let expected = [("1", true), ("2", true), ("3", true), ("4", true), ("5", true), ("7", false)].map(|(text, is_kept)| titled(text, is_kept));
    assert_eq!(windows.titles(), expected);
}

/// Covers FINDFILES-078: a number that no window has is refused with the reason.
#[test]
fn show_results_when_there_is_no_such_window_should_refuse_and_change_nothing() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);
    let before = ids(&windows.shell.results());

    for arguments in [&[("window", "3")][..], &[("window", "0")], &[("window", "7")], &[("window", "-1")], &[("window", "first")], &[("window", "")], &[]] {
        // Act
        let outcome = windows.shell.run(SHOW_RESULTS, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!((ids(&windows.shell.results()), used_last(&windows)), (before.clone(), json!(2)), "{arguments:?}");
    }
}
