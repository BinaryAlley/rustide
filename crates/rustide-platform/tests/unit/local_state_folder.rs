//! Unit tests for the folder for what belongs to this user on this computer (ADR 0007). The function itself is asked in the integration tests; here are the
//! platforms that the tests do not run on.

use std::env;

use crate::{local_state_folder::LOCAL_STATE, user_folder::Platform};

#[test]
fn of_rustide_on_when_the_platform_has_its_usual_variables_should_name_the_folder_that_stays_on_this_computer() {
    // Arrange
    let root = env::temp_dir();
    let (home, local) = (root.join("home"), root.join("local"));
    let cases = [
        (Platform::Windows, local.join("Rustide")),
        (Platform::MacOs, home.join("Library").join("Application Support").join("Rustide")),
        (Platform::Other, home.join(".local").join("state").join("rustide")),
    ];

    for (platform, expected) in cases {
        // Act
        let folder = LOCAL_STATE.of_rustide_on(platform, |name| match name {
            "HOME" => Some(home.clone().into_os_string()),
            "LOCALAPPDATA" => Some(local.clone().into_os_string()),
            _ => None,
        });

        // Assert
        assert_eq!(folder, Some(expected), "case: {platform:?}");
    }
}
