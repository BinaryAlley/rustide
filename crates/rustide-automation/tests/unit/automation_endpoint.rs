//! Unit tests for [`AutomationEndpoint`].

use std::fs;

use crate::{AutomationEndpoint, AutomationError};

#[test]
fn new_when_called_twice_should_make_different_long_tokens() {
    // Act
    let first = AutomationEndpoint::new(1);
    let second = AutomationEndpoint::new(1);

    // Assert
    assert_eq!(first.token.len(), 32);
    assert_ne!(first.token, second.token);
}

#[test]
fn write_when_read_back_should_give_the_same_endpoint() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = folder.path().join("endpoint.json");
    let endpoint = AutomationEndpoint::new(4242);

    // Act
    let written = endpoint.write(&file);
    let read = AutomationEndpoint::read(&file);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(read, Ok(endpoint));
}

#[test]
fn read_when_file_is_missing_or_invalid_should_fail() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let invalid = folder.path().join("invalid.json");
    fs::write(&invalid, r#"{"port":"high"}"#).expect("the file can be written");

    // Act
    let missing = AutomationEndpoint::read(&folder.path().join("missing.json"));
    let not_an_endpoint = AutomationEndpoint::read(&invalid);
    let unwritable = AutomationEndpoint::new(1).write(&folder.path().join("no-folder").join("endpoint.json"));

    // Assert
    assert!(matches!(missing, Err(AutomationError::ConnectionFailed { .. })));
    assert!(matches!(not_an_endpoint, Err(AutomationError::InvalidMessage { .. })));
    assert!(matches!(unwritable, Err(AutomationError::ConnectionFailed { .. })));
}

#[test]
fn default_file_when_called_should_be_absolute_and_named_for_rustide() {
    // Act
    let file = AutomationEndpoint::default_file();

    // Assert
    assert!(file.ends_with("rustide-automation-endpoint.json"));
}

/// Covers MCPOPTIONS-012: what this Rustide published goes, and what another one published since stays.
#[test]
fn withdraw_when_another_rustide_has_published_since_should_leave_its_file() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let file = folder.path().join("endpoint.json");
    let [first, second] = [1, 2].map(AutomationEndpoint::new);

    // Act
    let written = second.write(&file);
    let by_the_first = (first.withdraw(&file), file.exists());
    let by_the_second = (second.withdraw(&file), file.exists());
    let again = second.withdraw(&file);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!((by_the_first, by_the_second, again), ((Ok(()), true), (Ok(()), false), Ok(())));
}
