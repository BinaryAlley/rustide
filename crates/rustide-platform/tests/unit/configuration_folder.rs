//! Unit tests for the folder that keeps the user's configuration (ADR 0004).

use std::{
    env,
    ffi::OsString,
    path::{Path, PathBuf},
};

use crate::configuration_folder::{Platform, folder_on};

/// Returns a reader of environment variables that finds `variables` and no others.
fn environment(variables: &[(&'static str, &Path)]) -> impl Fn(&str) -> Option<OsString> {
    let variables: Vec<(&str, PathBuf)> = variables.iter().map(|(name, value)| (*name, value.to_path_buf())).collect();
    move |wanted| variables.iter().find(|(name, _)| *name == wanted).map(|(_, value)| value.clone().into_os_string())
}

#[test]
fn folder_on_when_the_platform_has_its_usual_variables_should_name_the_folder_in_the_users_configuration_folder() {
    // Arrange
    let root = env::temp_dir();
    let (home, roaming) = (root.join("home"), root.join("roaming"));
    let cases = [
        (Platform::Windows, roaming.join("Rustide")),
        (Platform::MacOs, home.join("Library").join("Application Support").join("Rustide")),
        (Platform::Other, home.join(".config").join("rustide")),
    ];

    for (platform, expected) in cases {
        // Act
        let folder = folder_on(platform, environment(&[("APPDATA", &roaming), ("HOME", &home)]));

        // Assert
        assert_eq!(folder, Some(expected), "case: {platform:?}");
    }
}

#[test]
fn folder_on_when_xdg_config_home_is_set_should_replace_the_configuration_folder_on_every_platform() {
    // Arrange
    let root = env::temp_dir();
    let (home, roaming, chosen) = (root.join("home"), root.join("roaming"), root.join("chosen"));
    let cases = [(Platform::Windows, "Rustide"), (Platform::MacOs, "Rustide"), (Platform::Other, "rustide")];

    for (platform, name) in cases {
        // Act
        let folder = folder_on(platform, environment(&[("XDG_CONFIG_HOME", &chosen), ("APPDATA", &roaming), ("HOME", &home)]));
        let without_others = folder_on(platform, environment(&[("XDG_CONFIG_HOME", &chosen)]));

        // Assert
        assert_eq!(folder, Some(chosen.join(name)), "case: {platform:?}");
        assert_eq!(without_others, folder, "case: {platform:?}: the other variables do not matter");
    }
}

#[test]
fn folder_on_when_xdg_config_home_is_empty_or_relative_should_go_by_the_usual_variables() {
    // Arrange
    let root = env::temp_dir();
    let (home, roaming) = (root.join("home"), root.join("roaming"));

    for platform in [Platform::Windows, Platform::MacOs, Platform::Other] {
        let usual = folder_on(platform, environment(&[("APPDATA", &roaming), ("HOME", &home)]));
        for value in ["", "settings", "./settings"] {
            // Act
            let folder = folder_on(platform, environment(&[("XDG_CONFIG_HOME", Path::new(value)), ("APPDATA", &roaming), ("HOME", &home)]));

            // Assert
            assert!(folder.is_some(), "case: {platform:?}, {value:?}");
            assert_eq!(folder, usual, "case: {platform:?}, {value:?}: the XDG Base Directory specification ignores such a value");
        }
    }
}

#[test]
fn folder_on_when_no_variable_names_a_folder_should_return_none() {
    for platform in [Platform::Windows, Platform::MacOs, Platform::Other] {
        // Act
        let unset = folder_on(platform, environment(&[]));
        let empty = folder_on(platform, environment(&[("XDG_CONFIG_HOME", Path::new("")), ("APPDATA", Path::new("")), ("HOME", Path::new(""))]));

        // Assert
        assert_eq!((unset, empty), (None, None), "case: {platform:?}: no folder of the current directory takes its place");
    }
}
