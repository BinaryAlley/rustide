//! Integration tests for the box that searches the results (FINDFILES-032, FINDFILES-072, FINDFILES-078).

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::FindShell,
    results_window::{place, searched, selected},
    window_shell::{FILTER_RESULTS, GROUP_BY, SEARCH_RESULTS, WindowShell, button, click, press, type_text},
};

/// Returns the shell after a search without groups in `App/Cart.cs`, whose lines 3 and 4 were found, and in `Library/Price.cs`, whose line 1 was, with the
/// focus in the box.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn with_the_box() -> Result<(WindowShell, SolutionOnDisk), String> {
    let (windows, files) = searched()?;
    windows.shell.run(GROUP_BY, &[("grouping", "none")]);
    click(&mut windows.main.clone(), button(SEARCH_RESULTS));
    Ok((windows, files))
}

/// Covers FINDFILES-072: what is typed narrows the list with each letter, also when it fits nothing, and the last line stays.
#[test]
fn box_when_typed_in_should_show_what_fits_with_every_letter() {
    // Arrange
    let (windows, _files) = with_the_box().expect("the shell can be set up");
    let mut main = windows.main.clone();
    let summary = windows.results_window("summary");
    let steps = [("t", "int t", 1), ("otal;", "int total;", 1), ("x", "int total;x", 0)];
    type_text(&mut main, "int ");

    for (typed, text, count) in steps {
        // Act
        type_text(&mut main, typed);
        windows.shell.settle();

        // Assert
        assert_eq!((windows.results_window("searchText"), windows.shown().len()), (json!(text), count), "{text}");
        assert_eq!(windows.results_window("summary"), summary, "{text}");
    }
}

/// Covers FINDFILES-072: the box looks in the code and in the path, folders included, without regard to capitals, and every sign stands for itself.
#[test]
fn search_results_when_run_should_look_in_the_code_and_the_path() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/App/Cart.cs", "int Total;\nTotal = Äpfel.*(1);\n");
    files.write("Shop/Library/Price.cs", "Total\n");
    files.add_project("App", &["Shop/App/Cart.cs", "Shop/Library/Price.cs"]);
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    let cart = files.path("Shop/App/Cart.cs").display().to_string();
    let library = files.path("Shop/Library").display().to_string().to_uppercase();
    let all = &["Cart.cs:1", "Cart.cs:2", "Price.cs:1"][..];
    let cases = [
        ("INT total", &["Cart.cs:1"][..]),
        ("äPFEL", &["Cart.cs:2"]),
        (".*(", &["Cart.cs:2"]),
        (".*", &["Cart.cs:2"]),
        ("price.CS", &["Price.cs:1"]),
        (library.as_str(), &["Price.cs:1"]),
        (cart.as_str(), &["Cart.cs:1", "Cart.cs:2"]),
        ("[a-z]", &[]),
        ("", all),
    ];

    for (text, expected) in cases {
        // Act
        let outcome = windows.shell.run(SEARCH_RESULTS, &[("text", text)]);

        // Assert
        assert_eq!((outcome, windows.results_window("searchText")), (CommandOutcome::Completed, json!(text)));
        assert_eq!(windows.shown(), expected, "{text:?}");
    }
}

/// Covers FINDFILES-072: a result is shown only if it fits the box and the filter of the files.
#[test]
fn search_results_when_files_are_filtered_too_should_show_what_fits_both() {
    // Arrange
    let (windows, files) = searched().expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    windows.shell.run(FILTER_RESULTS, &[("filter", "open-documents")]);

    for (text, expected) in [("Total", &["Cart.cs:3", "Cart.cs:4"][..]), ("int ", &["Cart.cs:3"]), ("Price.cs", &[])] {
        // Act
        windows.shell.run(SEARCH_RESULTS, &[("text", text)]);

        // Assert
        assert_eq!(windows.shown(), expected, "{text}");
        assert_eq!(windows.results_window("filter"), "open-documents", "{text}");
    }
}

/// Covers FINDFILES-072: Esc empties the box, which keeps the focus, and everything is shown again.
#[test]
fn box_when_escape_is_pressed_should_be_empty_and_keep_the_focus() {
    // Arrange
    let (windows, _files) = with_the_box().expect("the shell can be set up");
    let mut main = windows.main.clone();
    type_text(&mut main, "Price.cs");
    windows.shell.settle();
    let filtered = windows.shown();

    // Act
    press(&mut main, "escape");
    windows.shell.settle();
    let emptied = (windows.results_window("searchText"), windows.shown().len());
    type_text(&mut main, "int ");
    windows.shell.settle();

    // Assert
    assert_eq!((filtered, emptied), (vec!["Price.cs:1".to_owned()], (json!(""), 3)));
    assert_eq!((windows.results_window("searchText"), windows.shown()), (json!("int "), vec!["Cart.cs:3".to_owned()]));
}

/// Covers FINDFILES-072: a second Esc goes back to the list, where Down selects the first row and letters do not go into the box.
#[test]
fn box_when_escape_is_pressed_twice_should_give_the_focus_to_the_list() {
    // Arrange
    let (windows, _files) = with_the_box().expect("the shell can be set up");
    let mut main = windows.main.clone();
    type_text(&mut main, "Price.cs");

    // Act
    for keys in ["escape", "escape", "down"] {
        press(&mut main, keys);
    }
    type_text(&mut main, "x");
    windows.shell.settle();

    // Assert
    assert_eq!((windows.results_window("searchText"), windows.shown().len()), (json!(""), 3));
    assert_eq!(selected(&windows), [0]);
}

/// Covers FINDFILES-035 and FINDFILES-072: F8 works from the box too, where the letters of the text do nothing else.
#[test]
fn next_result_when_the_focus_is_in_the_box_should_go_to_the_first_one_shown() {
    // Arrange
    let (windows, _files) = with_the_box().expect("the shell can be set up");
    let mut main = windows.main.clone();
    type_text(&mut main, "total + 1");
    windows.shell.settle();
    let before = windows.shell.active_document();

    // Act
    press(&mut main, "f8");

    // Assert
    assert_eq!((before, place(&windows)), (Value::Null, ("Cart.cs".to_owned(), json!(4))));
    assert_eq!(windows.results_window("searchText"), "total + 1");
}

/// Covers FINDFILES-072: a box that was filled by a command, or emptied by the next search, shows that, so that typing goes on from there.
#[test]
fn box_when_its_text_was_set_elsewhere_should_go_on_from_it() {
    // Arrange
    let (windows, _files) = with_the_box().expect("the shell can be set up");
    let mut main = windows.main.clone();
    windows.shell.run(SEARCH_RESULTS, &[("text", "Price.")]);

    // Act
    press(&mut main, "end");
    type_text(&mut main, "cs");
    windows.shell.settle();
    let after_the_command = (windows.results_window("searchText"), windows.shown());
    windows.shell.find("Total", &[]);
    click(&mut main, button(SEARCH_RESULTS));
    type_text(&mut main, "int ");
    windows.shell.settle();

    // Assert
    assert_eq!(after_the_command, (json!("Price.cs"), vec!["Price.cs:1".to_owned()]));
    assert_eq!((windows.results_window("searchText"), windows.shown()), (json!("int "), vec!["Cart.cs:3".to_owned()]));
}

/// Covers FINDFILES-062 and FINDFILES-072: the state with all results keeps those that are hidden, which agents read.
#[test]
fn results_when_they_are_filtered_should_still_be_all_in_the_long_state() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let counted = |shell: &FindShell| shell.results()["resultCount"].clone();
    let before = counted(&windows.shell);

    // Act
    windows.shell.run(SEARCH_RESULTS, &[("text", "nowhere")]);

    // Assert
    assert_eq!((windows.rows(), counted(&windows.shell)), (Vec::new(), before));
}

/// Covers FINDFILES-034 and FINDFILES-072: in the box Ctrl+C copies its text, not the selected rows.
#[test]
fn box_when_copied_from_should_write_its_own_text() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");
    let mut main = windows.main.clone();
    click(&mut main, windows.result_row(0));
    click(&mut main, button(SEARCH_RESULTS));
    type_text(&mut main, "Total");
    windows.shell.settle();

    // Act
    press(&mut main, "ctrl-a ctrl-c");

    // Assert
    let copied = windows.shell.context.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied.as_deref(), Some("Total"));
}
