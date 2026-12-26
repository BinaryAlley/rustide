//! Unit tests for [`PlacePage`](super::PlacePage).

use std::env;

use rustide_platform::PathSet;
use rustide_workspace::SolutionFile;

use super::{Naming, base_name};
use crate::{dialog_form::DialogPurpose, place_page::PlacePage, place_question::PlaceAnswer, remembered_places::RememberedPlaces};

/// Covers NEWPROJ-021 and NEWPROJ-106: the suggestion leaves out the folders that are there and the projects that the open solution has elsewhere.
#[test]
fn take_answer_when_the_open_solution_has_a_name_should_suggest_the_next_one() {
    // Arrange
    let folder = env::temp_dir().join("Shop");
    let path = folder.join("Shop.slnx");
    let open = SolutionFile::parse(&path, "<Solution>\n  <Project Path=\"Old/Gate2/Gate2.csproj\" />\n</Solution>\n").expect("the text is a solution");
    let mut page = PlacePage::new(&DialogPurpose::OpenSolution { solution_folder: None }, Some(path), &RememberedPlaces::default(), None);
    page.naming = Naming::Suggesting("Gate".to_owned());
    "Gate1".clone_into(&mut page.name);
    page.check(Some(&open));
    let mut taken = PathSet::default();
    taken.extend([folder.join("Gate1")]);

    // Act
    page.take_answer(PlaceAnswer::TakenNames(taken), Some(&open));

    // Assert
    assert_eq!(page.name(), "Gate3");
}

#[test]
fn base_name_when_the_kind_suggests_something_should_leave_the_number_out() {
    let cases = [
        ("a number at the end", Some("ConsoleApp1"), "ConsoleApp"),
        ("several digits", Some("River2024"), "River"),
        ("no number", Some("River"), "River"),
        ("a number inside", Some("Web2Page1"), "Web2Page"),
        ("nothing", None, "Project"),
        ("an empty text", Some(""), "Project"),
        ("only a number", Some("42"), "Project"),
        ("no name for a folder", Some("River?1"), "Project"),
        ("a way out of the folder", Some("../River1"), "Project"),
    ];
    for (case, suggested, expected) in cases {
        // Act
        let base = base_name(suggested);

        // Assert
        assert_eq!(base, expected, "case: {case}");
    }
}
