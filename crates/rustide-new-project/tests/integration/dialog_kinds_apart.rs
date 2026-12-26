//! Integration tests for how the dialog for new projects names kinds and languages, and for what it takes over while it is open
//! (specs/shell/new-project.md, NEWPROJ-102, NEWPROJ-106, NEWPROJ-113, NEWPROJ-117 and NEWPROJ-118).

use std::fs;

use rustide_host_protocol::OfferedProjectKind;
use rustide_workspace::ProjectChoicesFile;
use serde_json::{Value, json};

use crate::{
    creation_shell::{CreationShell, NEW, listed},
    dialog_shell::{CHOOSE_OPTIONS, CREATE, DialogShell, SEARCH, SELECT_KIND, SET_FILTER, SET_LOCATION, SET_PROJECT_NAME, SET_SOLUTION, offered},
    new_project_shell::succeeded,
};

/// The group of the console program that the user has installed.
const OWN_GROUP: &str = "Own.Console";

/// Returns the kinds of the tests with one of the user's behind the first, which has the short name and the language of that one.
fn with_a_double() -> Vec<OfferedProjectKind> {
    let mut kinds = offered();
    let own = kinds.first().cloned().map(|kind| OfferedProjectKind { group: OWN_GROUP.to_owned(), name: "Console of the River".to_owned(), ..kind });
    kinds.splice(1..1, own);
    kinds
}

/// Returns a shell in which a library was created for a person in the folder `Shop/New` while the dialog was open, after `prepare` has done its part on the
/// second page.
fn created_beside_the_dialog(prepare: impl FnOnce(&DialogShell) -> Result<(), String>) -> Result<DialogShell, String> {
    let dialog = DialogShell::new()?;
    dialog.open(NEW)?;
    dialog.go_to_place()?;
    prepare(&dialog)?;
    let place = dialog.creation.path("Shop/New");
    dialog.creation.begin(false, NEW, &[("kind", "classlib"), ("name", "Gate"), ("location", &place), ("sameDirectory", "true")])?;
    let (mut listing, request) = dialog.creation.listing_host()?;
    listing.send(&listed(request.request_id, offered())).map_err(|error| error.to_string())?;
    dialog.creation.asked_to_create()?.create();
    let ended = dialog.creation.ended();
    if ended.get("result") == Some(&succeeded()) { Ok(dialog) } else { Err(ended.to_string()) }
}

/// Covers NEWPROJ-102 and NEWPROJ-117: of two kinds with the same short name and language the chosen one is created, and is the one that was used last.
#[test]
fn create_when_two_kinds_share_a_short_name_should_create_the_chosen_one() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.run(NEW, &[]);
    dialog.tell(with_a_double()).expect("the kinds are asked for");
    let groups = [0, 1, 2].map(|index| dialog.field(&format!("/kinds/{index}/group")));
    dialog.act(SELECT_KIND, &[("kind", "console"), ("language", "C#"), ("group", OWN_GROUP)]).expect("the kind is there");
    let selected = dialog.field("/selectedKind/group");
    dialog.go_to_place().expect("the second page opens");
    dialog.act(CHOOSE_OPTIONS, &[]).expect("the third page opens");
    dialog.looked_for_options().expect("the place can be used");

    // Act
    dialog.act(CREATE, &[]).expect("the project can be created");
    let (mut listing, request) = dialog.creation.listing_host().expect("the kinds are asked for");
    listing.send(&listed(request.request_id, with_a_double())).expect("the kinds can be told");
    let mut creating = dialog.creation.asked_to_create().expect("the project is asked for");
    let group = creating.request.group.clone();
    creating.create();
    dialog.creation.ended();

    // Assert
    dialog.run(NEW, &[]);
    dialog.tell(with_a_double()).expect("the kinds are asked for");
    assert_eq!(groups, [json!("River.console"), json!(OWN_GROUP), Value::Null], "only a kind with a double needs its group");
    assert_eq!((selected, group.as_str()), (json!(OWN_GROUP), OWN_GROUP));
    assert_eq!(dialog.field("/usedKinds"), json!([{ "kind": "console", "language": "C#", "group": OWN_GROUP }]));
}

/// Covers NEWPROJ-118: the label says "Visual Basic", the search finds both forms, and the filter is set with the short one.
#[test]
fn dialog_when_a_kind_is_for_visual_basic_should_write_its_language_out() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.run(NEW, &[]);
    let mut kinds = offered();
    let basic = kinds.first().cloned().map(|kind| OfferedProjectKind { language: Some("VB".to_owned()), ..kind });
    kinds.extend(basic);
    dialog.tell(kinds).expect("the kinds are asked for");

    for text in ["visual basic", "vb"] {
        // Act
        dialog.act(SEARCH, &[("text", text)]).expect("the search runs");

        // Assert
        assert_eq!(dialog.shown(), ["console VB"], "case: {text}");
        assert_eq!(dialog.field("/kinds/0/labels/0"), json!("Visual Basic"), "case: {text}");
    }
    dialog.act(SEARCH, &[("text", "")]).expect("the search runs");
    dialog.act(SET_FILTER, &[("filter", "language"), ("value", "VB")]).expect("the filter has the value");
    assert_eq!(dialog.shown(), ["console VB"]);
}

/// Covers NEWPROJ-106: another location has other names that are taken, so the number of a suggested name is sought again there, and a typed name stays.
#[test]
fn set_location_when_the_name_is_taken_there_should_change_only_a_suggested_one() {
    for (case, typed, expected) in [("suggested", None, "ConsoleApp2"), ("typed", Some("ConsoleApp1"), "ConsoleApp1")] {
        // Arrange
        let dialog = DialogShell::new().expect("the shell can be set up");
        dialog.creation.shell.files.write("Full/ConsoleApp1/ConsoleApp1/River.txt", "water");
        dialog.open(NEW).expect("the dialog opens");
        dialog.go_to_place().expect("the second page opens");
        if let Some(name) = typed {
            dialog.act(SET_PROJECT_NAME, &[("text", name)]).expect("the box is there");
        }

        // Act
        dialog.act(SET_LOCATION, &[("text", &dialog.creation.path("Full"))]).expect("the box is there");
        dialog.looked().expect("the disk answers");
        let there = dialog.field("/place/projectName");
        dialog.act(SET_LOCATION, &[("text", &dialog.creation.path("Free"))]).expect("the box is there");
        dialog.looked().expect("the disk answers");

        // Assert
        assert_eq!((there, dialog.field("/place/projectName")), (json!(expected), json!("ConsoleApp1")), "case: {case}");
    }
}

/// Covers NEWPROJ-106: the number is also sought again when the project goes to a new solution after all.
#[test]
fn set_solution_when_it_is_a_new_one_again_should_suggest_the_first_name_again() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.use_kind(false, ("console", "C#"), "ConsoleApp1").expect("the project is created");
    dialog.open(NEW).expect("the dialog opens");
    dialog.go_to_place().expect("the second page opens");
    dialog.act(SET_SOLUTION, &[("solution", "open")]).expect("a solution is open");
    dialog.looked().expect("the disk answers");

    // Act
    dialog.act(SET_SOLUTION, &[("solution", "new")]).expect("there is a choice");
    dialog.looked().expect("the disk answers");

    // Assert
    assert_eq!(dialog.field("/place/projectName"), json!("ConsoleApp1"));
}

/// Covers NEWPROJ-113: what is remembered while the dialog is open, as when its file was read late, is taken over, unless the user has changed it.
#[test]
fn dialog_when_a_place_is_remembered_while_it_is_open_should_take_it_unless_changed() {
    // Arrange
    let untouched = |_: &DialogShell| Ok(());
    let changed = |dialog: &DialogShell| dialog.act(SET_LOCATION, &[("text", &dialog.creation.path("Mine"))]);

    // Act
    let untouched = created_beside_the_dialog(untouched).expect("the project is created");
    let changed = created_beside_the_dialog(changed).expect("the project is created");

    // Assert
    let remembered = json!(untouched.creation.path("Shop/New"));
    assert_eq!((untouched.field("/place/location"), untouched.field("/place/isSameDirectory")), (remembered, json!(true)));
    let locations = json!([changed.creation.path("Shop/New")]);
    assert_eq!((changed.field("/place/location"), changed.field("/place/locations")), (json!(changed.creation.path("Mine")), locations));
    assert_eq!(changed.field("/place/isSameDirectory"), json!(true), "only the location was changed");
}

/// Covers NEWPROJ-113: a creation that could not be written is written with the next one, and stays in the dialog meanwhile.
#[test]
fn dialog_when_a_creation_could_not_be_written_should_write_it_with_the_next_one() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let file = ProjectChoicesFile::new(folder.path());
    fs::write(file.path(), r#"{ "format": 99 }"#).expect("the file can be written");
    let dialog = DialogShell { creation: CreationShell::with_choices_in(folder.path()).expect("the shell can be set up") };
    dialog.creation.settle();
    dialog.use_kind(false, ("classlib", "C#"), "One").expect("the project is created");
    fs::remove_file(file.path()).expect("the file is there");

    // Act
    dialog.use_kind(false, ("console", "F#"), "Two").expect("the project is created");

    // Assert
    dialog.creation.settle();
    let written: Vec<String> = file.read().expect("the file can be read").kinds.into_iter().map(|used| used.kind).collect();
    dialog.open(NEW).expect("the dialog opens");
    assert_eq!(written, ["console", "classlib"]);
    assert_eq!(dialog.used(), ["console F#", "classlib C#"]);
}
