//! End-to-end tests of the console window of a debugged program (DEBUGRUN-140 to DEBUGRUN-149): the real workbench, the debugger that Rustide ships, the real
//! console host and the real startup hook. The console has no window, and an agent reads through MCP what it shows. Run `build/install-tools.ps1` first and
//! dot-source `build/environment.ps1`.

use std::{
    fs, thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_build::use_console_windows;
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_debug_console::ConsoleWindowOpener;
use rustide_host_protocol::StartTarget;
use rustide_platform::hide_console_window;
use rustide_user_interface::{
    CommandDispatcher, READ_PROGRAM_OUTPUT, StateRegistry, exit_rustide,
    fixtures::{expect_other_threads, switch_agent_permissions_on, with_mcp_on},
};
use rustide_workspace::fixtures::FakeHostProgram;
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    debugged_console::{BuiltProgram, PATIENCE, built_hook, dotnet},
    rustide_cli_program::rustide_cli,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// A real workbench whose startup project is a real program, and an agent that reads it through MCP.
struct RealConsole {
    /// The folder of the solution, which lives as long as this value.
    _folder: TempDir,
    /// The program that stands for the language host and for the process of a build.
    _host: FakeHostProgram,
    /// The program.
    _program: BuiltProgram,
    /// The application.
    context: TestAppContext,
    /// The workbench.
    _workbench: Workbench,
    /// The way of the agent into the application.
    client: ChannelAutomationClient,
}

impl RealConsole {
    /// Sets everything up. The program does what `argument` says, and its console windows are opened only when `has_windows` says so.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(argument: &str, has_windows: bool) -> Result<Self, String> {
        let program = BuiltProgram::new()?;
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (solution, project) = (folder.path().join("Shop.slnx"), folder.path().join("Asking.csproj"));
        let written = fs::write(&project, "<Project />").and_then(|()| fs::write(&solution, r#"<Solution><Project Path="Asking.csproj" /></Solution>"#));
        written.map_err(|error| error.to_string())?;
        let target = StartTarget {
            command: dotnet().to_string_lossy().into_owned(),
            arguments: vec![program.assembly().to_string_lossy().into_owned(), argument.to_owned()],
            working_directory: folder.path().to_string_lossy().into_owned(),
            is_console_program: true,
        };
        let host = FakeHostProgram::reporting_programs(&[(&project, Some(target))])
            .and_then(FakeHostProgram::succeeding_at_builds)
            .map_err(|error| error.to_string())?;
        let context = TestAppContext::single();
        expect_other_threads(&context);
        if has_windows {
            let opener = ConsoleWindowOpener::new(rustide_cli().get_program().into(), built_hook()?, hide_console_window);
            context.update(|app| use_console_windows(app, opener));
        }
        let created = context.update(|app| Workbench::create_with_git(app, host.launch_options(), git_that_reads_nothing()));
        let workbench = created.map_err(|error| error.to_string())?;
        open_solution_as_a_person(&context, &workbench, &solution).map_err(|outcome| format!("the solution does not open: {outcome:?}"))?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let console = Self { _folder: folder, _host: host, _program: program, context, _workbench: workbench, client };
        let has_program = console.wait_until(|waiting| waiting.state("debug.startup-items").get("itemCount") == Some(&json!(1)));
        if has_program { Ok(console) } else { Err("the solution has no program that can be started".to_owned()) }
    }

    /// Returns the state `id` as a person reads it.
    fn state(&self, id: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
    }

    /// Returns the state `debug.console` as the agent reads it through MCP.
    fn read_as_agent(&self) -> Value {
        let responses = mcp_session(&self.context, &self.client, Vec::new(), &[tool_call(1, "state_debug_console", &json!({}))]);
        self.context.run_until_parked();
        tool_result(responses.first()).0
    }

    /// Runs the command `id` as a person does.
    fn run(&self, id: &'static str) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app));
        self.context.run_until_parked();
        outcome
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time.
    fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + PATIENCE;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(5));
        }
        false
    }

    /// Waits until the window shows `text`, and returns whether it has.
    fn wait_for_text(&self, text: &str) -> bool {
        self.wait_until(|waiting| waiting.state("debug.console").get("lines").is_some_and(|lines| lines.to_string().contains(text)))
    }

    /// Returns the text of the output "Debug", which is the chosen one.
    fn output(&self) -> String {
        self.state("output.text").to_string()
    }
}

/// Covers DEBUGRUN-140 to DEBUGRUN-142 and DEBUGRUN-149: what the program writes is in the window and not in the Output, what it writes for the debugger is
/// there, and the window says how it ended. An agent reads through MCP that the window is open, and what it shows only with the permission. The window goes
/// with Rustide.
#[test]
fn debug_start_when_a_real_program_runs_to_its_end_should_show_it_in_the_window() {
    // Arrange
    let console = RealConsole::new("leave", true).expect("everything is set up");

    // Act
    let outcome = console.run("debug.start");
    let is_told = console.wait_for_text(") has ended with exit code 7 (0x7).");
    let has_ended = console.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("stopped")));
    let (state, output) = (console.state("debug.console"), console.output());
    let without_permission = console.read_as_agent();
    console.context.update(|app| switch_agent_permissions_on(app, &[READ_PROGRAM_OUTPUT.name]));
    let with_permission = console.read_as_agent();
    console.context.update(exit_rustide);
    let is_closed = console.wait_until(|waiting| waiting.state("debug.console") == json!({"isOpen": false}));

    // Assert
    assert!(matches!(outcome, CommandOutcome::Started { .. }), "{outcome:?}");
    assert!(is_told && has_ended && state.to_string().contains("for the window"), "{state}\n{output}");
    assert!(output.contains("for the debugger") && !output.contains("for the window") && !output.contains("console window"), "{output}");
    let is_withheld = without_permission.get("lines").is_none() && without_permission.to_string().contains(READ_PROGRAM_OUTPUT.name);
    assert!(is_withheld && without_permission.get("isOpen") == Some(&json!(true)), "{without_permission}");
    assert_eq!(with_permission, state);
    assert!(is_closed, "the window outlives Rustide");
}

/// Covers DEBUGRUN-141 to DEBUGRUN-143: the program waits for what is typed in the window. Stop Debugging ends it, and the window says that it has ended.
#[test]
fn stop_debugging_when_a_real_program_waits_for_input_should_end_it_and_leave_the_window() {
    // Arrange
    let console = RealConsole::new("ask", true).expect("everything is set up");
    let outcome = console.run("debug.start");
    let is_asked = console.wait_for_text("Name?");
    let is_running = console.state("debug.session").get("state") == Some(&json!("running"));

    // Act
    let stopping = console.run("debug.stop-debugging");
    let is_told = console.wait_for_text(") has ended.");

    // Assert
    assert!(is_asked && is_running, "{outcome:?}: {}\n{}", console.state("debug.console"), console.output());
    assert_eq!(stopping, CommandOutcome::Completed);
    assert!(is_told, "{}", console.state("debug.console"));
}

/// Covers DEBUGRUN-006: without a window a question is in the Output, and the program that reads an answer waits for good, because the debugger keeps its input
/// open. Stop Debugging ends it.
#[test]
fn debug_start_when_a_real_program_without_a_window_reads_should_wait_until_it_is_stopped() {
    // Arrange
    let console = RealConsole::new("ask", false).expect("everything is set up");
    console.run("debug.start");
    let is_asked = console.wait_until(|waiting| waiting.output().contains("Name?"));

    // Act
    let has_gone_on = {
        let deadline = Instant::now() + Duration::from_secs(2);
        console.wait_until(|waiting| waiting.output().contains("Hello") || Instant::now() > deadline);
        console.output().contains("Hello")
    };
    let stopping = console.run("debug.stop-debugging");
    let has_ended = console.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("stopped")));

    // Assert
    assert!(is_asked && !has_gone_on, "{}", console.output());
    assert_eq!((stopping, has_ended), (CommandOutcome::Completed, true));
    assert_eq!(console.state("debug.console"), json!({"isOpen": false}));
}
