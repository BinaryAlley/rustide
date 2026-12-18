//! Integration tests for [`rustide_platform::configuration_folder`]. They only ask where the folder is; nothing in it is read or written.

use std::{env, path::PathBuf};

use rustide_platform::configuration_folder;

#[test]
fn configuration_folder_when_called_should_name_rustides_own_folder_for_this_user() {
    // Act
    let folder = configuration_folder();

    // Assert
    let usual = if cfg!(windows) { "APPDATA" } else { "HOME" };
    let is_known = ["XDG_CONFIG_HOME", usual].into_iter().any(|name| env::var_os(name).is_some_and(|value| PathBuf::from(value).is_absolute()));
    assert_eq!(folder.is_some(), is_known, "folder: {folder:?}");
    if let Some(found) = folder {
        assert!(found.is_absolute(), "folder: {}", found.display());
        assert!(found.file_name().is_some_and(|name| name.eq_ignore_ascii_case("rustide")), "folder: {}", found.display());
    }
}
