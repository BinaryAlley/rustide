//! Integration tests for what the dialog for new projects still knows after Rustide was started again (specs/shell/new-project.md, NEWPROJ-030, NEWPROJ-112
//! and NEWPROJ-113).

use std::{fs, path::Path};

use rustide_user_interface::exit_rustide;
use rustide_workspace::{ProjectChoicesFile, UsedProjectKind};
use serde_json::{Value, json};

use crate::{
    creation_shell::{CreationShell, NEW, listed},
    dialog_shell::{DialogShell, offered},
    new_project_shell::succeeded,
};

/// Returns a Rustide that keeps in `folder` what the next dialog begins with, and has read it.
fn started_with(folder: &Path) -> Result<DialogShell, String> {
    let dialog = DialogShell { creation: CreationShell::with_choices_in(folder)? };
    dialog.creation.settle();
    Ok(dialog)
}

/// Lets a person, or an agent, create the library `Gate` with a new solution in the same directory, in the folder `Shop/New`, which is returned.
fn create_solution(dialog: &DialogShell, is_an_agents: bool) -> Result<String, String> {
    let creation = &dialog.creation;
    let place = creation.path("Shop/New");
    creation.begin(is_an_agents, NEW, &[("kind", "classlib"), ("name", "Gate"), ("location", &place), ("sameDirectory", "true")])?;
    let (mut listing, request) = creation.listing_host()?;
    listing.send(&listed(request.request_id, offered())).map_err(|error| error.to_string())?;
    creation.asked_to_create()?.create();
    if creation.ended().get("result") == Some(&succeeded()) { Ok(place) } else { Err(creation.last_creation().to_string()) }
}

/// Covers NEWPROJ-030, NEWPROJ-112 and NEWPROJ-113: the locations, the box and the kinds are there again, and Rustide exits only when they are written.
#[test]
fn dialog_when_rustide_is_started_again_should_begin_with_the_last_choices() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let first = started_with(folder.path()).expect("the shell can be set up");
    let place = create_solution(&first, false).expect("the project is created");
    first.creation.shell.context.update(exit_rustide);
    first.creation.shell.context.run_until_parked();

    // Act
    let second = started_with(folder.path()).expect("the shell can be set up");
    second.open(NEW).expect("the dialog opens");
    let used = second.used();
    second.go_to_place().expect("the second page opens");

    // Assert
    assert_eq!(used, ["classlib C#"]);
    assert_eq!((second.field("/place/location"), second.field("/place/locations")), (json!(place), json!([place])));
    assert_eq!(second.field("/place/isSameDirectory"), json!(true));
}

/// Covers NEWPROJ-113: two instances of Rustide at once lose nothing of each other, and each has all of it after its own next creation.
#[test]
fn dialog_when_two_instances_create_projects_should_have_the_kinds_of_both() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let [first, second] = [(); 2].map(|()| started_with(folder.path()).expect("the shell can be set up"));

    // Act
    first.use_kind(false, ("classlib", "C#"), "One").expect("the project is created");
    second.use_kind(false, ("console", "F#"), "Two").expect("the project is created");

    // Assert
    second.open(NEW).expect("the dialog opens");
    assert_eq!(second.used(), ["console F#", "classlib C#"]);
}

/// Covers NEWPROJ-089 and NEWPROJ-113: nothing is kept of what an agent has created.
#[test]
fn dialog_when_an_agent_created_a_project_should_keep_nothing() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let dialog = started_with(folder.path()).expect("the shell can be set up");

    // Act
    create_solution(&dialog, true).expect("the project is created");

    // Assert
    assert!(!ProjectChoicesFile::new(folder.path()).path().exists());
}

/// Covers NEWPROJ-113: a file that makes no sense or that a newer Rustide wrote does not keep the dialog from working, and the latter stays as it is.
#[test]
fn dialog_when_the_file_cannot_be_used_should_remember_for_this_session() {
    let newer = r#"{ "format": 99, "kinds": "all" }"#;
    for (case, text, is_replaced) in [("broken", "{ \"format\": 1, ", true), ("newer", newer, false)] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be made");
        let file = ProjectChoicesFile::new(folder.path());
        fs::write(file.path(), text).expect("the file can be written");
        let dialog = started_with(folder.path()).expect("the shell can be set up");

        // Act
        dialog.use_kind(false, ("classlib", "C#"), "One").expect("the project is created");

        // Assert
        dialog.open(NEW).expect("the dialog opens");
        assert_eq!(dialog.used(), ["classlib C#"], "case: {case}");
        let written = file.read().map_or_default(|choices| choices.kinds);
        let expected = UsedProjectKind { kind: "classlib".to_owned(), language: Some("C#".to_owned()), group: Some("River.classlib".to_owned()) };
        assert_eq!(written, if is_replaced { vec![expected] } else { Vec::new() }, "case: {case}");
        assert_eq!(fs::read_to_string(file.path()).is_ok_and(|now| now == text), !is_replaced, "case: {case}");
        assert_ne!(dialog.state(), Value::Null, "case: {case}");
    }
}
