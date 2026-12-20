//! Integration tests for the filters of the results: the files whose results are shown, and Clear All Filters (FINDFILES-032, FINDFILES-072, FINDFILES-078).

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{NEXT_RESULT, REFRESH, many_files, refusal, value_at},
    results_window::{COPY, place, toolbar_control},
    window_shell::{CLEAR_ALL_FILTERS, FILTER_RESULTS, GROUP_BY, ROWS, SEARCH_RESULTS, WindowShell, bounds_of, button, choice_row, click, click_to_add, press},
};

/// Closes the active document.
const CLOSE_DOCUMENT: &str = "window.close-document";

/// The results in the solution of [`searched_files`], in their order.
const ALL_SHOWN: [&str; 4] = ["Cart.cs:1", "Cart.cs:2", "Closed.cs:1", "Price.cs:1"];

/// Returns the shell with a solution in which `Total` is in both lines of `App/Cart.cs` and in the only line of `App/Closed.cs` and of `Library/Price.cs`,
/// after a search for it without groups, so that every result is on the screen. No document is open.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn searched_files() -> Result<(WindowShell, SolutionOnDisk), String> {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "int Total;\nTotal = 1;\n");
    files.write("Shop/App/Closed.cs", "Total\n");
    files.write("Shop/Library/Price.cs", "Total\n");
    files.add_project("App", &["Shop/App/Cart.cs", "Shop/App/Closed.cs"]);
    files.add_project("Library", &["Shop/Library/Price.cs"]);
    let windows = WindowShell::new(Some(&files))?;
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.find("Total", &[]);
    Ok((windows, files))
}

/// Shows only the results in the files that `filter` names.
fn filter(windows: &WindowShell, filter: &str) {
    let outcome = windows.shell.run(FILTER_RESULTS, &[("filter", filter)]);
    assert_eq!(outcome, CommandOutcome::Completed, "{filter}");
}

/// Covers FINDFILES-032 and FINDFILES-072: each filter shows the results in its files, and neither the results nor the last line change.
#[test]
fn filter_results_when_run_should_show_only_the_results_in_those_files() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    let cart = files.path("Shop/App/Cart.cs");
    windows.shell.open(&cart);
    windows.shell.edit(&cart, (0, 0), " ");
    windows.shell.settle();
    windows.shell.open(&files.path("Shop/Library/Price.cs"));
    let (results, summary) = (windows.shell.results(), windows.results_window("summary"));
    let cases = [
        ("current-document", "Current Document", &["Price.cs:1"][..]),
        ("changed-documents", "Changed Documents", &["Cart.cs:1", "Cart.cs:2"]),
        ("open-documents", "Open Documents", &["Cart.cs:1", "Cart.cs:2", "Price.cs:1"]),
        ("all-files", "All Files", &ALL_SHOWN),
    ];
    assert_eq!(windows.results_window("filter"), "all-files");

    for (name, label, expected) in cases {
        // Act
        filter(&windows, name);

        // Assert
        assert_eq!(windows.shown(), expected, "{name}");
        assert_eq!((windows.results_window("filter"), &toolbar_control(&windows, FILTER_RESULTS)["text"]), (json!(name), &json!(label)));
        assert_eq!((windows.shell.results(), windows.results_window("summary")), (results.clone(), summary.clone()), "{name}");
    }
}

/// Covers FINDFILES-032: the box has the four filters in the order of the spec, and a click on one shows the results so.
#[test]
fn filter_box_when_a_row_is_clicked_should_filter_the_results_so() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    windows.shell.open(&files.path("Shop/Library/Price.cs"));
    let mut main = windows.main.clone();

    for (index, name, count) in [(1, "current-document", 1), (3, "open-documents", 3), (2, "changed-documents", 0), (0, "all-files", 4)] {
        // Act
        click(&mut main, button(FILTER_RESULTS));
        let is_listed = [0, 1, 2, 3, 4].map(|row| main.debug_bounds(choice_row(row)).is_some());
        click(&mut main, choice_row(index));

        // Assert
        assert_eq!(is_listed, [true, true, true, true, false], "{name}");
        assert!(main.debug_bounds(choice_row(0)).is_none(), "{name}: the list stays open");
        assert_eq!((windows.results_window("filter"), windows.shown().len()), (json!(name), count));
    }
}

/// Covers FINDFILES-072: the rows follow when another document becomes the active one, and there are none while no document is open.
#[test]
fn rows_when_the_active_document_changes_should_be_those_of_the_current_one() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    filter(&windows, "current-document");
    let before = windows.shown();

    // Act
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let in_the_first = windows.shown();
    windows.shell.open(&files.path("Shop/Library/Price.cs"));
    let in_the_second = windows.shown();
    windows.shell.run(CLOSE_DOCUMENT, &[]);
    let after_closing = windows.shown();
    windows.shell.run(CLOSE_DOCUMENT, &[]);
    let after_the_last = windows.shown();

    // Assert
    assert_eq!(in_the_first, ["Cart.cs:1", "Cart.cs:2"]);
    assert_eq!(in_the_second, ["Price.cs:1"]);
    assert_eq!(after_closing, in_the_first);
    assert_eq!([before, after_the_last], [Vec::<String>::new(), Vec::new()]);
}

/// Covers FINDFILES-072: the rows follow when a document is opened or closed.
#[test]
fn rows_when_documents_open_and_close_should_be_those_of_the_open_ones() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    filter(&windows, "open-documents");
    let before = windows.shown();

    // Act
    windows.shell.open(&files.path("Shop/App/Closed.cs"));
    windows.shell.open(&files.path("Shop/Library/Price.cs"));
    let while_open = windows.shown();
    windows.shell.run(CLOSE_DOCUMENT, &[]);

    // Assert
    assert_eq!((before, while_open), (Vec::new(), vec!["Closed.cs:1".to_owned(), "Price.cs:1".to_owned()]));
    assert_eq!(windows.shown(), ["Closed.cs:1"]);
}

/// Covers FINDFILES-039 and FINDFILES-072: a document is listed from its first unsaved change on, with the lines where its matches are now, until it is saved.
#[test]
fn rows_when_a_document_is_changed_and_saved_should_come_and_go() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    let cart = files.path("Shop/App/Cart.cs");
    windows.shell.open(&cart);
    filter(&windows, "changed-documents");
    let before = windows.shown();

    // Act
    windows.shell.edit(&cart, (0, 0), "new\n");
    windows.shell.settle();
    let while_changed = windows.shown();
    windows.shell.run("file.save", &[]);

    // Assert
    assert_eq!((before, while_changed), (Vec::new(), vec!["Cart.cs:2".to_owned(), "Cart.cs:3".to_owned()]));
    assert_eq!(windows.shown(), Vec::<String>::new());
    filter(&windows, "all-files");
    assert_eq!(windows.shown(), ["Cart.cs:2", "Cart.cs:3", "Closed.cs:1", "Price.cs:1"]);
}

/// Covers FINDFILES-035 and FINDFILES-072: F8 and Shift+F8 go only through the results that are shown, and begin again at their ends.
#[test]
fn next_result_when_results_are_hidden_should_skip_them() {
    // Arrange
    let (windows, _files) = searched_files().expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.run(SEARCH_RESULTS, &[("text", "nowhere")]);
    let nothing_shown = windows.shown();
    let outcome = windows.shell.run(NEXT_RESULT, &[]);
    windows.shell.run(SEARCH_RESULTS, &[("text", "Cart.cs")]);

    for (step, (keys, line)) in [("f8", 1), ("f8", 2), ("f8", 1), ("shift-f8", 2), ("shift-f8", 1)].into_iter().enumerate() {
        // Act
        press(&mut main, keys);

        // Assert
        assert_eq!(place(&windows), ("Cart.cs".to_owned(), json!(line)), "step {step}");
    }
    assert_eq!(nothing_shown, Vec::<String>::new());
    assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "there is nothing to go to: {outcome:?}");
}

/// Covers FINDFILES-034 and FINDFILES-072: Copy writes the selected results that are shown, and is disabled while none is.
#[test]
fn copy_when_a_selected_result_is_hidden_should_leave_it_out() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    let mut main = windows.main.clone();
    click(&mut main, windows.result_row(1));
    click_to_add(&mut main, windows.result_row(3));

    // Act
    windows.shell.run(SEARCH_RESULTS, &[("text", "Cart.cs")]);
    let outcome = windows.shell.run(COPY, &[]);
    windows.shell.run(SEARCH_RESULTS, &[("text", "Closed.cs")]);
    let is_enabled = windows.shell.is_enabled(COPY);

    // Assert
    let copied = windows.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert_eq!((outcome, copied), (CommandOutcome::Completed, format!("{}(2):Total = 1;", files.path("Shop/App/Cart.cs").display())));
    assert!(!is_enabled, "no selected result is shown");
}

/// Covers FINDFILES-032 and FINDFILES-072: the button is enabled while something is filtered, and empties the search box too. The grouping is no filter.
#[test]
fn clear_all_filters_when_clicked_should_show_everything_and_be_disabled() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let mut main = windows.main.clone();
    let at_first = windows.shell.is_enabled(CLEAR_ALL_FILTERS);

    for (name, text, count) in [("open-documents", "", 2), ("open-documents", "int ", 1)] {
        filter(&windows, name);
        windows.shell.run(SEARCH_RESULTS, &[("text", text)]);
        let filtered = (windows.shell.is_enabled(CLEAR_ALL_FILTERS), windows.shown().len());

        // Act
        click(&mut main, button(CLEAR_ALL_FILTERS));

        // Assert
        assert_eq!(filtered, (true, count), "{name}, {text:?}");
        assert_eq!((windows.results_window("filter"), windows.results_window("searchText")), (json!("all-files"), json!("")), "{name}, {text:?}");
        assert_eq!(windows.shown(), ALL_SHOWN, "{name}, {text:?}");
        assert_eq!((at_first, windows.shell.is_enabled(CLEAR_ALL_FILTERS)), (false, false), "{name}, {text:?}");
        assert_eq!(windows.results_window("grouping"), "none", "{name}, {text:?}");
    }
}

/// Covers FINDFILES-072: a text in the search box alone does not enable the button, though it hides results.
#[test]
fn clear_all_filters_when_only_the_search_box_has_a_text_should_be_disabled() {
    // Arrange
    let (windows, _files) = searched_files().expect("the shell can be set up");

    // Act
    windows.shell.run(SEARCH_RESULTS, &[("text", "Price.cs")]);

    // Assert
    assert_eq!((windows.shown(), windows.results_window("searchText")), (vec!["Price.cs:1".to_owned()], json!("Price.cs")));
    assert!(!windows.shell.is_enabled(CLEAR_ALL_FILTERS), "the command is enabled");
    assert_eq!(toolbar_control(&windows, CLEAR_ALL_FILTERS)["isEnabled"], false);
}

/// Covers FINDFILES-072: the next search begins without filters, and the grouping stays.
#[test]
fn find_all_when_the_results_were_filtered_should_begin_without_filters() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    filter(&windows, "current-document");
    windows.shell.run(SEARCH_RESULTS, &[("text", "int ")]);
    let before = windows.shown();

    // Act
    windows.shell.find("Total", &[]);

    // Assert
    assert_eq!((before, windows.shown()), (vec!["Cart.cs:1".to_owned()], ALL_SHOWN.map(str::to_owned).to_vec()));
    let fields = ["filter", "searchText", "grouping"].map(|field| windows.results_window(field));
    assert_eq!(fields, [json!("all-files"), json!(""), json!("none")]);
    assert!(!windows.shell.is_enabled(CLEAR_ALL_FILTERS));
}

/// Covers FINDFILES-072: Refresh is the same search again, so the filters stay.
#[test]
fn refresh_when_the_results_are_filtered_should_keep_the_filters() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    filter(&windows, "current-document");
    windows.shell.run(SEARCH_RESULTS, &[("text", "int ")]);

    // Act
    let outcome = windows.shell.run(REFRESH, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert_eq!((windows.results_window("filter"), windows.results_window("searchText")), (json!("current-document"), json!("int ")));
    assert_eq!((windows.shown(), windows.shell.results()["resultCount"].clone()), (vec!["Cart.cs:1".to_owned()], json!(4)));
}

/// Covers FINDFILES-078: a filter that does not exist, or none at all, is refused with the reason.
#[test]
fn filter_results_when_there_is_no_such_filter_should_refuse_and_change_nothing() {
    // Arrange
    let (windows, files) = searched_files().expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/Library/Price.cs"));
    filter(&windows, "current-document");

    for arguments in [&[("filter", "closed-documents")][..], &[("filter", "")], &[]] {
        // Act
        let outcome = windows.shell.run(FILTER_RESULTS, arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!((windows.results_window("filter"), windows.shown()), (json!("current-document"), vec!["Price.cs:1".to_owned()]), "{arguments:?}");
    }
}

/// Covers FINDFILES-031 and FINDFILES-072: while a search runs, what it still finds is filtered too, and the last line counts everything.
#[test]
fn rows_when_a_search_runs_on_should_be_filtered_as_they_come() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.start_finding("Total", &[]);
    windows.shell.run_until_something_is_found();

    // Act
    let outcome = windows.shell.start(SEARCH_RESULTS, &[("text", "File199")]);
    let status = value_at(&windows.shell.results(), "/search/status").clone();
    windows.shell.settle();

    // Assert
    assert_eq!((outcome, status), (CommandOutcome::Completed, json!("running")));
    assert_eq!(windows.shown(), ["File199.txt:1", "File199.txt:3"]);
    let groups: Vec<Value> = windows.rows().iter().filter(|row| row["kind"] == "group").map(|row| row["count"].clone()).collect();
    assert!(!groups.is_empty() && groups.iter().all(|count| *count == 2), "{groups:?}");
    assert_eq!(windows.results_window("summary"), "Matching lines: 400  Matching files: 200  Total files searched: 200");
}

/// Covers FINDFILES-041, FINDFILES-072 and AGENTS.md rule 46: as many results as are kept can be filtered, and only the rows in view are drawn.
#[test]
fn rows_when_there_are_very_many_results_should_be_those_that_fit_the_filter() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let lines: Vec<String> = (1..=100_000).map(|number| format!("Total {number}\n")).collect();
    files.write("Shop/App/Long.txt", lines.concat());
    files.add_project("App", &["Shop/App/Long.txt"]);
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    windows.shell.find("Total", &[]);

    // Act
    windows.shell.run(SEARCH_RESULTS, &[("text", "Total 99999")]);
    let only_one = windows.shown();
    windows.shell.run(SEARCH_RESULTS, &[("text", "l 9")]);

    // Assert
    assert_eq!(only_one, ["Long.txt:99999"]);
    let shown = windows.shown();
    let height = bounds_of(&mut windows.main, ROWS).size.height;
    assert!(shown.starts_with(&["Long.txt:9".to_owned(), "Long.txt:90".to_owned()]), "{shown:?}");
    assert!(px(19.0) * shown.len() < height + px(40.0), "{} rows in {height:?}", shown.len());
}

/// Covers FINDFILES-032 and the measurements: the box for the grouping is wider than that for the files, both are as high, and the box for searching is at the
/// right end.
#[test]
fn toolbar_when_drawn_should_have_the_boxes_in_their_places() {
    // Arrange
    let (mut windows, _files) = searched_files().expect("the shell can be set up");

    // Act
    let [files, copy, grouping, search] = [FILTER_RESULTS, COPY, GROUP_BY, SEARCH_RESULTS].map(|command| bounds_of(&mut windows.main, button(command)));

    // Assert
    assert!(files.right() <= copy.left() && copy.right() <= grouping.left() && grouping.right() <= search.left(), "{files:?}, {grouping:?}, {search:?}");
    assert!(files.size.width < grouping.size.width, "{files:?}, {grouping:?}");
    assert!((files.size.height - grouping.size.height).abs() < px(0.6), "{files:?}, {grouping:?}");
    assert!(bounds_of(&mut windows.main, ROWS).right() - search.right() < px(40.0), "{search:?}");
}
