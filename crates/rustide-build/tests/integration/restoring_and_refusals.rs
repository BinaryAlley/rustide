//! Behavior tests for restores and builds of an agent that are refused right before they start, and for what an agent reads of a restore
//! (specs/packages/restore-on-open.md, RESTORE-048, RESTORE-049 and RESTORE-052).

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{
    CommandDispatcher, Evaluations, OPEN_SOLUTIONS, RUN_PROGRAMS, StateRegistry,
    fixtures::{switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
};
use rustide_workspace::AgentChange;
use serde_json::{Value, json};

use crate::{
    build_shell::BUILD_SOLUTION,
    restoring_shell::{RESTORE, RestoringShell},
};

/// An agent that has said nothing about its folders.
const AGENT: CommandOrigin = CommandOrigin::Agent(None);

/// A project in the folder `.rt` beside the solution, which is closed to agents.
const CLOSED_PROJECT: &str = ".rt/Hidden";

/// What NuGet says of it.
const REASON: &str = "Unable to find package Tiny";

/// Returns the state `id` as whoever `origin` stands for reads it.
fn read_as(restoring: &RestoringShell, origin: CommandOrigin, id: &str) -> Value {
    restoring.shell.context.update(|app| CommandDispatcher::run_for(app, origin, |reader_app| StateRegistry::read(reader_app, id))).unwrap_or_default()
}

/// Returns the output `name` as a person and as an agent read it.
fn read_output(restoring: &RestoringShell, name: &str) -> [Value; 2] {
    restoring.shell.run_with("output.select-source", &CommandArguments::default().with("name", name));
    [CommandOrigin::User, AGENT].map(|origin| read_as(restoring, origin, "output.text"))
}

/// Opens a solution with a project in a closed folder, whose packages cannot be restored.
///
/// # Errors
///
/// Returns what did not happen.
fn fail_in_a_closed_folder() -> Result<RestoringShell, String> {
    let restoring = RestoringShell::new(&["Shop.Web", CLOSED_PROJECT])?;
    let mut restore = restoring.open_and_restore()?;
    restore.send_outputs(0, vec![restoring.package_error(CLOSED_PROJECT, REASON)]).map_err(|error| error.to_string())?;
    restoring.end(&mut restore, BuildOutcome::Failed)?;
    Ok(restoring)
}

/// Covers RESTORE-049: a permission that is switched off between the command and the start of the process keeps the process from starting, and the restore
/// ends as failed with the reason.
#[test]
fn restore_when_run_programs_is_switched_off_before_the_process_starts_should_end_as_failed() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution loads");
    assert!(restoring.starts_nothing(), "something was restored for nothing");

    // Act
    let outcome = restoring.shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
        let run = |agent_app: &mut App| CommandDispatcher::run(CommandId::new(RESTORE), &CommandArguments::default(), agent_app);
        let outcome = CommandDispatcher::run_for(app, AGENT, run);
        switch_agent_permissions_off(app, &[RUN_PROGRAMS.name]);
        outcome
    });

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(restoring.starts_nothing(), "the restore was started");
    let state = restoring.state();
    assert_eq!((state.get("isRunning"), state.get("result")), (Some(&json!(false)), Some(&json!("failed"))));
    let [by_person, _] = read_output(&restoring, "Packages");
    assert!(by_person.to_string().contains("This did not run. It needs the permission Run Programs"), "{by_person}");
}

/// Covers RESTORE-048 and MCPOPTIONS-043: a build that lacks both permissions when its turn comes names both.
#[test]
fn build_solution_when_both_permissions_are_missing_after_the_restore_should_name_both() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Web"]).expect("the shell can be set up");
    let mut restore = restoring.open_and_restore().expect("the packages are restored");
    restoring.shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
        let run = |agent_app: &mut App| CommandDispatcher::run(CommandId::new(BUILD_SOLUTION), &CommandArguments::default(), agent_app);
        CommandDispatcher::run_for(app, AGENT, run)
    });
    restoring.shell.context.run_until_parked();
    let written = AgentChange::of_files([restoring.project_path("Shop.Web")]);

    // Act
    restoring.shell.context.update(|app| {
        CommandDispatcher::run_for(app, AGENT, |agent_app| drop(Evaluations::note_writing(agent_app, written)));
        switch_agent_permissions_off(app, &[RUN_PROGRAMS.name]);
    });
    restoring.succeed(&mut restore).expect("the restore ends");

    // Assert
    assert!(restoring.starts_nothing(), "the build was started");
    assert_eq!(restoring.shell.wait_for_end(), "failed");
    let lines = restoring.shell.lines().join("\n");
    assert!([RUN_PROGRAMS.name, OPEN_SOLUTIONS.name].iter().all(|name| lines.contains(name)), "{lines}");
}

/// Covers RESTORE-052 and MCPOPTIONS-054: an agent still reads that the restore failed and for which file, as the Error List has it, but not the words of
/// NuGet.
#[test]
fn restore_state_when_a_project_in_a_closed_folder_is_not_restored_should_say_what_is_withheld() {
    // Arrange
    let restoring = fail_in_a_closed_folder().expect("the restore fails");

    // Act
    let [by_person, by_agent] = [CommandOrigin::User, AGENT].map(|origin| read_as(&restoring, origin, "packages.restore"));
    let status = read_as(&restoring, AGENT, "shell.status-bar");

    // Assert
    let value = |state: &Value, name: &str| state.pointer(&format!("/failedProjects/0/{name}")).cloned();
    assert_eq!((value(&by_person, "reasons"), value(&by_person, "withheld")), (Some(json!([REASON])), None));
    assert_eq!((value(&by_agent, "reasons"), value(&by_agent, "path")), (Some(json!([])), value(&by_person, "path")));
    assert!(value(&by_agent, "withheld").is_some_and(|words| words.is_string()), "{by_agent}");
    assert_eq!(by_agent.get("result"), Some(&json!("failed")));
    assert_eq!(status.get("text"), Some(&json!("The packages could not be restored.")));
}

/// Covers RESTORE-052: the output "Packages" keeps from an agent what the output "Build" keeps from it, and nothing else.
#[test]
fn output_text_when_an_agent_reads_packages_should_withhold_what_it_does_of_a_build() {
    // Arrange
    let restoring = fail_in_a_closed_folder().expect("the restore fails");
    let of_the_restore = read_output(&restoring, "Packages");
    let mut build = restoring.shell.start_build().expect("the build starts");
    build.send_outputs(0, vec![restoring.package_error(CLOSED_PROJECT, REASON)]).expect("the engine reads");
    build.send_response(BuildOutcome::Failed, [0, 1, 0, 0]).expect("the engine reads");
    assert_eq!(restoring.shell.wait_for_end(), "failed");

    // Act
    let of_the_build = read_output(&restoring, "Build");

    // Assert
    let told = |state: &Value| {
        let lines = state.get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
        let about = lines.into_iter().find(|line| line.to_string().contains("Hidden"));
        (about.as_ref().and_then(|line| line.get("text")).cloned(), about.as_ref().and_then(|line| line.get("place")).cloned(), state.get("withheld").cloned())
    };
    let ([restore_by_person, restore_by_agent], [build_by_person, build_by_agent]) = (of_the_restore, of_the_build);
    assert!(restore_by_person.to_string().contains(REASON), "a person does not read it: {restore_by_person}");
    assert_eq!(told(&restore_by_person), told(&build_by_person));
    assert_eq!(told(&restore_by_agent), told(&build_by_agent));
}
