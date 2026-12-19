//! Integration tests for the window with the results of Find in Files (FINDFILES-021, FINDFILES-030 to FINDFILES-039, FINDFILES-041).

use gpui::{VisualTestContext, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_find_in_files::{FIND_RESULTS_WINDOW, FIND_WINDOW};
use rustide_platform::break_key_name;
use rustide_theme::Theme;
use rustide_user_interface::{CommandDispatcher, DOCK, to_color};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{NEXT_RESULT, PREVIOUS_RESULT, REFRESH, STOP, file_name, items, many_files, shop, value_at},
    stand_ins::StandInBuild,
    window_shell::{MODIFY, ROWS, TEXT_BOX, WindowShell, bounds_of, button, click, click_at_once, click_to_add, double_click, press, row_selector, selector},
};

/// Copies the selected rows (FINDFILES-032).
const COPY: &str = "find-in-files.copy";

/// The controls of later stages, which are there and do nothing yet.
const LATER: [&str; 6] = [
    "find-in-files.filter-results",
    "find-in-files.clear-all-filters",
    "find-in-files.group-by",
    "find-in-files.keep-results",
    "find-in-files.list-view",
    "find-in-files.search-results",
];

/// Returns a solution in which `Total` is in two lines of `App/Cart.cs`, twice in the second one, and in one line of `Library/Price.cs`.
fn three_lines() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "class Cart\n{\n    int Total;\n\tTotal = Total + 1;\n}\n");
    files.write("Shop/Library/Price.cs", "Total\n");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    files.add_project("Library", &["Shop/Library/Price.cs"]);
    files
}

/// Returns the shell with the solution of [`three_lines`], in which `Total` was searched for, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn searched() -> Result<(WindowShell, SolutionOnDisk), String> {
    let files = three_lines();
    let windows = WindowShell::new(Some(&files))?;
    windows.shell.find("Total", &[]);
    windows.main.run_until_parked();
    Ok((windows, files))
}

/// Returns the name of the file of the active document and the line of its caret.
fn place(windows: &WindowShell) -> (String, Value) {
    let document = windows.shell.active_document();
    (file_name(&document), value_at(&document, "/caret/line").clone())
}

/// Returns the rows of results on the screen, without those of groups.
fn results_of(windows: &WindowShell) -> Vec<Value> {
    windows.rows().into_iter().filter(|row| value_at(row, "/kind") == "result").collect()
}

/// Returns the positions of the selected results among the results on the screen.
fn selected(windows: &WindowShell) -> Vec<usize> {
    results_of(windows).iter().enumerate().filter(|(_, row)| value_at(row, "/isSelected") == true).map(|(position, _)| position).collect()
}

/// Returns the control of the results' toolbar that runs `command`, or null when there is none.
fn toolbar_control(windows: &WindowShell, command: &str) -> Value {
    let toolbar = windows.results_window("toolbar");
    toolbar.as_array().and_then(|all| all.iter().find(|control| value_at(control, "/command") == command)).cloned().unwrap_or_default()
}

/// Returns how many boxes with the fill of a match are painted in the row with the debug selector `row`.
fn painted_matches(window: &mut VisualTestContext, row: &'static str) -> usize {
    let bounds = bounds_of(window, row);
    let fill = to_color(Theme::dark().colors.search_match_fill);
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let bounds = bounds.scale(scale_factor);
    quads.iter().filter(|quad| quad.background.as_solid() == Some(fill) && bounds.contains(&quad.bounds.center())).count()
}

/// Covers FINDFILES-030: the results open below the documents with the text in the title, and the next search uses the same window.
#[test]
fn find_all_when_run_should_show_the_results_in_one_window_below_the_documents() {
    // Arrange
    let files = three_lines();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let was_open = windows.is_open(FIND_RESULTS_WINDOW);

    // Act
    windows.shell.find("Total", &[]);
    let first = windows.title_of(FIND_RESULTS_WINDOW);
    windows.shell.find("class", &[]);

    // Assert
    windows.main.run_until_parked();
    assert_eq!((was_open, windows.is_open(FIND_RESULTS_WINDOW)), (false, true));
    assert_eq!([first, windows.title_of(FIND_RESULTS_WINDOW)], ["Find \"Total\"", "Find \"class\""]);
    assert_eq!(windows.shell.context.windows().len(), 1, "the results do not float");
    let rows = bounds_of(&mut windows.main, ROWS);
    assert!(rows.top() > px(500.0), "the results are not at the bottom: {rows:?}");
}

/// Covers FINDFILES-032 and NOTDONE-006: every control in its order, with its name and its tooltip.
#[test]
fn toolbar_when_read_should_list_every_control_of_the_spec() {
    // Arrange
    let (mut windows, _files) = searched().expect("the shell can be set up");

    // Act
    let toolbar = windows.results_window("toolbar").as_array().cloned().unwrap_or_default();

    // Assert
    let listed: Vec<Value> = toolbar.iter().map(|control| json!([control["kind"], control["command"], control["text"], control["isImplemented"]])).collect();
    let separator = json!(["separator", null, null, null]);
    let expected = [
        json!(["dropDownBox", "find-in-files.filter-results", "All Files", false]),
        separator.clone(),
        json!(["button", COPY, null, true]),
        separator.clone(),
        json!(["button", PREVIOUS_RESULT, null, true]),
        json!(["button", NEXT_RESULT, null, true]),
        separator.clone(),
        json!(["button", "find-in-files.clear-all-filters", null, false]),
        separator.clone(),
        json!(["dropDownBox", "find-in-files.group-by", "Path then File", false]),
        separator.clone(),
        json!(["button", STOP, null, true]),
        json!(["button", REFRESH, null, true]),
        json!(["button", "find-in-files.keep-results", "Keep Results", false]),
        json!(["button", "find-in-files.list-view", "List View", false]),
        separator,
        json!(["button", MODIFY, "Modify Find", true]),
        json!(["searchBox", "find-in-files.search-results", "Search Find Results", false]),
    ];
    assert_eq!(listed, expected);
    for (command, name) in [(COPY, "Copy"), (PREVIOUS_RESULT, "Previous match"), (NEXT_RESULT, "Next match"), (STOP, "Stop"), (REFRESH, "Refresh")] {
        let tooltip = toolbar_control(&windows, command)["tooltip"].clone();
        assert!(tooltip.as_str().is_some_and(|text| text.starts_with(name)), "{command}: {tooltip}");
        assert!(windows.main.debug_bounds(button(command)).is_some(), "{command} is not drawn");
    }
}

/// Covers FINDFILES-032: the shortcuts in the table of the toolbar.
#[test]
fn commands_when_registered_should_have_the_shortcuts_of_the_spec() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");

    for (command, expected) in [(COPY, "Ctrl+C"), (PREVIOUS_RESULT, "Shift+F8"), (NEXT_RESULT, "F8"), (STOP, "Alt+F3, S")] {
        // Act
        let registered = windows.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(command)));

        // Assert
        assert_eq!(registered.and_then(|found| found.shortcut), Some(expected), "{command}");
    }
}

/// Covers AGENTS.md rule 30: the controls of later stages say that they do nothing yet.
#[test]
fn run_when_a_control_is_of_a_later_stage_should_say_that_it_is_not_implemented() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let before = windows.rows();

    for command in LATER {
        // Act
        let outcome = windows.shell.run(command, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{command}: {outcome:?}");
        assert_eq!(windows.rows(), before, "{command}");
    }
}

/// Covers FINDFILES-031: the line above the list repeats the search with the options that are on, and the last line has the numbers.
#[test]
fn window_when_a_search_has_ended_should_repeat_it_and_show_the_numbers() {
    let cases: [(&[(&str, &str)], &str); 4] = [
        (&[], "Find all \"Total\", Entire solution"),
        (&[("matchCase", "true")], "Find all \"Total\", Match case, Entire solution"),
        (
            &[("matchCase", "true"), ("matchWholeWord", "true"), ("useRegularExpressions", "true")],
            "Find all \"Total\", Match case, Match whole word, Use regular expressions, Entire solution",
        ),
        (&[("lookIn", "all-open-documents")], "Find all \"Total\", All open documents"),
    ];

    for (options, expected) in cases {
        // Arrange
        let files = three_lines();
        let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        for file in ["Shop/App/Cart.cs", "Shop/Library/Price.cs"] {
            windows.shell.open(&files.path(file));
        }

        // Act
        windows.shell.find("Total", options);

        // Assert
        assert_eq!(windows.results_window("description"), expected);
        assert_eq!(windows.results_window("summary"), "Matching lines: 3  Matching files: 2  Total files searched: 2", "{expected}");
    }
}

/// Covers FINDFILES-031: while a search runs, the last line says so and its numbers grow.
#[test]
fn last_line_when_a_search_runs_should_begin_with_searching_and_count_on() {
    // Arrange
    let files = many_files(200);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.start_finding("Total", &[]);

    // Act
    let first_count = windows.shell.run_until_something_is_found()["counts"]["matchingLines"].clone();
    let first = windows.results_window("summary");
    // The results come at most once a frame, so nothing but the time may be left to wait for.
    while windows.shell.results()["counts"]["matchingLines"] == first_count && (windows.shell.step() || windows.shell.waits_for_a_time()) {}
    let results = windows.shell.results();
    let second = windows.results_window("summary");

    // Assert
    assert_eq!(results["search"]["status"], "running", "{}", results["search"]);
    assert_ne!(results["counts"]["matchingLines"], first_count);
    for (line, count) in [(first, &first_count), (second, &results["counts"]["matchingLines"])] {
        assert!(line.as_str().is_some_and(|text| text.starts_with("Searching...") && text.contains(&format!("Matching lines: {count} "))), "{line}");
    }
    windows.shell.settle();
    assert_eq!(windows.results_window("summary"), "Matching lines: 400  Matching files: 200  Total files searched: 200");
}

/// Covers FINDFILES-031: a search without matches shows an empty list and zeros.
#[test]
fn window_when_nothing_was_found_should_show_no_rows_and_zeros() {
    // Arrange
    let (mut windows, _files) = searched().expect("the shell can be set up");

    // Act
    windows.shell.find("nowhere", &[]);

    // Assert
    windows.main.run_until_parked();
    assert_eq!(windows.rows(), Vec::<Value>::new());
    assert_eq!(windows.results_window("summary"), "Matching lines: 0  Matching files: 0  Total files searched: 2");
    assert!(windows.main.debug_bounds(row_selector(0)).is_none());
}

/// Covers FINDFILES-033: the folder that all matches share, the folders below it and the files are rows of their own with their numbers of matching lines.
#[test]
fn list_when_files_are_in_several_folders_should_group_them_by_path_and_file() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");

    // Act
    let rows = windows.rows();

    // Assert
    let listed: Vec<Value> = rows.iter().map(|row| json!([row["kind"], row["level"], row["count"], row["line"]])).collect();
    let expected = [
        json!(["group", 0, 3, null]),
        json!(["group", 1, 2, null]),
        json!(["group", 2, 2, null]),
        json!(["result", 3, null, "3"]),
        json!(["result", 3, null, "4"]),
        json!(["group", 1, 1, null]),
        json!(["group", 2, 1, null]),
        json!(["result", 3, null, "1"]),
    ];
    assert_eq!(listed, expected, "{rows:?}");
    for (index, name) in [(0, "Shop"), (1, "App"), (2, "Cart.cs"), (5, "Library"), (6, "Price.cs")] {
        assert!(rows[index]["text"].as_str().is_some_and(|text| text.contains(name)), "{name}: {}", rows[index]);
    }
}

/// Covers FINDFILES-033 and the measurements: a line with two matches is one row, without the spaces at its beginning, with both matches filled and with the
/// place of the first one.
#[test]
fn row_when_drawn_should_show_the_line_and_fill_its_matches() {
    // Arrange
    let (mut windows, _files) = searched().expect("the shell can be set up");
    let rows = results_of(&windows);

    // Act
    let [first, second] = [0, 1].map(|position| windows.result_row(position));

    // Assert
    let cells: Vec<Value> = rows.iter().map(|row| json!([row["code"], row["file"], row["line"], row["column"]])).collect();
    let expected = [json!(["int Total;", "Cart.cs", "3", "9"]), json!(["Total = Total + 1;", "Cart.cs", "4", "2"]), json!(["Total", "Price.cs", "1", "1"])];
    assert_eq!(cells, expected);
    assert_eq!([first, second].map(|row| painted_matches(&mut windows.main, row)), [1, 2]);
    let heights = [first, second].map(|row| bounds_of(&mut windows.main, row).size.height);
    assert!(heights.iter().all(|height| (*height - px(19.0)).abs() < px(0.6)), "{heights:?}");
    let columns = windows.results_window("columns");
    let headings: Vec<&Value> = columns.as_array().into_iter().flatten().map(|column| &column["heading"]).collect();
    assert_eq!(headings, ["Code", "File", "Line", "Col"], "{columns}");
}

/// Covers FINDFILES-034: a click and the arrow keys show the match and leave the focus in the list; a double click and Enter go into the document.
#[test]
fn row_when_chosen_should_show_the_match_and_move_the_focus_only_with_a_double_click_or_enter() {
    // Arrange
    let (mut windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();

    // Act
    click(&mut main, windows.result_row(1));
    let after_click = (place(&windows), selected(&windows), windows.is_document_focused());
    press(&mut main, "up");
    let after_up = (place(&windows), selected(&windows), windows.is_document_focused());
    press(&mut main, "enter");
    let after_enter = (place(&windows), windows.is_document_focused());
    double_click(&mut main, windows.result_row(2));
    let after_double_click = (place(&windows), windows.is_document_focused());

    // Assert
    assert_eq!(after_click, (("Cart.cs".to_owned(), json!(4)), vec![1], false));
    assert_eq!(after_up, (("Cart.cs".to_owned(), json!(3)), vec![0], false));
    assert_eq!(after_enter, (("Cart.cs".to_owned(), json!(3)), true));
    assert_eq!(after_double_click, (("Price.cs".to_owned(), json!(1)), true));
}

/// Covers FINDFILES-035: in a document, F8 goes to the next result and Shift+F8 to the previous one, and they begin again at the other end. Which list the keys
/// belong to when there are others is not settled here.
#[test]
fn next_result_when_its_shortcut_is_pressed_in_a_document_should_go_through_the_results_and_begin_again() {
    // Arrange
    let (mut windows, files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.open(&files.path("Shop/Library/Price.cs"));
    assert!(windows.is_document_focused(), "the document has the focus");
    let expected =
        [("f8", "Cart.cs", 3), ("f8", "Cart.cs", 4), ("f8", "Price.cs", 1), ("f8", "Cart.cs", 3), ("shift-f8", "Price.cs", 1), ("shift-f8", "Cart.cs", 4)];

    for (step, (keys, file, line)) in expected.into_iter().enumerate() {
        // Act
        press(&mut main, keys);

        // Assert
        assert_eq!(place(&windows), (file.to_owned(), json!(line)), "step {step}");
    }
}

/// Covers FINDFILES-021: Stop is enabled only during a search. Its button, Alt+F3, S and Ctrl+Break end the search, and the last line says so.
#[test]
fn stop_when_used_during_a_search_should_end_it_and_say_so_in_the_last_line() {
    let break_keys = selector(format!("ctrl-{}", break_key_name()));
    for keys in [None, Some("alt-f3 s"), Some(break_keys)] {
        // Arrange
        let files = many_files(100);
        let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        let mut main = windows.main.clone();
        windows.shell.open(&files.path("Shop/App/File000.txt"));
        windows.shell.find("Total", &[]);
        main.run_until_parked();
        let at_rest = toolbar_control(&windows, STOP)["isEnabled"].clone();
        windows.shell.start_finding("Total", &[]);
        windows.shell.run_until_something_is_found();
        let during = toolbar_control(&windows, STOP)["isEnabled"].clone();

        // Act
        match keys {
            Some(pressed) => main.simulate_keystrokes(pressed),
            None => click_at_once(&mut main, button(STOP)),
        }

        // Assert
        windows.shell.settle();
        assert_eq!((at_rest, during), (json!(false), json!(true)), "{keys:?}");
        assert_eq!(windows.shell.results()["search"]["status"], "stopped", "{keys:?}");
        let summary = windows.results_window("summary");
        assert!(summary.as_str().is_some_and(|line| line.starts_with("Matching lines: ") && line.contains("stopped")), "{keys:?}: {summary}");
    }
}

/// Covers FINDFILES-021: while a build runs too, Ctrl+Break is for the search only where the search is what the user works in.
#[test]
fn ctrl_break_when_a_build_runs_too_should_stop_what_the_user_works_in() {
    let break_keys = selector(format!("ctrl-{}", break_key_name()));
    for (focus, is_for_the_search) in [("the results", true), ("Find and Replace", true), ("the document", false)] {
        // Arrange
        let files = many_files(100);
        let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
        let mut main = windows.main.clone();
        windows.shell.open(&files.path("Shop/App/File000.txt"));
        if focus == "Find and Replace" {
            windows.open_find_window();
            windows.shell.run(DOCK.as_str(), &[("toolWindow", FIND_WINDOW.as_str())]);
            main.run_until_parked();
        }
        windows.shell.context.update(StandInBuild::start);
        windows.shell.start_finding("Total", &[]);
        windows.shell.run_until_something_is_found();
        // The search has taken the focus into the results, and the user may go elsewhere while it runs.
        match focus {
            "the results" => {}
            "Find and Replace" => click_at_once(&mut main, TEXT_BOX),
            _ => {
                let documents = windows.shell.documents.clone();
                let handle = main.update(|_, app| documents.read(app).active().map(|entry| entry.focus_handle().clone())).expect("a document is open");
                main.update(|window, app| window.focus(&handle, app));
            }
        }

        // Act
        main.simulate_keystrokes(break_keys);

        // Assert
        let is_build_running = windows.shell.context.read(StandInBuild::is_running);
        windows.shell.settle();
        let status = windows.shell.results()["search"]["status"].clone();
        let expected = if is_for_the_search { ("stopped", true) } else { ("finished", false) };
        assert_eq!((status.as_str().unwrap_or_default(), is_build_running), expected, "{focus}");
    }
}

/// Covers FINDFILES-038: Refresh searches again, and Modify Find opens the window with the text and the options of this search.
#[test]
fn modify_find_when_clicked_should_open_the_window_with_the_search_of_the_results() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[("matchCase", "true")]);
    let mut main = windows.main.clone();
    main.run_until_parked();
    let operation = windows.shell.results()["search"]["operation"].clone();

    // Act
    click(&mut main, button(REFRESH));
    windows.shell.settle();
    let refreshed = windows.shell.results();
    click(&mut main, button(MODIFY));

    // Assert
    assert_ne!(refreshed["search"]["operation"], operation);
    assert_eq!(refreshed["search"]["text"], "Total");
    assert!(windows.is_open(FIND_WINDOW));
    assert_eq!((windows.find_window("text"), windows.control("matchCase")["isChecked"].clone()), (json!("Total"), json!(true)));
}

/// Covers FINDFILES-032, FINDFILES-034 and FINDFILES-036: Ctrl+C in the list and the button copy one line for each selected row, in the order of the list.
#[test]
fn copy_when_rows_are_selected_should_put_a_line_for_each_on_the_clipboard() {
    for (is_by_key, positions) in [(true, vec![0]), (false, vec![0]), (true, vec![1, 0]), (false, vec![2, 0])] {
        // Arrange
        let (windows, _files) = searched().expect("the shell can be set up");
        let mut main = windows.main.clone();
        let found = windows.shell.results();
        let path = |position: usize| items(&found)[position]["path"].as_str().unwrap_or_default().to_owned();
        let lines = [format!("{}(3):int Total;", path(0)), format!("{}(4):Total = Total + 1;", path(1)), format!("{}(1):Total", path(2))];
        for (index, position) in positions.iter().enumerate() {
            let row = windows.result_row(*position);
            if index == 0 { click(&mut main, row) } else { click_to_add(&mut main, row) }
        }

        // Act
        if is_by_key {
            press(&mut main, "ctrl-c");
        } else {
            click(&mut main, button(COPY));
        }

        // Assert
        let copied = windows.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        let mut sorted = positions.clone();
        sorted.sort_unstable();
        let expected: Vec<&str> = sorted.iter().map(|position| lines[*position].as_str()).collect();
        assert_eq!(copied.lines().collect::<Vec<_>>(), expected, "by key: {is_by_key}, rows: {positions:?}");
    }
}

/// Covers FINDFILES-039: after an edit the rows show the lines where the matches are now.
#[test]
fn list_when_a_document_is_edited_should_show_the_lines_of_its_matches_now() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    let path = files.path("Shop/App/Cart.cs");
    windows.shell.open(&path);

    // Act
    windows.shell.edit(&path, (0, 0), "new\nnew\n");
    windows.shell.settle();

    // Assert
    let lines: Vec<Value> = results_of(&windows).iter().map(|row| row["line"].clone()).collect();
    assert_eq!(lines, ["5", "6", "1"]);
}

/// Covers the edge case of a closed solution: the list becomes empty.
#[test]
fn list_when_the_solution_is_closed_should_be_empty() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let before = windows.rows().len();

    // Act
    windows.shell.close_solution();

    // Assert
    windows.shell.settle();
    assert!(before > 0);
    assert_eq!(windows.rows(), Vec::<Value>::new());
}

/// Covers FINDFILES-041 and the edge case of thousands of matches: the last line says that some results are left out, and only the rows in view are drawn.
#[test]
fn window_when_more_is_found_than_is_kept_should_say_so_and_draw_only_the_rows_in_view() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Long.txt", "Total\n".repeat(100_001));
    files.add_project("App", &["Shop/App/Long.txt"]);
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");

    // Act
    windows.shell.find("Total", &[]);

    // Assert
    windows.main.run_until_parked();
    let summary = windows.results_window("summary");
    assert!(summary.as_str().is_some_and(|line| line.contains("100001") && line.contains("left out")), "{summary}");
    let (height, count) = (bounds_of(&mut windows.main, ROWS).size.height, windows.rows().len());
    assert!(count > 0 && px(19.0) * count < height + px(40.0), "{count} rows in {height:?}");
}
