//! Behavior tests for debugging several programs of a launch profile in one session (specs/debugger/running-and-stepping.md, DEBUGRUN-152 to DEBUGRUN-164;
//! specs/solution-explorer/references.md, REFS-064; specs/options/pages/debugging.md, OPTDEBUG-034), driven as automation does it. Each program has a debugger
//! of its own that the test plays.

use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use gpui::Modifiers;
use rustide_build::BuildOptions;
use rustide_commands::{CommandId, CommandOutcome};
use rustide_debug_adapter::{
    AdapterRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_debug_console::fixtures::{FakeConsoleWindow, FakeConsoleWindows};
use rustide_editor_view::register_text_editor;
use rustide_host_protocol::BuildOutcome;
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::{CommandDispatcher, DETACHING_OBSTACLE, DebugService, DebugServiceError, PlaceStarter, RunPlace, Setting, SettingsRegistry};
use rustide_workspace::SourcePosition;
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    console_shell::{CONSOLE_STATE, ConsoleShell},
    debugging_shell::{BREAK_ALL, CONTINUE, DebuggingShell, START, STEP_INTO, STEP_OVER, STOP_DEBUGGING, is_refused, launch_of},
    fake_starter::FakeStarter,
    launch_profiles::{ONE_DEBUGGED, TWO_DEBUGGED, choose_both, failure, of_starts, run},
    launch_settings::write_settings,
    next_statement::{NEXT_STATEMENT, frame_at, painted_in},
    startup_item::{SOLUTION, projects},
};

/// Ends the session and starts its programs again.
const RESTART: &str = "debug.restart";

/// Makes a program the current one.
const CHOOSE_PROGRAM: &str = "debug.choose-program";

/// Lets go of a program.
const DETACH_PROGRAM: &str = "debug.detach-program";

/// Ends a program.
const TERMINATE_PROGRAM: &str = "debug.terminate-program";

/// Lets go of all programs.
const DETACH_ALL: &str = "debug.detach-all";

/// Ends all programs.
const TERMINATE_ALL: &str = "debug.terminate-all";

/// The option of several programs, as the test changes it.
const BREAK_ALL_PROGRAMS: Setting<bool> = Setting { name: "debug.break-all-programs", default: true, description: "The test's own view of it." };

/// A shell in which every first start of a debugger gets that of Alpha, and every second one that of Zeta.
struct SeveralPrograms {
    /// The shell. Its debugger is that of Alpha.
    debugging: DebuggingShell,
    /// The debugger of Zeta.
    zeta_adapter: FakeDebugAdapter,
}

impl SeveralPrograms {
    /// Sets up the shell with the profile that debugs Alpha and Zeta chosen.
    fn new() -> Result<Self, String> {
        Self::with_shell(|options| options)
    }

    /// Sets up the shell as [`SeveralPrograms::new`] does, with `consoles` in place of what opens the windows of the programs.
    fn with_console_windows(consoles: &FakeConsoleWindows) -> Result<Self, String> {
        let open = consoles.opener();
        Self::with_shell(|options| options.with_console_windows(open))
    }

    /// Sets up the shell with what `configure` makes of its options.
    fn with_shell(configure: impl FnOnce(BuildOptions) -> BuildOptions) -> Result<Self, String> {
        let (alpha_adapter, zeta_adapter) = (FakeDebugAdapter::answering(), FakeDebugAdapter::answering());
        alpha_adapter.set_process_ids(&[100, 101]);
        zeta_adapter.set_process_ids(&[200, 201]);
        let (of_alpha, of_zeta, count) = (alpha_adapter.connector(), zeta_adapter.connector(), AtomicUsize::new(0));
        let connect = move || if count.fetch_add(1, Ordering::Relaxed).is_multiple_of(2) { of_alpha() } else { of_zeta() };
        let starter = FakeStarter::new();
        let shell = BuildShell::with_programs(SOLUTION, &projects(), |options| configure(starter.configure(options).with_debugger_connection(connect)))?;
        choose(&shell, TWO_DEBUGGED)?;
        Ok(Self { debugging: DebuggingShell { shell, starter, fake_adapter: alpha_adapter }, zeta_adapter })
    }

    /// Sets up the shell and starts both programs.
    fn running() -> Result<(Self, FakeDebuggedProgram, FakeDebuggedProgram), String> {
        let several = Self::new()?;
        several.begin(START)?;
        let programs = several.next_programs()?;
        if several.wait_for(["running", "running"]) { Ok((several, programs.0, programs.1)) } else { Err(several.debugging.look().to_string()) }
    }

    /// Runs `command`, which starts them, and lets the build succeed.
    fn begin(&self, command: &'static str) -> Result<CommandOutcome, String> {
        let outcome = self.debugging.shell.run(command);
        let mut build = self.debugging.started_build(&outcome)?;
        build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).map_err(|error| error.to_string())?;
        Ok(outcome)
    }

    /// Waits until both debuggers were started, and returns their programs.
    fn next_programs(&self) -> Result<(FakeDebuggedProgram, FakeDebuggedProgram), String> {
        let counts = [&self.debugging.fake_adapter, &self.zeta_adapter].map(FakeDebugAdapter::start_count);
        let begun = self.debugging.shell.wait_until(|waiting| listed(waiting, "processId").iter().filter_map(Value::as_u64).count() == 2);
        if !begun {
            return Err(format!("not both are debugged ({counts:?}): {}", self.debugging.look()));
        }
        let alpha = self.debugging.fake_adapter.next_program().ok_or("Alpha has no debugger")?;
        let zeta = self.zeta_adapter.next_program().ok_or("Zeta has no debugger")?;
        Ok((alpha, zeta))
    }

    /// Waits until the first debugger of `adapter` was started, which happens only while the shell works, and returns its program.
    fn first_program(&self, adapter: &FakeDebugAdapter) -> Option<FakeDebuggedProgram> {
        self.debugging.shell.wait_until(|_| adapter.start_count() > 0).then(|| adapter.next_program()).flatten()
    }

    /// Waits until the debugger of `program` was asked to start it, which happens only while the shell works.
    fn wait_for_launch(&self, program: &FakeDebuggedProgram) -> bool {
        self.debugging.shell.wait_until(|_| program.requests().iter().any(|request| matches!(request, AdapterRequest::Launch(_))))
    }

    /// Waits until the programs are in `states`.
    fn wait_for(&self, states: [&str; 2]) -> bool {
        self.debugging.shell.wait_until(|waiting| listed(waiting, "state") == states)
    }

    /// Lets go of the program with the process `process_id` through the service, because no command does it yet (DEBUGRUN-161).
    fn detach(&self, process_id: u32) -> Result<(), DebugServiceError> {
        detach_in(&self.debugging.shell, process_id)
    }

    /// Returns the numbers of the processes that are debugged.
    fn processes(&self) -> Vec<Value> {
        listed(&self.debugging.shell, "processId")
    }

    /// Returns the process of the current program.
    fn current(&self) -> Value {
        self.debugging.session().get("processId").cloned().unwrap_or_default()
    }
}

/// Writes `text` as the profiles of the solution of `shell`, and chooses "Both".
fn choose(shell: &BuildShell, text: &str) -> Result<(), String> {
    fs::write(shell.path_of("Shop.slnLaunch.user"), text).map_err(|error| error.to_string())?;
    choose_both(shell, text)
}

/// Lets go of the program of `shell` with the process `process_id` through the service.
fn detach_in(shell: &BuildShell, process_id: u32) -> Result<(), DebugServiceError> {
    let detached = shell.context.update(|app| DebugService::global(app).update(app, |service, context| service.detach_program(process_id, context)));
    shell.context.run_until_parked();
    detached
}

/// Returns the field `field` of each program in the state `debug.programs`.
fn listed(shell: &BuildShell, field: &str) -> Vec<Value> {
    let programs = shell.state("debug.programs").get("programs").and_then(Value::as_array).cloned().unwrap_or_default();
    programs.iter().map(|program| program.get(field).cloned().unwrap_or_default()).collect()
}

/// Covers DEBUGRUN-152, DEBUGRUN-164 and REFS-064: one build, then the programs of the profile in their order, each with its debugger, in one session.
#[test]
fn start_when_several_projects_have_the_debugger_should_debug_all_in_one_session() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");

    // Act
    let outcome = several.begin(START).expect("the build succeeds");
    let (alpha, zeta) = several.next_programs().expect("both are debugged");

    // Assert
    let shell = &several.debugging.shell;
    assert_eq!(outcome, CommandOutcome::Started { operation: 1 });
    assert_eq!((listed(shell, "name"), listed(shell, "startNumber")), (vec![json!("Alpha"), json!("Zeta")], vec![json!(1), json!(2)]));
    assert_eq!((listed(shell, "isCurrent"), several.current()), (vec![json!(true), json!(false)], json!(100)));
    assert_eq!([&alpha, &zeta].map(|program| launch_of(program).map(|launch| launch.program)), [Some("Alpha.exe".to_owned()), Some("Zeta.exe".to_owned())]);
    assert!(shell.wait_until(|waiting| of_starts(waiting, "state") == ["running", "running"]), "{}", shell.state("debug.starts"));
    assert!(shell.wait_until(|waiting| waiting.status_bar().contains("2 of 2")), "the status bar says: {}", shell.status_bar());
    assert!(several.debugging.starter.asked().is_empty() && shell.host.try_next_start().is_none(), "something was started twice");
}

/// Covers DEBUGRUN-152 and DEBUGRUN-180 to DEBUGRUN-183: each program of a profile that is debugged gets the launch settings of its own project.
#[test]
fn start_when_several_projects_have_launch_settings_should_give_each_debugged_program_its_own() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");
    let shell = &several.debugging.shell;
    for (project, word) in [("Alpha", "of-alpha"), ("Zeta", "of-zeta")] {
        let profile = json!({ "commandName": "Project", "commandLineArgs": word, "environmentVariables": { "OWN_WORD": word } });
        write_settings(shell, project, &json!({ "profiles": { project: profile } }).to_string()).expect("the file can be written");
    }

    // Act
    several.begin(START).expect("the build succeeds");
    let (alpha, zeta) = several.next_programs().expect("both are debugged");

    // Assert
    let launches = [&alpha, &zeta].map(|program| launch_of(program).expect("the debugger was handed a program"));
    assert_eq!([&launches[0], &launches[1]].map(|launch| launch.arguments.last().map(String::as_str)), [Some("of-alpha"), Some("of-zeta")]);
    assert_eq!([&launches[0], &launches[1]].map(|launch| launch.environment.get("OWN_WORD").map(String::as_str)), [Some("of-alpha"), Some("of-zeta")]);
    let profiles: Vec<Value> = of_starts(shell, "launchSettings").iter().map(|settings| settings["profile"].clone()).collect();
    assert_eq!(profiles, ["Alpha", "Zeta"]);
}

/// Covers DEBUGRUN-159 and DEBUGRUN-184: when the launch settings of the second project cannot be used, its program is not started and the first is ended.
#[test]
fn start_when_the_launch_settings_of_the_second_project_are_broken_should_end_the_first_and_say_why() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");
    let shell = &several.debugging.shell;
    write_settings(shell, "Zeta", "{ broken").expect("the file can be written");

    // Act
    several.begin(START).expect("the build succeeds");
    let is_over = shell.wait_until(|waiting| of_starts(waiting, "state") == ["ended", "notStarted"]);
    let is_told = shell.wait_until(|waiting| waiting.status_bar().contains("launchSettings.json"));

    // Assert
    assert!(is_over && is_told, "{}", several.debugging.look());
    assert_eq!((several.zeta_adapter.start_count(), several.processes()), (0, Vec::new()));
}

/// Covers DEBUGRUN-152: the second program is started only when the first one was.
#[test]
fn start_when_the_first_program_is_still_being_started_should_let_the_second_wait() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");
    several.debugging.fake_adapter.leave_unanswered("launch");

    // Act
    several.begin(START).expect("the build succeeds");
    let alpha = several.first_program(&several.debugging.fake_adapter).expect("the debugger of Alpha is started");
    let is_asked = several.wait_for_launch(&alpha);
    several.debugging.shell.settle();

    // Assert
    assert!(is_asked);
    assert_eq!((several.zeta_adapter.start_count(), several.debugging.is_starting()), (0, Some(true)));
}

/// Covers REFS-064: a step starts both, and only the first pauses at its first statement.
#[test]
fn step_into_when_several_projects_have_the_debugger_should_pause_the_first_at_its_first_statement() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");

    // Act
    several.begin(STEP_INTO).expect("the build succeeds");
    let (alpha, zeta) = several.next_programs().expect("both are debugged");

    // Assert
    assert_eq!([&alpha, &zeta].map(|program| launch_of(program).map(|launch| launch.should_stop_at_entry)), [Some(true), Some(false)]);
    assert!(several.wait_for(["paused", "paused"]), "{}", several.debugging.look());
    assert_eq!(several.current(), json!(100));
}

/// Covers DEBUGRUN-155 and DEBUGRUN-120: a place that the programs are started to counts for both.
#[test]
fn start_to_a_place_when_several_projects_have_the_debugger_should_give_it_to_both() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");
    let shell = &several.debugging.shell;
    let place = RunPlace { path: shell.path_of("Zeta/Cart.cs"), start: SourcePosition { line: 5, column: Some(9) }, is_forced: false };

    // Act
    let started = shell.context.update(|app| PlaceStarter::of(app).map(|starter| (starter.start)(place, app)));
    shell.context.run_until_parked();
    shell.take_started_build().expect("a build was started").send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
    let (alpha, zeta) = several.next_programs().expect("both are debugged");

    // Assert
    assert_eq!(started, Some(Ok(1)));
    let is_told = |program: &FakeDebuggedProgram| {
        program.wait_for_request(|request| matches!(request, AdapterRequest::SetBreakpoints { breakpoints, .. } if !breakpoints.is_empty())).is_some()
    };
    assert_eq!([&alpha, &zeta].map(is_told), [true, true]);
}

/// Covers DEBUGRUN-159: when the second cannot be started, the first is ended, and the status bar names the second and why.
#[test]
fn start_when_the_second_program_cannot_be_started_should_end_the_first_and_say_why() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");
    several.zeta_adapter.fail_next_start();

    // Act
    several.begin(START).expect("the build succeeds");
    let shell = &several.debugging.shell;
    let is_over = shell.wait_until(|waiting| of_starts(waiting, "state") == ["ended", "notStarted"]);
    let is_told = shell.wait_until(|waiting| waiting.status_bar().contains("Zeta"));

    // Assert
    assert!(is_over && is_told, "{}", several.debugging.look());
    assert_eq!((several.debugging.session()["state"].clone(), several.processes()), (json!("stopped"), Vec::new()));
    let status = shell.status_bar();
    assert!(status.contains("Both") && status.contains("Zeta was not started"), "the status bar says: {status}");
}

/// Covers DEBUGRUN-159: when the first cannot be started, the second is not either.
#[test]
fn start_when_the_first_program_cannot_be_started_should_not_start_the_second() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");
    several.debugging.fake_adapter.fail_next_start();

    // Act
    several.begin(START).expect("the build succeeds");
    let shell = &several.debugging.shell;
    let is_over = shell.wait_until(|waiting| of_starts(waiting, "state") == ["notStarted", "notStarted"]);
    shell.settle();

    // Assert
    assert!(is_over, "{}", several.debugging.look());
    assert_eq!(several.zeta_adapter.start_count(), 0);
    let status = shell.status_bar();
    assert!(status.contains("0 of 2") && status.contains("Alpha was not started"), "the status bar says: {status}");
}

/// Covers DEBUGRUN-159: Stop Debugging while the second is being started ends both, and while the first is being started the second never comes.
#[test]
fn stop_debugging_when_a_program_is_still_being_started_should_end_all_and_start_no_more() {
    for (is_first_silent, expected_count) in [(true, 0), (false, 1)] {
        // Arrange
        let several = SeveralPrograms::new().expect("the shell can be set up");
        let silent = if is_first_silent { &several.debugging.fake_adapter } else { &several.zeta_adapter };
        silent.leave_unanswered("launch");
        several.begin(START).expect("the build succeeds");
        let program = several.first_program(silent).expect("the debugger is started");
        let is_asked = several.wait_for_launch(&program);

        // Act
        let outcome = several.debugging.shell.run(STOP_DEBUGGING);
        several.debugging.shell.settle();

        // Assert
        assert!(is_asked, "first: {is_first_silent}");
        assert_eq!((outcome, several.debugging.is_starting()), (CommandOutcome::Completed, Some(false)), "first: {is_first_silent}");
        assert_eq!(several.zeta_adapter.start_count(), expected_count, "first: {is_first_silent}");
        assert_eq!((several.processes(), several.debugging.session()["state"].clone()), (Vec::new(), json!("stopped")), "first: {is_first_silent}");
    }
}

/// Covers DEBUGRUN-154 and DEBUGRUN-155: the controls of the session are about both: Break All and Continue. While the option is off, Break All is enabled as
/// long as one runs (OPTDEBUG-034).
#[test]
fn session_commands_when_several_programs_are_debugged_should_move_all() {
    for breaks_together in [true, false] {
        // Arrange
        let (several, _alpha, zeta) = SeveralPrograms::running().expect("both run");
        let shell = &several.debugging.shell;
        shell.context.update(|app| SettingsRegistry::set(app, &BREAK_ALL_PROGRAMS, breaks_together));

        // Act
        zeta.pause("breakpoint");
        let has_stopped = several.wait_for([if breaks_together { "paused" } else { "running" }, "paused"]);
        let (current, can_break) = (several.current(), shell.is_enabled(BREAK_ALL));
        let broken = (!breaks_together).then(|| shell.run(BREAK_ALL));
        let are_paused = several.wait_for(["paused", "paused"]);
        let continued = shell.run(CONTINUE);
        let are_running = several.wait_for(["running", "running"]);

        // Assert
        assert!(has_stopped && are_paused && are_running, "together: {breaks_together}: {}", several.debugging.look());
        assert_eq!((current, can_break), (json!(200), !breaks_together), "together: {breaks_together}");
        assert!(broken.is_none_or(|outcome| outcome == CommandOutcome::Completed), "together: {breaks_together}");
        assert_eq!(continued, CommandOutcome::Completed, "together: {breaks_together}");
    }
}

/// Covers DEBUGRUN-163, DEBUGRUN-153 and DEBUGRUN-161: the commands act on the program whose process they are given, and the start of one that the service lets
/// go of is told as detached.
#[test]
fn program_commands_when_given_a_process_should_act_on_that_program() {
    // Arrange
    let (several, _alpha, zeta) = SeveralPrograms::running().expect("both run");
    let shell = &several.debugging.shell;

    // Act
    let chosen = run(shell, CHOOSE_PROGRAM, &[("processId", "200")]);
    let current = several.current();
    let detached = several.detach(200);
    let is_let_go = shell.wait_until(|waiting| of_starts(waiting, "state") == ["running", "detached"]);
    let left = several.processes();
    let terminated = run(shell, TERMINATE_PROGRAM, &[("processId", "100")]);
    let has_ended = several.debugging.wait_for_session("stopped");

    // Assert
    assert_eq!((detached, [chosen, terminated]), (Ok(()), [const { CommandOutcome::Completed }; 2]));
    assert_eq!((current, left), (json!(200), vec![json!(100)]));
    assert!(is_let_go && has_ended, "{}", several.debugging.look());
    assert!(zeta.requests().contains(&AdapterRequest::Disconnect { should_end_program: false }), "{:?}", zeta.requests());
    assert_eq!(of_starts(shell, "state"), ["ended", "detached"]);
    assert_eq!(of_starts(shell, "processId"), [json!(100), json!(200)]);
}

/// Covers DEBUGRUN-163: without a session, without a process, and with one that no program has, they fail, say why, and change nothing.
#[test]
fn program_commands_when_there_is_no_such_program_should_fail_and_change_nothing() {
    // Arrange
    let idle = DebuggingShell::new().expect("the shell can be set up");
    let (several, _alpha, _zeta) = SeveralPrograms::running().expect("both run");
    let shell = &several.debugging.shell;
    let before = shell.state("debug.programs");

    for command in [CHOOSE_PROGRAM, TERMINATE_PROGRAM] {
        // Act
        let without_session = run(&idle.shell, command, &[("processId", "100")]);
        let is_enabled = [idle.shell.is_enabled(command), shell.is_enabled(command)];
        let refused = [&[][..], &[("processId", "seven")], &[("processId", "7")]].map(|arguments| run(shell, command, arguments));

        // Assert
        assert!(failure(&without_session).contains("stopped"), "{command}: {without_session:?}");
        assert_eq!(is_enabled, [false, true], "{command}");
        assert!(refused.iter().all(|outcome| !failure(outcome).is_empty()), "{command}: {refused:?}");
        assert!(failure(&refused[2]).contains('7'), "{command}: {:?}", refused[2]);
        assert_eq!(shell.state("debug.programs"), before, "{command}");
    }
}

/// Covers DEBUGRUN-161, DEBUGRUN-163, DEBUGRUN-166 and AGENTS.md rule 30: the commands that let go of programs are not implemented. Run by a person or an agent
/// they say why, ask the debuggers nothing and leave both programs debugged.
#[test]
fn detach_commands_when_run_should_say_why_they_are_not_implemented_and_change_nothing() {
    // Arrange
    let (several, alpha, zeta) = SeveralPrograms::running().expect("both run");
    let shell = &several.debugging.shell;
    let before = several.debugging.look();

    for (command, arguments) in [(DETACH_PROGRAM, &[("processId", "200")][..]), (DETACH_ALL, &[])] {
        // Act
        let outcomes = [run(shell, command, arguments), several.debugging.run_as_allowed_agent(command)];
        shell.settle();

        // Assert
        let is_told = |outcome: &CommandOutcome| matches!(outcome, CommandOutcome::NotImplemented { message } if message.contains(DETACHING_OBSTACLE));
        assert!(outcomes.iter().all(is_told), "{command}: {outcomes:?}");
        assert!(shell.status_bar().contains(DETACHING_OBSTACLE), "{command}: the status bar says: {}", shell.status_bar());
        assert!(!shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(command))), "{command}");
        assert_eq!(several.debugging.look(), before, "{command}");
        let is_let_go = |program: &FakeDebuggedProgram| program.requests().iter().any(|request| matches!(request, AdapterRequest::Disconnect { .. }));
        assert_eq!([&alpha, &zeta].map(is_let_go), [false, false], "{command}");
    }
}

/// Covers DEBUGRUN-163: an agent needs Run Programs to detach and to terminate, and nothing to choose.
#[test]
fn program_commands_when_an_agent_runs_them_should_need_what_the_specification_says() {
    // Arrange
    let (several, _alpha, _zeta) = SeveralPrograms::running().expect("both run");

    // Act
    let [chosen, detached, terminated] = [CHOOSE_PROGRAM, DETACH_PROGRAM, TERMINATE_PROGRAM].map(|command| several.debugging.run_as_agent(command));

    // Assert
    assert!(!is_refused(&chosen) && failure(&chosen).contains("processId"), "{chosen:?}");
    assert!(is_refused(&detached) && is_refused(&terminated), "{detached:?}, {terminated:?}");
    assert_eq!(several.processes(), [json!(100), json!(200)]);
    let labels = [CHOOSE_PROGRAM, DETACH_PROGRAM, TERMINATE_PROGRAM]
        .map(|command| several.debugging.shell.context.read(|app| CommandDispatcher::label(app, CommandId::new(command)).to_string()));
    assert_eq!(labels, ["Switch To Process", "Detach Process", "Terminate Process"]);
}

/// Covers DEBUGRUN-160: Restart starts both again in their order, also one that has ended by then.
#[test]
fn restart_when_one_of_the_programs_has_ended_should_start_both_again() {
    // Arrange
    let (several, alpha, _zeta) = SeveralPrograms::running().expect("both run");
    alpha.exit(0);
    let shell = &several.debugging.shell;
    let has_ended = shell.wait_until(|_| several.processes() == [json!(200)]);

    // Act
    let outcome = several.begin(RESTART).expect("the build succeeds");
    let are_debugged = shell.wait_until(|_| several.processes() == [json!(101), json!(201)]);

    // Assert
    assert_eq!((has_ended, outcome), (true, CommandOutcome::Started { operation: 3 }));
    assert!(are_debugged, "{}", several.debugging.look());
    assert_eq!(of_starts(shell, "name"), ["Alpha", "Zeta", "Alpha", "Zeta"]);
    assert!(shell.wait_until(|waiting| of_starts(waiting, "state") == ["ended", "ended", "running", "running"]), "{}", shell.state("debug.starts"));
}

/// Covers DEBUGRUN-160: a program that was detached is started again only when it has ended; else the start says that it still runs.
#[test]
fn restart_when_a_program_was_detached_should_not_start_a_second_copy() {
    for still_runs in [true, false] {
        // Arrange
        let (several, _alpha, _zeta) = SeveralPrograms::running().expect("both run");
        let shell = &several.debugging.shell;
        let clock = move |_: u32| still_runs.then_some(Duration::ZERO);
        shell.context.update(|app| DebugService::global(app).update(app, |service, _| service.set_processor_clock(Arc::new(clock))));
        several.detach(200).expect("the debugger is asked");
        let is_let_go = shell.wait_until(|_| several.processes() == [json!(100)]);

        // Act
        several.begin(RESTART).expect("the build succeeds");
        let expected = if still_runs { vec![json!(101)] } else { vec![json!(101), json!(201)] };
        let are_debugged = shell.wait_until(|_| several.processes() == expected);

        // Assert
        assert!(is_let_go && are_debugged, "still runs: {still_runs}: {}", several.debugging.look());
        assert_eq!(several.zeta_adapter.start_count(), if still_runs { 1 } else { 2 }, "still runs: {still_runs}");
        let reason = of_starts(shell, "reason").pop().unwrap_or_default();
        assert_eq!(reason.as_str().is_some_and(|reason| reason.contains("still runs")), still_runs, "{reason}");
    }
}

/// Covers DEBUGRUN-160: a program that runs beside the debugged one is started again only when it has ended.
#[test]
fn restart_when_a_program_runs_without_the_debugger_should_start_it_again_only_when_it_has_ended() {
    for has_ended in [false, true] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        choose(&debugging.shell, ONE_DEBUGGED).expect("the profile can be chosen");
        let (_, _program) = debugging.start_with(START).expect("the debugger is started");
        let mut are_running = debugging.shell.wait_until(|waiting| of_starts(waiting, "state") == ["running", "running"]);
        if has_ended {
            debugging.starter.end_program(Some(0)).expect("the program runs");
            are_running &= debugging.shell.wait_until(|waiting| of_starts(waiting, "state") == ["running", "ended"]);
        }

        // Act
        let outcome = debugging.shell.run(RESTART);
        let _next_program = debugging.finish_start(&outcome).expect("the start goes on");
        let is_over = debugging.shell.wait_until(|_| debugging.is_starting() == Some(false));
        debugging.shell.settle();

        // Assert
        assert!(are_running && is_over && debugging.wait_for_session("running"), "ended: {has_ended}: {}", debugging.look());
        assert_eq!(debugging.starter.asked().len(), if has_ended { 2 } else { 1 }, "ended: {has_ended}");
    }
}

/// Covers DEBUGRUN-161 and DEBUGRUN-143: the window of a detached program stays, without a word about an end, also when the next session begins.
#[test]
fn detach_when_the_program_has_a_console_window_should_leave_the_window_open() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_process_ids(&[100, 101]);
    let shell = ConsoleShell::new(fake_adapter).expect("the shell can be set up");
    let (window, _program) = shell.start_with_window().expect("the program runs with a window");

    // Act
    let detached = detach_in(&shell.debugging.shell, 100);
    let has_ended = shell.debugging.wait_for_session("stopped");
    let next: Option<(FakeConsoleWindow, FakeDebuggedProgram)> = shell.start_with_window().ok();
    shell.debugging.shell.settle();

    // Assert
    assert_eq!((detached, has_ended, next.is_some()), (Ok(()), true, true));
    assert!(!window.is_let_go(), "the window of the detached program was closed");
}

/// Covers DEBUGRUN-165: while the chosen program runs and another one is paused, Continue and Start can run, Start is called Continue, and they let the paused
/// one run on. The steps, which are of the current program, cannot run.
#[test]
fn continue_when_the_current_program_runs_and_another_is_paused_should_let_that_one_run_on() {
    for command in [CONTINUE, START] {
        // Arrange
        let (several, _alpha, zeta) = SeveralPrograms::running().expect("both run");
        let shell = &several.debugging.shell;
        shell.context.update(|app| SettingsRegistry::set(app, &BREAK_ALL_PROGRAMS, false));
        let while_all_run = [CONTINUE, START].map(|id| shell.is_enabled(id));
        zeta.pause("breakpoint");
        let has_stopped = several.wait_for(["running", "paused"]);
        run(shell, CHOOSE_PROGRAM, &[("processId", "100")]);

        // Act
        let label = shell.context.read(|app| CommandDispatcher::label(app, CommandId::new(START)).to_string());
        let are_enabled = [CONTINUE, START, STEP_INTO].map(|id| shell.is_enabled(id));
        let outcome = shell.run(command);
        let are_running = several.wait_for(["running", "running"]);

        // Assert
        assert!(has_stopped && are_running, "{command}: {}", several.debugging.look());
        assert_eq!((while_all_run, are_enabled), ([false, false], [true, true, false]), "{command}");
        assert_eq!((label.as_str(), outcome, several.current()), ("Continue", CommandOutcome::Completed, json!(100)), "{command}");
        assert!(shell.host.try_next_start().is_none(), "{command} has started a build");
    }
}

/// Covers DEBUGRUN-166: Terminate All ends all programs, and with the service, because no command does it yet, all are let go of; both end the session.
#[test]
fn acting_on_all_programs_when_several_are_debugged_should_act_on_each() {
    for (is_detaching, expected) in [(true, "detached"), (false, "ended")] {
        // Arrange
        let (several, _alpha, _zeta) = SeveralPrograms::running().expect("both run");
        let shell = &several.debugging.shell;
        let can_run = shell.wait_until(|waiting| waiting.is_enabled(TERMINATE_ALL));

        // Act
        let is_done = if is_detaching {
            shell.context.update(|app| DebugService::global(app).update(app, DebugService::detach_all)).is_ok()
        } else {
            shell.run(TERMINATE_ALL) == CommandOutcome::Completed
        };
        let is_over = several.debugging.wait_for_session("stopped");

        // Assert
        assert!(can_run && is_done && is_over, "{expected}: {}", several.debugging.look());
        assert_eq!(of_starts(shell, "state"), [expected, expected]);
    }
}

/// Covers DEBUGRUN-166 and DEBUGRUN-078: without a session Terminate All fails and says so, Detach All, which is not implemented, says that at any time, and an
/// agent needs Run Programs for both.
#[test]
fn commands_for_all_programs_when_they_cannot_run_should_fail_and_change_nothing() {
    // Arrange
    let idle = DebuggingShell::new().expect("the shell can be set up");
    let (several, _alpha, _zeta) = SeveralPrograms::running().expect("both run");

    // Act
    let without_session = [DETACH_ALL, TERMINATE_ALL].map(|command| idle.shell.run(command));
    let as_agent = [DETACH_ALL, TERMINATE_ALL].map(|command| several.debugging.run_as_agent(command));

    // Assert
    assert!(matches!(without_session[0], CommandOutcome::NotImplemented { .. }), "{without_session:?}");
    assert!(failure(&without_session[1]).contains("stopped") && !idle.shell.is_enabled(TERMINATE_ALL), "{without_session:?}");
    assert!(as_agent.iter().all(is_refused), "{as_agent:?}");
    assert_eq!(several.processes(), [json!(100), json!(200)]);
}

/// Covers DEBUGRUN-149 and DEBUGRUN-152: after a start of several programs the state tells of the window of each, with its start and its project, and at the
/// top of that of the last one.
#[test]
fn console_state_when_several_programs_have_windows_should_tell_of_each() {
    // Arrange
    let consoles = FakeConsoleWindows::default();
    let several = SeveralPrograms::with_console_windows(&consoles).expect("the shell can be set up");
    several.begin(START).expect("the build succeeds");
    let (_alpha, _zeta) = several.next_programs().expect("both are debugged");
    let windows = [consoles.next_window(), consoles.next_window()];
    let shell = &several.debugging.shell;
    let field = |name: &str| -> Vec<Value> {
        let programs = shell.state(CONSOLE_STATE).get("programs").and_then(Value::as_array).cloned().unwrap_or_default();
        programs.iter().map(|program| program.get(name).cloned().unwrap_or_default()).collect()
    };

    // Act
    let are_open = shell.wait_until(|_| field("isOpen") == [json!(true), json!(true)]);

    // Assert
    assert!(are_open && windows.iter().all(Option::is_some), "{}", shell.state(CONSOLE_STATE));
    assert_eq!((field("startNumber"), field("name")), (vec![json!(1), json!(2)], vec![json!("Alpha"), json!("Zeta")]));
    assert_eq!(shell.state(CONSOLE_STATE)["startNumber"], json!(2));
}

/// Covers DEBUGRUN-167: the statement of the first pause has the ordinary look; after the choice of another paused program it has the other fill, and the state
/// says so; when the same program pauses again it has the ordinary one.
#[test]
fn next_statement_when_another_program_is_shown_should_have_the_other_look() {
    // Arrange
    let (mut several, _alpha, zeta) = SeveralPrograms::running().expect("both run");
    several.debugging.shell.context.update(register_text_editor).expect("the editor registers");
    for (adapter, name) in [(&several.debugging.fake_adapter, "Alpha.cs"), (&several.zeta_adapter, "Zeta.cs")] {
        let path = several.debugging.shell.path_of(name);
        fs::write(&path, "one();\ntwo();\nthree();\n").expect("the file can be written");
        adapter.set_frames(vec![frame_at(Some(&path), [2, 1, 2, 7])]);
    }
    let mut window = several.debugging.shell.open_window();
    let looks: [fn(&ThemeColors) -> ThemeColor; 2] = [|colors| colors.next_statement_fill, |colors| colors.next_statement_elsewhere_fill];
    let is_marked_in = |shell: &BuildShell, name: &str| {
        shell.wait_until_shown(|waiting| {
            let state = waiting.state(NEXT_STATEMENT);
            state["isMarked"] == json!(true) && state["path"].as_str().is_some_and(|path| path.ends_with(name))
        })
    };
    let is_elsewhere = |shell: &BuildShell| shell.state(NEXT_STATEMENT).get("isElsewhere").cloned();

    // Act
    zeta.pause("breakpoint");
    let are_paused = several.wait_for(["paused", "paused"]) && is_marked_in(&several.debugging.shell, "Zeta.cs");
    let first = (is_elsewhere(&several.debugging.shell), looks.map(|look| painted_in(&mut window, look)));
    run(&several.debugging.shell, CHOOSE_PROGRAM, &[("processId", "100")]);
    let is_chosen = is_marked_in(&several.debugging.shell, "Alpha.cs");
    let chosen = (is_elsewhere(&several.debugging.shell), looks.map(|look| painted_in(&mut window, look)));
    several.debugging.shell.run(STEP_OVER);
    let has_stepped = several.debugging.shell.wait_until_shown(|waiting| waiting.state(NEXT_STATEMENT).get("elapsedMilliseconds").is_some())
        && is_marked_in(&several.debugging.shell, "Alpha.cs");
    let stepped = is_elsewhere(&several.debugging.shell);

    // Assert
    assert!(are_paused && is_chosen && has_stepped, "{}", several.debugging.shell.state(NEXT_STATEMENT));
    assert_eq!((first, chosen), ((None, [1, 0]), (Some(json!(true)), [0, 1])));
    assert_eq!(stepped, None);
}

/// The second row of the toolbar.
const SECOND_ROW: &str = "shell.second-toolbar";

/// Returns the field `field` of the boxes Process, Thread and Stack Frame, or nothing while they are not there.
fn boxes(shell: &BuildShell, field: &str) -> Vec<Value> {
    let row = shell.state(SECOND_ROW);
    let boxes = row.as_array().into_iter().flatten().filter(|item| item["kind"] == "dropDownBox");
    boxes.map(|item| item.get(field).cloned().unwrap_or_default()).collect()
}

/// Covers DEBUGRUN-011, DEBUGRUN-168 and MAINWIN-052: the second row is there during a session alone. While the programs run it names the current one, and
/// Thread and Stack Frame are empty and disabled.
#[test]
fn second_toolbar_row_when_the_programs_run_should_name_the_current_one_alone() {
    // Arrange
    let without_a_session = SeveralPrograms::new().expect("the shell can be set up");

    // Act
    let (several, _alpha, _zeta) = SeveralPrograms::running().expect("both programs run");

    // Assert
    let shell = &several.debugging.shell;
    assert_eq!(without_a_session.debugging.shell.state(SECOND_ROW), json!([]));
    assert_eq!(boxes(shell, "label"), ["Process", "Thread", "Stack Frame"]);
    let texts = boxes(shell, "text");
    assert!(texts[0].as_str().is_some_and(|text| text.starts_with("[100] ")), "{texts:?}");
    assert_eq!(texts[1..], [json!(""), json!("")]);
    assert_eq!((boxes(shell, "isEnabled")[0].clone(), boxes(shell, "isEnabled")[2].clone()), (json!(true), json!(false)));
    assert!(!failure(&shell.run("debug.stack-frame-list")).is_empty(), "there is no call to list");
}

/// Covers DEBUGRUN-168: with the programs paused, Stack Frame has the current call. Choosing Zeta changes all boxes to it.
#[test]
fn session_boxes_when_another_program_is_chosen_should_follow_it() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");
    for (adapter, name) in [(&several.debugging.fake_adapter, "Alpha.Main()"), (&several.zeta_adapter, "Zeta.Main()")] {
        adapter.set_frames(vec![json!({"id": 1, "name": name, "line": 0, "column": 0})]);
    }
    several.begin(START).expect("the build succeeds");
    let (alpha, _zeta) = several.next_programs().expect("both are debugged");
    assert!(several.wait_for(["running", "running"]), "{}", several.debugging.look());
    let shell = &several.debugging.shell;
    let has_call = |name: &str| shell.wait_until(|waiting| boxes(waiting, "text").last() == Some(&json!(name)));

    // Act
    alpha.pause("breakpoint");
    let shows_alpha = has_call("Alpha.Main()");
    let outcome = run(shell, CHOOSE_PROGRAM, &[("processId", "200")]);
    let shows_zeta = has_call("Zeta.Main()");

    // Assert
    assert_eq!((shows_alpha, outcome, shows_zeta), (true, CommandOutcome::Completed, true), "{}", shell.state(SECOND_ROW));
    let texts = boxes(shell, "text");
    assert!(texts[0].as_str().is_some_and(|text| text.starts_with("[200] ")), "{texts:?}");
    assert_eq!(boxes(shell, "isEnabled")[2], json!(true));
}

/// Covers DEBUGRUN-168: the list of the box Process opens and closes with its command and lists the programs; a click on the second makes it the current one.
#[test]
fn process_list_when_its_second_row_is_clicked_should_make_that_program_the_current_one() {
    // Arrange
    let (mut several, _alpha, _zeta) = SeveralPrograms::running().expect("both programs run");
    let mut window = several.debugging.shell.open_window();
    let is_open = |seen: &SeveralPrograms| boxes(&seen.debugging.shell, "isOpen")[0].clone();

    // Act
    several.debugging.shell.run("debug.process-list");
    let opened = is_open(&several);
    several.debugging.shell.run("debug.process-list");
    let closed = is_open(&several);
    several.debugging.shell.run("debug.process-list");
    window.run_until_parked();
    let row = window.debug_bounds("menu-choice-1").expect("the row of Zeta is drawn");
    window.simulate_click(row.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    assert_eq!((opened, closed, is_open(&several)), (json!(true), json!(false), json!(false)));
    assert_eq!(several.current(), json!(200));
    assert!(window.debug_bounds("second-toolbar-row").is_some(), "the second row is not drawn");
}

/// Covers DEBUGRUN-168: an open list of calls closes when the program runs on, and does not open by itself at the next pause.
#[test]
fn stack_frame_list_when_the_program_runs_on_should_close_for_good() {
    // Arrange
    let (several, alpha, _zeta) = SeveralPrograms::running().expect("both programs run");
    several.debugging.fake_adapter.set_frames(vec![json!({"id": 1, "name": "Alpha.Main()", "line": 0, "column": 0})]);
    let shell = &several.debugging.shell;
    let has_call = || shell.wait_until(|waiting| boxes(waiting, "text").last() == Some(&json!("Alpha.Main()")));
    alpha.pause("breakpoint");
    assert!(has_call(), "{}", shell.state(SECOND_ROW));

    // Act
    shell.run("debug.stack-frame-list");
    let opened = boxes(shell, "isOpen")[2].clone();
    shell.run(CONTINUE);
    let runs = several.wait_for(["running", "running"]);
    alpha.pause("breakpoint");
    let is_paused_again = has_call();

    // Assert
    assert_eq!((opened, runs, is_paused_again), (json!(true), true, true));
    assert_eq!(boxes(shell, "isOpen")[2], json!(false));
}

/// Covers MENUBAR-054 with DEBUGRUN-168: the boxes belong to the toolbar Debug and are hidden with it.
#[test]
fn second_toolbar_row_when_the_toolbar_debug_is_hidden_should_be_gone() {
    // Arrange
    let (several, _alpha, _zeta) = SeveralPrograms::running().expect("both programs run");
    let shell = &several.debugging.shell;

    // Act
    shell.run("view.toolbar-debug");
    let hidden = shell.state(SECOND_ROW);
    shell.run("view.toolbar-debug");

    // Assert
    assert_eq!((hidden, boxes(shell, "label").len()), (json!([]), 3));
}

/// Covers DEBUGRUN-159 and DEBUGRUN-180: Stop Debugging while the launch settings of the second project are being read gives that start up too.
#[test]
fn stop_debugging_when_launch_settings_are_being_read_should_give_the_start_up() {
    // Arrange
    let several = SeveralPrograms::new().expect("the shell can be set up");
    let shell = &several.debugging.shell;
    several.begin(START).expect("the build succeeds");
    // The settings of the second are read from the moment on in which the first one runs.
    let is_reading = shell.wait_step_by_step(|waiting| of_starts(waiting, "state") == ["running", "starting"]);
    let started_count = several.zeta_adapter.start_count();

    // Act
    let outcome = shell.run(STOP_DEBUGGING);
    shell.settle();

    // Assert
    assert!(is_reading, "{}", shell.state("debug.starts"));
    assert_eq!((started_count, outcome, several.zeta_adapter.start_count()), (0, CommandOutcome::Completed, 0));
    assert_eq!(of_starts(shell, "state"), ["ended", "notStarted"], "{}", shell.state("debug.starts"));
    let reasons = of_starts(shell, "reason");
    assert!(reasons.get(1).and_then(Value::as_str).is_some_and(|reason| reason.contains("stopped")), "{reasons:?}");
    assert_eq!((several.processes(), several.debugging.is_starting()), (Vec::new(), Some(false)));
}
