//! Unit tests for [`program_in_folder`].

use std::{
    env::{self, consts::EXE_SUFFIX},
    ffi::OsStr,
    fs,
};

use crate::program_in_folder;

#[test]
fn program_in_folder_when_the_folder_has_the_program_should_return_its_path() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let program = folder.path().join(format!("sample{EXE_SUFFIX}"));
    fs::copy(env::current_exe().expect("the tests know their program"), &program).expect("a program can be copied");
    let full_name = program.file_name().expect("the program has a name").to_owned();

    for name in [OsStr::new("sample"), &full_name] {
        // Act
        let found = program_in_folder(folder.path(), name);

        // Assert
        let found = found.expect("the program is there");
        assert!(found.is_file(), "case: {}", name.display());
        assert!(found.to_string_lossy().eq_ignore_ascii_case(&program.to_string_lossy()), "found: {}", found.display());
    }
}

#[test]
fn program_in_folder_when_what_has_the_name_is_no_program_should_return_none() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::create_dir_all(folder.path().join(format!("folder{EXE_SUFFIX}"))).expect("a folder can be created");
    fs::write(folder.path().join("text"), "no program").expect("a file can be written");
    fs::write(folder.path().join("script.js"), "no program").expect("a file can be written");

    for name in ["folder", "text", "script", "script.js", "missing", "", ".", ".."] {
        // Act
        let found = program_in_folder(folder.path(), OsStr::new(name));

        // Assert
        assert_eq!(found, None, "case: {name}");
    }
}

#[cfg(windows)]
#[test]
fn file_names_with_when_endings_are_listed_should_keep_their_order_and_leave_out_what_cannot_be_started() {
    use crate::program_in_folder::file_names_with;

    // Arrange
    let cases = [
        ("several", "tool", ".CMD;.JS; .exe ;", vec!["tool.CMD", "tool.exe"]),
        ("a name with its ending", "tool.exe", ".EXE", vec!["tool.exe", "tool.exe.EXE"]),
        ("a name with a point", "tool.new", ".EXE", vec!["tool.new.EXE"]),
        ("none", "tool", "", vec!["tool.COM", "tool.EXE", "tool.BAT", "tool.CMD"]),
        ("none that can be started", "tool", ".JS", vec!["tool.COM", "tool.EXE", "tool.BAT", "tool.CMD"]),
    ];

    for (case, name, listed, expected) in cases {
        // Act
        let names = file_names_with(OsStr::new(name), listed);

        // Assert
        assert_eq!(names, expected, "case: {case}");
    }
}
