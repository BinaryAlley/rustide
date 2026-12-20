//! Integration tests for Include miscellaneous files: open documents that belong to no project (FINDFILES-014, FINDFILES-071).

use serde_json::{Value, json};

use crate::{
    find_shell::{FindShell, found_files, shop, value_at},
    window_shell::{SET_CHOICE, WindowShell},
};

/// The files of the solution of [`shop`] that its projects and solution folders hold.
const SOLUTION_FILES: [&str; 6] = ["Cart.cs", "Item.cs", "Open.txt", "Price.cs", "Shared.cs", "readme.md"];

/// Covers FINDFILES-014 and FINDFILES-071: such documents are searched with Entire solution while the choice is on, each once, and closed ones never.
#[test]
fn find_all_when_miscellaneous_files_are_open_should_search_them_with_the_solution_only() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let without = found_files(&shell.find("Total", &[]));
    for name in ["Outside/Loose.txt", "Shop/App/Unlisted.txt", "Shop/App/Cart.cs"] {
        shell.open(&files.path(name));
    }
    let with_loose = ["Cart.cs", "Item.cs", "Loose.txt", "Open.txt", "Price.cs", "Shared.cs", "Unlisted.txt", "readme.md"];
    let cases: [(&str, &str, &[&str]); 4] = [
        ("entire-solution", "true", &with_loose),
        ("entire-solution", "false", &SOLUTION_FILES),
        ("current-project", "true", &["Cart.cs", "Item.cs", "Shared.cs"]),
        ("all-open-documents", "false", &["Cart.cs", "Loose.txt", "Unlisted.txt"]),
    ];

    for (look_in, includes, expected) in cases {
        // Act
        let results = shell.find("Total", &[("lookIn", look_in), ("includeMiscellaneousFiles", includes)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{look_in}, {includes}");
        assert_eq!(results["counts"]["searchedFiles"], expected.len(), "{look_in}, {includes}");
        assert_eq!(results["search"]["includeMiscellaneousFiles"], includes == "true", "{look_in}");
    }
    assert_eq!(without, SOLUTION_FILES);
}

/// Covers FINDFILES-011, FINDFILES-070 and FINDFILES-071: their text is that in the editor, and the file types hold for them too.
#[test]
fn find_all_when_a_miscellaneous_file_was_edited_should_find_its_unsaved_text_if_its_type_fits() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let path = files.path("Outside/Loose.txt");
    shell.open(&path);
    shell.edit(&path, (0, 0), "fresh ");

    for (file_types, expected) in [("*.txt", &["Loose.txt"][..]), ("*.cs", &[])] {
        // Act
        let results = shell.find("fresh", &[("fileTypes", file_types)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{file_types}");
    }
}

/// Covers FINDFILES-003 and FINDFILES-071: the check box is on at first, and there only while the whole solution is searched.
#[test]
fn check_box_when_another_place_is_chosen_should_not_be_there() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let places =
        [("entire-solution", true), ("current-project", false), ("current-directory", false), ("all-open-documents", false), ("current-document", false)];

    for (place, is_there) in places {
        // Act
        windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", place)]);

        // Assert
        let control = windows.control("includeMiscellaneousFiles");
        let expected = if is_there { [json!(true), json!(true)] } else { [Value::Null, Value::Null] };
        assert_eq!(["isEnabled", "isChecked"].map(|field| value_at(&control, &format!("/{field}")).clone()), expected, "{place}");
    }
}
