//! Integration tests for what the box finds and how its rows are walked through (GOTOALL-006 to GOTOALL-015, GOTOALL-023).

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::json;

use crate::go_shell::{GO_TO_ALL, GO_TO_FILE, GO_TO_TEXT, GoShell, shop};

/// Returns `rows` as [`GoShell::rows`] does.
fn named(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter().map(|(kind, title)| ((*kind).to_owned(), (*title).to_owned())).collect()
}

/// Covers GOTOALL-009, GOTOALL-010 and GOTOALL-019: files come before lines of text, which are ordered by path and line.
#[test]
fn set_text_when_files_and_lines_match_should_list_the_files_first() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_ALL, &[("text", "x")]);

    // Act
    let outcome = shell.run("go-to-all.set-text", &[("text", "cart")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let expected = named(&[("file", "Cart.cs"), ("file", "CartView.cs"), ("line", "class Cart"), ("line", "class CartView { }")]);
    assert_eq!((shell.rows(), shell.selected()), (expected, Some(0)));
    let state = shell.go_to_all();
    assert_eq!((&state["isSearching"], &state["hasMore"], &state["rowCount"]), (&json!(false), &json!(false), &json!(4)));
    assert_eq!((&state["rows"][2]["line"], &state["rows"][2]["column"], &state["rows"][2]["marks"]), (&json!(1), &json!(7), &json!([[6, 10]])));
}

/// Covers GOTOALL-006: a filter takes the place of another one and keeps the text, and a prefix that is typed does the same.
#[test]
fn set_filter_when_the_box_has_a_text_should_keep_it_behind_the_new_prefix() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_FILE, &[("text", "cart")]);

    for (command, arguments, text, count) in [
        ("go-to-all.set-filter", ("filter", "text"), "x:cart", 2),
        ("go-to-all.set-filter", ("filter", "none"), "cart", 4),
        ("go-to-all.set-text", ("text", "f:cart"), "f:cart", 2),
        ("go-to-all.set-filter", ("filter", "types"), "t:cart", 0),
    ] {
        // Act
        shell.run(command, &[arguments]);

        // Assert
        let state = shell.go_to_all();
        assert_eq!((&state["text"], &state["rowCount"]), (&json!(text), &json!(count)), "{arguments:?}");
    }
}

/// Covers GOTOALL-010: a line with the text twice has two rows.
#[test]
fn set_text_when_a_line_has_the_text_twice_should_give_it_two_rows() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));
    shell.run(GO_TO_TEXT, &[("text", "total")]);

    // Act
    shell.run("go-to-all.set-scope", &[("scope", "current-document")]);

    // Assert
    let twice = "int half = Total + Total;";
    assert_eq!(shell.rows(), named(&[("line", "int Total;"), ("line", twice), ("line", twice)]));
}

/// Covers GOTOALL-023: an open document counts as it is, saved or not, and any other file as it is on disk.
#[test]
fn set_text_when_a_document_was_changed_should_find_what_it_says_now() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    let cart = files.path("Shop/App/Cart.cs");
    shell.open(&cart);
    shell.select(&cart, 0, 10);
    shell.run("editor.insert-text", &[("path", &cart.to_string_lossy()), ("text", "class Basket")]);
    files.write("Shop/Library/Price.cs", "class Basket { }\n");

    for (text, count) in [("class basket", 2), ("class price", 0)] {
        // Act
        shell.run(GO_TO_TEXT, &[("text", text)]);

        // Assert
        assert_eq!(shell.go_to_all()["rowCount"], count, "{text}: {:?}", shell.rows());
    }
}

/// Covers GOTOALL-023.
#[test]
fn set_text_when_files_are_binary_or_hidden_should_pass_them_over() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let hidden = files.add_hidden_folder("Shop/App");
    let in_hidden = format!("{hidden}/Hidden.txt");
    // A zero alone makes no file binary, as in Find in Files: it also has to be no text in its encoding (FINDFILES-012).
    for (name, contents) in [("Shop/App/Plain.txt", &b"needle\n"[..]), ("Shop/App/Binary.bin", b"\0\xFFneedle\0\n"), (&in_hidden, b"needle\n")] {
        files.write(name, contents);
    }
    files.add_project("App", &["Shop/App/Plain.txt", "Shop/App/Binary.bin", &in_hidden]);
    let shell = GoShell::new(&files).expect("the shell can be set up");

    // Act
    shell.run(GO_TO_TEXT, &[("text", "needle")]);

    // Assert
    let state = shell.go_to_all();
    assert_eq!(state["rowCount"], 1, "{state}");
    assert!(state["rows"][0]["path"].as_str().is_some_and(|path| path.ends_with("Plain.txt")), "{state}");
}

/// Covers GOTOALL-014 and GOTOALL-015: the selection stops at both ends.
#[test]
fn select_next_when_the_end_is_reached_should_stay_there() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_ALL, &[("text", "cart")]);

    for (command, arguments, selected) in [
        ("go-to-all.select-previous", &[][..], 0),
        ("go-to-all.select-next", &[], 1),
        ("go-to-all.select-next", &[("count", "2")], 3),
        ("go-to-all.select-next", &[("count", "50")], 3),
        ("go-to-all.select-row", &[("row", "2")], 2),
        ("go-to-all.select-previous", &[("count", "50")], 0),
    ] {
        // Act
        let outcome = shell.run(command, arguments);

        // Assert
        assert_eq!((outcome, shell.selected()), (CommandOutcome::Completed, Some(selected)), "{command} {arguments:?}");
    }
}

/// Covers GOTOALL-012: every change of the text selects the first row again.
#[test]
fn set_text_when_a_row_was_chosen_should_select_the_first_again() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_ALL, &[("text", "car")]);
    shell.run("go-to-all.select-row", &[("row", "2")]);

    // Act
    shell.run("go-to-all.set-text", &[("text", "cart")]);

    // Assert
    assert_eq!(shell.selected(), Some(0));
}

/// Covers GOTOALL-013: the preview shows the place, and nothing is opened for it.
#[test]
fn select_row_when_the_preview_is_on_should_show_the_place_without_opening_the_file() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_TEXT, &[("text", "half")]);

    // Act
    let preview = shell.go_to_all()["preview"].clone();

    // Assert
    assert!(preview["path"].as_str().is_some_and(|path| path.ends_with("Cart.cs")), "{preview}");
    assert_eq!((&preview["firstLine"], &preview["lines"][3]), (&json!(1), &json!("    int half = Total + Total;")));
    assert_eq!(shell.open_files(), Vec::<String>::new());
    shell.run("go-to-all.set-text", &[("text", "x:nothing has this")]);
    let state = shell.go_to_all();
    assert!(state["preview"].is_null() && state["showsPreview"] == true, "{state}");
}

/// Covers GOTOALL-022: without a language host files and lines are found, and the state says that there may be more.
#[test]
fn run_when_there_is_no_language_host_should_say_that_the_results_are_incomplete() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");

    // Act
    shell.run(GO_TO_ALL, &[("text", "price")]);

    // Assert
    let state = shell.go_to_all();
    assert_eq!((&state["isIncomplete"], &state["rowCount"]), (&json!(true), &json!(2)), "{state}");
}
