//! Integration tests for the choices that stand under Look in, which are only those that fit the place (FINDFILES-010, FINDFILES-071, FINDFILES-087), and for
//! Include subfolders. The parts of the current document are tested in `document_parts.rs`. What the tests had to settle: a control that does not fit the place
//! is not in `controls` of the state of the window, and not drawn.

use gpui::{Pixels, VisualTestContext, px};
use rustide_commands::CommandOutcome;
use rustide_user_interface::SettingsRegistry;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    document_parts::{PARTS, radio_button},
    find_shell::{FIND_ALL, FIND_NEXT, FindShell, REFRESH, RESULTS, SEARCH, file_name, found_files, refusal, shop, value_at},
    folders::{CHOOSE_FOLDERS, look_in},
    replace_shell::{BEFORE, on_disk},
    window_shell::{FILE_TYPES_BOX, LOOK_IN_BOX, MODIFY, SET_CHOICE, TEXT_BOX, WindowShell, bounds_of, button, check_box, click, press, type_text},
};

/// Include subfolders, as arguments, choices and states name it.
const INCLUDE_SUBFOLDERS: &str = "includeSubfolders";

/// The setting that keeps Include subfolders.
const INCLUDE_SUBFOLDERS_SETTING: &str = "find-in-files.include-subfolders";

/// Include external items, which waits for C++.
const EXTERNAL: &str = "includeExternalItems";

/// Include miscellaneous files.
const MISCELLANEOUS: &str = "includeMiscellaneousFiles";

/// The box File types.
const FILE_TYPES: &str = "fileTypes";

/// Opens the window on its second page (FINDFILES-001).
const SHOW_REPLACE: &str = "edit.replace-in-files";

/// Returns the shell with the solution of [`shop`] and `App/Cart.cs` open, the window "Find and Replace" with `Total` as the search text, and the files.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<(WindowShell, VisualTestContext, SolutionOnDisk), String> {
    let files = shop();
    let mut windows = WindowShell::new(Some(&files))?;
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let mut find_window = windows.open_find_window();
    press(&mut find_window, "ctrl-a");
    type_text(&mut find_window, "Total");
    Ok((windows, find_window, files))
}

/// Gives the choice `choice` the value `value`, and draws the window again.
fn choose(windows: &WindowShell, find_window: &mut VisualTestContext, choice: &str, value: &str) {
    let outcome = windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);
    assert_eq!(outcome, CommandOutcome::Completed, "{choice}: {value}");
    find_window.run_until_parked();
}

/// Returns each control that depends on the place, with its debug selector, from top to bottom.
fn dependent_controls() -> Vec<(&'static str, &'static str)> {
    let check_boxes = [EXTERNAL, MISCELLANEOUS, INCLUDE_SUBFOLDERS].map(|id| (id, check_box(id)));
    check_boxes.into_iter().chain(PARTS.map(|(part, _)| (part, radio_button(part)))).chain([(FILE_TYPES, FILE_TYPES_BOX)]).collect()
}

/// Returns the identifiers of the controls in the state that depend on the place, in their order.
fn listed(windows: &WindowShell) -> Vec<Value> {
    let known = dependent_controls();
    let controls = windows.find_window("controls").as_array().cloned().unwrap_or_default();
    controls.iter().map(|control| value_at(control, "/id").clone()).filter(|id| known.iter().any(|(dependent, _)| id == dependent)).collect()
}

/// Returns the identifiers of the controls that depend on the place and are drawn.
fn drawn(find_window: &mut VisualTestContext) -> Vec<&'static str> {
    dependent_controls().into_iter().filter(|(_, part)| find_window.debug_bounds(part).is_some()).map(|(id, _)| id).collect()
}

/// Covers FINDFILES-010 and FINDFILES-071: on both pages only the choices that fit the place are there, and they come back with it.
#[test]
fn look_in_when_a_place_is_chosen_should_show_only_the_choices_that_fit_it() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let folders = look_in(&files, &["Outside", "Shop/Library"]);
    let parts = PARTS.map(|(part, _)| part);
    let places = [
        ("entire-solution", &[EXTERNAL, MISCELLANEOUS, FILE_TYPES][..]),
        ("current-project", &[EXTERNAL, FILE_TYPES]),
        ("current-directory", &[INCLUDE_SUBFOLDERS, FILE_TYPES]),
        (&folders, &[INCLUDE_SUBFOLDERS, FILE_TYPES]),
        ("all-open-documents", &[FILE_TYPES]),
        ("current-document", &parts),
        ("entire-solution", &[EXTERNAL, MISCELLANEOUS, FILE_TYPES]),
    ];

    for page in ["find", "replace"] {
        if page == "replace" {
            windows.shell.run(SHOW_REPLACE, &[]);
        }
        for (place, expected) in places {
            // Act
            choose(&windows, &mut find_window, "lookIn", place);

            // Assert
            assert_eq!(listed(&windows), expected, "{place} on the page {page}");
            assert_eq!(drawn(&mut find_window), expected, "{place} on the page {page}");
        }
    }
}

/// Covers FINDFILES-010 and FINDFILES-076: the choices change at once when a folder of the dialog takes the place of Entire solution.
#[test]
fn choose_folders_when_a_folder_was_chosen_should_show_include_subfolders() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let before = listed(&windows);

    // Act
    click(&mut find_window, button(CHOOSE_FOLDERS));
    windows.shell.context.simulate_path_prompt_response(|_| Some(vec![files.path("Outside")]));
    windows.shell.settle();

    // Assert
    assert_eq!(before, [EXTERNAL, MISCELLANEOUS, FILE_TYPES]);
    assert_eq!(listed(&windows), [INCLUDE_SUBFOLDERS, FILE_TYPES]);
}

/// Covers FINDFILES-003, FINDFILES-010 and the measurements: Include subfolders is a check box that works and is on at first. It stands under the box Look in,
/// not left of it.
#[test]
fn include_subfolders_when_a_folder_is_chosen_should_be_a_check_box_that_is_on() {
    for uses_folders in [false, true] {
        // Arrange
        let (windows, mut find_window, files) = opened().expect("the shell can be set up");
        let place = if uses_folders { look_in(&files, &["Outside"]) } else { "current-directory".to_owned() };

        // Act
        choose(&windows, &mut find_window, "lookIn", &place);

        // Assert
        let control = windows.control(INCLUDE_SUBFOLDERS);
        let look = ["kind", "text", "isChecked", "isEnabled", "isImplemented"].map(|field| value_at(&control, &format!("/{field}")).clone());
        assert_eq!(look, [json!("checkBox"), json!("Include subfolders"), json!(true), json!(true), json!(true)], "{place}");
        let [row, around] = [check_box(INCLUDE_SUBFOLDERS), LOOK_IN_BOX].map(|part| bounds_of(&mut find_window, part));
        assert!(row.top() >= around.bottom() && row.left() >= around.left() - px(1.0), "{row:?} under {around:?}");
    }
}

/// Covers FINDFILES-010: what stands under the choices moves up when there are fewer of them, and down again when there are more. What stands above stays.
#[test]
fn look_in_when_the_place_has_fewer_choices_should_move_up_what_follows() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let folders = look_in(&files, &["Outside"]);
    let mut tops = |place: &str| -> [Pixels; 4] {
        choose(&windows, &mut find_window, "lookIn", place);
        [TEXT_BOX, LOOK_IN_BOX, FILE_TYPES_BOX, check_box("appendResults")].map(|part| bounds_of(&mut find_window, part).top())
    };

    // Act
    let places = ["entire-solution", "current-project", "current-directory", &folders, "all-open-documents", "entire-solution"];
    let [two, one, directory, named, none, two_again] = places.map(&mut tops);

    // Assert
    assert_eq!((directory, named, two_again), (one, one, two));
    for above in 0..2 {
        assert!(none[above] == one[above] && one[above] == two[above], "{none:?}, {one:?}, {two:?}");
    }
    for below in 2..4 {
        assert!(none[below] < one[below] && one[below] < two[below], "{none:?}, {one:?}, {two:?}");
    }
}

/// Covers FINDFILES-010 and FINDFILES-061: a click takes the files of the folders below out of the search, and a second one brings them back.
#[test]
fn include_subfolders_when_clicked_should_decide_whether_the_folders_below_are_searched() {
    // Arrange
    let (mut windows, mut find_window, _files) = opened().expect("the shell can be set up");
    choose(&windows, &mut find_window, "lookIn", "current-directory");

    for (is_checked, expected) in [(false, &["Cart.cs", "Unlisted.txt"][..]), (true, &["Cart.cs", "Item.cs", "Unlisted.txt"])] {
        // Act
        click(&mut find_window, check_box(INCLUDE_SUBFOLDERS));
        let shown = (windows.control(INCLUDE_SUBFOLDERS)["isChecked"].clone(), windows.shell.state(SEARCH)[INCLUDE_SUBFOLDERS].clone());
        click(&mut find_window, button(FIND_ALL));
        windows.shell.settle();

        // Assert
        let results = windows.shell.results();
        assert_eq!(shown, (json!(is_checked), json!(is_checked)));
        assert_eq!(found_files(&results), expected, "{is_checked}");
        assert_eq!(results["search"][INCLUDE_SUBFOLDERS], is_checked);
        find_window = windows.open_find_window();
    }
}

/// Covers FINDFILES-010 and FINDFILES-076: without the subfolders only the files that lie right in the named folders are searched, also when one of them lies
/// in another. The other places have no such choice and are searched as always.
#[test]
fn find_all_when_subfolders_are_left_out_should_search_the_files_right_in_the_folders() {
    // Arrange
    let files = shop();
    files.write("Outside/Deep/Below.txt", "one Total here\n");
    files.write("Outside/Deep/Deeper/Lowest.txt", "one Total here\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    shell.open(&files.path("Shop/App/Cart.cs"));
    let folders = |names: &[&str]| look_in(&files, names);
    let (solution, project) = (&["Cart.cs", "Item.cs", "Open.txt", "Price.cs", "Shared.cs", "readme.md"][..], &["Cart.cs", "Item.cs", "Shared.cs"][..]);
    let outside = &["Below.txt", "Loose.txt", "Lowest.txt", "Shared.cs"][..];
    let cases = [
        ("current-directory".to_owned(), &["Cart.cs", "Unlisted.txt"][..], &["Cart.cs", "Item.cs", "Unlisted.txt"][..]),
        (folders(&["Outside"]), &["Loose.txt", "Shared.cs"], outside),
        (folders(&["Outside", "Outside/Deep"]), &["Below.txt", "Loose.txt", "Shared.cs"], outside),
        (folders(&["Shop/App/Models", "Shop/App"]), &["Cart.cs", "Item.cs", "Unlisted.txt"], &["Cart.cs", "Item.cs", "Unlisted.txt"]),
        ("entire-solution".to_owned(), solution, solution),
        ("current-project".to_owned(), project, project),
    ];

    for (place, without, with) in cases {
        // Act
        let [alone, all] = ["false", "true"].map(|includes| shell.find("Total", &[("lookIn", &place), (INCLUDE_SUBFOLDERS, includes)]));

        // Assert
        assert_eq!(found_files(&alone), without, "{place}: {}", alone["counts"]);
        assert_eq!(found_files(&all), with, "{place}: {}", all["counts"]);
        assert_eq!(alone["counts"]["unreadFiles"], 0, "{place}");
    }
}

/// Covers FINDFILES-010, FINDFILES-023 and FINDFILES-051: the steps from match to match and the replacing leave the folders below out too.
#[test]
fn find_next_and_replace_all_when_subfolders_are_left_out_should_stay_in_the_folder() {
    // Arrange
    let files = shop();
    files.write("Outside/Deep/Below.txt", BEFORE);
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let outside = look_in(&files, &["Outside"]);
    let options = [("lookIn", outside.as_str()), (INCLUDE_SUBFOLDERS, "false")];

    // Act
    let visited = [(); 3].map(|()| {
        shell.run(FIND_NEXT, &[&[("text", "Total")][..], &options].concat());
        file_name(value_at(&shell.state(SEARCH), "/step"))
    });
    let results = shell.replace("Total", "Sum", &options);

    // Assert
    assert_eq!(visited, ["Loose.txt", "Shared.cs", "Loose.txt"]);
    assert_eq!(value_at(&results, "/counts/replacements"), 2, "{results}");
    assert_eq!(on_disk(&files.path("Outside/Deep/Below.txt")), BEFORE);
}

/// Covers FINDFILES-038 and FINDFILES-041: Refresh searches as before, whatever was chosen since, and Modify Find brings the choice back.
#[test]
fn refresh_when_include_subfolders_was_changed_since_should_search_as_before() {
    // Arrange
    let (windows, mut find_window, files) = opened().expect("the shell can be set up");
    let folders = look_in(&files, &["Shop/App"]);
    windows.shell.find("Total", &[("lookIn", &folders), (INCLUDE_SUBFOLDERS, "false")]);
    choose(&windows, &mut find_window, INCLUDE_SUBFOLDERS, "true");

    // Act
    windows.shell.run(REFRESH, &[]);
    let (refreshed, chosen) = (found_files(&windows.shell.results()), windows.shell.state(SEARCH)[INCLUDE_SUBFOLDERS].clone());
    windows.shell.run(MODIFY, &[]);

    // Assert
    assert_eq!(refreshed, ["Cart.cs", "Unlisted.txt"]);
    assert_eq!((chosen, windows.control(INCLUDE_SUBFOLDERS)["isChecked"].clone()), (json!(true), json!(false)));
}

/// Covers FINDFILES-007, FINDFILES-087 and ADR 0004: the choice stays while another place has no such check box, and over a restart, in a setting with a
/// description.
#[test]
fn include_subfolders_when_it_was_switched_off_should_stay_off() {
    // Arrange
    let files = shop();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let windows = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let steps = [(INCLUDE_SUBFOLDERS, "false"), ("lookIn", "entire-solution"), ("lookIn", "current-directory")];

    // Act
    let seen = steps.map(|(choice, value)| {
        let outcome = windows.shell.run(SET_CHOICE, &[("choice", choice), ("value", value)]);
        (outcome, windows.shell.state(SEARCH)[INCLUDE_SUBFOLDERS].clone())
    });
    let is_checked = windows.control(INCLUDE_SUBFOLDERS)["isChecked"].clone();
    let registered = windows.shell.context.read(SettingsRegistry::settings);
    drop(windows);
    let restarted = FindShell::with_settings(Some(folder.path()), 1).expect("the shell can be set up");

    // Assert
    assert_eq!((seen, is_checked), ([(); 3].map(|()| (CommandOutcome::Completed, json!(false))), json!(false)));
    assert_eq!(restarted.state(SEARCH)[INCLUDE_SUBFOLDERS], false);
    let description = registered.iter().find(|(name, _)| *name == INCLUDE_SUBFOLDERS_SETTING).map(|(_, description)| *description);
    assert!(description.is_some_and(|text| !text.trim().is_empty()), "{registered:?}");
}

/// Covers FINDFILES-061 and FINDFILES-087: a value that is neither `true` nor `false` is refused by the search and by the choice, and nothing changes.
#[test]
fn find_all_when_include_subfolders_makes_no_sense_should_refuse() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let before = windows.shell.state(SEARCH);
    let cases = [
        (FIND_ALL, vec![("text", "Total"), ("lookIn", "entire-solution"), (INCLUDE_SUBFOLDERS, "perhaps")]),
        (SET_CHOICE, vec![("choice", INCLUDE_SUBFOLDERS), ("value", "perhaps")]),
    ];

    for (command, arguments) in cases {
        // Act
        let outcome = windows.shell.run(command, &arguments);

        // Assert
        assert!(refusal(&outcome).is_some_and(|reason| !reason.trim().is_empty()), "{command}: {outcome:?}");
        assert_eq!((windows.shell.state(SEARCH), windows.shell.state(RESULTS)["search"].clone()), (before.clone(), Value::Null), "{command}");
    }
    assert_eq!(before[INCLUDE_SUBFOLDERS], true);
}

/// Covers FINDFILES-031 and FINDFILES-087: the line that repeats the search has "Subfolders" before the folders and before the current directory while they are
/// included, and nothing of it for a place without that choice.
#[test]
fn description_when_subfolders_are_included_should_say_so_before_the_place() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    windows.shell.open(&files.path("Shop/App/Cart.cs"));
    let [outside, library] = ["Outside", "Shop/Library"].map(|name| look_in(&files, &[name]));
    let both = format!("{outside};{library}");
    let cases = [
        (both.as_str(), "true", format!("Find all \"Total\", Subfolders, \"{outside}\";\"{library}\"")),
        (&both, "false", format!("Find all \"Total\", \"{outside}\";\"{library}\"")),
        (&outside, "true", format!("Find all \"Total\", Subfolders, \"{outside}\"")),
        ("current-directory", "true", "Find all \"Total\", Subfolders, Current directory".to_owned()),
        ("current-directory", "false", "Find all \"Total\", Current directory".to_owned()),
        ("entire-solution", "true", "Find all \"Total\", Entire solution".to_owned()),
        ("current-document", "true", "Find all \"Total\", Current document".to_owned()),
    ];

    for (place, includes, expected) in cases {
        // Act
        windows.shell.find("Total", &[("lookIn", place), (INCLUDE_SUBFOLDERS, includes)]);

        // Assert
        let description = windows.results_window("description");
        let line = description.as_str().unwrap_or_default();
        // Whether the path stands behind the name of the current directory is left open.
        let is_right = if place == "current-directory" { line.starts_with(&expected) } else { line == expected };
        assert!(is_right, "{place}, {includes}: {line} instead of {expected}");
    }
}
