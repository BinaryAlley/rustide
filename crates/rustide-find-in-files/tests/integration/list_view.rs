//! Integration tests for List View, which shows the results as plain text (FINDFILES-036, FINDFILES-074, FINDFILES-078).
//!
//! What the tests had to settle: in List View the rows of the results in the state `find-in-files.results-window` have the whole line as `text`, beside their
//! `id` and whether they are selected, `isSelected`. The button in the toolbar says whether List View is on, `isChecked`. The first line is tested in
//! `list_view_text.rs`.

use std::{fs, path::Path};

use rustide_commands::CommandOutcome;
use rustide_user_interface::SettingsRegistry;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{NEXT_RESULT, value_at},
    results_window::{COPY, painted_matches, place, results_of, searched, selected, three_lines, toolbar_control},
    window_shell::{
        FILTER_RESULTS, GROUP_BY, KEEP_RESULTS, ROWS, SEARCH_RESULTS, WindowShell, bounds_of, button, choice_row, click, click_to_add, double_click, press,
    },
};

/// The command of the button, and the setting that keeps it (FINDFILES-078).
const LIST_VIEW: &str = "find-in-files.list-view";

/// Returns the shell with the solution of [`three_lines`], in which `Total` was searched for and List View is on, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn as_text() -> Result<(WindowShell, SolutionOnDisk), String> {
    let (windows, files) = searched()?;
    let outcome = windows.shell.run(LIST_VIEW, &[]);
    if outcome == CommandOutcome::Completed { Ok((windows, files)) } else { Err(format!("{LIST_VIEW}: {outcome:?}")) }
}

/// Returns the whole text of each result on the screen.
fn texts(windows: &WindowShell) -> Vec<String> {
    results_of(windows).iter().map(|row| value_at(row, "/text").as_str().unwrap_or_default().to_owned()).collect()
}

/// Returns the line that stands for the line `line` with the text `code` of the file at `path`.
fn line_of(path: &Path, line: u32, code: &str) -> String {
    format!("{}({line}):{code}", path.display())
}

/// Returns the lines that stand for the results of [`three_lines`].
fn expected_texts(files: &SolutionOnDisk) -> [String; 3] {
    let [cart, price] = ["Shop/App/Cart.cs", "Shop/Library/Price.cs"].map(|name| files.path(name));
    [line_of(&cart, 3, "int Total;"), line_of(&cart, 4, "Total = Total + 1;"), line_of(&price, 1, "Total")]
}

/// Returns whether List View is on, as its button says it.
fn is_on(windows: &WindowShell) -> Value {
    value_at(&toolbar_control(windows, LIST_VIEW), "/isChecked").clone()
}

/// Covers FINDFILES-036 and FINDFILES-074: a click on the button shows the lines that Copy writes, without any group, and a second one the list as it was. The
/// results, the line that repeats the search and the last line stay.
#[test]
fn list_view_when_clicked_should_show_the_lines_that_copy_writes() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let around = || (windows.shell.results(), windows.results_window("summary"), windows.results_window("description"));
    let (before, rows_before, at_first) = (around(), windows.rows(), is_on(&windows));

    // Act
    click(&mut main, button(LIST_VIEW));

    // Assert
    assert_eq!((at_first, is_on(&windows)), (json!(false), json!(true)));
    assert_eq!(texts(&windows), expected_texts(&files));
    assert!(windows.rows().iter().skip(1).all(|row| row["kind"] == "result" && row["id"].is_string()), "{:?}", windows.rows());
    assert_eq!(around(), before);
    for position in 0..3 {
        let row = windows.result_row(position);
        if position == 0 { click(&mut main, row) } else { click_to_add(&mut main, row) }
    }
    windows.shell.run(COPY, &[]);
    let copied = windows.shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
    assert_eq!(copied.lines().collect::<Vec<_>>(), texts(&windows));
    press(&mut main, "home");
    click(&mut main, button(LIST_VIEW));
    let without_selection = |rows: Vec<Value>| rows.into_iter().map(|row| [row["id"].clone(), row["kind"].clone(), row["code"].clone()]).collect::<Vec<_>>();
    assert_eq!((is_on(&windows), without_selection(windows.rows())), (json!(false), without_selection(rows_before)));
}

/// Covers FINDFILES-036: Group by is disabled then, its list does not open, and the grouping is there again afterwards.
#[test]
fn group_by_when_list_view_is_on_should_be_disabled() {
    // Arrange
    let (mut windows, _files) = as_text().expect("the shell can be set up");
    let is_enabled = |shown: &WindowShell| (shown.shell.is_enabled(GROUP_BY), value_at(&toolbar_control(shown, GROUP_BY), "/isEnabled").clone());

    // Act
    click(&mut windows.main, button(GROUP_BY));

    // Assert
    assert_eq!(is_enabled(&windows), (false, json!(false)));
    assert!(windows.main.debug_bounds(choice_row(0)).is_none(), "the list opens");
    windows.shell.run(LIST_VIEW, &[]);
    assert_eq!((is_enabled(&windows), windows.results_window("grouping")), ((true, json!(true)), json!("path-then-file")));
    assert!(windows.rows().iter().any(|row| row["kind"] == "group"));
}

/// Covers FINDFILES-033, FINDFILES-034 and FINDFILES-074: the rows work as in the list. A click and the arrow keys show the match and leave the focus, a double
/// click and Enter go into the document, and the matches have their fill.
#[test]
fn row_when_list_view_is_on_should_work_as_in_the_list() {
    // Arrange
    let (mut windows, _files) = as_text().expect("the shell can be set up");
    let mut main = windows.main.clone();

    // Act
    click(&mut main, windows.result_row(1));
    let after_click = (place(&windows), selected(&windows), windows.is_document_focused());
    press(&mut main, "down");
    let after_down = (place(&windows), selected(&windows), windows.is_document_focused());
    press(&mut main, "enter");
    let after_enter = windows.is_document_focused();
    double_click(&mut main, windows.result_row(0));
    let after_double_click = (place(&windows), windows.is_document_focused());

    // Assert
    assert_eq!(after_click, (("Cart.cs".to_owned(), json!(4)), vec![1], false));
    assert_eq!(after_down, (("Price.cs".to_owned(), json!(1)), vec![2], false));
    assert_eq!((after_enter, after_double_click), (true, (("Cart.cs".to_owned(), json!(3)), true)));
    let fills = [0, 1, 2].map(|position| painted_matches(&mut main, windows.result_row(position)));
    assert_eq!(fills, [1, 2, 1]);
}

/// Covers FINDFILES-035 and FINDFILES-074: what was selected stays selected when List View is switched on and off, and F8 goes on from there.
#[test]
fn list_view_when_a_result_is_selected_should_keep_it_selected() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    click(&mut main, windows.result_row(1));

    // Act
    windows.shell.run(LIST_VIEW, &[]);
    let in_list_view = (is_on(&windows), results_of(&windows).len(), selected(&windows));
    windows.shell.run(NEXT_RESULT, &[]);
    let after_next = (place(&windows), selected(&windows));
    windows.shell.run(LIST_VIEW, &[]);

    // Assert
    assert_eq!((windows.rows().len() > 3, in_list_view), (true, (json!(true), 3, vec![1])));
    assert_eq!(after_next, (("Price.cs".to_owned(), json!(1)), vec![2]));
    assert_eq!(selected(&windows), [2]);
}

/// Covers FINDFILES-072 and FINDFILES-074: the filter and the search box of the results count in List View too, and stay when it is switched.
#[test]
fn filters_when_list_view_is_on_should_hide_the_other_lines() {
    // Arrange
    let (windows, files) = as_text().expect("the shell can be set up");
    let [first, second, third] = expected_texts(&files);
    windows.shell.open(&files.path("Shop/Library/Price.cs"));

    // Act
    windows.shell.run(SEARCH_RESULTS, &[("text", "int ")]);
    let found = texts(&windows);
    windows.shell.run(SEARCH_RESULTS, &[("text", "")]);
    windows.shell.run(FILTER_RESULTS, &[("filter", "current-document")]);
    let filtered = texts(&windows);
    windows.shell.run(LIST_VIEW, &[]);
    let in_the_list = windows.shown();
    windows.shell.run(LIST_VIEW, &[]);
    windows.shell.run("find-in-files.clear-all-filters", &[]);

    // Assert
    assert_eq!((found, filtered), (vec![first.clone()], vec![third.clone()]));
    assert_eq!(in_the_list, ["Price.cs:1"]);
    assert_eq!(texts(&windows), [first, second, third]);
}

/// Covers FINDFILES-039 and FINDFILES-074: after an edit the lines say where the matches are now.
#[test]
fn rows_when_a_document_is_edited_should_have_the_lines_of_their_matches_now() {
    // Arrange
    let (windows, files) = as_text().expect("the shell can be set up");
    let cart = files.path("Shop/App/Cart.cs");
    windows.shell.open(&cart);

    // Act
    windows.shell.edit(&cart, (0, 0), "new\nnew\n");
    windows.shell.settle();

    // Assert
    let [.., price] = expected_texts(&files);
    assert_eq!(texts(&windows), [line_of(&cart, 5, "int Total;"), line_of(&cart, 6, "Total = Total + 1;"), price]);
}

/// Covers FINDFILES-073 and FINDFILES-074: the next search is shown as text too, also in another window.
#[test]
fn find_all_when_list_view_is_on_should_show_the_new_results_as_text() {
    // Arrange
    let (windows, files) = as_text().expect("the shell can be set up");
    let expected = [line_of(&files.path("Shop/App/Cart.cs"), 1, "class Cart")];

    // Act
    windows.shell.find("class", &[]);
    let in_the_same_window = texts(&windows);
    windows.shell.run(KEEP_RESULTS, &[]);
    windows.shell.find("class", &[]);

    // Assert
    assert_eq!((in_the_same_window.as_slice(), texts(&windows).as_slice()), (&expected[..], &expected[..]));
}

/// Covers FINDFILES-074, FINDFILES-078 and ADR 0004: it is off at first, and kept over a restart in a setting with a description, which the list follows.
#[test]
fn list_view_when_rustide_is_started_again_should_be_as_it_was() {
    // Arrange
    let files = three_lines();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let windows = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    let at_first = is_on(&windows);
    windows.shell.run(LIST_VIEW, &[]);
    drop(windows);

    // Act
    let restarted = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    restarted.shell.find("Total", &[]);

    // Assert
    assert_eq!((at_first, is_on(&restarted)), (json!(false), json!(true)));
    assert_eq!(texts(&restarted), expected_texts(&files));
    let registered = restarted.shell.context.read(SettingsRegistry::settings);
    assert!(registered.iter().any(|(name, description)| *name == LIST_VIEW && !description.trim().is_empty()));
    restarted.shell.choose_setting(LIST_VIEW, json!(false));
    assert!(is_on(&restarted) == json!(false) && restarted.rows().iter().any(|row| row["kind"] == "group"), "the list does not follow the setting");
}

/// Covers FINDFILES-041, FINDFILES-074 and AGENTS.md rule 46: of very many results only the lines in view are made, and the last one can be gone to.
#[test]
fn rows_when_there_are_very_many_results_should_be_those_in_view() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "");
    files.add_project("App", &["Shop/App/Cart.cs"]);
    let cart = files.path("Shop/App/Cart.cs");
    let code: Vec<String> = (1..=50_000).map(|number| format!("Total {number}\n")).collect();
    fs::write(&cart, code.concat()).expect("the file can be written");
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    let mut main = windows.main.clone();

    // Act
    windows.shell.run(LIST_VIEW, &[]);
    let at_the_top = texts(&windows);
    let row_height = bounds_of(&mut main, windows.result_row(0)).size.height;
    click(&mut main, windows.result_row(0));
    press(&mut main, "end");

    // Assert
    assert_eq!(at_the_top.first(), Some(&line_of(&cart, 1, "Total 1")));
    assert_eq!(texts(&windows).last(), Some(&line_of(&cart, 50_000, "Total 50000")));
    let height = bounds_of(&mut main, ROWS).size.height;
    for count in [at_the_top.len(), texts(&windows).len()] {
        assert!(count > 1 && row_height * count < height + row_height * 2.0, "{count} rows in {height:?}");
    }
}
