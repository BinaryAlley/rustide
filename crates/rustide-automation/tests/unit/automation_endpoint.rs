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

/// Covers MCPOPTIONS-063: a file that is at the place already is replaced and not written into, so whoever else can reach it, here by another name, never gets
/// the token.
#[test]
fn write_when_a_file_is_there_should_make_a_new_one_in_its_place() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let (file, other_name) = (folder.path().join("endpoint.json"), folder.path().join("other.json"));
    fs::write(&file, "before").expect("the file can be written");
    fs::hard_link(&file, &other_name).expect("the file can have another name");
    let endpoint = AutomationEndpoint::new(4242);

    // Act
    let written = endpoint.write(&file);

    // Assert
    assert_eq!(written, Ok(()));
    assert_eq!(fs::read_to_string(&other_name).ok().as_deref(), Some("before"), "the token went into the file that was there");
    assert_eq!(AutomationEndpoint::read(&file), Ok(endpoint));
    let names = fs::read_dir(folder.path()).expect("the folder can be read").count();
    assert_eq!(names, 2, "nothing else is left behind");
}

/// Covers MCPOPTIONS-063: the file has rights for the user alone, also when one with other rights was there, and a link there is replaced and not followed.
#[cfg(unix)]
#[test]
fn write_when_a_file_with_open_rights_or_a_link_is_there_should_leave_a_file_only_the_user_can_read() {
    use std::os::unix::fs::{PermissionsExt as _, symlink};

    for is_link in [false, true] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let (file, target) = (folder.path().join("endpoint.json"), folder.path().join("target.json"));
        fs::write(&target, "before").expect("the file can be written");
        if is_link {
            symlink(&target, &file).expect("the link can be made");
        } else {
            fs::write(&file, "before").expect("the file can be written");
            fs::set_permissions(&file, fs::Permissions::from_mode(0o666)).expect("the file is there");
        }

        // Act
        let written = AutomationEndpoint::new(4242).write(&file);

        // Assert
        assert_eq!(written, Ok(()), "link: {is_link}");
        let found = fs::symlink_metadata(&file).expect("the file is there");
        assert!(found.is_file(), "link: {is_link}");
        assert_eq!(found.permissions().mode() & 0o777, 0o600, "link: {is_link}");
        assert_eq!(fs::read_to_string(&target).ok().as_deref(), Some("before"), "link: {is_link}");
    }
}

/// Covers MCPOPTIONS-063: in a folder that others can change nothing is published, unless the folder is closed to them first.
#[cfg(unix)]
#[test]
fn write_when_others_can_use_the_folder_should_publish_nothing_that_they_can_reach() {
    use std::os::unix::fs::PermissionsExt as _;

    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    fs::set_permissions(folder.path(), fs::Permissions::from_mode(0o777)).expect("the folder is there");
    let file = folder.path().join("endpoint.json");

    // Act
    let written = AutomationEndpoint::new(4242).write(&file);

    // Assert
    let is_closed = fs::metadata(folder.path()).expect("the folder is there").permissions().mode() & 0o077 == 0;
    assert!(is_closed || (written.is_err() && !file.exists()), "{written:?}");
}

/// Covers MCPOPTIONS-063: where the system names no folder for the user alone, the file does not lie in the temporary folder, which everybody can use.
#[cfg(unix)]
#[test]
fn default_file_when_there_is_no_runtime_folder_should_not_lie_in_the_temporary_folder() {
    // Act
    let file = AutomationEndpoint::default_file();

    // Assert
    let has_runtime_folder = std::env::var_os("XDG_RUNTIME_DIR").is_some();
    assert!(has_runtime_folder || file.parent() != Some(&std::env::temp_dir()), "{}", file.display());
}
