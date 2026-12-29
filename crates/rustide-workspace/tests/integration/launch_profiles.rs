//! Integration tests for [`LaunchProfiles`]: the files with the launch profiles of a solution (REFS-044, REFS-061 to REFS-063).

use std::{
    cell::Cell,
    fs, io,
    path::{Path, PathBuf},
};

use rustide_workspace::{
    LaunchAction, LaunchProfile, LaunchProfileChange, LaunchProfileKey, LaunchProfiles, LaunchProfilesError, SolutionSaves, TextFileError,
};
use tempfile::TempDir;

/// A file with two profiles, fields that nobody knows at every level, and entries that make no sense, laid out as Rustide writes it.
const RICH: &str = r#"[
  {
    "Version": 7,
    "Name": "Both",
    "Projects": [
      {
        "Zone": "z",
        "Path": "Api\\Api.csproj",
        "Action": "Start",
        "Extra": {
          "b": 1,
          "a": [
            null,
            true
          ]
        }
      },
      {
        "Path": "Web/Web.csproj",
        "Action": "StartWithoutDebugging"
      },
      {
        "Path": "Odd\\Odd.csproj",
        "Action": "Juggle"
      }
    ],
    "After": "x"
  },
  "not a profile",
  {
    "Name": "Empty",
    "Projects": []
  }
]
"#;

/// A folder with a solution, whose files of launch profiles the tests write and read.
struct Solution {
    /// The folder.
    folder: TempDir,
    /// The files under test.
    profiles: LaunchProfiles,
}

impl Solution {
    /// Creates the folder.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    fn new() -> io::Result<Self> {
        let folder = tempfile::tempdir()?;
        let profiles = LaunchProfiles::of_solution(&folder.path().join("Shop.sln"));
        Ok(Self { folder, profiles })
    }

    /// Creates the folder with `text` as the file that is not shared.
    ///
    /// # Errors
    ///
    /// Returns why it could not be created.
    fn with_own(text: &str) -> io::Result<Self> {
        let solution = Self::new()?;
        solution.write(false, text)?;
        Ok(solution)
    }

    /// Returns where the file is that is shared, or the other one.
    fn path(&self, is_shared: bool) -> PathBuf {
        self.folder.path().join(if is_shared { "Shop.slnLaunch" } else { "Shop.slnLaunch.user" })
    }

    /// Returns the path of the project `name`.
    fn project(&self, name: &str) -> PathBuf {
        self.folder.path().join(name).join(format!("{name}.csproj"))
    }

    /// Writes `text` as one of the files.
    ///
    /// # Errors
    ///
    /// Returns why it could not be written.
    fn write(&self, is_shared: bool, text: &str) -> io::Result<()> {
        fs::write(self.path(is_shared), text)
    }

    /// Returns the text of one of the files, empty when it cannot be read.
    fn text(&self, is_shared: bool) -> String {
        fs::read_to_string(self.path(is_shared)).unwrap_or_default()
    }

    /// Makes `change`.
    fn apply(&self, change: &LaunchProfileChange) -> Result<LaunchProfileKey, LaunchProfilesError> {
        self.profiles.apply(change, &SolutionSaves::default(), &|_| Ok(()))
    }

    /// Returns the profiles of the file that is not shared, none when it cannot be read.
    fn own(&self) -> Vec<LaunchProfile> {
        self.profiles.read().own.unwrap_or_default()
    }

    /// Returns the names in the file that is not shared.
    fn own_names(&self) -> Vec<String> {
        self.own().into_iter().map(|profile| profile.key.name).collect()
    }
}

/// Returns the key of the profile `name` that is not shared.
fn own_key(name: &str) -> LaunchProfileKey {
    LaunchProfileKey { name: name.to_owned(), is_shared: false }
}

/// Returns the line breaks of `text` as `\n`.
fn with_line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// Covers REFS-044.
#[test]
fn read_when_there_are_no_files_should_return_no_profiles() {
    // Arrange
    let solution = Solution::new().expect("the folder can be made");

    // Act
    let read = solution.profiles.read();

    // Assert
    assert_eq!((read.shared, read.own), (Ok(Vec::new()), Ok(Vec::new())));
}

/// Covers REFS-044 and REFS-061: paths are written with either slash, and what makes no sense is left out.
#[test]
fn read_when_the_file_has_unknown_parts_should_return_what_makes_sense_in_order() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");

    // Act
    let profiles = solution.own();

    // Assert
    let names: Vec<&str> = profiles.iter().map(|profile| profile.key.name.as_str()).collect();
    assert_eq!(names, ["Both", "Empty"]);
    let projects: Vec<(PathBuf, LaunchAction)> = profiles[0].projects.iter().map(|project| (project.path.clone(), project.action)).collect();
    assert_eq!(projects, [(solution.project("Api"), LaunchAction::Start), (solution.project("Web"), LaunchAction::StartWithoutDebugging)]);
}

/// Covers REFS-061: a broken file is told and never written.
#[test]
fn apply_when_the_file_is_broken_should_fail_and_leave_it() {
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let large = format!("[{}]", " ".repeat(5 * 1024 * 1024));
    let cases = [("no JSON", "[{ nonsense"), ("an object", "{}"), ("cut off", "[{\"Name\": \"A\""), ("nested too deep", &deep), ("too large", &large)];
    for (case, text) in cases {
        // Arrange
        let solution = Solution::with_own(text).expect("the folder can be made");

        // Act
        let read = solution.profiles.read();
        let applied = solution.apply(&LaunchProfileChange::Create { name: None, is_shared: false });

        // Assert
        assert!(read.own.is_err(), "case: {case}");
        assert_eq!(read.shared, Ok(Vec::new()), "case: {case}");
        assert_eq!(applied.err(), read.own.err(), "case: {case}");
        assert!(solution.text(false) == text, "the file was written, case: {case}");
    }
}

/// Covers REFS-061: only an ordinary file is read.
#[test]
fn read_when_a_folder_has_the_name_should_return_an_error() {
    // Arrange
    let solution = Solution::new().expect("the folder can be made");
    fs::create_dir_all(solution.path(true)).expect("the folder can be created");

    // Act
    let read = solution.profiles.read();

    // Assert
    assert!(matches!(read.shared, Err(LaunchProfilesError::Unreadable { .. })), "unexpected result: {:?}", read.shared);
}

/// Covers REFS-061: paths that lead elsewhere are only names.
#[test]
fn read_when_paths_lead_outside_should_return_them_without_opening_them() {
    // Arrange
    let text = r#"[{"Name":"A","Projects":[{"Path":"..\\..\\Out\\Out.csproj","Action":"Start"},{"Path":"\\\\nowhere.invalid\\share\\X.csproj","Action":"Start"},{"Path":"","Action":"Start"}]}]"#;
    let solution = Solution::with_own(text).expect("the folder can be made");

    // Act
    let profiles = solution.own();

    // Assert
    assert_eq!(profiles[0].projects.len(), 2);
    assert!(!profiles[0].projects[0].path.starts_with(solution.folder.path()));
}

/// Covers REFS-061: an empty file has no profiles, and its signature stays when it is written.
#[test]
fn apply_when_the_file_is_empty_but_for_its_signature_should_keep_the_signature() {
    // Arrange
    let solution = Solution::with_own("\u{feff}").expect("the folder can be made");

    // Act
    let created = solution.apply(&LaunchProfileChange::Create { name: Some("One".to_owned()), is_shared: false });

    // Assert
    assert_eq!(created, Ok(own_key("One")));
    assert!(solution.text(false).starts_with('\u{feff}'));
    assert_eq!(solution.own_names(), ["One"]);
}

/// Covers REFS-044 and REFS-061: what Rustide does not know stays, in its order.
#[test]
fn apply_when_an_action_changes_should_change_nothing_else_in_the_file() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");
    let change =
        LaunchProfileChange::SetAction { profile: own_key("Both"), project: solution.project("Api"), action: Some(LaunchAction::StartWithoutDebugging) };

    // Act
    let applied = solution.apply(&change);

    // Assert
    assert_eq!(applied, Ok(own_key("Both")));
    assert_eq!(solution.text(false), RICH.replacen("\"Start\"", "\"StartWithoutDebugging\"", 1));
}

/// Covers REFS-061: the line breaks of the file stay.
#[test]
fn apply_when_the_file_has_other_line_breaks_should_keep_them() {
    // Arrange
    let solution = Solution::with_own(&RICH.replace('\n', "\r\n")).expect("the folder can be made");

    // Act
    let applied = solution.apply(&LaunchProfileChange::Delete { profile: own_key("Empty") });

    // Assert
    assert_eq!(applied, Ok(own_key("Empty")));
    let text = solution.text(false);
    assert_eq!(text.matches('\n').count(), text.matches("\r\n").count());
    assert!(text.contains("not a profile"));
    assert_eq!(solution.own_names(), ["Both"]);
}

/// Covers REFS-044: the format is the documented one, with paths from the folder of the solution.
#[test]
fn apply_when_a_profile_is_made_should_write_the_documented_format() {
    // Arrange
    let solution = Solution::new().expect("the folder can be made");
    let key = LaunchProfileKey { name: "Team".to_owned(), is_shared: true };
    let act = |project: &str, action| LaunchProfileChange::SetAction { profile: key.clone(), project: solution.project(project), action };

    // Act
    let created = solution.apply(&LaunchProfileChange::Create { name: Some("Team".to_owned()), is_shared: true });
    let started = solution.apply(&act("Api", Some(LaunchAction::Start)));
    let beside = solution.apply(&act("Web", Some(LaunchAction::StartWithoutDebugging)));
    let taken_out = solution.apply(&act("Web", None)).and_then(|_| solution.apply(&act("Web", Some(LaunchAction::StartWithoutDebugging))));

    // Assert
    assert_eq!([created, started, beside, taken_out], [Ok(key.clone()), Ok(key.clone()), Ok(key.clone()), Ok(key.clone())]);
    let expected = "[\n  {\n    \"Name\": \"Team\",\n    \"Projects\": [\n      {\n        \"Path\": \"Api\\\\Api.csproj\",\n        \"Action\": \"Start\"\n      },\n      {\n        \"Path\": \"Web\\\\Web.csproj\",\n        \"Action\": \"StartWithoutDebugging\"\n      }\n    ]\n  }\n]\n";
    assert_eq!(with_line_feeds(&solution.text(true)), expected);
    assert!(!solution.path(false).exists());
}

/// Covers REFS-043 and REFS-063: names that nobody gave differ from all others.
#[test]
fn apply_when_no_name_is_given_should_number_the_new_profiles() {
    // Arrange
    let solution = Solution::new().expect("the folder can be made");
    let create = |is_shared| LaunchProfileChange::Create { name: None, is_shared };

    // Act
    let names: Vec<String> =
        [false, true, false].into_iter().map(|is_shared| solution.apply(&create(is_shared)).expect("a profile can be made").name).collect();
    let copied = solution.apply(&LaunchProfileChange::Copy { profile: own_key("New Profile (2)"), name: None });

    // Assert
    assert_eq!(names, ["New Profile", "New Profile (1)", "New Profile (2)"]);
    assert_eq!(copied, Ok(own_key("New Profile (2) (1)")));
}

/// Covers REFS-059: a copy has everything that is in the original.
#[test]
fn apply_when_a_profile_is_copied_should_copy_what_nobody_knows_too() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");

    // Act
    let copied = solution.apply(&LaunchProfileChange::Copy { profile: own_key("Both"), name: Some("Second".to_owned()) });

    // Assert
    assert_eq!(copied, Ok(own_key("Second")));
    assert_eq!(solution.text(false).matches("\"Extra\"").count(), 2);
    let profiles = solution.own();
    assert_eq!(profiles[0].projects, profiles[2].projects);
}

/// Covers REFS-063.
#[test]
fn apply_when_a_name_cannot_be_used_should_fail_and_write_nothing() {
    let long = "x".repeat(201);
    let cases = ["", " ", " a", "a ", "a\nb", "a\u{7}", &long, "both", "TEAM"];
    for name in cases {
        // Arrange
        let solution = Solution::with_own(RICH).expect("the folder can be made");
        solution.write(true, r#"[{"Name":"Team","Projects":[]}]"#).expect("the file can be written");
        let given = Some(name.to_owned());
        let changes = [
            LaunchProfileChange::Create { name: given.clone(), is_shared: false },
            LaunchProfileChange::Copy { profile: own_key("Empty"), name: given },
            LaunchProfileChange::Rename { profile: own_key("Empty"), new_name: name.to_owned() },
        ];

        for change in changes {
            // Act
            let applied = solution.apply(&change);

            // Assert
            let is_about_the_name = matches!(applied, Err(LaunchProfilesError::BadName | LaunchProfilesError::NameTaken { .. }));
            assert!(is_about_the_name, "case: {name:?}, {change:?}: {applied:?}");
            assert_eq!(solution.text(false), RICH, "case: {name:?}, {change:?}");
        }
    }
}

/// Covers REFS-059 and REFS-063: the letter case of a name alone can be changed.
#[test]
fn apply_when_only_the_letter_case_is_renamed_should_rename() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");

    // Act
    let renamed = solution.apply(&LaunchProfileChange::Rename { profile: own_key("Both"), new_name: "BOTH".to_owned() });

    // Assert
    assert_eq!(renamed, Ok(own_key("BOTH")));
    assert_eq!(solution.text(false), RICH.replacen("\"Both\"", "\"BOTH\"", 1));
}

/// Covers REFS-063: the second of two with one name in a file is a duplicate, and what is changed is the first.
#[test]
fn apply_when_two_profiles_have_one_name_should_change_the_first() {
    // Arrange
    let solution = Solution::with_own(r#"[{"Name":"A","Projects":[]},{"Name":"A","Mark":1,"Projects":[]}]"#).expect("the folder can be made");
    let before: Vec<bool> = solution.own().iter().map(|profile| profile.is_duplicate).collect();

    // Act
    let deleted = solution.apply(&LaunchProfileChange::Delete { profile: own_key("A") });

    // Assert
    assert_eq!(before, [false, true]);
    assert_eq!(deleted, Ok(own_key("A")));
    assert!(solution.text(false).contains("Mark"));
}

/// Covers REFS-059: sharing moves the whole entry to the other file.
#[test]
fn apply_when_a_profile_is_shared_should_move_it_as_it_is() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");

    // Act
    let shared = solution.apply(&LaunchProfileChange::Share { profile: own_key("Both"), is_shared: true });

    // Assert
    assert_eq!(shared, Ok(LaunchProfileKey { name: "Both".to_owned(), is_shared: true }));
    assert!(solution.text(true).contains("\"Extra\"") && solution.text(true).contains("Juggle"));
    assert_eq!(solution.own_names(), ["Empty"]);
}

/// Covers REFS-059: nothing is lost when only the first of the two files can be written.
#[test]
fn apply_when_sharing_cannot_be_finished_should_leave_the_profile_in_both_files() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");
    let own_path = solution.path(false);
    let check = |path: &Path| if path == own_path { Err("no".to_owned()) } else { Ok(()) };

    // Act
    let shared = solution.profiles.apply(&LaunchProfileChange::Share { profile: own_key("Both"), is_shared: true }, &SolutionSaves::default(), &check);

    // Assert
    assert!(matches!(shared, Err(LaunchProfilesError::LeftInBoth { .. })), "unexpected result: {shared:?}");
    assert_eq!(solution.text(false), RICH);
    assert!(solution.text(true).contains("\"Both\""));
}

/// Covers REFS-042 and REFS-059: the order of starting, in which entries that make no sense keep their place.
#[test]
fn apply_when_a_project_is_moved_should_put_it_at_the_position() {
    for (project, position, expected) in [("A", 3, ["B", "C", "A"]), ("C", 1, ["C", "A", "B"]), ("B", 2, ["A", "B", "C"]), ("A", 2, ["B", "A", "C"])] {
        // Arrange
        let entries: Vec<String> = ["A", "B", "C"].iter().map(|name| format!(r#"{{"Path":"{name}\\{name}.csproj","Action":"Start"}}"#)).collect();
        let solution = Solution::with_own(&format!(r#"[{{"Name":"P","Projects":[5,{}]}}]"#, entries.join(","))).expect("the folder can be made");

        // Act
        let moved = solution.apply(&LaunchProfileChange::Move { profile: own_key("P"), project: solution.project(project), position });

        // Assert
        assert_eq!(moved, Ok(own_key("P")), "case: {project} to {position}");
        let order: Vec<PathBuf> = solution.own()[0].projects.iter().map(|started| started.path.clone()).collect();
        assert_eq!(order, expected.map(|name| solution.project(name)), "case: {project} to {position}");
    }
}

/// Covers REFS-059 and REFS-062: what is not there cannot be changed.
#[test]
fn apply_when_what_it_is_about_is_not_there_should_fail_and_write_nothing() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");
    let (gone, api) = (own_key("Gone"), solution.project("Api"));
    let cases = [
        LaunchProfileChange::Delete { profile: gone.clone() },
        LaunchProfileChange::Rename { profile: gone.clone(), new_name: "X".to_owned() },
        LaunchProfileChange::Copy { profile: gone.clone(), name: None },
        LaunchProfileChange::Share { profile: gone.clone(), is_shared: true },
        LaunchProfileChange::SetAction { profile: gone, project: api.clone(), action: None },
        LaunchProfileChange::Move { profile: own_key("Empty"), project: api.clone(), position: 1 },
        LaunchProfileChange::Move { profile: own_key("Both"), project: api.clone(), position: 0 },
        LaunchProfileChange::Move { profile: own_key("Both"), project: api, position: 3 },
    ];
    for change in cases {
        // Act
        let applied = solution.apply(&change);

        // Assert
        let is_missing =
            matches!(applied, Err(LaunchProfilesError::NoProfile { .. } | LaunchProfilesError::NoProject | LaunchProfilesError::NoPosition { .. }));
        assert!(is_missing, "case: {change:?}: {applied:?}");
        assert_eq!(solution.text(false), RICH, "case: {change:?}");
        assert!(!solution.path(true).exists(), "case: {change:?}");
    }
}

/// Covers REFS-059 and REFS-062: what another program adds to the one file while the other is written stays.
#[test]
fn apply_when_another_program_writes_while_a_profile_is_shared_should_keep_what_it_wrote() {
    // Arrange
    let solution = Solution::with_own(r#"[{"Name":"Mine","Projects":[]}]"#).expect("the folder can be made");
    let has_written = Cell::new(false);
    let write_first = |_: &Path| {
        if !has_written.replace(true) {
            solution.write(false, r#"[{"Name":"Mine","Projects":[]},{"Name":"Theirs","Projects":[]}]"#).expect("the file can be written");
        }
        Ok(())
    };

    // Act
    let applied = solution.profiles.apply(&LaunchProfileChange::Share { profile: own_key("Mine"), is_shared: true }, &SolutionSaves::default(), &write_first);

    // Assert
    assert_eq!(applied, Ok(LaunchProfileKey { name: "Mine".to_owned(), is_shared: true }));
    assert_eq!(solution.own_names(), ["Theirs"]);
}

/// Covers REFS-065: whoever may not write the file changes nothing.
#[test]
fn apply_when_the_check_refuses_should_fail_with_its_reason() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");

    // Act
    let applied =
        solution.profiles.apply(&LaunchProfileChange::Delete { profile: own_key("Both") }, &SolutionSaves::default(), &|_| Err("not yours".to_owned()));

    // Assert
    let error = applied.expect_err("the change is refused");
    assert!(matches!(&error, LaunchProfilesError::Unwritable { source: TextFileError::Unwritable { .. }, .. }), "unexpected error: {error:?}");
    assert!(error.to_string().contains("not yours"));
    assert_eq!(solution.text(false), RICH);
}

/// Covers REFS-061 and REFS-064: a disk that cannot be written.
#[test]
fn apply_when_the_file_cannot_be_written_should_fail_and_leave_it() {
    // Arrange
    let solution = Solution::new().expect("the folder can be made");
    let in_the_way = solution.folder.path().join("file");
    fs::write(&in_the_way, "").expect("the file can be written");
    let profiles = LaunchProfiles::of_solution(&in_the_way.join("Shop.sln"));

    // Act
    let applied = profiles.apply(&LaunchProfileChange::Create { name: None, is_shared: true }, &SolutionSaves::default(), &|_| Ok(()));

    // Assert
    assert!(matches!(applied, Err(LaunchProfilesError::Unwritable { .. } | LaunchProfilesError::Unreadable { .. })), "unexpected result: {applied:?}");
}

/// Covers REFS-067: changes that build on one another, in both files, are made together.
#[test]
fn apply_all_when_the_changes_build_on_one_another_should_make_all_of_them() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");
    let new = own_key("New");
    let changes = [
        LaunchProfileChange::Create { name: Some("New".to_owned()), is_shared: false },
        LaunchProfileChange::SetAction { profile: new.clone(), project: solution.project("Api"), action: Some(LaunchAction::Start) },
        LaunchProfileChange::Delete { profile: own_key("Empty") },
        LaunchProfileChange::Rename { profile: new, new_name: "Empty".to_owned() },
        LaunchProfileChange::Share { profile: own_key("Empty"), is_shared: true },
        LaunchProfileChange::Copy { profile: own_key("Both"), name: Some("Third".to_owned()) },
    ];

    // Act
    let applied = solution.profiles.apply_all(&changes, &SolutionSaves::default(), &|_| Ok(()));

    // Assert
    let shared_key = LaunchProfileKey { name: "Empty".to_owned(), is_shared: true };
    assert_eq!(applied, Ok(vec![own_key("New"), own_key("New"), own_key("Empty"), own_key("Empty"), shared_key.clone(), own_key("Third")]));
    assert_eq!(solution.own_names(), ["Both", "Third"]);
    let shared = solution.profiles.read().shared.expect("the shared file can be read");
    assert_eq!(shared.iter().map(|profile| (&profile.key, profile.projects.len())).collect::<Vec<_>>(), [(&shared_key, 1)]);
}

/// Covers REFS-067: when one change does not fit any more, neither file is written.
#[test]
fn apply_all_when_one_change_does_not_fit_should_write_nothing() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");
    let changes = [
        LaunchProfileChange::Create { name: Some("New".to_owned()), is_shared: true },
        LaunchProfileChange::Delete { profile: own_key("Both") },
        LaunchProfileChange::Rename { profile: own_key("Gone"), new_name: "Other".to_owned() },
    ];

    // Act
    let applied = solution.profiles.apply_all(&changes, &SolutionSaves::default(), &|_| Ok(()));

    // Assert
    assert_eq!(applied, Err(LaunchProfilesError::NoProfile { name: "Gone".to_owned() }));
    assert_eq!((solution.text(false).as_str(), solution.path(true).exists()), (RICH, false));
}

/// Covers REFS-067: when the second file cannot be written, the first holds again what it held.
#[test]
fn apply_all_when_the_second_file_cannot_be_written_should_put_the_first_back() {
    for is_shared in [true, false] {
        // Arrange
        let solution = Solution::with_own(RICH).expect("the folder can be made");
        let before = "\r\n [ {\"Name\":\"Team\",\"Projects\":[]} ]";
        solution.write(true, before).expect("the file can be written");
        let source = LaunchProfileKey { name: if is_shared { "Both" } else { "Team" }.to_owned(), is_shared: !is_shared };
        let source_path = solution.path(!is_shared);
        let check = |path: &Path| if path == source_path { Err("no".to_owned()) } else { Ok(()) };

        // Act
        let applied = solution.profiles.apply_all(&[LaunchProfileChange::Share { profile: source, is_shared }], &SolutionSaves::default(), &check);

        // Assert
        assert!(matches!(applied, Err(LaunchProfilesError::Unwritable { .. })), "case: {is_shared}: {applied:?}");
        assert_eq!((solution.text(false).as_str(), solution.text(true).as_str()), (RICH, before), "case: {is_shared}");
    }
}

/// Covers REFS-062 and REFS-067: what another program writes between the two files is kept, and the changes are made to it.
#[test]
fn apply_all_when_another_program_writes_between_the_files_should_make_the_changes_to_that() {
    // Arrange
    let solution = Solution::with_own(r#"[{"Name":"Mine","Projects":[]}]"#).expect("the folder can be made");
    let has_written = Cell::new(false);
    let write_first = |_: &Path| {
        if !has_written.replace(true) {
            solution.write(false, r#"[{"Name":"Mine","Projects":[]},{"Name":"Theirs","Projects":[]}]"#).expect("the file can be written");
        }
        Ok(())
    };

    // Act
    let applied =
        solution.profiles.apply_all(&[LaunchProfileChange::Share { profile: own_key("Mine"), is_shared: true }], &SolutionSaves::default(), &write_first);

    // Assert
    assert_eq!(applied, Ok(vec![LaunchProfileKey { name: "Mine".to_owned(), is_shared: true }]));
    let shared = solution.profiles.read().shared.expect("the shared file can be read");
    assert_eq!((solution.own_names(), shared.len()), (vec!["Theirs".to_owned()], 1));
}

/// Covers REFS-061 and REFS-067: a broken file only stops the changes that are about it.
#[test]
fn apply_all_when_the_other_file_is_broken_should_change_the_one_that_is_not() {
    // Arrange
    let solution = Solution::with_own(RICH).expect("the folder can be made");
    solution.write(true, "{").expect("the file can be written");
    let create = |is_shared| LaunchProfileChange::Create { name: Some("New".to_owned()), is_shared };

    // Act
    let results = [false, true].map(|is_shared| solution.profiles.apply_all(&[create(is_shared)], &SolutionSaves::default(), &|_| Ok(())));

    // Assert
    assert!(matches!(results, [Ok(_), Err(LaunchProfilesError::NotProfiles { .. })]), "unexpected results: {results:?}");
    assert_eq!((solution.own_names().last().map(String::as_str), solution.text(true).as_str()), (Some("New"), "{"));
}

/// Covers REFS-068: the named projects are put in order, and everything else in the list keeps its place.
#[test]
fn apply_when_projects_are_ordered_should_leave_the_places_of_all_others() {
    // Arrange
    let entry = |name: &str| format!(r#"{{"Path":"{name}\\{name}.csproj","Action":"Start"}}"#);
    let text = format!(r#"[{{"Name":"P","Projects":[5,{},{},{},{}]}}]"#, entry("A"), entry("Gone"), entry("B"), entry("C"));
    let solution = Solution::with_own(&text).expect("the folder can be made");
    let projects = ["C", "Unknown", "A", "B"].map(|name| solution.project(name)).to_vec();

    // Act
    let ordered = solution.apply(&LaunchProfileChange::Order { profile: own_key("P"), projects });

    // Assert
    assert_eq!(ordered, Ok(own_key("P")));
    let order: Vec<PathBuf> = solution.own()[0].projects.iter().map(|started| started.path.clone()).collect();
    assert_eq!(order, ["C", "Gone", "A", "B"].map(|name| solution.project(name)));
}

/// Covers REFS-063: what the page asks of a name before it is written.
#[test]
fn check_name_when_the_name_is_taken_or_wrong_should_say_which() {
    // Arrange
    let taken = ["Both".to_owned()];
    let cases = [
        ("free", "Other", Ok(())),
        ("taken but for the letter case", "BOTH", Err(LaunchProfilesError::NameTaken { name: "BOTH".to_owned() })),
        ("empty", "", Err(LaunchProfilesError::BadName)),
        ("a space at the end", "Other ", Err(LaunchProfilesError::BadName)),
    ];

    for (case, name, expected) in cases {
        // Act
        let checked = LaunchProfiles::check_name(name, &taken);

        // Assert
        assert_eq!(checked, expected, "case: {case}");
    }
}

/// Covers REFS-043 and REFS-059: the names that a new profile and a copy get.
#[test]
fn free_name_when_names_are_taken_should_number_them() {
    // Arrange
    let taken = ["New Profile".to_owned(), "Both".to_owned(), "both (1)".to_owned()];

    // Act
    let names = [LaunchProfiles::free_name(None, &[]), LaunchProfiles::free_name(None, &taken), LaunchProfiles::free_name(Some("Both"), &taken)];

    // Assert
    assert_eq!(names, ["New Profile", "New Profile (1)", "Both (2)"]);
}
