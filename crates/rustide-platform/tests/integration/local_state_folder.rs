//! Integration tests for [`rustide_platform::local_state_folder`] (ADR 0007, point 5). The folder depends on the environment of the process, so each case asks
//! in a process of its own: this test again, with [`ASKED`] set. Nothing is read or written in any of the folders.

use std::{
    env,
    io::{self, Write as _},
    path::Path,
    process::{Command, Stdio},
};

use rustide_platform::local_state_folder;

/// The variable that tells the process of a case to write where the folder is instead of testing.
const ASKED: &str = "RUSTIDE_TEST_LOCAL_STATE_FOLDER";

/// What stands before the folder in the output of such a process.
const ANSWER: &str = "local state folder: ";

/// The variables that have or could have a part in it.
const VARIABLES: [&str; 6] = ["XDG_STATE_HOME", "XDG_CONFIG_HOME", "LOCALAPPDATA", "APPDATA", "HOME", "USERPROFILE"];

/// Returns what the function says in a process that has only `variables` of [`VARIABLES`].
///
/// # Errors
///
/// Returns why the process could not be run or that it did not answer.
fn folder_with(test_name: &str, variables: &[(&str, &Path)]) -> io::Result<String> {
    let mut process = Command::new(env::current_exe()?);
    process.args([test_name, "--exact", "--nocapture"]).env(ASKED, "1").stderr(Stdio::null());
    for name in VARIABLES {
        process.env_remove(name);
    }
    for (name, value) in variables {
        process.env(name, value);
    }
    let output = process.output()?;
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.lines().find_map(|line| line.split_once(ANSWER)).map(|(_, answer)| answer.to_owned()).ok_or_else(|| io::Error::other(text))
}

/// Covers ADR 0007, point 5: what belongs to this computer is not in the folder that can follow the user to another one, and `XDG_STATE_HOME` replaces it.
#[test]
fn local_state_folder_when_called_should_name_rustides_folder_for_this_computer() {
    if env::var_os(ASKED).is_some() {
        writeln!(io::stdout(), "\n{ANSWER}{:?}", local_state_folder()).expect("the output is read");
        return;
    }

    // Arrange
    let test_name = "local_state_folder::local_state_folder_when_called_should_name_rustides_folder_for_this_computer";
    let root = env::temp_dir();
    let [home, local, roaming, configuration, chosen] = ["home", "local", "roaming", "configuration", "chosen"].map(|name| root.join(name));
    let usual_variables = [("HOME", home.as_path()), ("LOCALAPPDATA", &local), ("APPDATA", &roaming), ("XDG_CONFIG_HOME", &configuration)];
    let (usual, name) = if cfg!(windows) {
        (local.join("Rustide"), "Rustide")
    } else if cfg!(target_os = "macos") {
        (home.join("Library").join("Application Support").join("Rustide"), "Rustide")
    } else {
        (home.join(".local").join("state").join("rustide"), "rustide")
    };
    let with_choice = |choice| [&usual_variables[..], &[("XDG_STATE_HOME", choice)]].concat();
    let cases = [
        ("as usual", usual_variables.to_vec(), Some(usual.clone())),
        ("another folder is chosen", with_choice(chosen.as_path()), Some(chosen.join(name))),
        ("only the choice is known", vec![("XDG_STATE_HOME", chosen.as_path())], Some(chosen.join(name))),
        ("the choice is empty", with_choice(Path::new("")), Some(usual.clone())),
        ("the choice is relative", with_choice(Path::new("state")), Some(usual)),
        ("nothing is known", Vec::new(), None),
    ];

    for (case, variables, expected) in cases {
        // Act
        let folder = folder_with(test_name, &variables);

        // Assert
        assert_eq!(folder.ok(), Some(format!("{expected:?}")), "case: {case}");
    }
}
