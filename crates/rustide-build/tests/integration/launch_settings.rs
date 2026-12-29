//! Behavior tests for the launch settings of a project (specs/debugger/running-and-stepping.md, DEBUGRUN-180 to DEBUGRUN-185), with builds that the test plays
//! and with a debugger and programs that test doubles take.

use std::{collections::BTreeSet, fs, path::MAIN_SEPARATOR};

use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    debugging_shell::{DebuggingShell, START, launch_of},
    launch_profiles::BESIDE,
};

/// The command that starts the startup project without the debugger.
const START_WITHOUT_DEBUGGING: &str = "debug.start-without-debugging";

/// The command that ends the session and starts its project again.
const RESTART: &str = "debug.restart";

/// What an agent must not read.
const SECRET: &str = "password-7413-of-the-shop";

/// Launch settings with everything that Rustide follows.
const SETTINGS: &str = r#"{
  // The first one counts.
  "profiles": {
    "Shop": {
      "commandName": "Project",
      "commandLineArgs": "--key \"password-7413-of-the-shop\"",
      "workingDirectory": "Properties",
      "environmentVariables": { "SHOP_KEY": "password-7413-of-the-shop", },
    },
  }
}"#;

/// Writes `text` as the launch settings of the project in the folder `project` of the solution of `shell`.
///
/// # Errors
///
/// Returns why it could not be written.
pub(crate) fn write_settings(shell: &BuildShell, project: &str, text: &str) -> Result<(), String> {
    let path = shell.path_of(&format!("{project}/Properties/launchSettings.json"));
    let folder = path.parent().ok_or("the file is in no folder")?;
    fs::create_dir_all(folder).and_then(|()| fs::write(&path, text)).map_err(|error| error.to_string())
}

/// Returns the text of the folder `Properties` of the project in the folder `project` of the solution of `shell`.
fn properties_folder(shell: &BuildShell, project: &str) -> String {
    shell.path_of(&format!("{project}/Properties")).to_string_lossy().replace('/', &MAIN_SEPARATOR.to_string())
}

/// Lets the build that the last command started succeed.
///
/// # Errors
///
/// Returns that no build was started or that it could not be told.
fn finish_build(shell: &BuildShell) -> Result<(), String> {
    let mut build = shell.take_started_build().map_err(|error| error.to_string())?;
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).map_err(|error| error.to_string())
}

/// Returns the field `launchSettings` of the newest start as an agent with the permissions `names_on` reads it.
fn read_as_agent(debugging: &DebuggingShell, names_on: &[&'static str]) -> Value {
    let given: BTreeSet<&'static str> = names_on.iter().copied().collect();
    let state = debugging.shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), given, |agent_app| StateRegistry::read(agent_app, "debug.starts"))
    });
    json!(state).pointer("/starts/0/launchSettings").cloned().unwrap_or_default()
}

/// Covers DEBUGRUN-181 to DEBUGRUN-183: without the debugger the program gets the arguments behind those of its start target, the folder and the variables.
#[test]
fn start_without_debugging_when_there_are_launch_settings_should_follow_them() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    write_settings(&debugging.shell, "Zeta", SETTINGS).expect("the file can be written");

    // Act
    debugging.shell.run(START_WITHOUT_DEBUGGING);
    finish_build(&debugging.shell).expect("the build is followed");
    let is_running = debugging.wait_for_start("running");

    // Assert
    assert!(is_running, "the program does not run: {:?}", debugging.starts());
    let asked = debugging.starter.asked();
    let [program] = asked.as_slice() else { panic!("one program is started: {asked:?}") };
    assert_eq!(program.arguments, ["--verbose", "two words", "--key", SECRET]);
    assert_eq!(program.working_directory.to_string_lossy(), properties_folder(&debugging.shell, "Zeta"));
    assert_eq!(program.environment.get("SHOP_KEY").map(String::as_str), Some(SECRET));
}

/// Covers DEBUGRUN-180 to DEBUGRUN-183: under the debugger the program gets the same, and after Restart what the file says by then.
#[test]
fn start_when_there_are_launch_settings_should_follow_them_and_read_them_anew_after_restart() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    write_settings(&debugging.shell, "Zeta", SETTINGS).expect("the file can be written");

    // Act
    let first_program = debugging.start_running().expect("the program runs");
    write_settings(&debugging.shell, "Zeta", r#"{ "profiles": { "Later": { "commandName": "Project", "commandLineArgs": "later" } } }"#)
        .expect("the file can be written");
    let outcome = debugging.shell.run(RESTART);
    let next_program = debugging.finish_start(&outcome).expect("the start goes on");
    let is_running = debugging.wait_for_session("running");

    // Assert
    assert!(is_running, "{}", debugging.session());
    let [first, next] = [&first_program, &next_program].map(|program| launch_of(program).expect("the debugger was handed a program"));
    assert_eq!(first.arguments, ["--verbose", "two words", "--key", SECRET]);
    assert_eq!(first.working_directory, properties_folder(&debugging.shell, "Zeta"));
    assert_eq!(first.environment.get("SHOP_KEY").map(String::as_str), Some(SECRET));
    assert_eq!(next.arguments, ["--verbose", "two words", "later"]);
    assert_eq!((next.working_directory.as_str(), next.environment.get("SHOP_KEY")), ("bin/Zeta", None));
}

/// Covers DEBUGRUN-180 and SECTX-045: a project that is started by its path, and is not the startup project, follows its own settings, with the debugger or
/// without.
#[test]
fn start_when_a_project_is_named_should_follow_the_settings_of_that_project() {
    for command in [START, START_WITHOUT_DEBUGGING] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        write_settings(&debugging.shell, "Zeta", SETTINGS).expect("the file can be written");
        write_settings(&debugging.shell, "Alpha", r#"{ "profiles": { "A": { "commandName": "Project", "commandLineArgs": "of-alpha" } } }"#)
            .expect("the file can be written");
        let project = debugging.shell.path_of("Alpha/Alpha.csproj").to_string_lossy().into_owned();

        // Act
        debugging.shell.run_with(command, &CommandArguments::default().with("project", project.as_str()));
        finish_build(&debugging.shell).expect("the build is followed");
        let is_running = debugging.wait_for_start("running");

        // Assert
        assert!(is_running, "{command}: {:?}", debugging.starts());
        let start = debugging.newest_start();
        assert_eq!((&start["name"], &start["launchSettings"]["profile"]), (&json!("Alpha"), &json!("A")), "{command}");
        let last = start["launchSettings"]["arguments"].as_array().and_then(|arguments| arguments.last()).cloned();
        assert_eq!(last, Some(json!("of-alpha")), "{command}");
    }
}

/// Covers DEBUGRUN-180: in a launch profile of the solution each project follows its own settings, and one with broken settings does not stop the others.
#[test]
fn start_when_a_launch_profile_is_chosen_should_give_each_project_its_own_settings() {
    for (alpha_settings, expected) in [
        (r#"{ "profiles": { "A": { "commandName": "Project", "commandLineArgs": "of-alpha" } } }"#, vec![("Alpha.exe", "of-alpha"), ("Zeta.exe", SECRET)]),
        ("{ broken", vec![("Zeta.exe", SECRET)]),
    ] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        fs::write(debugging.shell.path_of("Shop.slnLaunch.user"), BESIDE).expect("the file can be written");
        write_settings(&debugging.shell, "Zeta", SETTINGS).expect("the file can be written");
        write_settings(&debugging.shell, "Alpha", alpha_settings).expect("the file can be written");
        let has_profile = debugging.shell.wait_until_shown(|waiting| waiting.state("debug.launch-profiles").to_string().contains("\"Both\""));
        debugging.shell.run_with("debug.select-launch-profile", &CommandArguments::default().with("profile", "Both"));

        // Act
        debugging.shell.run(START_WITHOUT_DEBUGGING);
        finish_build(&debugging.shell).expect("the build is followed");
        let has_started = debugging.shell.wait_until(|_| debugging.is_starting() == Some(false));

        // Assert
        assert!(has_profile && has_started, "{:?}", debugging.starts());
        let asked = debugging.starter.asked();
        let told: Vec<(&str, &str)> = asked.iter().map(|start| (start.command.as_str(), start.arguments.last().map_or("", String::as_str))).collect();
        assert_eq!(told, expected);
    }
}

/// Covers DEBUGRUN-184: with a file that cannot be used nothing is started, with the debugger or without, the status bar says why without a value, and the file
/// stays as it was.
#[test]
fn start_when_the_launch_settings_are_broken_should_start_nothing_and_leave_the_file() {
    let broken = format!("{{ \"profiles\": {{ \"Shop\": {{\n  \"commandLineArgs\": \"{SECRET}\" \"x\" }} }} }}");
    let missing_folder = format!(r#"{{ "profiles": {{ "Shop": {{ "commandName": "Project", "workingDirectory": "{SECRET}" }} }} }}"#);
    for command in [START, START_WITHOUT_DEBUGGING] {
        for (text, told) in [(&broken, "line 2"), (&missing_folder, "workingDirectory")] {
            // Arrange
            let debugging = DebuggingShell::new().expect("the shell can be set up");
            write_settings(&debugging.shell, "Zeta", text).expect("the file can be written");

            // Act
            debugging.shell.run(command);
            finish_build(&debugging.shell).expect("the build is followed");
            let is_given_up = debugging.wait_for_start("notStarted");

            // Assert
            let start = debugging.newest_start();
            assert!(is_given_up, "{command}: {start}");
            let reason = start.get("reason").and_then(Value::as_str).unwrap_or_default().to_owned();
            assert!(reason.contains("Zeta") && reason.contains("launchSettings.json") && reason.contains(told), "{command}: {reason}");
            assert!(!reason.contains(SECRET), "{command}: {reason}");
            assert_eq!(debugging.shell.status_bar(), reason, "{command}");
            assert_eq!((debugging.starter.asked().len(), debugging.fake_adapter.start_count()), (0, 0), "{command}: something was started");
            let kept = fs::read_to_string(debugging.shell.path_of("Zeta/Properties/launchSettings.json")).expect("the file can be read");
            assert_eq!(&kept, text, "{command}");
        }
    }
}

/// Covers DEBUGRUN-185: an agent reads which profile and which variables counted, and their values only with Read Program Output.
#[test]
fn starts_when_an_agent_reads_launch_settings_should_withhold_their_values() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    write_settings(&debugging.shell, "Zeta", SETTINGS).expect("the file can be written");
    let _program = debugging.start_running().expect("the program runs");

    // Act
    let withheld = read_as_agent(&debugging, &["Run Programs"]);
    let allowed = read_as_agent(&debugging, &["Read Program Output"]);
    let of_person = debugging.newest_start().get("launchSettings").cloned().unwrap_or_default();

    // Assert
    assert_eq!((withheld.get("profile"), withheld.get("variableNames")), (Some(&json!("Shop")), Some(&json!(["SHOP_KEY"]))), "{withheld}");
    assert!(withheld.get("withheld").and_then(Value::as_str).is_some_and(|text| text.contains("Read Program Output")), "{withheld}");
    assert!(!withheld.to_string().contains(SECRET), "{withheld}");
    assert!(["arguments", "workingDirectory", "environment"].iter().all(|name| withheld.get(name).is_none()), "{withheld}");
    assert_eq!((allowed.get("arguments"), allowed.pointer("/environment/SHOP_KEY")), (Some(&json!(["--key", SECRET])), Some(&json!(SECRET))));
    assert_eq!(of_person, allowed);
}
