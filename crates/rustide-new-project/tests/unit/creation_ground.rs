//! Unit tests for [`CreationGround`].

use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

use gpui::TestAppContext;
use rustide_commands::CommandOrigin;
use rustide_host_protocol::{ProjectCreationPlannedNotification, RequestId};
use rustide_user_interface::FileAccess;
use tempfile::TempDir;

use crate::{
    creation_ground::{CreationGround, is_there},
    wanted_creation::{SolutionPlace, WantedCreation},
};

/// Returns what a person may use.
fn everything() -> FileAccess {
    TestAppContext::single().update(|app| FileAccess::of(app, CommandOrigin::User))
}

/// Returns the project `Gate` for the new solution `River` in `folder`.
fn gate(folder: &TempDir) -> WantedCreation {
    let solution = folder.path().join("River");
    WantedCreation {
        kind: "console".to_owned(),
        language: None,
        group: None,
        framework: None,
        name: "Gate".to_owned(),
        project_folder: solution.join("Gate"),
        options: Vec::new(),
        solution: SolutionPlace::New { name: "River".to_owned(), folder: solution },
    }
}

/// Writes `mine` to the file `relative` in `folder`, whose folders are made.
fn write(folder: &TempDir, relative: &str) {
    let path = folder.path().join(relative);
    fs::create_dir_all(path.parent().expect("the file is in a folder")).expect("the folder can be made");
    fs::write(path, "mine").expect("the file can be written");
}

/// Covers NEWPROJ-029 and NEWPROJ-094: what the disk has decides whether anything can be created, and the reason names it.
#[test]
fn check_when_something_is_in_the_way_should_name_it() {
    let cases = [
        ("Other/a.txt", ""),
        ("River/notes.txt", ""),
        ("River/Gate/a.txt", "Gate"),
        ("River/Gate", "Gate"),
        ("River", "River"),
        ("River/River.slnx", "River.slnx"),
        ("River/River.sln", "River.sln"),
    ];
    for (file, named) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a folder can be made");
        write(&folder, file);

        // Act
        let checked = CreationGround::check(&gate(&folder), &everything());

        // Assert
        assert_eq!(checked.is_ok(), named.is_empty(), "case: {file}: {checked:?}");
        assert!(checked.err().unwrap_or_default().contains(named), "case: {file}");
    }
}

/// Covers NEWPROJ-044 and NEWPROJ-094: the open solution's file must be there and be one that can be written, and is as before.
#[test]
fn check_when_the_open_solution_cannot_be_written_should_name_its_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let file = folder.path().join("Shop.slnx");
    let mut wanted = gate(&folder);
    wanted.solution = SolutionPlace::Open { file: file.clone(), solution_folder: Vec::new() };
    let missing = CreationGround::check(&wanted, &everything());
    write(&folder, "Shop.slnx");

    // Act
    let there = CreationGround::check(&wanted, &everything());

    // Assert
    assert!(missing.expect_err("there is no file").contains("Shop.slnx"));
    assert_eq!((there, fs::read_to_string(&file).ok().as_deref()), (Ok(()), Some("mine")));
}

/// Covers NEWPROJ-095: what was there is known, also when only a folder on the way was, and a plan that names some of it is found out.
#[test]
fn note_when_something_is_there_should_know_it_and_nothing_else() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    write(&folder, "River/notes.txt");
    let place = |relative: &str| folder.path().join(relative);
    let plan = |files: &[&str]| ProjectCreationPlannedNotification {
        request_id: RequestId::new(1),
        files: files.iter().map(|file| place(file).to_string_lossy().into_owned()).collect(),
        folders: vec![place("River/Gate").to_string_lossy().into_owned()],
    };

    // Act
    let ground = CreationGround::note(&gate(&folder), &everything()).expect("nothing is in the way");

    // Assert
    let was_there = ["", "River", "River/notes.txt", "River/Gate", "River/River.slnx"].map(|relative| ground.was_there(&place(relative)));
    assert_eq!(was_there, [true, true, true, false, false]);
    assert_eq!(ground.taken_place(&plan(&["River/Gate/Gate.csproj", "River/River.slnx"])), None);
    assert!(ground.taken_place(&plan(&["River/Gate/Gate.csproj", "River/notes.txt"])).is_some_and(|taken| taken.ends_with("notes.txt")));
    assert!(ground.is_unmoved() && ground.is_usable(&everything()));
}

/// Covers NEWPROJ-095: each folder in and above those of the creation leads where it did as long as there is no link, whether it is there or not.
#[test]
fn place_of_when_no_link_is_in_the_way_should_be_the_folder_itself() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let ground = CreationGround::note(&gate(&folder), &everything()).expect("nothing is in the way");
    fs::create_dir_all(folder.path().join("River/Gate/Source")).expect("the folder can be made");

    for (relative, is_one) in [("River", true), ("River/Gate", true), ("River/Gate/Source", true), ("River/Other", true), ("Other", false)] {
        // Act
        let place = ground.place_of(&folder.path().join(relative));

        // Assert
        let name = |path: &PathBuf| path.file_name().map(OsStr::to_owned);
        assert_eq!(place.as_ref().and_then(name), Path::new(relative).file_name().filter(|_| is_one).map(OsStr::to_owned), "case: {relative}");
    }
}

/// Something is there when it is a file or a folder, and nothing below a file.
#[test]
fn is_there_when_asked_should_say_what_the_disk_has() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    write(&folder, "River/notes.txt");

    // Act
    let answers = ["River", "River/notes.txt", "River/notes.txt/inner", "Other"].map(|relative| is_there(&folder.path().join(relative)));

    // Assert
    assert_eq!(answers, [true, true, false, false]);
}
