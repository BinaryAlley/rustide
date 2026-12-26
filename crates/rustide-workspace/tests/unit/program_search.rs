//! Unit tests for [`find_program`].

use std::{
    env::{self, consts::EXE_SUFFIX},
    fs,
    path::{Path, PathBuf},
};

use crate::program_search::{find_program, find_program_in};

/// Covers NEWPROJ-115: a relative folder of the `PATH` would be one below the folder in which Rustide was started, so it does not count.
#[test]
fn find_program_in_when_a_relative_folder_has_the_program_should_go_on_to_the_absolute_one() {
    // Arrange
    let program = env::current_exe().expect("the tests know their program");
    let name = PathBuf::from(program.file_name().expect("the program has a name"));
    let own_folder = program.parent().expect("the program is in a folder").to_path_buf();
    let started = env::current_dir().expect("the tests have a current folder");
    let up_to_the_root: PathBuf = started.ancestors().skip(1).map(|_| "..").collect();
    let relative = own_folder.strip_prefix(started.ancestors().last().expect("the folder has a root")).map(|below| up_to_the_root.join(below));
    let empty = tempfile::tempdir().expect("a temporary folder can be created");
    let mut folders = vec![PathBuf::from("."), PathBuf::new(), empty.path().to_path_buf()];
    folders.extend(relative);
    let only_relative = env::join_paths(&folders).expect("the folders can be joined");
    folders.push(own_folder);
    let with_absolute = env::join_paths(&folders).expect("the folders can be joined");

    // Act
    let found = (find_program_in(&name, Some(&only_relative)), find_program_in(&name, Some(&with_absolute)), find_program_in(&name, None));

    // Assert
    assert_eq!(found, (None, Some(program), None));
}

#[test]
fn find_program_in_when_several_folders_have_the_program_should_return_the_first() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let program = env::current_exe().expect("the tests know their program");
    let places = ["first", "second"].map(|name| folder.path().join(name));
    for place in &places {
        fs::create_dir_all(place).expect("a folder can be created");
        fs::copy(&program, place.join(format!("sample{EXE_SUFFIX}"))).expect("a program can be copied");
    }
    let folders = env::join_paths(&places).expect("the folders can be joined");

    // Act
    let found = find_program_in(Path::new("sample"), Some(&folders));

    // Assert
    assert!(found.as_deref().is_some_and(|found| found.starts_with(&places[0])), "found: {found:?}");
}

#[test]
fn find_program_when_the_program_is_named_with_a_folder_should_return_it_as_it_is() {
    // Arrange
    let cases = [env::temp_dir().join("no-such-program"), Path::new("tools").join("no-such-program"), Path::new(".").join("no-such-program")];

    for program in cases {
        // Act
        let found = find_program(&program);

        // Assert
        assert_eq!(found, Some(program));
    }
}

#[test]
fn find_program_when_no_folder_has_the_name_should_return_none() {
    // Act
    let found = find_program(Path::new("this-program-does-not-exist-anywhere"));

    // Assert
    assert_eq!(found, None);
}
