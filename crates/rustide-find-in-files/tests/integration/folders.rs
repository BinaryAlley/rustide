//! Integration tests for folders in Look in (FINDFILES-010, FINDFILES-076, FINDFILES-081). What the tests had to settle:
//!
//! - Folders are a value of `lookIn` like the names of the other places: their whole paths, separated by ";". Spaces around a path and empty pieces count for
//!   nothing, as in File types. All states show them as they were written.
//! - The folders that were searched last are in `lookInChoices` behind the five places, each text as one row whose `id` and `label` are that text.
//! - The setting `find-in-files.earlier-folders` keeps them, and `find-in-files.look-in` what was chosen last.
//! - The dialog is asked for one folder. It takes the place of a chosen place that is none, and joins folders that are chosen.

use std::path::{MAIN_SEPARATOR, PathBuf};

use rustide_commands::CommandOutcome;
use rustide_find_in_files::FIND_WINDOW;
use rustide_user_interface::SettingsRegistry;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    find_shell::{FIND_ALL, FIND_NEXT, FindShell, REFRESH, RESULTS, SEARCH, file_name, found_files, items, refusal, shop, value_at},
    replace_shell::{BEFORE, on_disk},
    window_shell::{LOOK_IN_BOX, MODIFY, SET_CHOICE, SHOW, WindowShell, button, click, list_row, press, type_text},
};

/// The button "...": asks the user for a folder (FINDFILES-010).
pub(crate) const CHOOSE_FOLDERS: &str = "find-in-files.choose-folders";

/// The setting that keeps the folders that were searched last.
const EARLIER_FOLDERS: &str = "find-in-files.earlier-folders";

/// The number of places in the list of Look in that are no folders.
const PLACE_COUNT: usize = 5;

/// Returns the folders `names` of `files` as the value of `lookIn`.
pub(crate) fn look_in(files: &SolutionOnDisk, names: &[&str]) -> String {
    let paths: Vec<String> = names.iter().map(|name| files.path(name).display().to_string()).collect();
    paths.join(";")
}

/// Returns the rows of the list of Look in behind the places that are no folders, each as its `id`.
fn earlier_folders(shell: &FindShell) -> Vec<Value> {
    let search = shell.state(SEARCH);
    value_at(&search, "/lookInChoices").as_array().into_iter().flatten().skip(PLACE_COUNT).map(|choice| value_at(choice, "/id").clone()).collect()
}

/// Returns where the next search looks.
fn chosen(shell: &FindShell) -> Value {
    value_at(&shell.state(SEARCH), "/lookIn").clone()
}

/// Answers the operating system's dialog, which has to be open, with `folder`, or closes it without one.
fn answer_dialog(shell: &FindShell, folder: Option<PathBuf>) {
    assert!(shell.context.did_prompt_for_paths(), "nobody is asked for a folder");
    shell.context.simulate_path_prompt_response(|options| {
        assert_eq!((options.directories, options.files), (true, false), "the dialog does not ask for a folder");
        folder.map(|path| vec![path])
    });
    shell.settle();
}

/// Covers FINDFILES-010, FINDFILES-018 and FINDFILES-076: each folder is searched with everything below it, whether it belongs to the solution or not, and
/// each file once, however the folders overlap and are written.
#[test]
fn find_all_when_folders_are_named_should_search_each_file_in_them_once() {
    // Arrange
    let files = shop();
    files.write("Outside/Deep/Below.txt", "one Total here\n");
    let path = |name: &str| files.path(name).display().to_string();
    let (outside, deep, library) = (path("Outside"), path("Outside/Deep"), path("Shop/Library"));
    let separator = MAIN_SEPARATOR;
    let (below, both) = (&["Below.txt", "Loose.txt", "Shared.cs"][..], &["Below.txt", "Loose.txt", "Open.txt", "Price.cs", "Shared.cs"][..]);
    let mut cases = vec![
        ("one", outside.clone(), below),
        ("two", format!("{library};{outside}"), both),
        ("one twice", format!("{outside};{outside}"), below),
        ("one in another", format!("{deep};{outside}"), below),
        ("one in another, the other way around", format!("{outside};{library};{deep}"), both),
        ("a separator at the end", format!("{outside}{separator};{outside}"), below),
        ("a way through another folder", format!("{outside};{library}{separator}..{separator}..{separator}Outside"), below),
        ("spaces and empty pieces", format!(" {library} ; ;{outside};"), both),
    ];
    if cfg!(windows) {
        cases.push(("other capitals and slashes", format!("{outside};{}", outside.to_uppercase().replace('\\', "/")), below));
    }
    let shell = FindShell::new(&files).expect("the shell can be set up");

    for (case, folders, expected) in cases {
        // Act
        let results = shell.find("Total", &[("lookIn", &folders)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{case}: {results}");
        // The project file of the library is searched like any other (FINDFILES-018), but has no match.
        let searched_count = expected.len() + usize::from(expected == both);
        let counts = json!({ "matchingLines": expected.len(), "matchingFiles": expected.len(), "searchedFiles": searched_count, "unreadFiles": 0 });
        assert_eq!(results["counts"], counts, "{case}");
        assert_eq!(results["search"]["lookIn"], folders, "{case}");
        assert_eq!(chosen(&shell), folders, "{case}");
    }
}

/// Covers FINDFILES-041 and FINDFILES-076: the results are in the order of the paths, not in that of the folders in the box.
#[test]
fn find_all_when_folders_are_named_in_another_order_should_list_the_results_by_path() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("Total", &[("lookIn", &look_in(&files, &["Shop/Library", "Shop/App/Models", "Outside"]))]);

    // Assert
    let names: Vec<String> = items(&results).iter().map(file_name).collect();
    assert_eq!(names, ["Loose.txt", "Shared.cs", "Item.cs", "Open.txt", "Price.cs"]);
}

/// Covers FINDFILES-010 and FINDFILES-011: folders need no solution, and an open document in them is searched as it is in the editor.
#[test]
fn find_all_when_no_solution_is_open_should_search_folders_with_unsaved_texts() {
    // Arrange
    let files = shop();
    let shell = FindShell::with_settings(None, 0).expect("the shell can be set up");
    shell.open(&files.path("Outside/Loose.txt"));
    shell.edit(&files.path("Outside/Loose.txt"), (0, 0), "Total\n");

    // Act
    let results = shell.find("Total", &[("lookIn", &look_in(&files, &["Outside"]))]);

    // Assert
    assert_eq!(found_files(&results), ["Loose.txt", "Loose.txt", "Shared.cs"], "{results}");
}

/// Covers FINDFILES-070 and FINDFILES-076: the file types are compared with the path from each searched folder on, so a chosen folder may be called `bin`,
/// and one in it is left out.
#[test]
fn find_all_when_a_chosen_folder_is_called_bin_should_compare_the_types_from_there_on() {
    // Arrange
    let files = shop();
    for file in ["Outside/bin/Built.txt", "Outside/bin/bin/Twice.txt", "Shop/Library/bin/Other.txt"] {
        files.write(file, "one Total here\n");
    }
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let of_bin = shell.find("Total", &[("lookIn", &look_in(&files, &["Outside/bin"]))]);
    let of_both = shell.find("Total", &[("lookIn", &look_in(&files, &["Shop/Library", "Outside/bin"]))]);

    // Assert
    assert_eq!(found_files(&of_bin), ["Built.txt"], "{of_bin}");
    assert_eq!(found_files(&of_both), ["Built.txt", "Open.txt", "Price.cs"], "{of_both}");
}

/// Covers FINDFILES-070 and FINDFILES-076: a type that begins with a folder means the one right in each searched folder.
#[test]
fn find_all_when_a_type_begins_with_a_folder_should_look_for_it_right_in_each_chosen_folder() {
    // Arrange
    let files = shop();
    for file in ["Outside/Deep/First.txt", "Outside/Other/Deep/Second.txt", "Shop/Library/Deep/Third.txt"] {
        files.write(file, "one Total here\n");
    }
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let folders = look_in(&files, &["Shop/Library", "Outside"]);

    // Act
    let results = shell.find("Total", &[("lookIn", &folders), ("fileTypes", r"\Deep\*.txt")]);

    // Assert
    assert_eq!(found_files(&results), ["First.txt", "Third.txt"], "{results}");
}

/// Covers FINDFILES-076: a folder that does not exist is refused by its name, whatever else is named, and nothing is searched. So is a file.
#[test]
fn find_all_when_a_folder_does_not_exist_should_name_it_and_find_nothing() {
    let files = shop();
    for (case, names, wrong) in [
        ("alone", &["Outside/Nowhere"][..], "Nowhere"),
        ("behind one that exists", &["Shop/Library", "Outside/Nowhere"], "Nowhere"),
        ("before one that exists", &["Outside/Nowhere", "Shop/Library"], "Nowhere"),
        ("a file", &["Shop/Library", "Outside/Loose.txt"], "Loose.txt"),
    ] {
        for command in [FIND_ALL, FIND_NEXT] {
            // Arrange
            let shell = FindShell::new(&files).expect("the shell can be set up");

            // Act
            let outcome = shell.run(command, &[("text", "Total"), ("lookIn", &look_in(&files, names))]);

            // Assert
            let message = refusal(&outcome).map_or_else(|| shell.status(), str::to_owned);
            assert!(message.contains(wrong), "{case}, {command}: {message:?}");
            assert!(!message.contains("Library"), "{case}, {command}: the message blames another folder: {message:?}");
            let results = shell.results();
            assert_eq!((items(&results).len(), results["search"]["status"] == "finished"), (0, false), "{case}, {command}: {results}");
            assert_eq!(shell.active_document(), Value::Null, "{case}, {command}");
        }
    }
}

/// Covers FINDFILES-076: what names no folder by its whole path starts nothing and changes nothing.
#[test]
fn find_all_when_look_in_has_no_whole_path_should_refuse() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let good = look_in(&files, &["Outside"]);
    shell.find("Total", &[("lookIn", &good)]);
    let before = (shell.results(), shell.state(SEARCH));

    for wrong in [";", " ", "Shop/App", "..", &format!("{good};Shop/App"), &format!("{good};entire-solution")] {
        // Act
        let outcome = shell.run(FIND_ALL, &[("text", "one"), ("lookIn", wrong)]);

        // Assert
        assert!(refusal(&outcome).is_some_and(|message| !message.trim().is_empty()), "{wrong:?}: {outcome:?}");
        assert_eq!((shell.results(), shell.state(SEARCH)), before, "{wrong:?}");
    }
}

/// Covers FINDFILES-023 and FINDFILES-076: Find Next goes through the files of the folders, and begins again after the last.
#[test]
fn find_next_when_folders_are_named_should_go_from_one_to_the_next() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let folders = look_in(&files, &["Shop/Library", "Outside"]);

    // Act
    let visited = [(); 5].map(|()| {
        shell.run(FIND_NEXT, &[("text", "Total"), ("lookIn", &folders)]);
        file_name(value_at(&shell.state(SEARCH), "/step"))
    });

    // Assert
    assert_eq!(visited, ["Loose.txt", "Shared.cs", "Open.txt", "Price.cs", "Loose.txt"]);
}

/// Covers FINDFILES-051 and FINDFILES-076: Replace All changes the files of the folders and no others.
#[test]
fn replace_all_when_folders_are_named_should_replace_only_there() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.replace("Total", "Sum", &[("lookIn", &look_in(&files, &["Outside", "Shop/App/Models"]))]);

    // Assert
    assert_eq!(value_at(&results, "/counts/replacements"), 3, "{results}");
    for (file, is_replaced) in [
        ("Outside/Loose.txt", true),
        ("Outside/Shared.cs", true),
        ("Shop/App/Models/Item.cs", true),
        ("Shop/App/Cart.cs", false),
        ("Shop/Library/Price.cs", false),
    ] {
        assert_eq!(on_disk(&files.path(file)) != BEFORE, is_replaced, "{file}");
    }
}

/// Covers FINDFILES-038, FINDFILES-041 and FINDFILES-076: Refresh searches the same folders whatever was chosen since, and Modify Find brings them back.
#[test]
fn refresh_when_another_place_was_chosen_since_should_search_the_same_folders() {
    // Arrange
    let files = shop();
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let folders = look_in(&files, &["Outside", "Shop/Library"]);
    windows.shell.find("Total", &[("lookIn", &folders)]);
    windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", "entire-solution")]);
    files.write("Outside/New.txt", "Total\n");

    // Act
    windows.shell.run(REFRESH, &[]);
    let (refreshed, chosen_then) = (windows.shell.results(), chosen(&windows.shell));
    windows.shell.run(MODIFY, &[]);

    // Assert
    assert_eq!(found_files(&refreshed), ["Loose.txt", "New.txt", "Open.txt", "Price.cs", "Shared.cs"], "{refreshed}");
    assert_eq!((chosen_then, windows.find_window("lookIn")), (json!("entire-solution"), json!(folders)));
}

/// Covers FINDFILES-031, FINDFILES-071, FINDFILES-076 and FINDFILES-087: the line that repeats the search names the folders, each in quotes, and says that
/// those below are included. Include miscellaneous files is not there while folders are chosen.
#[test]
fn description_when_folders_were_searched_should_name_them() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let folders = look_in(&files, &["Outside", "Shop/Library"]);

    // Act
    windows.shell.find("Total", &[("lookIn", &folders)]);

    // Assert
    assert_eq!(windows.results_window("description"), format!("Find all \"Total\", Subfolders, \"{}\"", folders.replace(';', "\";\"")));
    windows.open_find_window();
    assert_eq!(windows.find_window("lookIn"), folders);
    assert_eq!(windows.control("includeMiscellaneousFiles"), Value::Null);
}

/// Covers FINDFILES-007 and FINDFILES-076: the folders that were searched last are in the list, the latest first, each text once and at most 20, behind the
/// places that are always there.
#[test]
fn look_in_list_when_folders_were_searched_should_offer_the_last_ones() {
    // Arrange
    let files = shop();
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let before = earlier_folders(&shell);
    for index in 0..22 {
        let name = format!("Outside/Folder{index}");
        files.write(&format!("{name}/File.txt"), "Total\n");
        shell.find("Total", &[("lookIn", &look_in(&files, &[&name]))]);
    }
    let (pair, ninth) = (look_in(&files, &["Outside", "Shop/Library"]), look_in(&files, &["Outside/Folder9"]));

    // Act
    for place in [&pair, &ninth, "entire-solution"] {
        shell.find("Total", &[("lookIn", place)]);
    }

    // Assert
    let others = (3..22).rev().filter(|index| *index != 9).map(|index| look_in(&files, &[&format!("Outside/Folder{index}")]));
    let expected: Vec<String> = [ninth, pair].into_iter().chain(others).collect();
    assert_eq!((before, expected.len()), (Vec::new(), 20));
    assert_eq!(earlier_folders(&shell), expected);
    let choices = shell.state(SEARCH)["lookInChoices"].clone();
    for choice in choices.as_array().into_iter().flatten().skip(PLACE_COUNT) {
        assert_eq!((&choice["label"], &choice["isAvailable"]), (&choice["id"], &json!(true)), "{choice}");
    }
}

/// Covers FINDFILES-007, FINDFILES-076 and ADR 0004: the chosen folders and the list are there again after a restart, and the settings are registered.
#[test]
fn look_in_when_rustide_is_started_again_should_still_be_the_folders() {
    // Arrange
    let files = shop();
    let settings = tempfile::tempdir().expect("a temporary folder can be made");
    let shell = FindShell::with_settings(Some(settings.path()), 0).expect("the shell can be set up");
    let [first, second] = [&["Outside"][..], &["Shop/Library", "Outside"]].map(|names| look_in(&files, names));
    for folders in [&first, &second] {
        shell.find("Total", &[("lookIn", folders)]);
    }
    let registered = shell.context.read(SettingsRegistry::settings);
    drop(shell);

    // Act
    let restarted = FindShell::with_settings(Some(settings.path()), 1).expect("the shell can be set up");

    // Assert
    assert_eq!((chosen(&restarted), earlier_folders(&restarted)), (json!(second), vec![json!(second), json!(first)]));
    restarted.run(FIND_ALL, &[("text", "Total")]);
    assert_eq!(found_files(&restarted.results()), ["Loose.txt", "Open.txt", "Price.cs", "Shared.cs"]);
    let description = registered.iter().find(|(name, _)| *name == EARLIER_FOLDERS).map(|(_, description)| *description);
    assert!(description.is_some_and(|text| !text.trim().is_empty()), "{registered:?}");
}

/// Covers FINDFILES-010 and FINDFILES-076: a click on a row with folders in the list of the window chooses them and searches nothing.
#[test]
fn look_in_list_when_a_row_with_folders_is_clicked_should_choose_them() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let folders = look_in(&files, &["Outside", "Shop/Library"]);
    windows.shell.find("Total", &[("lookIn", &folders)]);
    let results = windows.shell.find("one", &[]);
    let mut find_window = windows.open_find_window();

    // Act: the folders are in the last row, whether the places that are not there now have rows or not.
    click(&mut find_window, LOOK_IN_BOX);
    let last = (0..=PLACE_COUNT).rev().find(|index| find_window.debug_bounds(list_row(*index)).is_some()).expect("the list has rows");
    click(&mut find_window, list_row(last));

    // Assert
    assert_eq!(windows.find_window("lookIn"), folders);
    assert_eq!(windows.shell.results(), results);
}

/// Covers FINDFILES-010, FINDFILES-076 and FINDFILES-079: "..." asks for a folder. The first one takes the place of Entire solution, the next one joins it, and
/// a dialog that is closed without one changes nothing. Nothing is searched by it.
#[test]
fn choose_folders_when_pressed_should_add_the_folder_of_the_dialog() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let mut find_window = windows.open_find_window();
    type_text(&mut find_window, "Total");
    let folders = ["Outside", "Shop/Library"];

    // Act
    click(&mut find_window, button(CHOOSE_FOLDERS));
    let while_open = windows.find_window("lookIn");
    answer_dialog(&windows.shell, Some(files.path("Outside")));
    let after_first = windows.find_window("lookIn");
    press(&mut find_window, "space");
    answer_dialog(&windows.shell, None);
    let after_none = windows.find_window("lookIn");
    press(&mut find_window, "enter");
    answer_dialog(&windows.shell, Some(files.path("Shop/Library")));

    // Assert
    let first = look_in(&files, &["Outside"]);
    assert_eq!([while_open, after_first, after_none], [json!("entire-solution"), json!(first), json!(first)]);
    assert_eq!(windows.find_window("lookIn"), look_in(&files, &folders));
    assert_eq!((windows.find_window("focusedControl"), windows.is_open(FIND_WINDOW)), (json!(CHOOSE_FOLDERS), true));
    assert_eq!(windows.shell.state(RESULTS)["search"], Value::Null);
}

/// Covers FINDFILES-076: what is chosen in the dialog counts also when the window was never open or was closed meanwhile.
#[test]
fn choose_folders_when_the_window_is_closed_should_still_choose_the_folder() {
    // Arrange
    let files = shop();
    let mut windows = WindowShell::new(Some(&files)).expect("the shell can be set up");

    for (name, is_opened) in [("Outside", false), ("Shop/Library", true)] {
        windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", "entire-solution")]);
        if is_opened {
            windows.shell.run(SHOW, &[]);
        }

        // Act
        let outcome = windows.shell.run(CHOOSE_FOLDERS, &[]);
        if let Some(mut find_window) = windows.floating_window() {
            press(&mut find_window, "escape");
        }
        answer_dialog(&windows.shell, Some(files.path(name)));

        // Assert
        assert_eq!((outcome, chosen(&windows.shell)), (CommandOutcome::Completed, json!(look_in(&files, &[name]))), "{name}");
        assert!(!windows.is_open(FIND_WINDOW), "{name}");
    }
}

/// Covers FINDFILES-081: a path with a ";" in it stands in double quotes, alone or between others. Without them it is none.
#[test]
fn find_all_when_a_path_has_a_separator_in_it_should_take_it_in_double_quotes() {
    // Arrange
    let files = shop();
    files.write("Outside/One;Two/Inside.txt", "one Total here\n");
    let shell = FindShell::new(&files).expect("the shell can be set up");
    let (with_separator, library) = (look_in(&files, &["Outside/One;Two"]), look_in(&files, &["Shop/Library"]));
    let both = &["Inside.txt", "Open.txt", "Price.cs"][..];

    for (folders, expected) in [
        (format!("\"{with_separator}\""), &["Inside.txt"][..]),
        (format!("\"{with_separator}\";{library}"), both),
        (format!("{library} ; \"{with_separator}\" ;"), both),
    ] {
        // Act
        let results = shell.find("Total", &[("lookIn", &folders)]);

        // Assert
        assert_eq!(found_files(&results), expected, "{folders}: {results}");
        assert_eq!((chosen(&shell), earlier_folders(&shell).first()), (json!(folders), Some(&json!(folders))));
    }
    let outcome = shell.run(FIND_ALL, &[("text", "Total"), ("lookIn", &with_separator)]);
    assert!(refusal(&outcome).is_some_and(|message| !message.trim().is_empty()), "{outcome:?}");
}

/// Covers FINDFILES-081: a folder that is named is searched even if the file types leave it out of another one. What lies deeper stays left out, and each file
/// is searched once.
#[test]
fn find_all_when_a_folder_that_the_types_leave_out_is_named_too_should_search_it() {
    // Arrange
    let files = shop();
    for file in ["Outside/bin/Built.txt", "Outside/bin/bin/Twice.txt", "Outside/obj/Other.txt"] {
        files.write(file, "one Total here\n");
    }
    let shell = FindShell::new(&files).expect("the shell can be set up");

    for (names, expected) in [
        (&["Outside"][..], &["Loose.txt", "Shared.cs"][..]),
        (&["Outside", "Outside/bin"], &["Built.txt", "Loose.txt", "Shared.cs"]),
        (&["Outside/bin", "Outside"], &["Built.txt", "Loose.txt", "Shared.cs"]),
    ] {
        // Act
        let results = shell.find("Total", &[("lookIn", &look_in(&files, names))]);

        // Assert
        assert_eq!(found_files(&results), expected, "{names:?}: {results}");
        assert_eq!(value_at(&results, "/counts/searchedFiles"), expected.len(), "{names:?}");
    }
}

/// Covers FINDFILES-081: two names for one folder count as two, so its files are found under both.
#[test]
fn find_all_when_two_names_lead_to_one_folder_should_search_it_under_both() {
    // Arrange
    let files = shop();
    files.link_folder("Other", "Outside");
    let shell = FindShell::new(&files).expect("the shell can be set up");

    // Act
    let results = shell.find("Total", &[("lookIn", &look_in(&files, &["Outside", "Other"]))]);

    // Assert
    assert_eq!(found_files(&results), ["Loose.txt", "Loose.txt", "Shared.cs", "Shared.cs"], "{results}");
    let mut paths: Vec<String> = items(&results).iter().map(|item| value_at(item, "/path").to_string()).collect();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), 4, "{paths:?}");
}

/// Covers FINDFILES-081: a folder that is chosen in the dialog changes nothing when the box has it already, and one with a ";" comes in double quotes.
#[test]
fn choose_folders_when_the_folder_is_in_the_box_should_change_nothing() {
    // Arrange
    let files = shop();
    files.write("Outside/One;Two/Inside.txt", "one Total here\n");
    let windows = WindowShell::new(Some(&files)).expect("the shell can be set up");
    let separator = MAIN_SEPARATOR;
    let (outside, library) = (look_in(&files, &["Outside"]), look_in(&files, &["Shop/Library"]));
    let quoted = format!("\"{}\"", look_in(&files, &["Outside/One;Two"]));

    for (before, name, after) in [
        (format!("{outside};{library}"), "Outside", format!("{outside};{library}")),
        (format!("{outside};{library}"), "Shop/Library", format!("{outside};{library}")),
        (format!("{outside}{separator}"), "Outside", format!("{outside}{separator}")),
        (format!("{library};{quoted}"), "Outside/One;Two", format!("{library};{quoted}")),
        (library.clone(), "Outside/One;Two", format!("{library};{quoted}")),
        ("entire-solution".to_owned(), "Outside/One;Two", quoted),
    ] {
        windows.shell.run(SET_CHOICE, &[("choice", "lookIn"), ("value", &before)]);

        // Act
        windows.shell.run(CHOOSE_FOLDERS, &[]);
        answer_dialog(&windows.shell, Some(files.path(name)));

        // Assert
        assert_eq!(chosen(&windows.shell), after, "{name} with {before}");
    }
}
