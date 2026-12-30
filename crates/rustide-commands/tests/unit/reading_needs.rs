//! Unit tests for [`ReadingNeeds`].

use std::path::PathBuf;

use crate::{AgentPermission, ReadingNeeds};

/// A permission.
const FIRST: AgentPermission = AgentPermission { name: "First", description: "The first one." };

/// Another one, whose name comes after that of [`FIRST`].
const SECOND: AgentPermission = AgentPermission { name: "Second", description: "The second one." };

/// Covers DEBUGRUN-082: what is made of two sensitive things needs the permissions of both, in whichever order they come together, and each only once.
#[test]
fn and_when_several_needs_come_together_should_name_each_permission_once() {
    // Arrange
    let [first, second] = [&FIRST, &SECOND].map(|permission| ReadingNeeds::from(Some(permission)));

    // Act
    let both = second.clone().and(&first).and(second.clone());

    // Assert
    assert_eq!(both, first.and(second));
    assert_eq!(both.permissions().map(|permission| permission.name).collect::<Vec<_>>(), ["First", "Second"]);
}

/// Covers MCPOPTIONS-054: what comes from a closed file stays that, whatever is added to it and to whatever it is added.
#[test]
fn and_when_one_part_comes_from_a_closed_file_should_keep_that() {
    // Arrange
    let (closed, first) = (ReadingNeeds::of_closed_file(), ReadingNeeds::from(Some(&FIRST)));

    // Act
    let mixed = [closed.clone().and(&first), first.clone().and(&closed)];

    // Assert
    assert_eq!(mixed.each_ref().map(ReadingNeeds::is_of_closed_file), [true; 2]);
    assert_eq!(mixed.each_ref().map(|needs| needs.permissions().count()), [1; 2]);
    assert_eq!((closed.is_empty(), first.is_of_closed_file()), (false, false));
}

/// Covers COMPARE-105: what was taken from a text that agents cannot search is kept from them like that of a closed file, and is told apart from it.
#[test]
fn and_when_one_part_was_closed_to_searching_should_keep_that() {
    // Arrange
    let (closed, first) = (ReadingNeeds::of_closed_search(), ReadingNeeds::from(Some(&FIRST)));

    // Act
    let mixed = [closed.clone().and(&first), first.and(&closed)];

    // Assert
    assert_eq!(mixed.each_ref().map(|needs| (needs.is_of_closed_search(), needs.is_of_closed_file(), needs.is_empty())), [(true, false, false); 2]);
    assert!(!closed.is_empty());
}

#[test]
fn is_empty_when_no_permission_is_needed_should_say_so() {
    // Arrange
    let nothing = ReadingNeeds::from(None);

    // Act
    let answers = [nothing.is_empty(), nothing.clone().and(None).is_empty(), nothing.and(Some(&FIRST)).is_empty()];

    // Assert
    assert_eq!(answers, [true, true, false]);
}

/// Covers NUGET-100: what tells something of files needs each of them once, together with everything else.
#[test]
fn of_files_when_mixed_with_others_should_need_every_file_once() {
    // Arrange
    let (app, tools) = (PathBuf::from("App.csproj"), PathBuf::from("Tools.csproj"));
    let of_both = ReadingNeeds::of_files([tools.clone(), app.clone(), tools.clone()]);

    // Act
    let mixed = of_both.and(Some(&FIRST)).and(ReadingNeeds::of_files([app.clone()]));

    // Assert
    assert_eq!(mixed.files().collect::<Vec<_>>(), [app.as_path(), tools.as_path()]);
    assert_eq!((mixed.permissions().count(), mixed.is_empty(), mixed.is_of_closed_file()), (1, false, false));
    assert!(!ReadingNeeds::of_files([app]).is_empty(), "a file alone is a need");
    assert!(ReadingNeeds::of_files([]).is_empty(), "no file is none");
}
