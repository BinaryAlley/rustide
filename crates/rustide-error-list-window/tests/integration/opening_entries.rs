//! Integration tests for opening the code of an entry from the Error List's window, the navigation history it leaves, and the tooltips (ERRORLIST-026,
//! ERRORLIST-028, BUILDBASE-005).

use std::path::PathBuf;

use gpui::{Pixels, Size, VisualTestContext, px};
use rustide_commands::CommandOutcome;
use rustide_workspace::{EntryPlace, ErrorListEntry, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::error_list_shell::{ErrorListShell, ORDERS, bounds_of, cell_selector, click, double_click, homeless, located, press, rest_on};

/// Returns an entry that says `broken`, at the column 23 of the line 12 of [`ORDERS`], and names a range.
fn broken() -> ErrorListEntry {
    let start = SourcePosition { line: 12, column: Some(23) };
    let end = SourcePosition { line: 14, column: Some(2) };
    ErrorListEntry {
        place: Some(EntryPlace { path: PathBuf::from(ORDERS), start: Some(start), end: Some(end) }),
        ..located(Severity::Error, "Shop", ORDERS, 12, "broken")
    }
}

/// Rests the pointer on the cell in the column `column` of the row `index`, and returns the size of the tooltip that shows, if one does.
fn tooltip_size(window: &mut VisualTestContext, index: usize, column: &str) -> Option<Size<Pixels>> {
    rest_on(window, cell_selector(index, column));
    window.debug_bounds("tooltip").map(|bounds| bounds.size)
}

/// Covers ERRORLIST-026: a double-click and Enter open the file with the caret at the start of the code, and the editor gets the focus.
#[test]
fn open_when_double_clicked_or_enter_is_pressed_should_go_to_the_code() {
    for is_by_key in [true, false] {
        // Arrange
        let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, "homeless"), broken()]).expect("the shell can be set up");
        let mut window = shell.open_window();
        let row = shell.row_of("broken");
        click(&mut window, row);
        let after_click = shell.active_document();

        // Act
        if is_by_key {
            press(&mut window, "enter");
        } else {
            double_click(&mut window, row);
        }

        // Assert
        assert_eq!(after_click, None, "a single click opened the file");
        assert_eq!(shell.active_document(), Some((PathBuf::from(ORDERS), 11, 22)), "by key: {is_by_key}");
        assert!(shell.is_document_focused(&mut window), "by key: {is_by_key}");
        assert_eq!(shell.selected(), ["broken"], "by key: {is_by_key}");
    }
}

/// Covers ERRORLIST-026: an entry without a file stays selected, and the list keeps the focus.
#[test]
fn open_when_the_entry_has_no_file_should_leave_the_user_in_the_list() {
    for is_by_key in [true, false] {
        // Arrange
        let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, "homeless"), broken()]).expect("the shell can be set up");
        let mut window = shell.open_window();
        let row = shell.row_of("homeless");
        click(&mut window, row);

        // Act
        if is_by_key {
            press(&mut window, "enter");
        } else {
            double_click(&mut window, row);
        }
        let selected = shell.selected();
        press(&mut window, "down");

        // Assert
        assert_eq!((selected, shell.active_document()), (vec!["homeless".to_owned()], None), "by key: {is_by_key}");
        assert_eq!(shell.selected(), ["broken"], "by key: {is_by_key}, the keys do not reach the list any more");
    }
}

/// Covers ERRORLIST-026: with nothing selected, Enter has nothing to open.
#[test]
fn open_when_nothing_is_selected_should_do_nothing() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([broken()]).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    press(&mut window, "enter");
    let after_enter = (shell.selected(), shell.active_document());
    press(&mut window, "down");

    // Assert
    assert_eq!(after_enter, (Vec::new(), None));
    assert_eq!(shell.selected(), ["broken"], "the keys do not reach the list");
}

/// Covers BUILDBASE-005 and NAVHIST-024: opening a line records the window with what was selected in it, then the document at the line, and going back selects
/// the entry again.
#[test]
fn navigation_history_when_an_entry_is_opened_should_hold_the_window_and_then_the_document() {
    // Arrange
    let mut shell = ErrorListShell::with_entries([homeless(Severity::Error, "homeless"), broken()]).expect("the shell can be set up");
    let mut window = shell.open_window();
    double_click(&mut window, shell.row_of("broken"));
    let history = shell.state("shell.navigation-history");
    shell.select("homeless", "only");

    // Act
    let outcome = shell.run("view.navigate-backward", &[]);
    window.run_until_parked();

    // Assert
    let rows = history["rows"].as_array().cloned().unwrap_or_default();
    let places: Vec<[Value; 3]> = rows.iter().map(|row| [row["kind"].clone(), row["path"].clone(), row["line"].clone()]).collect();
    assert_eq!(places, [[json!("document"), json!(ORDERS), json!(12)], [json!("toolWindow"), Value::Null, Value::Null]], "history: {history}");
    assert_eq!((&rows[1]["toolWindow"], &rows[1]["text"]), (&json!("error-list"), &json!("Error List")));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.state("shell.docking")["active"], json!("error-list"));
    assert_eq!(shell.selected(), ["broken"]);
}

/// Covers BUILDBASE-005 and NAVHIST-024: activating the window records a place for it.
#[test]
fn navigation_history_when_the_window_is_activated_should_hold_it() {
    // Arrange
    let shell = ErrorListShell::with_entries([broken()]).expect("the shell can be set up");
    shell.open_document(ORDERS);

    // Act
    shell.run("view.error-list", &[]);

    // Assert
    let history = shell.state("shell.navigation-history");
    assert_eq!((&history["rows"][0]["toolWindow"], &history["rows"][0]["isCurrent"]), (&json!("error-list"), &json!(true)), "history: {history}");
    assert_eq!(history["rows"][1]["path"], json!(ORDERS), "history: {history}");
}

/// Covers ERRORLIST-028: only a description that is cut off has a tooltip, which wraps at 600 px.
#[test]
fn tooltip_when_a_description_is_cut_off_should_show_it_wrapped() {
    // Arrange
    let added = [
        homeless(Severity::Error, "short"),
        homeless(Severity::Warning, &"a long text ".repeat(40)),
        homeless(Severity::Message, &"longer still ".repeat(120)),
    ];
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let mut window = shell.open_window();
    let row_height = bounds_of(&mut window, cell_selector(0, "description")).size.height;

    // Act
    let [short, long, longer] = [0, 1, 2].map(|index| tooltip_size(&mut window, index, "description"));

    // Assert
    assert_eq!(short, None, "a description that fits has no tooltip");
    let long = long.expect("a description that is cut off has a tooltip");
    let longer = longer.expect("a description that is cut off has a tooltip");
    // The padding and the border come on top of the text.
    assert!(long.width <= px(640.0) && longer.width <= px(640.0), "long: {long:?}, longer: {longer:?}");
    assert!(long.width > px(400.0), "it wraps far too early: {long:?}");
    assert!(long.height > row_height * 1.5 && longer.height > long.height, "the text is not shown whole: long: {long:?}, longer: {longer:?}");
}

/// Covers ERRORLIST-028: a file name that is cut off shows the full path, one that fits nothing, and the other columns never.
#[test]
fn tooltip_when_a_file_name_is_cut_off_should_show_the_full_path() {
    // Arrange
    let name = format!("{}.cs", "Orders".repeat(10));
    let added = [
        located(Severity::Error, "Shop", "/shop/Short.cs", 1, "fits"),
        located(Severity::Warning, "Shop", &format!("/{name}"), 1, "near the root"),
        located(Severity::Message, "Shop", &format!("/folder/another folder/{name}"), 1, "in a folder"),
    ];
    let mut shell = ErrorListShell::with_entries(added).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    let [fits, near_root, in_folder] = [0, 1, 2].map(|index| tooltip_size(&mut window, index, "file"));
    let others = ["severity", "code", "project", "line"].map(|column| tooltip_size(&mut window, 1, column));

    // Assert
    assert_eq!(fits, None, "a name that fits has no tooltip");
    let [near_root, in_folder] = [near_root, in_folder].map(|size| size.expect("a name that is cut off has a tooltip"));
    assert!(in_folder.width > near_root.width, "the folder is missing: near the root: {near_root:?}, in a folder: {in_folder:?}");
    assert_eq!(others, [None; 4]);
}
