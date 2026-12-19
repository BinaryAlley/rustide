//! Integration tests for the box File types in the window "Find and Replace" and for what the results say of it (FINDFILES-003, FINDFILES-019, FINDFILES-070).

use gpui::{VisualTestContext, px};
use rustide_find_in_files::FIND_WINDOW;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    file_types::{CPP_FILE_TYPES, DEFAULT_FILE_TYPES, WEB_FILE_TYPES},
    find_shell::{FIND_NEXT, found_files, shop},
    window_shell::{
        FILE_TYPES_BOX, FILE_TYPES_LIST_BUTTON, LOOK_IN_BOX, MODIFY, TEXT_BOX, TEXT_LIST_BUTTON, WindowShell, bounds_of, button, check_box, click, list_row,
        press, type_text,
    },
};

/// Returns the shell after searches for `Total` with each of `file_types`, the window "Find and Replace", which floats, and the solution's files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened_after(file_types: &[&str]) -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    for types in file_types {
        windows.shell.find("Total", &[("fileTypes", types)]);
    }
    let find_window = windows.open_find_window();
    Ok((windows, find_window, files))
}

/// Covers FINDFILES-003, FINDFILES-004 and FINDFILES-006: what is typed there is searched with, and Enter starts it as in the search text.
#[test]
fn enter_when_pressed_in_file_types_should_find_all_with_the_types() {
    // Arrange
    let (windows, mut find_window, _files) = opened_after(&["*.none"]).expect("the shell can be set up");
    click(&mut find_window, TEXT_BOX);
    press(&mut find_window, "ctrl-a");
    type_text(&mut find_window, "Total");
    click(&mut find_window, FILE_TYPES_BOX);
    press(&mut find_window, "ctrl-a");
    type_text(&mut find_window, "*.md");
    let shown = windows.find_window("fileTypes");

    // Act
    press(&mut find_window, "enter");
    windows.shell.settle();

    // Assert
    assert_eq!(shown, "*.md");
    assert_eq!(found_files(&windows.shell.results()), ["readme.md"]);
    assert!(!windows.is_open(FIND_WINDOW), "Find All closes the floating window");
}

/// Covers FINDFILES-019 and FINDFILES-070: the list has the typed texts and the three rows. A click puts one into the box and searches nothing.
#[test]
fn file_types_list_when_a_row_is_clicked_should_put_it_into_the_box() {
    for (row, expected) in [(0, "*.md"), (1, "*.cs"), (2, DEFAULT_FILE_TYPES), (3, WEB_FILE_TYPES), (4, CPP_FILE_TYPES)] {
        // Arrange
        let (windows, mut find_window, _files) = opened_after(&["*.cs", "*.md"]).expect("the shell can be set up");
        let results = windows.shell.results();
        click(&mut find_window, FILE_TYPES_LIST_BUTTON);
        let open_list = windows.find_window("openList");
        let has_more = find_window.debug_bounds(list_row(5)).is_some();

        // Act
        click(&mut find_window, list_row(row));

        // Assert
        assert_eq!((open_list, has_more), (json!("fileTypes"), false));
        assert_eq!((windows.find_window("fileTypes"), windows.find_window("openList")), (json!(expected), Value::Null), "row {row}");
        assert_eq!(windows.shell.results(), results, "row {row}");
    }
}

/// Covers FINDFILES-006: Esc closes this list before the window too.
#[test]
fn escape_when_the_list_of_file_types_is_open_should_close_it_before_the_window() {
    // Arrange
    let (windows, mut find_window, _files) = opened_after(&[]).expect("the shell can be set up");
    click(&mut find_window, FILE_TYPES_LIST_BUTTON);

    // Act
    press(&mut find_window, "escape");

    // Assert
    assert_eq!((windows.find_window("openList"), windows.is_open(FIND_WINDOW)), (Value::Null, true));
    press(&mut find_window, "escape");
    assert!(!windows.is_open(FIND_WINDOW));
}

/// Covers FINDFILES-003 and the measurements: the box stands below the check boxes of Look in, begins where Look in does and ends where the search text does.
#[test]
fn file_types_box_when_drawn_should_stand_between_look_in_and_the_buttons() {
    // Arrange
    let (windows, mut find_window, _files) = opened_after(&[]).expect("the shell can be set up");

    // Act
    let [text, look_in, miscellaneous, file_types, find_next] =
        [TEXT_BOX, LOOK_IN_BOX, check_box("includeMiscellaneousFiles"), FILE_TYPES_BOX, button(FIND_NEXT)].map(|part| bounds_of(&mut find_window, part));
    let arrow = bounds_of(&mut find_window, FILE_TYPES_LIST_BUTTON);

    // Assert
    assert!(
        (file_types.left() - look_in.left()).abs() < px(1.0) && (file_types.right() - text.right()).abs() < px(1.0),
        "{file_types:?}, {look_in:?}, {text:?}"
    );
    assert!((file_types.size.height - text.size.height).abs() < px(1.0), "{file_types:?}, {text:?}");
    assert!(miscellaneous.bottom() <= file_types.top() && file_types.bottom() <= find_next.top(), "{miscellaneous:?}, {file_types:?}, {find_next:?}");
    assert!(file_types.contains(&arrow.center()) && arrow.center().x > file_types.center().x, "{arrow:?} in {file_types:?}");
    assert_eq!(windows.find_window("fileTypes"), DEFAULT_FILE_TYPES);
}

/// Covers FINDFILES-031 and FINDFILES-070: the line that repeats the search names the types at its end, unless they are the default.
#[test]
fn description_when_file_types_were_chosen_should_end_with_them() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");

    for (file_types, match_case, expected) in [
        ("*.cs;*.md", "false", "Find all \"Total\", Entire solution, *.cs;*.md"),
        ("*.cs", "true", "Find all \"Total\", Match case, Entire solution, *.cs"),
        (DEFAULT_FILE_TYPES, "false", "Find all \"Total\", Entire solution"),
    ] {
        // Act
        windows.shell.find("Total", &[("fileTypes", file_types), ("matchCase", match_case)]);

        // Assert
        assert_eq!(windows.results_window("description"), expected);
    }
}

/// Covers FINDFILES-038 and FINDFILES-070: Modify Find brings back the types and the choice of the search of the results, whatever was chosen since.
#[test]
fn modify_find_when_the_search_had_file_types_should_bring_them_back() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.find("Total", &[("fileTypes", "*.cs"), ("includeMiscellaneousFiles", "false")]);
    windows.shell.run(FIND_NEXT, &[("fileTypes", "*.md"), ("includeMiscellaneousFiles", "true")]);

    // Act
    windows.shell.run(MODIFY, &[]);

    // Assert
    let is_checked = windows.control("includeMiscellaneousFiles")["isChecked"].clone();
    assert_eq!((windows.find_window("fileTypes"), is_checked), (json!("*.cs"), json!(false)));
}

/// Covers FINDFILES-003 and FINDFILES-019: a list begins at the left edge of its box and is at least as wide, also when its rows are longer than the box. It
/// stays inside the window, and its rows inside of it.
#[test]
fn list_when_its_rows_are_longer_than_its_box_should_begin_where_the_box_does_and_stay_inside_the_window() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    let folders = ["a-folder-with-a-rather-long-name", "another-folder-with-a-long-name", "and-a-third-folder-of-that-kind"].join("/");
    let file = format!("Shop/App/{folders}/Cart.cs");
    files.write(&file, "one Total here\n");
    files.add_project("App", &[&file]);
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.open(&files.path(&file));
    windows.shell.replace(&"many words ".repeat(40), &"other words ".repeat(40), &[]);
    windows.shell.run("edit.replace-in-files", &[]);
    let mut find_window = windows.floating_window().expect("the window opens");
    let mut faults = Vec::new();

    for (name, text_box, opener) in [
        ("text", TEXT_BOX, TEXT_LIST_BUTTON),
        ("newText", "find-window-new-text", "find-window-new-text-list-button"),
        ("lookIn", LOOK_IN_BOX, LOOK_IN_BOX),
        ("fileTypes", FILE_TYPES_BOX, FILE_TYPES_LIST_BUTTON),
    ] {
        // Act
        click(&mut find_window, opener);

        // Assert
        assert_eq!(windows.find_window("openList"), json!(name));
        let (around, list) = (bounds_of(&mut find_window, text_box), bounds_of(&mut find_window, "menu-0"));
        let window_size = find_window.update(|shown, _| shown.viewport_size());
        let rows: Vec<_> = (0..10).map_while(|index| find_window.debug_bounds(list_row(index))).collect();
        let checks = [
            ("does not begin where its box does", (list.left() - around.left()).abs() <= px(1.0)),
            ("ends before its box does", list.right() >= around.right() - px(1.0)),
            ("is not inside the window", list.right() <= window_size.width && list.bottom() <= window_size.height),
            ("has no rows", !rows.is_empty()),
            ("has rows that reach out of it at a side", rows.iter().all(|row| row.left() >= list.left() && row.right() <= list.right())),
            ("has rows that reach out of it above or below", rows.iter().all(|row| row.top() >= list.top() && row.bottom() <= list.bottom())),
        ];
        let failed = checks.into_iter().filter(|(_, is_right)| !is_right);
        faults.extend(failed.map(|(fault, _)| format!("the list of {name} {fault}: {list:?} at {around:?} in {window_size:?}")));
        press(&mut find_window, "escape");
    }
    assert!(faults.is_empty(), "{faults:#?}");
}
