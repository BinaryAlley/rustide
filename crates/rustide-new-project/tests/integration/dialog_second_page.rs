//! Integration tests for the second page of the dialog for new projects, by command and without a window (specs/shell/new-project.md, NEWPROJ-020 to
//! NEWPROJ-030, NEWPROJ-038, NEWPROJ-102, NEWPROJ-106 and NEWPROJ-108).

use std::path::{MAIN_SEPARATOR, Path};

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, NEW, listed},
    dialog_shell::{
        BACK, CHOOSE_LOCATION, CLOSE, DIALOG, DialogShell, NEXT, SEARCH, SELECT_KIND, SET_LOCATION, SET_PROJECT_NAME, SET_SAME_DIRECTORY, SET_SOLUTION,
        SET_SOLUTION_NAME, offered,
    },
    new_project_shell::failure,
};

/// Returns the second page of a dialog that the command `id` has opened over the open solution, for the first kind.
///
/// # Errors
///
/// Returns what did not work.
fn second_page(id: &'static str) -> Result<DialogShell, String> {
    let dialog = DialogShell::new()?;
    dialog.open(id)?;
    dialog.go_to_place()?;
    Ok(dialog)
}

/// Returns `relative` as the line below the boxes shows a folder: with a separator at its end.
fn as_folder(dialog: &DialogShell, relative: &str) -> Value {
    json!(format!("{}{MAIN_SEPARATOR}", dialog.creation.path(relative)))
}

/// Covers NEWPROJ-020, NEWPROJ-021, NEWPROJ-023 and NEWPROJ-104: the second page begins with a name of the kind and the first place, and says where the project
/// goes.
#[test]
fn next_when_a_kind_is_selected_should_show_the_page_for_name_and_place() {
    // Arrange
    let dialog = DialogShell::with_nothing_open().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    let on_the_first_page = dialog.field("/place");

    // Act
    dialog.go_to_place().expect("the second page opens");

    // Assert
    assert_eq!(on_the_first_page, Value::Null);
    assert_eq!((dialog.field("/page"), dialog.field("/heading")), (json!("place"), json!("Configure your new project")));
    let expected = json!({
        "projectName": "ConsoleApp1", "projectNameProblem": null,
        "location": dialog.creation.path("Projects"), "locationProblem": null, "locations": [],
        "solution": "new", "canChooseSolution": false,
        "solutionName": "ConsoleApp1", "canChangeSolutionName": true, "solutionNameProblem": null, "isSameDirectory": false,
        "folder": as_folder(&dialog, "Projects/ConsoleApp1/ConsoleApp1"), "folderProblem": null, "isLooking": false,
    });
    assert_eq!(dialog.field("/place"), expected);
    assert_eq!((dialog.field("/canGoOn"), dialog.selected().as_str()), (json!(true), "console C#"));
}

/// Covers NEWPROJ-021: the name is that of the kind without its number, or Project, with the lowest number that is free.
#[test]
fn next_when_folders_are_there_should_suggest_the_lowest_free_number() {
    for (kind, folders, expected) in [
        ("console", vec!["ConsoleApp1", "ConsoleApp2", "ConsoleApp4"], "ConsoleApp3"),
        ("classlib", vec!["ConsoleApp1"], "ClassLibrary1"),
        ("river", vec!["Project1"], "Project2"),
    ] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        for folder in folders {
            dialog.creation.shell.files.write(&format!("Projects/{folder}/River.txt"), "water");
        }
        dialog.open(NEW).expect("the dialog opens");
        let of_the_kind: Vec<(&str, &str)> = [("kind", kind)].into_iter().chain((kind != "river").then_some(("language", "C#"))).collect();
        dialog.act(SELECT_KIND, &of_the_kind).expect("the kind is shown");

        // Act
        dialog.go_to_place().expect("the second page opens");

        // Assert
        assert_eq!(dialog.field("/place/projectName"), json!(expected), "case: {kind}");
        assert_eq!(dialog.field("/canGoOn"), json!(true), "case: {kind}");
    }
}

/// Covers NEWPROJ-022 and NEWPROJ-026: the solution is called as the project until somebody types its name, and again after the box for the same directory.
#[test]
fn set_project_name_when_the_solution_has_no_name_of_its_own_should_name_it_too() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");
    let name = || dialog.field("/place/solutionName");

    // Act
    dialog.act(SET_PROJECT_NAME, &[("text", "River")]).expect("the box is there");
    let followed = name();
    dialog.act(SET_SOLUTION_NAME, &[("text", "Water")]).expect("the box is there");
    dialog.act(SET_PROJECT_NAME, &[("text", "River.Gate")]).expect("the box is there");
    let typed = name();
    dialog.act(SET_SAME_DIRECTORY, &[("value", "true")]).expect("the box is there");
    let same = (name(), dialog.field("/place/canChangeSolutionName"), dialog.field("/place/folder"));
    let refused = dialog.run(SET_SOLUTION_NAME, &[("text", "Lake")]);
    dialog.act(SET_SAME_DIRECTORY, &[("value", "false")]).expect("the box is there");
    dialog.act(SET_PROJECT_NAME, &[("text", "River.Core")]).expect("the box is there");

    // Assert
    assert_eq!((followed, typed), (json!("River"), json!("Water")));
    assert_eq!(same, (json!("River.Gate"), json!(false), as_folder(&dialog, "Projects/River.Gate")));
    assert!(!failure(&refused).is_empty(), "{refused:?}");
    assert_eq!((name(), dialog.field("/place/canChangeSolutionName")), (json!("River.Core"), json!(true)));
}

/// Covers NEWPROJ-023: the line follows the names, the location and the box for the same directory.
#[test]
fn dialog_when_names_and_places_change_should_say_where_the_project_goes() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");
    let elsewhere = dialog.creation.path("Elsewhere");

    // Act
    dialog.act(SET_PROJECT_NAME, &[("text", "River.Gate")]).expect("the box is there");
    dialog.act(SET_SOLUTION_NAME, &[("text", "Water")]).expect("the box is there");
    dialog.act(SET_LOCATION, &[("text", &elsewhere)]).expect("the box is there");

    // Assert
    assert_eq!(dialog.field("/place/folder"), as_folder(&dialog, "Elsewhere/Water/River.Gate"));
    assert_eq!(dialog.field("/canGoOn"), json!(true), "a folder that is not there yet is made");
}

/// Covers NEWPROJ-024: with a solution open the project can go there instead, which changes the location and the solution's name, and back again.
#[test]
fn set_solution_when_a_solution_is_open_should_switch_between_it_and_a_new_one() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");
    dialog.act(SET_PROJECT_NAME, &[("text", "River.Gate")]).expect("the box is there");
    dialog.act(SET_SOLUTION_NAME, &[("text", "Water")]).expect("the box is there");
    dialog.act(SET_SAME_DIRECTORY, &[("value", "false")]).expect("the box is there");
    dialog.act(SET_SOLUTION_NAME, &[("text", "Lake")]).expect("the box is there");
    let before = dialog.field("/place");

    // Act
    dialog.act(SET_SOLUTION, &[("solution", "open")]).expect("a solution is open");
    let added = dialog.field("/place");
    dialog.act(SET_SOLUTION, &[("solution", "new")]).expect("the choice is there");

    // Assert
    let solution = dialog.creation.shell.files.solution_path();
    let name = solution.file_stem().map(|stem| stem.to_string_lossy().into_owned());
    assert_eq!((&before["canChooseSolution"], &before["solution"]), (&json!(true), &json!("new")));
    assert_eq!((&added["solution"], &added["solutionName"], &added["canChangeSolutionName"]), (&json!("open"), &json!(name), &json!(false)));
    assert_eq!((&added["location"], &added["isSameDirectory"]), (&json!(dialog.creation.path("Shop")), &Value::Null));
    assert_eq!(added["folder"], as_folder(&dialog, "Shop/River.Gate"));
    assert_eq!(dialog.field("/place"), before);
}

/// Covers NEWPROJ-025: a dialog for the open solution has only the project's name and the location, which is the folder of the solution.
#[test]
fn next_when_the_dialog_adds_to_the_solution_should_show_no_solution() {
    // Arrange, Act
    let dialog = second_page(ADD_NEW).expect("the second page opens");

    // Assert
    let place = dialog.field("/place");
    assert_eq!((&place["location"], &place["canChooseSolution"]), (&json!(dialog.creation.path("Shop")), &json!(false)));
    assert_eq!((&place["solutionName"], &place["canChangeSolutionName"], &place["isSameDirectory"]), (&Value::Null, &Value::Null, &Value::Null));
    assert_eq!(place["folder"], as_folder(&dialog, "Shop/ConsoleApp1"));
    for (id, pairs) in [(SET_SOLUTION, ("solution", "new")), (SET_SOLUTION_NAME, ("text", "Water")), (SET_SAME_DIRECTORY, ("value", "true"))] {
        assert!(!failure(&dialog.run(id, &[pairs])).is_empty(), "case: {id}");
    }
    assert_eq!(dialog.field("/place"), place);
}

/// Covers NEWPROJ-027 and NEWPROJ-028: a wrong name is said at its box, at both when the solution follows, and neither the line nor the way on is there.
#[test]
fn set_project_name_when_the_name_is_wrong_should_say_so_at_both_names() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");

    for name in ["", "   ", "a?b", "a/b", "a\\b", "CON", "River.", ".."] {
        // Act
        dialog.act(SET_PROJECT_NAME, &[("text", name)]).expect("the box is there");

        // Assert
        let place = dialog.field("/place");
        assert!(place["projectNameProblem"].is_string() && place["solutionNameProblem"].is_string(), "case: {name}: {place}");
        assert_eq!((&place["folder"], &place["folderProblem"], &place["locationProblem"]), (&Value::Null, &Value::Null, &Value::Null), "case: {name}");
        assert_eq!((dialog.field("/canGoOn"), &place["projectName"]), (json!(false), &json!(name)), "case: {name}");
    }
    for name in ["River Gate", "7 rivers", "River#", "Fish & Water"] {
        // Act
        dialog.act(SET_PROJECT_NAME, &[("text", name)]).expect("the box is there");

        // Assert
        let place = dialog.field("/place");
        assert_eq!((&place["projectNameProblem"], &place["solutionNameProblem"]), (&Value::Null, &Value::Null), "case: {name}");
        assert_eq!(dialog.field("/canGoOn"), json!(true), "case: {name}");
    }
}

/// Covers NEWPROJ-027: a wrong name of the solution is said there alone, also an empty one.
#[test]
fn set_solution_name_when_the_name_is_wrong_should_say_so_there() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");

    for name in ["", "a?b", "NUL"] {
        // Act
        dialog.act(SET_SOLUTION_NAME, &[("text", name)]).expect("the box is there");

        // Assert
        let place = dialog.field("/place");
        assert!(place["solutionNameProblem"].is_string() && place["projectNameProblem"].is_null(), "case: {name}: {place}");
        assert_eq!((dialog.field("/canGoOn"), &place["folder"]), (json!(false), &Value::Null), "case: {name}");
    }
}

/// Covers NEWPROJ-027 and NEWPROJ-028: a location that is no full path, or that cannot be a folder on any system, is wrong.
#[test]
fn set_location_when_it_is_no_full_path_should_say_so() {
    for id in [NEW, ADD_NEW] {
        // Arrange
        let dialog = second_page(id).expect("the second page opens");
        let with_a_mark = dialog.creation.path("Proj?cts");

        for location in ["", "  ", "Projects", "./Projects", with_a_mark.as_str()] {
            // Act
            dialog.act(SET_LOCATION, &[("text", location)]).expect("the box is there");

            // Assert
            let place = dialog.field("/place");
            assert!(place["locationProblem"].is_string() && place["projectNameProblem"].is_null(), "case: {id} {location}: {place}");
            assert_eq!((dialog.field("/canGoOn"), &place["folder"]), (json!(false), &Value::Null), "case: {id} {location}");
        }
    }
}

/// Covers NEWPROJ-028 and NEWPROJ-090: the commands that create refuse such a location too.
#[test]
fn new_project_when_the_location_has_a_wrong_character_should_fail_at_once() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    let location = dialog.creation.path("Proj?cts");

    for id in [NEW, ADD_NEW] {
        // Act
        let outcome = dialog.run(id, &[("kind", "console"), ("name", "River"), ("location", &location)]);

        // Assert
        assert!(failure(&outcome).contains("location"), "case: {id}: {outcome:?}");
        assert!(dialog.creation.starts_no_host(), "case: {id}");
    }
}

/// Covers NEWPROJ-029 and NEWPROJ-106: a folder with something in it, a file in its place and a solution file that is there are said below the line, and there
/// is no way on; an empty folder is none of that.
#[test]
fn dialog_when_something_is_in_the_way_should_say_so_and_not_go_on() {
    let cases = [
        ("a full folder", "Projects/Water/River/Bed.txt", true),
        ("a file in the place of a folder", "Projects/Water/River", true),
        ("a solution file", "Projects/Water/Water.slnx", true),
        ("another file beside it", "Projects/Water/Notes.txt", false),
    ];
    for (case, file, is_in_the_way) in cases {
        // Arrange
        let dialog = second_page(NEW).expect("the second page opens");
        dialog.creation.shell.files.write(file, "water");
        dialog.act(SET_SOLUTION_NAME, &[("text", "Water")]).expect("the box is there");

        // Act
        dialog.act(SET_PROJECT_NAME, &[("text", "River")]).expect("the box is there");

        // Assert
        let place = dialog.field("/place");
        assert_eq!(place["folderProblem"].is_string(), is_in_the_way, "case: {case}: {place}");
        assert_eq!((dialog.field("/canGoOn"), &place["folder"]), (json!(!is_in_the_way), &as_folder(&dialog, "Projects/Water/River")), "case: {case}");
        assert_eq!((&place["locationProblem"], &place["projectNameProblem"]), (&Value::Null, &Value::Null), "case: {case}");
    }
}

/// Covers NEWPROJ-106 and the edge case of a project of the same name: it is a wrong name.
#[test]
fn set_project_name_when_the_open_solution_has_it_should_be_wrong_only_there() {
    // Arrange
    let dialog = second_page(ADD_NEW).expect("the second page opens");
    let elsewhere = dialog.creation.path("Elsewhere");
    dialog.act(SET_LOCATION, &[("text", &elsewhere)]).expect("the box is there");

    // Act
    dialog.act(SET_PROJECT_NAME, &[("text", "App")]).expect("the box is there");

    // Assert
    assert!(dialog.field("/place/projectNameProblem").is_string(), "{}", dialog.field("/place"));
    assert_eq!(dialog.field("/canGoOn"), json!(false));
    dialog.act(CLOSE, &[]).expect("the dialog closes");
    dialog.open(NEW).expect("the dialog opens");
    dialog.go_to_place().expect("the second page opens");
    dialog.act(SET_PROJECT_NAME, &[("text", "App")]).expect("the box is there");
    assert_eq!((dialog.field("/place/projectNameProblem"), dialog.field("/canGoOn")), (Value::Null, json!(true)));
}

/// Covers NEWPROJ-106: until the disk has answered there is no way on, and only the answer to what stands in the boxes at the end counts.
#[test]
fn set_project_name_when_the_disk_has_not_answered_should_wait_and_drop_late_answers() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");
    dialog.creation.shell.files.write("Projects/Water/River/Bed.txt", "water");
    dialog.act(SET_SOLUTION_NAME, &[("text", "Water")]).expect("the box is there");

    // Act
    dialog.creation.shell.start(SET_PROJECT_NAME, &[("text", "River")]);
    let asked = (dialog.field("/place/isLooking"), dialog.field("/canGoOn"), dialog.field("/place/folder"));
    dialog.creation.shell.start(SET_PROJECT_NAME, &[("text", "Brook")]);
    dialog.looked().expect("the disk answers");

    // Assert
    assert_eq!(asked, (json!(true), json!(false), as_folder(&dialog, "Projects/Water/River")));
    assert_eq!((dialog.field("/place/folderProblem"), dialog.field("/canGoOn")), (Value::Null, json!(true)), "{}", dialog.field("/place"));
}

/// Covers NEWPROJ-021 and NEWPROJ-106: a name that is typed before the suggestion is ready stays.
#[test]
fn next_when_a_name_is_typed_at_once_should_not_replace_it_with_the_suggestion() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.creation.shell.files.write("Projects/ConsoleApp1/River.txt", "water");
    dialog.open(NEW).expect("the dialog opens");

    // Act
    dialog.creation.shell.start(NEXT, &[]);
    dialog.creation.shell.start(SET_PROJECT_NAME, &[("text", "River")]);
    dialog.looked().expect("the disk answers");

    // Assert
    assert_eq!((dialog.field("/place/projectName"), dialog.field("/canGoOn")), (json!("River"), json!(true)));
}

/// Covers NEWPROJ-027 and NEWPROJ-106: a drive that is not there is said at the location. Only Windows has drives.
#[test]
fn set_location_when_the_drive_is_missing_should_say_so_at_the_location() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");
    let Some(drive) = ('A'..='Z').rev().map(|letter| format!("{letter}:\\")).find(|root| cfg!(windows) && !Path::new(root).exists()) else { return };

    // Act
    dialog.act(SET_LOCATION, &[("text", &format!("{drive}Projects"))]).expect("the box is there");
    dialog.looked().expect("the disk answers");

    // Assert
    let place = dialog.field("/place");
    assert!(place["locationProblem"].is_string(), "{place}");
    assert_eq!((&place["folder"], &place["folderProblem"], dialog.field("/canGoOn")), (&Value::Null, &Value::Null, json!(false)));
}

/// Covers NEWPROJ-038: going back keeps the search and the names that were typed; a suggested name follows another kind, and a typed one does not.
#[test]
fn back_when_another_kind_is_chosen_should_keep_only_typed_names() {
    for is_typed in [false, true] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        dialog.open(NEW).expect("the dialog opens");
        dialog.act(SEARCH, &[("text", "o")]).expect("the search runs");
        dialog.go_to_place().expect("the second page opens");
        let elsewhere = dialog.creation.path("Elsewhere");
        dialog.act(SET_LOCATION, &[("text", &elsewhere)]).expect("the box is there");
        if is_typed {
            dialog.act(SET_PROJECT_NAME, &[("text", "River")]).expect("the box is there");
        }

        // Act
        dialog.act(BACK, &[]).expect("there is a page before");
        let first = (dialog.field("/page"), dialog.field("/search"), dialog.selected(), dialog.field("/heading"));
        dialog.act(SELECT_KIND, &[("kind", "winforms"), ("language", "C#")]).expect("the kind is shown");
        dialog.go_to_place().expect("the second page opens again");

        // Assert
        assert_eq!(first, (json!("kind"), json!("o"), "console C#".to_owned(), json!("Create a new project")), "case: typed: {is_typed}");
        let expected = if is_typed { "River" } else { "WinFormsApp1" };
        assert_eq!(dialog.field("/place/projectName"), json!(expected), "case: typed: {is_typed}");
        assert_eq!(dialog.field("/place/location"), json!(elsewhere), "case: typed: {is_typed}");
    }
}

/// Covers NEWPROJ-030, NEWPROJ-057 and NEWPROJ-089: a person's new solution makes its place and the box for the same directory the ones of the next dialog.
/// What was added to a solution, what an agent created and what failed do not.
#[test]
fn dialog_when_a_project_was_created_should_begin_with_its_place() {
    let cases = [("a person's new solution", false, true, true), ("a person's addition", false, false, false), ("an agent's new solution", true, true, false)];
    for (case, is_an_agents, is_new_solution, is_remembered) in cases {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        let place = dialog.creation.path("Shop/New");
        let both = [("kind", "console"), ("name", "Gate"), ("location", place.as_str()), ("sameDirectory", "true")];
        let pairs = both.get(..if is_new_solution { 4 } else { 3 }).expect("there are four parameters");
        dialog.creation.begin(is_an_agents, if is_new_solution { NEW } else { ADD_NEW }, pairs).expect("the creation starts");
        let mut host = dialog.creation.creating_host().expect("the host is asked to create");
        host.create();
        drop(host);
        let ended = dialog.creation.ended();

        // Act
        dialog.run(NEW, &[]);
        let (mut listing, request) = dialog.creation.listing_host().expect("the kinds are asked for");
        drop(listing.send(&listed(request.request_id, offered())));
        dialog.creation.wait_until(|| dialog.field("/isListing") == false);
        dialog.go_to_place().expect("the second page opens");

        // Assert
        assert_eq!(ended["result"], "succeeded", "case: {case}: {ended}");
        let expected = if is_remembered { place.clone() } else { dialog.creation.path("Projects") };
        assert_eq!((request.folder, dialog.field("/place/location")), (expected.clone(), json!(expected)), "case: {case}");
        assert_eq!(dialog.field("/place/isSameDirectory"), json!(is_remembered), "case: {case}");
        let known = if is_remembered { json!([place]) } else { json!([]) };
        assert_eq!(dialog.field("/place/locations"), known, "case: {case}");
    }
}

/// Covers NEWPROJ-030: what was only typed is not remembered when nothing is created.
#[test]
fn dialog_when_nothing_was_created_should_forget_what_was_typed() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");
    let elsewhere = dialog.creation.path("Elsewhere");
    dialog.act(SET_LOCATION, &[("text", &elsewhere)]).expect("the box is there");
    dialog.act(SET_SAME_DIRECTORY, &[("value", "true")]).expect("the box is there");

    // Act
    dialog.act(CLOSE, &[]).expect("the dialog closes");
    dialog.open(NEW).expect("the dialog opens again");
    dialog.go_to_place().expect("the second page opens");

    // Assert
    assert_eq!((dialog.field("/place/location"), dialog.field("/place/isSameDirectory")), (json!(dialog.creation.path("Projects")), json!(false)));
}

/// Covers NEWPROJ-020: "..." asks the system's dialog for a folder, which becomes the location; without an answer it stays, and a dialog that is gone gets
/// none.
#[test]
fn choose_location_when_a_folder_is_chosen_should_take_it() {
    for (case, is_chosen, is_closed) in [("chosen", true, false), ("given up", false, false), ("closed meanwhile", true, true)] {
        // Arrange
        let dialog = second_page(NEW).expect("the second page opens");
        let chosen = dialog.creation.shell.files.path("Elsewhere");
        let before = dialog.field("/place/location");

        // Act
        dialog.act(CHOOSE_LOCATION, &[]).expect("the dialog of the system opens");
        let is_asked = dialog.creation.shell.context.did_prompt_for_paths();
        if is_closed {
            dialog.act(CLOSE, &[]).expect("the dialog closes");
        }
        dialog.creation.shell.context.simulate_path_prompt_response(|options| {
            assert!(options.directories && !options.files);
            is_chosen.then(|| vec![chosen.clone()])
        });
        dialog.creation.shell.context.run_until_parked();

        // Assert
        assert!(is_asked, "case: {case}");
        let expected = if is_closed {
            Value::Null
        } else if is_chosen {
            json!(dialog.creation.path("Elsewhere"))
        } else {
            before
        };
        assert_eq!(dialog.field("/place/location"), expected, "case: {case}");
    }
}

/// Covers NEWPROJ-102: a command of the page that is not shown fails and changes nothing, and so does a value that is none.
#[test]
fn dialog_commands_when_their_page_is_not_shown_should_fail() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.open(NEW).expect("the dialog opens");
    let first = dialog.state();

    // Act
    let of_the_second = [
        (SET_PROJECT_NAME, vec![("text", "River")]),
        (SET_LOCATION, vec![("text", "River")]),
        (SET_SOLUTION_NAME, vec![("text", "River")]),
        (SET_SOLUTION, vec![("solution", "open")]),
        (SET_SAME_DIRECTORY, vec![("value", "true")]),
        (CHOOSE_LOCATION, vec![]),
        (BACK, vec![]),
    ]
    .map(|(id, pairs)| (id, dialog.run(id, &pairs)));
    let after_these = dialog.state();
    dialog.go_to_place().expect("the second page opens");
    let second = dialog.state();
    let of_the_first = [
        (SEARCH, vec![("text", "river")]),
        (SELECT_KIND, vec![("kind", "river")]),
        (NEXT, vec![]),
        (SET_SOLUTION, vec![("solution", "both")]),
        (SET_SAME_DIRECTORY, vec![("value", "perhaps")]),
    ]
    .map(|(id, pairs)| (id, dialog.run(id, &pairs)));

    // Assert
    for (id, outcome) in of_the_second.iter().chain(&of_the_first) {
        assert_ne!(*outcome, CommandOutcome::Completed, "case: {id}");
    }
    assert_eq!((after_these, dialog.state()), (first, second));
}

/// Covers NEWPROJ-099 and NEWPROJ-102: an agent changes nothing on the second page and reads only that it is open.
#[test]
fn dialog_when_an_agent_reads_the_second_page_should_keep_names_and_places() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");
    dialog.act(SET_PROJECT_NAME, &[("text", "River")]).expect("the box is there");
    let before = dialog.state();

    // Act
    let refused = [(SET_PROJECT_NAME, vec![("text", "Brook")]), (SET_LOCATION, vec![("text", "Brook")]), (CHOOSE_LOCATION, vec![]), (BACK, vec![])]
        .map(|(id, pairs)| dialog.creation.shell.run_as_an_agent(id, &pairs));
    let told = dialog.creation.shell.state_for_an_agent(DIALOG);

    // Assert
    assert!(refused.iter().all(|outcome| failure(outcome).contains("belongs to the person")), "{refused:?}");
    assert_eq!(dialog.state(), before);
    assert_eq!((&told["page"], &told["heading"]), (&json!("place"), &json!("Configure your new project")));
    assert_eq!((&told["place"], &told["canGoOn"], &told["selectedKind"]), (&Value::Null, &Value::Null, &Value::Null));
    assert!(!told.to_string().contains("River") && !told.to_string().contains("Projects"), "{told}");
}

/// Covers NEWPROJ-108: when the solution closes that the project was to go to, the choice goes back to a new one.
#[test]
fn dialog_when_the_chosen_solution_closes_should_go_back_to_a_new_one() {
    // Arrange
    let dialog = second_page(NEW).expect("the second page opens");
    dialog.act(SET_SOLUTION, &[("solution", "open")]).expect("a solution is open");

    // Act
    dialog.run("file.close-solution", &[]);
    dialog.looked().expect("the disk answers");

    // Assert
    let place = dialog.field("/place");
    assert_eq!((&place["solution"], &place["canChooseSolution"]), (&json!("new"), &json!(false)));
    assert_eq!((&place["location"], dialog.field("/canGoOn")), (&json!(dialog.creation.path("Projects")), json!(true)));
}

/// Covers NEWPROJ-108: the second page stays while the .NET SDK answers with the chosen kind, and goes when the kind is gone.
#[test]
fn dialog_when_the_kinds_arrive_late_should_stay_on_the_second_page_with_its_kind() {
    for (case, is_there) in [("there", true), ("gone", false)] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        dialog.open(NEW).expect("the dialog opens");
        dialog.act(CLOSE, &[]).expect("the dialog closes");
        dialog.run(NEW, &[]);
        dialog.act(SELECT_KIND, &[("kind", "river")]).expect("the kind is shown");
        dialog.go_to_place().expect("the second page opens");

        // Act
        let kinds = offered().into_iter().filter(|kind| is_there || kind.language.is_some()).collect();
        dialog.tell(kinds).expect("the kinds are asked for");

        // Assert
        let expected = if is_there { ("place", "river") } else { ("kind", "console C#") };
        assert_eq!((dialog.field("/page"), dialog.selected().as_str()), (json!(expected.0), expected.1), "case: {case}");
    }
}
