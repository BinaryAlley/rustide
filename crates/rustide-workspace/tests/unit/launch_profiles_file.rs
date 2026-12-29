//! Unit tests for [`LaunchProfilesFile`]: what happens when another program writes the file at the same time (REFS-062).

use std::{cell::Cell, fs};

use crate::{LaunchProfilesError, SolutionSaves, launch_profiles_file::LaunchProfilesFile, ordered_json::OrderedJson};

/// Covers REFS-062: what another program writes between the reading and the writing stays, and the change is made to that.
#[test]
fn change_when_another_program_writes_meanwhile_should_make_the_change_to_that() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = LaunchProfilesFile::new(&folder.path().join("Shop.sln"), false);
    fs::write(file.path(), r#"["mine"]"#).expect("the file can be written");
    let has_written = Cell::new(false);

    // Act
    let changed = file.change(&SolutionSaves::default(), &|_| Ok(()), |entries| {
        if !has_written.replace(true) {
            fs::write(file.path(), r#"["mine","theirs"]"#).expect("the file can be written");
        }
        entries.push(OrderedJson::text("new"));
        Ok(())
    });

    // Assert
    assert_eq!(changed, Ok(()));
    let entries = file.entries().expect("the file can be read");
    assert_eq!(entries.iter().filter_map(OrderedJson::as_text).collect::<Vec<_>>(), ["mine", "theirs", "new"]);
}

/// Covers REFS-062: a file that never holds still is given up, with what the other program wrote in it.
#[test]
fn change_when_another_program_never_stops_writing_should_give_up() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = LaunchProfilesFile::new(&folder.path().join("Shop.sln"), true);
    let count = Cell::new(0_u32);

    // Act
    let changed = file.change(&SolutionSaves::default(), &|_| Ok(()), |entries| {
        count.set(count.get() + 1);
        fs::write(file.path(), format!("[{}]", count.get())).expect("the file can be written");
        entries.push(OrderedJson::text("new"));
        Ok(())
    });

    // Assert
    assert_eq!(changed, Err(LaunchProfilesError::KeepsChanging { file: "Shop.slnLaunch".to_owned() }));
    assert_eq!(fs::read_to_string(file.path()).expect("the file can be read"), format!("[{}]", count.get()));
}
