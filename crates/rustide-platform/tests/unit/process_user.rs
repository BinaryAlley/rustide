//! Unit tests for the user of a process on Windows.

use std::{io::ErrorKind, process};

use crate::{
    process_handle::open_process,
    process_user::{user_of, user_text},
};

#[test]
fn user_text_when_the_bytes_are_a_user_should_write_every_part() {
    // Arrange
    let system = [1, 1, 0, 0, 0, 0, 0, 5, 18, 0, 0, 0];
    let account = [1, 2, 0, 0, 0, 0, 0, 5, 21, 0, 0, 0, 0xE8, 3, 0, 0];

    // Act
    let texts = [user_text(&system).ok(), user_text(&account).ok()];

    // Assert
    assert_eq!(texts, [Some("S-1-5-18".to_owned()), Some("S-1-5-21-1000".to_owned())]);
}

#[test]
fn user_text_when_the_bytes_are_cut_should_return_invalid_data() {
    for length in [0, 7, 11] {
        // Act
        let result = user_text(&vec![1; length]);

        // Assert
        assert_eq!(result.map_err(|error| error.kind()), Err(ErrorKind::InvalidData), "{length} bytes");
    }
}

#[test]
fn user_of_when_asked_for_this_process_should_return_a_user_that_can_be_written() {
    // Arrange
    let process = open_process(process::id()).expect("this process runs");

    // Act
    let user = user_of(&process).expect("this process has a user");

    // Assert
    assert!(user_text(&user).is_ok_and(|text| text.starts_with("S-1-")));
}
