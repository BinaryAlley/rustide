//! Behavior tests for the startup choice and the launch profiles, driven as automation does it, with builds that the test plays and programs that a test double
//! takes (specs/solution-explorer/references.md, REFS-043 to REFS-047 and REFS-058 to REFS-065; specs/build/start-toolbar.md, STARTBAR-010 and STARTBAR-011).

use std::{collections::BTreeSet, fs, io};

use rustide_build::{BuildOptions, StartedProgram};
use rustide_commands::{AgentPermission, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{
    CommandDispatcher, DELETE_FILES, ProjectUsedLast, RUN_PROGRAMS, StartupMark,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    build_shell::{BuildShell, CANCEL},
    debugging_shell::{DebuggingShell, START, STEP_INTO, STOP_DEBUGGING},
    fake_starter::FakeStarter,
    startup_item::{SOLUTION, path_text, projects},
};

/// The command that starts without the debugger.
const START_WITHOUT_DEBUGGING: &str = "debug.start-without-debugging";
/// The command of the startup item.
const SELECT_STARTUP_ITEM: &str = "debug.select-startup-item";
/// The command that makes a profile the startup item.
const SELECT_LAUNCH_PROFILE: &str = "debug.select-launch-profile";
/// The command that says which of the three ways to say what starts is on.
const SET_STARTUP_CHOICE: &str = "debug.set-startup-choice";
/// The command that says how a profile starts a project.
const SET_LAUNCH_ACTION: &str = "debug.set-launch-action";

/// Two programs that start without the debugger, the second of the solution first.
pub(crate) const BESIDE: &str = r#"[{"Name":"Both","Projects":[{"Path":"Alpha\\Alpha.csproj","Action":"StartWithoutDebugging"},{"Path":"Zeta\\Zeta.csproj","Action":"StartWithoutDebugging"}]}]"#;
/// One program with the debugger, and another beside it.
const ONE_DEBUGGED: &str =
    r#"[{"Name":"Both","Projects":[{"Path":"Alpha\\Alpha.csproj","Action":"Start"},{"Path":"Zeta\\Zeta.csproj","Action":"StartWithoutDebugging"}]}]"#;
/// Two programs with the debugger.
const TWO_DEBUGGED: &str = r#"[{"Name":"Both","Projects":[{"Path":"Alpha\\Alpha.csproj","Action":"Start"},{"Path":"Zeta\\Zeta.csproj","Action":"Start"}]}]"#;

/// The arguments of a command, by name.
type Arguments<'given> = &'given [(&'static str, &'given str)];

/// Returns a folder whose file of profiles that are not shared holds `text`.
///
/// # Errors
///
/// Returns why it could not be made.
fn folder_with(text: &str) -> io::Result<TempDir> {
    let folder = tempfile::tempdir()?;
    fs::write(folder.path().join("Shop.slnLaunch.user"), text)?;
    Ok(folder)
}

/// Sets up a shell with the solution of the programs Zeta and Alpha in a folder whose profiles are `text`, waits until they are read, and chooses "Both" if
/// there is one.
///
/// # Errors
///
/// Returns why the shell could not be set up, or that the profiles were not read.
fn shell_with(text: &str, configure: impl FnOnce(BuildOptions) -> BuildOptions) -> Result<BuildShell, String> {
    let shell = BuildShell::with_programs_in(folder_with(text).map_err(|error| error.to_string())?, SOLUTION, &projects(), configure)?;
    choose_both(&shell, text)?;
    Ok(shell)
}

/// Waits until the profiles of `text` are read, and chooses "Both" if there is one.
///
/// # Errors
///
/// Returns that they were not read or that the profile cannot be chosen.
fn choose_both(shell: &BuildShell, text: &str) -> Result<(), String> {
    if !text.contains("\"Both\"") {
        return Ok(());
    }
    if !shell.wait_until_shown(|waiting| names(waiting).contains(&"Both".to_owned())) {
        return Err(format!("the profiles are not read: {}", profiles(shell)));
    }
    match run(shell, SELECT_LAUNCH_PROFILE, &[("profile", "Both")]) {
        CommandOutcome::Completed => Ok(()),
        outcome @ (CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Failed { .. }
        | CommandOutcome::Unknown) => Err(format!("{outcome:?}")),
    }
}

/// Sets up the shell with a debugger that answers by itself, with the profile "Both" of `text` chosen.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn debugging_with(text: &str) -> Result<DebuggingShell, String> {
    let debugging = DebuggingShell::new()?;
    fs::write(debugging.shell.path_of("Shop.slnLaunch.user"), text).map_err(|error| error.to_string())?;
    choose_both(&debugging.shell, text)?;
    Ok(debugging)
}

/// Runs the command `id` with `arguments`.
fn run(shell: &BuildShell, id: &'static str, arguments: &[(&'static str, &str)]) -> CommandOutcome {
    shell.run_with(id, &arguments.iter().fold(CommandArguments::default(), |all, &(name, value)| all.with(name, value)))
}

/// Runs the command `id`, which changes a profile, with `arguments`, and returns the change as the state lists it once it has ended.
fn change(shell: &BuildShell, id: &'static str, arguments: &[(&'static str, &str)]) -> Value {
    let outcome = run(shell, id, arguments);
    let CommandOutcome::Started { operation } = outcome else { return json!({ "state": format!("{outcome:?}") }) };
    let found = |waiting: &BuildShell| {
        let state = profiles(waiting);
        entries(&state, "changes").into_iter().find(|change| change.get("number") == Some(&json!(operation))).unwrap_or_default()
    };
    shell.wait_until_shown(|waiting| found(waiting).get("state").is_some_and(|state| *state != json!("writing")));
    found(shell)
}

/// Returns the entries of the list `name` of `state`.
fn entries(state: &Value, name: &str) -> Vec<Value> {
    state.get(name).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the state `debug.launch-profiles`.
fn profiles(shell: &BuildShell) -> Value {
    shell.state("debug.launch-profiles")
}

/// Returns the names of the profiles, in order.
fn names(shell: &BuildShell) -> Vec<String> {
    entries(&profiles(shell), "profiles").iter().filter_map(|profile| profile.get("name")?.as_str().map(str::to_owned)).collect()
}

/// Returns the starts, the oldest first.
fn starts(shell: &BuildShell) -> Vec<Value> {
    let mut starts = entries(&shell.state("debug.starts"), "starts");
    starts.reverse();
    starts
}

/// Returns the values of `name` of the starts, the oldest first.
fn of_starts(shell: &BuildShell, name: &str) -> Vec<Value> {
    starts(shell).iter().map(|start| start.get(name).cloned().unwrap_or_default()).collect()
}

/// Returns the entry of the toolbar whose command is `command`.
fn button(shell: &BuildShell, command: &str) -> Value {
    let toolbar = shell.state("shell.toolbar");
    toolbar.as_array().into_iter().flatten().find(|entry| entry.get("command") == Some(&json!(command))).cloned().unwrap_or_default()
}

/// Lets the build of the last command end with `outcome`, and waits until no start waits any more.
///
/// # Errors
///
/// Returns what did not happen.
fn finish_build(shell: &BuildShell, outcome: BuildOutcome) -> Result<(), String> {
    let mut build = shell.take_started_build().map_err(|error| error.to_string())?;
    build.send_response(outcome, [1, 0, 2, 0]).map_err(|error| error.to_string())?;
    let is_over = shell.wait_until(|waiting| waiting.state("debug.starts").get("isStarting") == Some(&json!(false)));
    if is_over { Ok(()) } else { Err(format!("a start still waits: {}", shell.state("debug.starts"))) }
}

/// Returns why `outcome` is a failure, or nothing.
fn failure(outcome: &CommandOutcome) -> &str {
    if let CommandOutcome::Failed { message } = outcome { message } else { "" }
}

/// Covers REFS-059, REFS-044 and REFS-060: a profile is made and filled by commands, the file has it, and the state tells it.
#[test]
fn commands_when_a_profile_is_made_and_filled_should_write_the_file_and_tell_the_state() {
    // Arrange
    let shell = shell_with("", |options| options).expect("the shell can be set up");
    let alpha = shell.path_of("Alpha/Alpha.csproj").to_string_lossy().into_owned();

    // Act
    let made = change(&shell, "debug.new-launch-profile", &[("name", "Team"), ("shared", "true")]);
    let set = change(&shell, SET_LAUNCH_ACTION, &[("profile", "Team"), ("project", &alpha), ("action", "start")]);

    // Assert
    assert_eq!((&made["state"], &set["state"]), (&json!("succeeded"), &json!("succeeded")), "{made} {set}");
    let state = profiles(&shell);
    let expected = json!([{
        "name": "Team",
        "isShared": true,
        "isDuplicate": false,
        "isChosen": false,
        "projects": [{ "path": path_text(&shell, "Alpha/Alpha.csproj"), "name": "Alpha", "action": "start", "isInSolution": true }],
    }]);
    assert_eq!((&state["profiles"], &state["choice"], &state["chosenProfile"]), (&expected, &json!("single"), &Value::Null));
    let written: Value = serde_json::from_str(&fs::read_to_string(shell.path_of("Shop.slnLaunch")).expect("the file is there")).expect("the file is JSON");
    assert_eq!(written, json!([{ "Name": "Team", "Projects": [{ "Path": "Alpha\\Alpha.csproj", "Action": "Start" }] }]));
}

/// Covers REFS-059: copying, renaming, sharing, moving and deleting.
#[test]
fn commands_when_a_profile_is_changed_in_every_way_should_follow_each_change() {
    // Arrange
    let shell = shell_with(BESIDE, |options| options).expect("the shell can be set up");
    let alpha = shell.path_of("Alpha/Alpha.csproj").to_string_lossy().into_owned();
    let steps: [(&'static str, Arguments<'_>, &[&str]); 5] = [
        ("debug.copy-launch-profile", &[("profile", "Both")], &["Both", "Both (1)"]),
        ("debug.rename-launch-profile", &[("profile", "Both (1)"), ("newName", "Second")], &["Both", "Second"]),
        ("debug.share-launch-profile", &[("profile", "Second"), ("isShared", "true")], &["Second", "Both"]),
        ("debug.move-launch-project", &[("profile", "Second"), ("project", &alpha), ("position", "2")], &["Second", "Both"]),
        ("debug.delete-launch-profile", &[("profile", "Both")], &["Second"]),
    ];

    for (command, arguments, expected) in steps {
        // Act
        let changed = change(&shell, command, arguments);

        // Assert
        assert_eq!(changed["state"], json!("succeeded"), "{command}: {changed}");
        assert_eq!(names(&shell), expected, "{command}");
    }
    let order: Vec<Value> = profiles(&shell)["profiles"][0]["projects"].as_array().into_iter().flatten().map(|project| project["name"].clone()).collect();
    assert_eq!(order, [json!("Zeta"), json!("Alpha")]);
}

/// Covers REFS-058: a chosen profile stays the chosen one when it is renamed or shared, and when it is deleted the single project is started.
#[test]
fn chosen_profile_when_it_changes_should_stay_chosen_until_it_is_deleted() {
    // Arrange
    let shell = shell_with(BESIDE, |options| options).expect("the shell can be set up");

    // Act
    change(&shell, "debug.rename-launch-profile", &[("profile", "Both"), ("newName", "All")]);
    let renamed = profiles(&shell)["chosenProfile"].clone();
    change(&shell, "debug.share-launch-profile", &[("profile", "All"), ("isShared", "true")]);
    let shared = profiles(&shell)["chosenProfile"].clone();
    change(&shell, "debug.delete-launch-profile", &[("profile", "All")]);

    // Assert
    assert_eq!(renamed, json!({ "name": "All", "isShared": false }));
    assert_eq!(shared, json!({ "name": "All", "isShared": true }));
    assert_eq!(profiles(&shell)["chosenProfile"], Value::Null);
    assert_eq!(button(&shell, SELECT_STARTUP_ITEM)["text"], json!("Zeta"));
    assert_eq!(shell.state("debug.startup-items")["startupProject"], path_text(&shell, "Zeta/Zeta.csproj"));
}

/// Covers STARTBAR-010, STARTBAR-044 and REFS-045: with a profile chosen the button shows its name, no project is the startup project, and the solution is
/// marked; choosing a project goes back to it.
#[test]
fn startup_item_when_a_profile_is_chosen_should_show_the_profile_and_mark_the_solution() {
    // Arrange
    let shell = shell_with(BESIDE, |options| options).expect("the shell can be set up");
    let mark = |shown: &BuildShell| shown.context.read(|app| StartupMark::now(app).clone());
    let (text, items, marked) = (button(&shell, SELECT_STARTUP_ITEM)["text"].clone(), shell.state("debug.startup-items"), mark(&shell));
    let alpha = shell.path_of("Alpha/Alpha.csproj");

    // Act
    let chosen = run(&shell, SELECT_STARTUP_ITEM, &[("project", &alpha.to_string_lossy())]);

    // Assert
    assert_eq!((text, &items["startupProject"], marked), (json!("Both"), &Value::Null, StartupMark::Solution));
    assert!(items["items"].as_array().into_iter().flatten().all(|item| item["isChosen"] == json!(false)), "{items}");
    assert_eq!(chosen, CommandOutcome::Completed);
    assert_eq!((profiles(&shell)["choice"].clone(), mark(&shell)), (json!("single"), StartupMark::Project(alpha)));
}

/// Covers REFS-058: the chosen profile is remembered with the solution.
#[test]
fn startup_choice_when_the_solution_is_opened_again_should_be_the_same() {
    // Arrange
    let remembered = tempfile::tempdir().expect("a temporary folder can be created");
    let folder = remembered.path().to_path_buf();
    let shell = shell_with(BESIDE, |options| options.with_configuration_folder(Some(folder))).expect("the shell can be set up");

    // Act
    shell.close_solution();
    let while_closed = profiles(&shell);
    shell.open_solution().expect("the solution opens");

    // Assert
    assert_eq!((&while_closed["profileCount"], &while_closed["chosenProfile"]), (&json!(0), &Value::Null));
    assert!(shell.wait_until_shown(|waiting| button(waiting, SELECT_STARTUP_ITEM)["text"] == json!("Both")), "{}", profiles(&shell));
}

/// Covers REFS-041 and REFS-058: with "Current selection" the project of the item selected last is started, also after a document was used.
#[test]
fn startup_choice_when_it_is_the_current_selection_should_follow_the_selected_project() {
    // Arrange
    let shell = shell_with("", |options| options).expect("the shell can be set up");
    let alpha = shell.path_of("Alpha/Alpha.csproj");
    let select = |project| {
        shell.context.update(|app| ProjectUsedLast::select(app, project));
        shell.context.run_until_parked();
    };

    // Act
    let chosen = run(&shell, SET_STARTUP_CHOICE, &[("choice", "current-selection")]);
    let at_first = shell.state("debug.startup-items")["startupProject"].clone();
    select(Some(alpha));
    let selected = shell.state("debug.startup-items")["startupProject"].clone();
    select(None);

    // Assert
    assert_eq!(chosen, CommandOutcome::Completed);
    assert_eq!((at_first, selected), (path_text(&shell, "Zeta/Zeta.csproj"), path_text(&shell, "Alpha/Alpha.csproj")));
    assert_eq!(shell.state("debug.startup-items")["startupProject"], path_text(&shell, "Alpha/Alpha.csproj"));
    assert_eq!(profiles(&shell)["choice"], json!("current-selection"));
}

/// Covers REFS-043: "multiple" makes a first profile when there is none and chooses it.
#[test]
fn startup_choice_when_it_is_multiple_without_a_profile_should_make_one_and_choose_it() {
    // Arrange
    let shell = shell_with("", |options| options).expect("the shell can be set up");

    // Act
    let made = change(&shell, SET_STARTUP_CHOICE, &[("choice", "multiple")]);
    let first = profiles(&shell)["chosenProfile"].clone();
    run(&shell, SET_STARTUP_CHOICE, &[("choice", "single")]);
    let again = run(&shell, SET_STARTUP_CHOICE, &[("choice", "multiple")]);

    // Assert
    assert_eq!(made["state"], json!("succeeded"), "{made}");
    assert_eq!(first, json!({ "name": "New Profile", "isShared": false }));
    assert_eq!((again, profiles(&shell)["chosenProfile"].clone()), (CommandOutcome::Completed, first));
}

/// Covers REFS-046 and REFS-064: one build, then every program in the order of the profile, without the debugger.
#[test]
fn start_without_debugging_when_a_profile_is_chosen_should_build_once_and_start_all_in_order() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(ONE_DEBUGGED, |options| starter.configure(options)).expect("the shell can be set up");

    // Act
    let outcome = shell.run(START_WITHOUT_DEBUGGING);
    let before = (starter.asked().len(), of_starts(&shell, "state"));
    finish_build(&shell, BuildOutcome::Succeeded).expect("the build ends");

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert_eq!(before, (0, vec![json!("building"), json!("building")]));
    assert_eq!(starter.asked().iter().map(|asked| asked.command.clone()).collect::<Vec<_>>(), ["Alpha.exe", "Zeta.exe"]);
    assert_eq!(of_starts(&shell, "state"), [json!("running"), json!("running")]);
    assert_eq!(of_starts(&shell, "withDebugger"), [json!(false), json!(false)]);
    assert_eq!(of_starts(&shell, "buildNumber"), [json!(1), json!(1)]);
    assert_eq!(of_starts(&shell, "profile"), [json!("Both"), json!("Both")]);
    assert!(shell.host.try_next_start().is_none(), "a second build was started");
    let status = shell.status_bar();
    assert!(status.contains("2 of 2") && status.contains("Both"), "the status bar says: {status}");
}

/// Covers REFS-046: when the build does not succeed, none is started, and the status bar names the profile.
#[test]
fn start_without_debugging_when_the_build_does_not_succeed_should_start_none_of_the_profile() {
    for (outcome, cause) in [(BuildOutcome::Failed, "the build failed"), (BuildOutcome::Cancelled, "the build was cancelled")] {
        // Arrange
        let starter = FakeStarter::new();
        let shell = shell_with(BESIDE, |options| starter.configure(options)).expect("the shell can be set up");
        shell.run(START_WITHOUT_DEBUGGING);
        let mut build = shell.take_started_build().expect("the start builds first");
        if outcome == BuildOutcome::Cancelled {
            shell.run(CANCEL);
        }

        // Act
        build.send_response(outcome, [0, 1, 0, 2]).expect("the engine reads");

        // Assert
        assert!(shell.wait_until(|waiting| waiting.state("debug.starts")["isStarting"] == json!(false)), "the start goes on after {cause}");
        assert_eq!(of_starts(&shell, "state"), [json!("notStarted"), json!("notStarted")], "{cause}");
        assert!(starter.asked().is_empty(), "a program was started after {cause}");
        let status = shell.status_bar();
        assert!(status.contains("Both") && status.contains(cause), "the status bar says: {status}");
    }
}

/// Covers REFS-064: a program that cannot be started, and a project that builds none, do not keep the others from starting, and are told.
#[test]
fn start_without_debugging_when_one_cannot_be_started_should_start_the_others_and_tell_why() {
    // Arrange
    let text = r#"[{"Name":"Both","Projects":[{"Path":"Lib\\Lib.csproj","Action":"Start"},{"Path":"Alpha\\Alpha.csproj","Action":"Start"},{"Path":"Gone\\Gone.csproj","Action":"Start"},{"Path":"Zeta\\Zeta.csproj","Action":"Start"}]}]"#;
    let start = |program: &rustide_build::ProgramStart| {
        if program.command == "Alpha.exe" { Err("the file is gone".to_owned()) } else { Ok(StartedProgram { process_id: 7, wait: Box::new(|| None) }) }
    };
    let shell = shell_with(text, |options| options.with_program_starter(start)).expect("the shell can be set up");

    // Act
    shell.run(START_WITHOUT_DEBUGGING);
    finish_build(&shell, BuildOutcome::Succeeded).expect("the build ends");

    // Assert
    assert_eq!(of_starts(&shell, "name"), [json!("Lib"), json!("Alpha"), json!("Zeta")], "what the solution does not have is left out");
    let outcomes = of_starts(&shell, "state");
    assert_eq!(&outcomes[..2], [json!("notStarted"), json!("notStarted")]);
    assert_ne!(outcomes[2], json!("notStarted"));
    let reasons = of_starts(&shell, "reason");
    assert!(reasons[0].as_str().is_some_and(|reason| reason.contains("no program")), "{reasons:?}");
    assert!(reasons[1].as_str().is_some_and(|reason| reason.contains("the file is gone")), "{reasons:?}");
    let status = shell.status_bar();
    assert!(status.contains("1 of 3") && status.contains("Lib"), "the status bar says: {status}");
}

/// Covers REFS-064: Start debugs the one project and starts the other beside it; Stop Debugging leaves that one alone.
#[test]
fn start_when_one_project_has_the_debugger_should_start_the_other_beside_it() {
    // Arrange
    let debugging = debugging_with(ONE_DEBUGGED).expect("the shell can be set up");

    // Act
    let (outcome, _program) = debugging.start_with(START).expect("the debugger is started");
    let are_running = debugging.shell.wait_until(|waiting| of_starts(waiting, "state") == [json!("running"), json!("running")]);
    let with_debugger = of_starts(&debugging.shell, "withDebugger");
    debugging.shell.run(STOP_DEBUGGING);
    let has_stopped = debugging.wait_for_session("stopped");

    // Assert
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert!(are_running, "{}", debugging.shell.state("debug.starts"));
    assert_eq!(with_debugger, [json!(true), json!(false)]);
    assert_eq!(debugging.starter.asked().iter().map(|asked| asked.command.clone()).collect::<Vec<_>>(), ["Zeta.exe"]);
    assert!(has_stopped, "{}", debugging.session());
    assert_eq!(of_starts(&debugging.shell, "state")[1], json!("running"));
}

/// Covers REFS-064 and AGENTS.md rule 30: several programs cannot be debugged yet, and nothing pretends to.
#[test]
fn start_when_several_projects_have_the_debugger_should_start_and_build_nothing_and_say_so() {
    // Arrange
    let debugging = debugging_with(TWO_DEBUGGED).expect("the shell can be set up");
    let before = debugging.look();

    // Act
    let outcome = debugging.shell.run(START);

    // Assert
    let message = failure(&outcome);
    assert!(message.contains("Both") && message.contains("not possible yet"), "{outcome:?}");
    assert_eq!(debugging.look(), before);
    assert!(debugging.shell.host.try_next_start().is_none(), "a process was started to build");
}

/// Covers REFS-064: when no project has the debugger, Start starts them without it, and a step has nothing to step into.
#[test]
fn start_when_no_project_has_the_debugger_should_start_all_and_step_into_none() {
    // Arrange
    let debugging = debugging_with(BESIDE).expect("the shell can be set up");

    // Act
    let stepped = debugging.shell.run(STEP_INTO);
    let started = debugging.shell.run(START);
    finish_build(&debugging.shell, BuildOutcome::Succeeded).expect("the build ends");

    // Assert
    assert!(failure(&stepped).contains("debugger"), "{stepped:?}");
    assert!(matches!(started, CommandOutcome::Started { .. }), "{started:?}");
    assert_eq!(debugging.starter.asked().len(), 2);
    assert_eq!(debugging.fake_adapter.start_count(), 0);
}

/// Covers REFS-046: a profile without an action cannot be started, and the button is disabled and says why.
#[test]
fn start_when_the_profile_starts_nothing_should_be_disabled_and_say_why() {
    // Arrange
    let shell = shell_with(r#"[{"Name":"Both","Projects":[]}]"#, |options| options).expect("the shell can be set up");

    // Act
    let start = button(&shell, START);
    let outcome = shell.run(START_WITHOUT_DEBUGGING);

    // Assert
    assert_eq!(start["isEnabled"], json!(false));
    assert!(start["tooltip"].as_str().is_some_and(|tooltip| tooltip.contains("Both")), "{start}");
    assert!(failure(&outcome).contains("Both"), "{outcome:?}");
    assert!(profiles(&shell)["problem"].as_str().is_some_and(|problem| problem.contains("Both")));
    assert!(shell.host.try_next_start().is_none(), "a process was started to build");
}

/// Covers REFS-064: closing the solution drops what waits.
#[test]
fn start_without_debugging_when_the_solution_is_closed_should_start_none_of_the_profile() {
    // Arrange
    let starter = FakeStarter::new();
    let shell = shell_with(BESIDE, |options| starter.configure(options)).expect("the shell can be set up");
    shell.run(START_WITHOUT_DEBUGGING);

    // Act
    shell.close_solution();
    shell.settle();

    // Assert
    assert_eq!(of_starts(&shell, "state"), [json!("notStarted"), json!("notStarted")]);
    assert_eq!(starter.asked().len(), 0);
}

/// Covers REFS-061 and REFS-062: what another program writes is followed, and a file that breaks is told and keeps what was read.
#[test]
fn profiles_when_another_program_writes_the_file_should_follow_it_and_tell_a_broken_one() {
    // Arrange
    let shell = shell_with(BESIDE, |options| options).expect("the shell can be set up");
    let path = shell.path_of("Shop.slnLaunch.user");

    // Act
    fs::write(&path, r#"[{"Name":"Other","Projects":[]}]"#).expect("the file can be written");
    let is_followed = shell.wait_until_shown(|waiting| names(waiting) == ["Other"]);
    fs::write(&path, "[{ broken").expect("the file can be written");
    let is_told = shell.wait_until_shown(|waiting| profiles(waiting)["fileProblems"].as_array().is_some_and(|problems| problems.len() == 1));
    let refused = change(&shell, "debug.new-launch-profile", &[]);

    // Assert
    assert!(is_followed && is_told, "{}", profiles(&shell));
    assert_eq!(names(&shell), ["Other"]);
    assert_eq!(refused["state"], json!("failed"), "{refused}");
    assert!(shell.status_bar().contains("Shop.slnLaunch.user"), "the status bar says: {}", shell.status_bar());
    assert_eq!(fs::read_to_string(&path).expect("the file can be read"), "[{ broken");
}

/// Covers REFS-059: what makes no sense is refused at once.
#[test]
fn commands_when_their_arguments_make_no_sense_should_fail_and_change_nothing() {
    // Arrange
    let shell = shell_with(BESIDE, |options| options).expect("the shell can be set up");
    let alpha = shell.path_of("Alpha/Alpha.csproj").to_string_lossy().into_owned();
    let cases: [(&'static str, &[(&'static str, &str)]); 8] = [
        (SELECT_LAUNCH_PROFILE, &[("profile", "both")]),
        (SELECT_LAUNCH_PROFILE, &[("profile", "Both"), ("shared", "true")]),
        (SELECT_LAUNCH_PROFILE, &[("profile", "Both"), ("shared", "maybe")]),
        (SET_STARTUP_CHOICE, &[("choice", "all")]),
        (SET_LAUNCH_ACTION, &[("profile", "Both"), ("project", &alpha), ("action", "juggle")]),
        (SET_LAUNCH_ACTION, &[("profile", "Both"), ("project", "Nowhere.csproj"), ("action", "start")]),
        ("debug.move-launch-project", &[("profile", "Both"), ("project", &alpha), ("position", "first")]),
        ("debug.share-launch-profile", &[("profile", "Both"), ("isShared", "")]),
    ];

    for (command, arguments) in cases {
        // Act
        let outcome = run(&shell, command, arguments);

        // Assert
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{command} {arguments:?}: {outcome:?}");
        assert_eq!(profiles(&shell)["changes"], json!([]), "{command} {arguments:?}");
    }
}

/// Covers REFS-059: nothing of what starts changes while a build runs or without a solution.
#[test]
fn commands_when_a_build_runs_or_no_solution_is_open_should_be_refused() {
    // Arrange
    let shell = shell_with(BESIDE, |options| options).expect("the shell can be set up");
    let refused = |shown: &BuildShell| {
        let outcomes = [run(shown, SELECT_LAUNCH_PROFILE, &[("profile", "Both")]), run(shown, "debug.new-launch-profile", &[])];
        outcomes.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. }))
    };
    shell.run(START_WITHOUT_DEBUGGING);

    // Act
    let while_building = refused(&shell);
    finish_build(&shell, BuildOutcome::Failed).expect("the build ends");
    shell.close_solution();

    // Assert
    assert!(while_building);
    assert!(refused(&shell));
}

/// Runs the command `id` with `arguments` as an agent for whom the user has turned `permissions` on.
fn run_as_agent(shell: &BuildShell, id: &'static str, arguments: &CommandArguments, permissions: &[&'static AgentPermission]) -> CommandOutcome {
    let names: BTreeSet<&'static str> = permissions.iter().map(|permission| permission.name).collect();
    let outcome = shell.context.update(|app| {
        CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names, |agent_app| {
            CommandDispatcher::run(CommandId::new(id), arguments, agent_app)
        })
    });
    shell.context.run_until_parked();
    outcome
}

/// Covers REFS-065: every command needs Run Programs, and deleting a profile Delete Files too.
#[test]
fn commands_when_an_agent_lacks_a_permission_should_be_refused_with_its_name() {
    // Arrange
    let shell = shell_with(BESIDE, |options| options).expect("the shell can be set up");
    let alpha = shell.path_of("Alpha/Alpha.csproj").to_string_lossy().into_owned();
    let commands = [
        SET_STARTUP_CHOICE,
        SELECT_LAUNCH_PROFILE,
        "debug.new-launch-profile",
        "debug.copy-launch-profile",
        "debug.rename-launch-profile",
        "debug.delete-launch-profile",
        "debug.share-launch-profile",
        SET_LAUNCH_ACTION,
        "debug.move-launch-project",
    ];
    let all = [("profile", "Both"), ("choice", "single"), ("newName", "X"), ("isShared", "true"), ("project", &alpha), ("action", "none"), ("position", "1")];
    let arguments = all.into_iter().fold(CommandArguments::default(), |given, (name, value)| given.with(name, value));

    for command in commands {
        // Act
        let without = run_as_agent(&shell, command, &arguments, &[&DELETE_FILES]);

        // Assert
        assert!(failure(&without).contains(RUN_PROGRAMS.name), "{command}: {without:?}");
    }
    let deleting = run_as_agent(&shell, "debug.delete-launch-profile", &arguments, &[&RUN_PROGRAMS]);
    assert!(failure(&deleting).contains(DELETE_FILES.name), "{deleting:?}");
    assert_eq!((names(&shell), profiles(&shell)["changes"].clone()), (vec!["Both".to_owned()], json!([])));
}

/// Covers REFS-065: a permission that is off by the time the file is written stops the change, and one that is on lets it through.
#[test]
fn change_of_an_agent_when_the_permission_is_off_by_the_time_of_writing_should_fail() {
    // Arrange
    let shell = shell_with(BESIDE, |options| options).expect("the shell can be set up");
    let arguments = CommandArguments::default().with("name", "New");
    let last = |shown: &BuildShell| profiles(shown)["changes"][0].clone();
    let has_ended = |shown: &BuildShell, number: u64| last(shown)["number"] == json!(number) && last(shown)["state"] != json!("writing");

    // Act
    // The permission holds for the command alone, and is off right after it.
    run_as_agent(&shell, "debug.new-launch-profile", &arguments, &[&RUN_PROGRAMS]);
    let has_first_ended = shell.wait_until_shown(|waiting| has_ended(waiting, 1));
    let first = last(&shell);
    shell.context.update(|app| {
        switch_mcp(app, true);
        switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
    });
    run_as_agent(&shell, "debug.new-launch-profile", &arguments, &[&RUN_PROGRAMS]);
    let has_second_ended = shell.wait_until_shown(|waiting| has_ended(waiting, 2));

    // Assert
    assert!(has_first_ended && has_second_ended, "{}", profiles(&shell));
    assert_eq!(first["state"], json!("failed"), "{first}");
    // An agent without a folder may write nowhere, which is said as the reason, or the profile is there.
    let second = last(&shell);
    let is_about_folders = second["state"] == json!("failed") && second["reason"].as_str().is_some_and(|reason| reason.contains("Shop.slnLaunch.user"));
    assert!(second["state"] == json!("succeeded") || is_about_folders, "{second}");
    assert_eq!(names(&shell).contains(&"New".to_owned()), second["state"] == json!("succeeded"));
}

/// Covers STARTBAR-011: the profiles come first in the list, the chosen one with the check mark, and choosing a row there chooses the profile.
#[test]
fn startup_item_list_when_there_are_profiles_should_have_them_in_front() {
    // Arrange
    let mut shell = shell_with("", |options| options).expect("the shell can be set up");
    fs::write(shell.path_of("Shop.slnLaunch.user"), BESIDE).expect("the file can be written");
    assert!(shell.wait_until_shown(|waiting| names(waiting) == ["Both"]), "{}", profiles(&shell));
    let mut window = shell.open_window();

    // Act
    shell.run(SELECT_STARTUP_ITEM);
    window.run_until_parked();
    let line = window.debug_bounds("menu-0-line-1");
    // From the startup project, Zeta, over Alpha to the profile.
    window.simulate_keystrokes("up up enter");
    window.run_until_parked();

    // Assert
    assert!(line.is_some(), "no line is between the profile and the projects");
    assert_eq!(profiles(&shell)["chosenProfile"], json!({ "name": "Both", "isShared": false }));
}
