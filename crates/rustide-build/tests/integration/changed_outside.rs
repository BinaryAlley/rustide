//! Behavior tests for what the configurations, the startup item and the packages make of solution and project files that something else changed, such as a Git
//! operation (OUTSIDE-070, OUTSIDE-073, RESTORE-004).

use std::{fs, path::PathBuf};

use rustide_commands::CommandArguments;
use rustide_host_protocol::{
    BuildOutcome, EvaluateProjectsResponse, EvaluationCompletion, MessageFromHost, MessageToHost, ProjectEvaluatedNotification, RestoreChoice,
};
use rustide_user_interface::SolutionService;
use rustide_workspace::fixtures::FakeHostProcess;
use serde_json::{Value, json};

use crate::{
    build_shell::{BUILD_SOLUTION, BuildShell},
    config_shell::{ConfigShell, PROJECT, SOLUTION},
    restoring_shell::RestoringShell,
    startup_item::{SOLUTION as STARTUP_SOLUTION, path_text, projects},
};

/// The state of the Configuration Manager.
const MANAGER: &str = "build.configuration-manager";

/// Runs the command `name` of `shell` with `arguments`.
fn run(shell: &ConfigShell, name: &'static str, arguments: &[(&'static str, &str)]) {
    shell.run_with(name, &arguments.iter().fold(CommandArguments::default(), |all, (key, value)| all.with(*key, *value)));
}

/// Hands the files at `paths` to the solution of `shell`, as a Git operation that has changed them does.
fn follow(shell: &ConfigShell, paths: Vec<PathBuf>) {
    shell.context.update(|app| shell.solution.update(app, |service, context| service.follow_files(paths.into(), context)));
    shell.context.run_until_parked();
}

/// Returns the active pair of `shell`.
fn active_pair(shell: &ConfigShell) -> Option<(String, String)> {
    let pair = |service: &SolutionService| service.configuration_pair().map(|(configuration, platform)| (configuration.to_owned(), platform.to_owned()));
    shell.context.read(|app| pair(shell.solution.read(app)))
}

/// Returns the row of the project `name` in the Configuration Manager's state.
fn row(shell: &ConfigShell, name: &str) -> Value {
    let rows = shell.state(MANAGER).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.into_iter().find(|row| row.get("name") == Some(&json!(name))).unwrap_or_default()
}

/// Covers OUTSIDE-073: the configurations are those of the changed solution file, projects that are gone have no row, and the active pair stays as long as the
/// file has it.
#[test]
fn follow_change_when_the_solution_file_changed_should_have_its_configurations_and_keep_the_active_pair() {
    let staging = SOLUTION.replace("<BuildType Name=\"Release\" />", "<BuildType Name=\"Release\" />\n    <BuildType Name=\"Staging\" />");
    let cases = [("the pair is there", staging.clone(), "Release"), ("the pair is gone", staging.replace("<BuildType Name=\"Release\" />", ""), "Debug")];
    for (case, text, expected) in cases {
        // Arrange
        let shell = ConfigShell::new(SOLUTION, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], None);
        run(&shell, "build.set-configuration", &[("name", "Release")]);
        run(&shell, "build.set-platform", &[("name", "x64")]);
        let path = shell.path_of("Shop.slnx");
        fs::write(&path, text.replace("  <Project Path=\"Lib/Lib.csproj\" />\n", "")).expect("the solution file can be written");

        // Act
        follow(&shell, vec![path]);
        let is_followed = shell.wait_until(|waiting| waiting.state(MANAGER)["rowCount"] == json!(1));

        // Assert
        assert!(is_followed, "case: {case}: {}", shell.state(MANAGER));
        assert!(shell.state(MANAGER).to_string().contains("Staging"), "case: {case}: {}", shell.state(MANAGER));
        assert_eq!(active_pair(&shell), Some((expected.to_owned(), "x64".to_owned())), "case: {case}");
    }
}

/// Covers OUTSIDE-073: configurations that were changed in Rustide and are not saved yet stay when the solution file changes.
#[test]
fn follow_change_when_configurations_are_not_saved_should_keep_them() {
    // Arrange
    let shell = ConfigShell::new(SOLUTION, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], None);
    let app_path = shell.path_of("App/App.csproj").to_string_lossy().into_owned();
    run(&shell, "build.set-project-context", &[("project", &app_path), ("configuration", "Release"), ("platform", "x64"), ("build", "false")]);
    let changed_row = row(&shell, "App");
    let path = shell.path_of("Shop.slnx");
    fs::write(&path, SOLUTION.replace("<BuildType Name=\"Debug\" />", "<BuildType Name=\"Debug\" />\n    <BuildType Name=\"Staging\" />"))
        .expect("the file can be written");

    // Act
    follow(&shell, vec![path]);

    // Assert
    assert_eq!((&changed_row["configuration"], &changed_row["isBuilt"]), (&json!("Release"), &json!(false)));
    assert_eq!(row(&shell, "App"), changed_row);
}

/// Covers OUTSIDE-070: a changed project file brings the configurations that it names.
#[test]
fn follow_change_when_a_project_file_changed_should_have_its_configurations() {
    // Arrange
    let shell = ConfigShell::new(SOLUTION, &[("App/App.csproj", PROJECT), ("Lib/Lib.csproj", PROJECT)], None);
    let path = shell.path_of("App/App.csproj");
    let has_read = shell.wait_until(|waiting| row(waiting, "App")["configurations"] == json!(["Debug", "Release"]));
    fs::write(&path, PROJECT.replace("Debug;Release", "Debug;Release;Special")).expect("the project file can be written");

    // Act
    follow(&shell, vec![path]);
    let is_followed = shell.wait_until(|waiting| row(waiting, "App")["configurations"] == json!(["Debug", "Release", "Special"]));

    // Assert
    assert!(has_read && is_followed, "{}", shell.state(MANAGER));
    assert_eq!(row(&shell, "Lib")["configurations"], json!(["Debug", "Release"]));
}

/// Covers OUTSIDE-073: the startup project stays, one that is gone gives way to the first that can be started, and is it again when it comes back.
#[test]
fn follow_change_when_the_startup_project_goes_and_comes_back_should_be_it_again() {
    // Arrange
    let shell = BuildShell::with_programs(STARTUP_SOLUTION, &projects(), |options| options).expect("the shell can be set up");
    let path = shell.path_of("Shop.slnx");
    let startup = || shell.state("debug.startup-items").get("startupProject").cloned();
    let change = |text: &str| {
        fs::write(&path, text).expect("the solution file can be written");
        let paths = vec![path.clone()];
        shell.context.update(|app| shell.solution.update(app, |service, context| service.follow_files(paths.into(), context)));
        shell.settle();
        startup()
    };
    let before = startup();
    let other = "<Solution>\n  <Project Path=\"Alpha/Alpha.csproj\" />\n  <Project Path=\"Lib/Lib.csproj\" />\n</Solution>\n";

    // Act
    let while_gone = change(other);
    let after = change(&other.replace("<Project Path=\"Lib", "<Project Path=\"Zeta/Zeta.csproj\" />\n  <Project Path=\"Lib"));

    // Assert
    assert_eq!(before, Some(path_text(&shell, "Zeta/Zeta.csproj")));
    assert_ne!(while_gone, before);
    assert_eq!(after, before);
}

/// Changes the file of the project `name` and hands it to the solution of `restoring`, as a Git operation does.
fn change_project(restoring: &RestoringShell, name: &str) -> Result<(), String> {
    let path = restoring.project_path(name);
    fs::write(&path, "<Project><!-- other packages --></Project>").map_err(|error| error.to_string())?;
    let shell = &restoring.shell;
    shell.context.update(|app| shell.solution.update(app, |service, context| service.follow_files(vec![path].into(), context)));
    shell.settle();
    Ok(())
}

/// Answers the next question of Rustide for the project `name` with what is in it, and waits until Rustide knows.
fn answer(restoring: &RestoringShell, host: &mut FakeHostProcess, name: &str) -> Option<()> {
    let message = host.receive_until(|message| matches!(message, MessageToHost::EvaluateProjectsRequest(_)))?;
    let MessageToHost::EvaluateProjectsRequest(request) = message else { return None };
    let project_path = restoring.project_path(name).to_string_lossy().into_owned();
    let notification = ProjectEvaluatedNotification { request_id: request.request_id, project_path, outcome: restoring.evaluation(name) };
    host.send(&MessageFromHost::ProjectEvaluatedNotification(notification)).ok()?;
    let response = EvaluateProjectsResponse { request_id: request.request_id, completion: EvaluationCompletion::Completed };
    host.send(&MessageFromHost::EvaluateProjectsResponse(response)).ok()?;
    let is_known = restoring.shell.wait_until_shown(|shell| shell.context.read(|app| !shell.solution.read(app).is_reading_projects()));
    is_known.then_some(())
}

/// Covers RESTORE-004: a changed project file brings a restore once the project was read again, also after one that has failed; none begins before, and none
/// when the packages are those that are there.
#[test]
fn follow_change_when_a_project_file_changed_should_restore_its_packages() {
    for case in ["nothing was missing", "the last restore failed", "the packages are there"] {
        // Arrange
        let restoring = RestoringShell::new(&["Shop.Api"]).expect("the shell can be set up");
        if case == "the last restore failed" {
            let mut failing = restoring.open_and_restore().expect("the packages are missing");
            restoring.end(&mut failing, BuildOutcome::Failed).expect("the restore ends");
        } else {
            restoring.write_all_results().expect("the files can be written");
            restoring.open().expect("the solution opens");
        }
        restoring.shell.settle();
        let was_idle = !restoring.is_restoring();

        // Act
        change_project(&restoring, "Shop.Api").expect("the project file can be written");
        let is_early = restoring.is_restoring();
        if case == "the packages are there" {
            restoring.write_all_results().expect("the files can be written");
        }
        let mut host = restoring.languages.next_start().expect("the project is read again");
        host.send_ready().expect("the client reads the host's messages");
        answer(&restoring, &mut host, "Shop.Api").expect("the project is read again");

        // Assert
        assert!(was_idle && !is_early, "case: {case}");
        if case == "the packages are there" {
            restoring.shell.settle();
            assert!(!restoring.is_restoring(), "case: {case}");
        } else {
            let mut restore = restoring.take_restore().unwrap_or_else(|error| panic!("case: {case}: {error}"));
            restoring.succeed(&mut restore).expect("the restore ends");
        }
    }
}

/// Covers RESTORE-004: a change while a build runs is looked at after it, also when the build has restored before the change.
#[test]
fn follow_change_when_a_build_runs_should_restore_after_it() {
    // Arrange
    let restoring = RestoringShell::new(&["Shop.Api"]).expect("the shell can be set up");
    restoring.write_all_results().expect("the files can be written");
    restoring.open().expect("the solution opens");
    restoring.shell.settle();
    restoring.shell.run(BUILD_SOLUTION);
    let mut build = restoring.shell.take_started_build().expect("the build starts");

    // Act
    change_project(&restoring, "Shop.Api").expect("the project file can be written");
    let mut host = restoring.languages.next_start().expect("the project is read again");
    host.send_ready().expect("the client reads the host's messages");
    answer(&restoring, &mut host, "Shop.Api").expect("the project is read again");
    restoring.shell.settle();
    let is_early = restoring.is_restoring();
    build.send_response(BuildOutcome::Succeeded, [0; 4]).expect("the build ends");
    let restore = restoring.take_restore();

    // Assert
    assert!(!is_early, "nothing restores beside the build");
    assert!(restore.is_ok_and(|started| started.request.restore == RestoreChoice::Only));
}
