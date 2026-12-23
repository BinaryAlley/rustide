//! Unit tests for [`ContainerEngineClient`]: which clients Rustide tries (CONTAINERS-011, CONTAINERS-017).

use std::{
    env,
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
};

use crate::ContainerEngineClient;

/// Covers CONTAINERS-011 and CONTAINERS-017: without the variable, the clients are the two programs that Rustide looks for, in their order.
#[test]
fn from_variable_when_the_variable_is_not_set_should_return_the_installed_clients() {
    // Act
    let clients = ContainerEngineClient::from_variable(None);

    // Assert
    assert_eq!(clients, [ContainerEngineClient::new("docker"), ContainerEngineClient::new("podman")]);
    assert_eq!(clients, ContainerEngineClient::installed());
}

/// Covers CONTAINERS-017: the program that the variable names is the only client, whether it is a path, a name or nothing, so that neither of the installed
/// ones is tried when it cannot be started.
#[test]
fn from_variable_when_the_variable_names_a_program_should_return_that_program_alone() {
    for named in ["this-program-does-not-exist-anywhere", "/sample/bin/sample-client", ""] {
        // Act
        let clients = ContainerEngineClient::from_variable(Some(OsString::from(named)));

        // Assert
        assert_eq!(clients, [ContainerEngineClient::new(named)], "named: {named:?}");
    }
}

/// Covers CONTAINERS-017: the clients of this process are what its own variable leads to.
#[test]
fn from_environment_when_called_should_return_what_the_variable_of_this_process_leads_to() {
    // Act
    let clients = ContainerEngineClient::from_environment();

    // Assert
    assert_eq!(clients, ContainerEngineClient::from_variable(env::var_os("RUSTIDE_CONTAINER_CLIENT")));
}

/// Covers CONTAINERS-017 and CONTAINERS-018: a script that is named with its folder and is not there counts as missing before anything is started, because
/// Windows would start its command interpreter for it. Every other program is looked for, or fails, when it is started.
#[test]
fn is_missing_when_asked_should_be_true_only_for_a_script_that_is_named_with_its_folder_and_is_not_there() {
    // Arrange
    let folder = tempfile::tempdir().expect("a folder can be made");
    let existing = folder.path().join("sample-client.cmd");
    fs::write(&existing, "").expect("the script can be written");
    let cases = [
        ("a name alone", PathBuf::from("this-program-does-not-exist-anywhere"), false),
        ("the name of a script alone", PathBuf::from("this-program-does-not-exist-anywhere.cmd"), false),
        ("a script that is there", existing, false),
        ("a script that is not there", folder.path().join("missing-client.cmd"), true),
        ("a script with the other ending, in capital letters, that is not there", folder.path().join("missing-client.BAT"), true),
        ("a script below a folder that is not there", Path::new("this-folder-does-not-exist-anywhere").join("sample-client.cmd"), true),
        ("a script that is not there, named from the folder where Rustide runs", Path::new(".").join("this-program-does-not-exist-anywhere.bat"), true),
        ("a program that is not there", folder.path().join("missing-client.exe"), false),
        ("a program without an ending that is not there", folder.path().join("missing-client"), false),
        ("nothing", PathBuf::new(), false),
    ];

    for (case, path, is_missing) in cases {
        // Act
        let client = ContainerEngineClient::new(path);

        // Assert
        assert_eq!(client.is_missing(), is_missing, "case: {case}");
    }
}
