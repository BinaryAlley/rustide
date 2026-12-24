//! Integration tests for [`keep_application_menu_entry`]: when Rustide writes its entry into the application menu of a Linux desktop, and how the user takes it
//! away (MAINWIN-050). The entry is in a temporary folder.

use std::{
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_platform::{AccountKind, DesktopEntry};
use rustide_user_interface::{CommandDispatcher, SettingsRegistry, StatusMessage, keep_application_menu_entry, register_application_menu_entry};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    file_command_shell::{FileCommandShell, UNTOUCHED},
    shell_outline::menu_at,
};

/// The command.
const COMMAND: &str = "tools.show-in-application-menu";

/// The setting.
const SETTING: &str = "application-menu.keeps-entry";

/// Longer than it takes until a choice is written and the windows have told their name again.
const LONG_ENOUGH: Duration = Duration::from_secs(10);

/// Returns a folder with Rustide unpacked in it.
///
/// # Errors
///
/// Returns why the files could not be written.
fn computer() -> io::Result<TempDir> {
    let folder = tempfile::tempdir()?;
    let icons = folder.path().join("assets/icons/application");
    fs::create_dir_all(&icons)?;
    fs::create_dir_all(folder.path().join("system"))?;
    fs::write(icons.join("rustide-48.png"), "a drawing")?;
    fs::write(folder.path().join("rustide"), "the program")?;
    Ok(folder)
}

/// Returns where the entry in `folder` belongs.
fn entry_file(folder: &Path) -> PathBuf {
    folder.join("data/applications/rustide.desktop")
}

/// Starts the shell with the settings in `folder`, which keeps the entry there when it `has_window`.
///
/// # Errors
///
/// Returns why something could not be registered.
fn start(folder: &Path, has_window: bool) -> Result<FileCommandShell, String> {
    let shell = FileCommandShell::new()?;
    let variables = |name: &str| match name {
        "XDG_DATA_HOME" => Some(folder.join("data").into_os_string()),
        "XDG_DATA_DIRS" => Some(folder.join("system").into_os_string()),
        _ => None::<OsString>,
    };
    let entry = DesktopEntry::from_environment(variables, &folder.join("rustide"), &folder.join("assets"), AccountKind::User);
    shell.context.executor().allow_parking();
    shell.context.update(|app| {
        SettingsRegistry::start(app, Some(folder.join("settings")));
        register_application_menu_entry(app).map_err(|error| error.to_string())?;
        StatusMessage::set(app, UNTOUCHED);
        keep_application_menu_entry(app, entry.filter(|_| has_window));
        Ok::<_, String>(())
    })?;
    settle(&shell);
    Ok(shell)
}

/// Lets everything that was started end.
fn settle(shell: &FileCommandShell) {
    shell.context.run_until_parked();
    shell.context.executor().advance_clock(LONG_ENOUGH);
    shell.context.run_until_parked();
}

/// Returns the row of the command in the Tools menu, or null when there is none.
fn row(shell: &FileCommandShell) -> Value {
    let rows = menu_at(shell, &["Tools"]).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.into_iter().find(|row| row.get("command") == Some(&json!(COMMAND))).unwrap_or_default()
}

/// Returns what the status bar says.
fn status(shell: &FileCommandShell) -> String {
    shell.context.read(StatusMessage::text).to_string()
}

/// Covers MAINWIN-050: the first start adds the entry by itself and says nothing about it.
#[test]
fn keep_application_menu_entry_when_nothing_is_there_should_add_it_in_the_background() {
    // Arrange
    let folder = computer().expect("the files can be written");

    // Act
    let shell = start(folder.path(), true).expect("the shell starts");

    // Assert
    assert!(entry_file(folder.path()).is_file());
    assert_eq!((row(&shell)["isChecked"].clone(), row(&shell)["label"].clone()), (json!(true), json!("Show in Application Menu")));
    assert_eq!(status(&shell), UNTOUCHED);
}

/// Covers MAINWIN-050: without a window, and where desktops have no such entry, nothing is written and there is no row that could do nothing.
#[test]
fn keep_application_menu_entry_when_there_is_no_entry_to_keep_should_do_nothing() {
    // Arrange
    let folder = computer().expect("the files can be written");

    // Act
    let shell = start(folder.path(), false).expect("the shell starts");
    let outcome = shell.run(COMMAND, &[]);

    // Assert
    assert!(!folder.path().join("data").exists());
    assert_eq!(row(&shell), Value::Null);
    assert_ne!(outcome, CommandOutcome::Completed);
}

/// Covers MAINWIN-050: once taken away, the entry stays away over a restart, until the user asks for it.
#[test]
fn show_in_application_menu_when_chosen_should_take_the_entry_away_until_it_is_chosen_again() {
    // Arrange
    let folder = computer().expect("the files can be written");
    let shell = start(folder.path(), true).expect("the shell starts");

    // Act
    let removed = shell.run(COMMAND, &[]);
    settle(&shell);
    let is_there_after_removing = entry_file(folder.path()).exists();
    let said = status(&shell);
    drop(shell);
    let next = start(folder.path(), true).expect("the shell starts");
    let is_there_after_restart = entry_file(folder.path()).exists();
    let checked_after_restart = row(&next)["isChecked"].clone();
    let added = next.run(COMMAND, &[]);
    settle(&next);

    // Assert
    assert_eq!((removed, is_there_after_removing), (CommandOutcome::Completed, false));
    assert!(said.contains("not in the application menu"), "{said}");
    assert_eq!((is_there_after_restart, checked_after_restart), (false, json!(false)));
    assert_eq!(added, CommandOutcome::Completed);
    assert!(entry_file(folder.path()).is_file());
    assert_eq!(row(&next)["isChecked"], json!(true));
}

/// Covers MAINWIN-050: two choices right after each other end as the last one says.
#[test]
fn show_in_application_menu_when_chosen_twice_at_once_should_end_as_the_last_choice() {
    // Arrange
    let folder = computer().expect("the files can be written");
    let shell = start(folder.path(), true).expect("the shell starts");
    let choose = |count: usize| {
        shell.context.update(|app| (0..count).for_each(|_| drop(CommandDispatcher::run(CommandId::new(COMMAND), &CommandArguments::default(), app))));
        settle(&shell);
        entry_file(folder.path()).exists()
    };

    // Act
    let results = [choose(2), choose(3), choose(2)];

    // Assert
    assert_eq!(results, [true, false, false]);
}

/// Covers MAINWIN-050: the user is told why it did not work, without a path, since agents read the status bar.
#[test]
fn show_in_application_menu_when_the_entry_is_not_rustides_should_say_so_and_leave_it() {
    // Arrange
    let folder = computer().expect("the files can be written");
    let file = entry_file(folder.path());
    fs::create_dir_all(file.parent().expect("the entry is in a folder")).expect("the folder can be made");
    fs::write(&file, "[Desktop Entry]\n").expect("the entry can be written");
    let shell = start(folder.path(), true).expect("the shell starts");
    let at_the_start = status(&shell);

    // Act
    shell.run(COMMAND, &[]);
    settle(&shell);

    // Assert
    assert_eq!(at_the_start, UNTOUCHED);
    assert!(status(&shell).contains("could not be taken out"), "{}", status(&shell));
    assert!(!status(&shell).contains("rustide.desktop"), "{}", status(&shell));
    assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("[Desktop Entry]\n"));
}

/// Covers MAINWIN-050 with ADR 0006: an agent can neither run the command nor change the setting.
#[test]
fn show_in_application_menu_when_an_agent_runs_it_should_be_refused() {
    // Arrange
    let folder = computer().expect("the files can be written");
    let shell = start(folder.path(), true).expect("the shell starts");
    let changing = CommandArguments::default().with("setting", SETTING).with("value", "false");

    for (id, arguments) in [(COMMAND, CommandArguments::default()), ("options.change-setting", changing)] {
        // Act
        let outcome = shell.context.update(|app| {
            CommandDispatcher::run_for(app, CommandOrigin::Agent(None), |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app))
        });
        settle(&shell);

        // Assert
        assert_ne!(outcome, CommandOutcome::Completed, "{id}");
        assert!(entry_file(folder.path()).is_file(), "{id}");
        assert_eq!(row(&shell)["isChecked"], json!(true), "{id}");
    }
}
