//! Unit tests for [`WantedCreation`].

use std::path::{Path, PathBuf};

use rustide_commands::CommandArguments;
use rustide_host_protocol::ProjectMessageLimits;
use rustide_workspace::SolutionFile;

use crate::wanted_creation::{SolutionPlace, WantedCreation};

/// Returns the folder that the tests count from. Nothing is asked of the disk.
fn root() -> PathBuf {
    if cfg!(windows) { PathBuf::from("C:\\Work") } else { PathBuf::from("/Work") }
}

/// Returns arguments with `pairs`, beside a kind, a name and a location unless `pairs` say something about them.
fn arguments(pairs: &[(&str, &str)]) -> CommandArguments {
    let location = root().to_string_lossy().into_owned();
    let usual = [("kind", "console"), ("name", "Gate"), ("location", location.as_str())];
    let others = usual.into_iter().filter(|(name, _)| !pairs.iter().any(|(given, _)| given == name));
    others.chain(pairs.iter().copied()).map(|(name, value)| (name.to_owned(), value.to_owned())).collect()
}

/// Covers NEWPROJ-023, NEWPROJ-026 and NEWPROJ-089: where the project and its new solution go.
#[test]
fn of_when_a_new_solution_is_wanted_should_work_out_the_folders() {
    let cases = [
        (Vec::new(), "Gate/Gate", "Gate", "Gate"),
        (vec![("solutionName", " River ")], "River/Gate", "River", "River"),
        (vec![("solutionName", "River"), ("sameDirectory", "true")], "Gate", "Gate", "Gate"),
        (vec![("solutionName", "River"), ("sameDirectory", "false")], "River/Gate", "River", "River"),
        (vec![("solutionName", ""), ("sameDirectory", "")], "Gate/Gate", "Gate", "Gate"),
    ];
    for (pairs, project_folder, solution_folder, solution_name) in cases {
        // Act
        let wanted = WantedCreation::of(&arguments(&pairs), None).expect("everything is given");

        // Assert
        assert_eq!(wanted.project_folder, root().join(project_folder), "case: {pairs:?}");
        assert_eq!(wanted.solution, SolutionPlace::New { name: solution_name.to_owned(), folder: root().join(solution_folder) }, "case: {pairs:?}");
        assert_eq!(wanted.places(), [root().join(project_folder), root().join(solution_folder)], "case: {pairs:?}");
        assert!(wanted.solution_folder().is_empty() && wanted.possible_solution_files().len() == 2, "case: {pairs:?}");
    }
}

/// Covers NEWPROJ-068 and NEWPROJ-089: a location counts from the folder of the open solution, which is meant without one.
#[test]
fn of_when_a_solution_is_open_should_count_from_its_folder() {
    // Arrange
    let open = root().join("Shop").join("Shop.slnx");
    let elsewhere = root().join("Else").to_string_lossy().into_owned();
    for (location, expected) in [("", "Shop/Gate"), ("New", "Shop/New/Gate"), ("../New", "New/Gate"), (elsewhere.as_str(), "Else/Gate")] {
        // Act
        let wanted = WantedCreation::of(&arguments(&[("location", location), ("folder", "Tools/Inner")]), Some(&open)).expect("everything is given");

        // Assert
        assert_eq!(wanted.project_folder, root().join(expected), "case: {location}");
        assert_eq!(wanted.places(), [root().join(expected), open.clone()], "case: {location}");
        assert_eq!((wanted.solution_folder(), wanted.possible_solution_files()), (vec!["Tools".to_owned(), "Inner".to_owned()], Vec::new()));
    }
}

/// Covers NEWPROJ-089: the first `=` ends the name of an option, whatever comes after it, and empty lines count for nothing.
#[test]
fn of_when_options_are_given_should_take_them_line_by_line() {
    // Act
    let wanted = WantedCreation::of(&arguments(&[("options", "\nFirst=1=2\r\n  \n Second =\nThird= a b ")]), None).expect("everything is given");

    // Assert
    let options: Vec<(&str, &str)> = wanted.options.iter().map(|option| (option.name.as_str(), option.value.as_str())).collect();
    assert_eq!(options, [("First", "1=2"), ("Second", ""), ("Third", " a b ")]);
}

/// Covers NEWPROJ-088 and NEWPROJ-090: each rule that is broken has its own sentence. What is past a limit is refused here, because a host would not answer.
#[test]
fn of_when_a_rule_is_broken_should_say_which() {
    let long_name = "n".repeat(ProjectMessageLimits::NAME_LENGTH + 1);
    let long_value = format!("a={}", "v".repeat(ProjectMessageLimits::TEXT_LENGTH + 1));
    let many = (0..=ProjectMessageLimits::CHOSEN_OPTION_COUNT).map(|number| format!("o{number}=1")).collect::<Vec<_>>().join("\n");
    let far = root().join("f".repeat(ProjectMessageLimits::PATH_LENGTH)).to_string_lossy().into_owned();
    let cases = [
        ("kind", " ", "kind"),
        ("name", "", "name of the project"),
        ("name", "a/b", "a/b"),
        ("name", "..", ".."),
        ("name", ".", "another folder"),
        ("solutionName", "a:b", "name of the solution"),
        ("location", "", "location"),
        ("location", "New", "location"),
        ("location", far.as_str(), "location"),
        ("options", "First", "First"),
        ("options", "=1", "=1"),
        ("options", "a=1\na=2", "twice"),
        ("options", long_value.as_str(), "too many characters"),
        ("options", many.as_str(), "at most"),
        ("framework", long_name.as_str(), "framework"),
        ("sameDirectory", "yes", "sameDirectory"),
    ];
    for (name, value, said) in cases {
        // Act
        let refused = WantedCreation::of(&arguments(&[(name, value)]), None).expect_err("a rule is broken");

        // Assert
        assert!(refused.contains(said), "case: {name}: {refused}");
    }
}

/// Covers NEWPROJ-064 and NEWPROJ-090: the open solution needs the solution folder and must not have a project of that name; a new one has nothing in the way.
#[test]
fn check_place_in_when_the_open_solution_is_in_the_way_should_refuse() {
    // Arrange
    let path = root().join("Shop").join("Shop.slnx");
    let text = "<Solution>\n  <Folder Name=\"/Tools/\" />\n  <Project Path=\"App/App.csproj\" />\n</Solution>\n";
    let open = SolutionFile::parse(&path, text).expect("the text is a solution");
    let cases = [("Gate", "Tools", true), ("Gate", "", true), ("app", "", false), ("Gate", "Nowhere", false)];
    for (name, folder, is_possible) in cases {
        let given = arguments(&[("name", name), ("folder", folder), ("location", "New")]);
        let wanted = WantedCreation::of(&given, Some(Path::new(&path))).expect("everything is given");

        // Act
        let checked = wanted.check_place_in(&open);

        // Assert
        assert_eq!(checked.err().is_none(), is_possible, "case: {name} in {folder:?}");
    }
    let new = WantedCreation::of(&arguments(&[("name", "App")]), None).expect("everything is given");
    assert_eq!(new.check_place_in(&open), Ok(()));
}
