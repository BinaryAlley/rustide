//! Unit tests for [`AccessRights`].

use std::{fs::File, os::windows::fs::OpenOptionsExt as _, process::Command};

use windows_sys::Win32::Storage::FileSystem::{READ_CONTROL, WRITE_DAC};

use crate::whole_file::access_rights::AccessRights;

#[test]
fn give_to_when_the_rights_differ_should_make_them_the_same() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let open = |name: &str| File::options().access_mode(READ_CONTROL | WRITE_DAC).open(folder.path().join(name)).expect("the file can be opened");
    for name in ["first.txt", "second.txt"] {
        File::create_new(folder.path().join(name)).expect("the file can be created");
    }
    let output = Command::new("icacls").arg(folder.path().join("first.txt")).args(["/grant", "*S-1-5-32-546:(RX)"]).output().expect("icacls can be started");
    assert!(output.status.success(), "{output:?}");
    let (first, second) = (open("first.txt"), open("second.txt"));
    let wanted = AccessRights::of(&first).expect("the rights can be read").expect("the disk knows access rights");
    let earlier = AccessRights::of(&second).expect("the rights can be read");

    // Act
    let given = wanted.give_to(&second);

    // Assert
    assert!(given.is_ok(), "{given:?}");
    assert_ne!(earlier.as_ref(), Some(&wanted));
    assert_eq!(AccessRights::of(&second).ok().flatten(), Some(wanted));
}

#[test]
fn of_and_give_to_when_the_file_was_not_opened_for_it_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let path = folder.path().join("notes.txt");
    File::create_new(&path).expect("the file can be created");
    let readable = File::options().access_mode(READ_CONTROL).open(&path).expect("the file can be opened");
    let unreadable = File::options().access_mode(0).open(&path).expect("the file can be opened");
    let rights = AccessRights::of(&readable).expect("the rights can be read").expect("the disk knows access rights");

    // Act
    let (read, given) = (AccessRights::of(&unreadable), rights.give_to(&readable));

    // Assert
    assert!(read.is_err(), "{read:?}");
    assert!(given.is_err(), "{given:?}");
}
