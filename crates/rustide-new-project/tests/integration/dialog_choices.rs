//! Integration tests for what the dialog for new projects suggests and offers: the name in another place, the kinds of each folder, two kinds that share a
//! name, and the question about unsaved changes (specs/shell/new-project.md, NEWPROJ-017, NEWPROJ-021, NEWPROJ-103, NEWPROJ-106 and NEWPROJ-111).

use gpui::VisualTestContext;
use rustide_host_protocol::OfferedProjectKind;
use serde_json::{Value, json};

use crate::{
    creation_shell::{ADD_NEW, NEW},
    dialog_first_page_view::{click, opened_with},
    dialog_shell::{CLOSE, DialogShell, SET_LOCATION, SET_SOLUTION, offered},
};

/// Covers NEWPROJ-021 and NEWPROJ-106: the number of a suggested name leaves out the projects of the open solution when the project goes there. It does not
/// when that is chosen on the second page: the name for a new solution stays and is wrong.
#[test]
fn set_solution_when_the_suggested_name_is_taken_there_should_suggest_another() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    dialog.use_kind(false, ("console", "C#"), "ConsoleApp1").expect("the project is created");
    dialog.open(NEW).expect("the dialog opens");
    dialog.go_to_place().expect("the second page opens");
    let of_a_new_one = dialog.field("/place/projectName");

    // Act
    dialog.act(SET_SOLUTION, &[("solution", "open")]).expect("a solution is open");
    dialog.looked().expect("the disk answers");

    // Assert
    assert_eq!(of_a_new_one, json!("ConsoleApp1"), "that folder has no such project");
    assert_eq!((dialog.field("/place/projectName"), dialog.field("/place/projectNameProblem")), (json!("ConsoleApp2"), Value::Null));
    assert_eq!(dialog.field("/canGoOn"), json!(true));
}

/// Covers NEWPROJ-103: the kinds that the same folder had the last time in this session are shown at once, also when the dialog was open for another folder in
/// between. They are not: only those of the last folder are kept.
#[test]
fn dialog_when_another_folder_was_asked_in_between_should_still_show_the_last_kinds_at_once() {
    // Arrange
    let dialog = DialogShell::new().expect("the shell can be set up");
    for id in [NEW, ADD_NEW] {
        dialog.open(id).expect("the dialog opens");
        dialog.act(CLOSE, &[]).expect("the dialog closes");
    }

    // Act
    dialog.run(NEW, &[]);

    // Assert
    assert_eq!((dialog.shown().len(), dialog.field("/isListing")), (offered().len(), json!(true)));
}

/// Covers NEWPROJ-017: a click selects the row that was clicked, also when a kind that the user has installed has the short name and the language of another
/// one. It selects the first of the two, so the other can never be chosen.
#[test]
fn list_when_two_kinds_share_a_short_name_should_select_the_clicked_one() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    dialog.creation.shell.open_window();
    dialog.run(NEW, &[]);
    let mut kinds = offered();
    let own = kinds.first().cloned().map(|kind| OfferedProjectKind {
        group: "Own.Console".to_owned(),
        name: "Console of the River".to_owned(),
        suggested_name: Some("River1".to_owned()),
        ..kind
    });
    kinds.splice(1..1, own);
    dialog.tell(kinds).expect("the kinds are asked for");
    let context = &dialog.creation.shell.context;
    context.run_until_parked();
    let handle = context.windows().last().copied().expect("the window is open");
    let mut window = VisualTestContext::from_window(handle, context);

    // Act
    let is_there = click(&mut window, "project-kinds-row-1", 1);
    dialog.go_to_place().expect("the second page opens");

    // Assert
    assert!(is_there);
    assert_eq!(dialog.field("/place/projectName"), json!("River1"));
}

/// Covers NEWPROJ-106: what was typed as the location while the disk was asked about another one counts, and the answer to the other one does not.
#[test]
fn set_location_when_it_changes_while_the_disk_is_asked_should_count_the_last_one() {
    // Arrange
    let mut dialog = DialogShell::new().expect("the shell can be set up");
    dialog.creation.shell.files.write("Full/ConsoleApp1/ConsoleApp1/River.txt", "water");
    opened_with(&mut dialog, NEW).expect("the window opens");
    dialog.go_to_place().expect("the second page opens");
    let (full, free) = (dialog.creation.path("Full"), dialog.creation.path("Free"));

    // Act
    dialog.act(SET_LOCATION, &[("text", &full)]).expect("the box is there");
    dialog.act(SET_LOCATION, &[("text", &free)]).expect("the box is there");
    dialog.looked().expect("the disk answers");

    // Assert
    assert_eq!((dialog.field("/place/location"), dialog.field("/place/folderProblem")), (json!(free), Value::Null));
    assert_eq!(dialog.field("/canGoOn"), json!(true));
}
