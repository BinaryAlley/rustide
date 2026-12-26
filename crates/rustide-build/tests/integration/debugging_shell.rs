//! [`DebuggingShell`]: the build shell with a debugger that answers by itself and a starter that takes the programs, so that a debugging session starts nothing
//! real, and what the tests of a session do with it.

use std::collections::BTreeSet;

use gpui::App;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{
    AdapterRequest, LaunchRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{
    CommandDispatcher, RUN_PROGRAMS,
    fixtures::{switch_agent_permissions_on, switch_mcp},
};
use serde_json::{Value, json};

use crate::{
    build_shell::{BuildShell, PlayedBuild},
    fake_starter::FakeStarter,
    startup_item::{SOLUTION, projects},
};

/// The command that starts the startup item under the debugger, and lets a paused program run on (DEBUGRUN-075).
pub(crate) const START: &str = "debug.start";

/// The command that lets a paused program run on (DEBUGRUN-075).
pub(crate) const CONTINUE: &str = "debug.continue";

/// The command that ends the program and the session (DEBUGRUN-075).
pub(crate) const STOP_DEBUGGING: &str = "debug.stop-debugging";

/// The command that pauses the running program (DEBUGRUN-075).
pub(crate) const BREAK_ALL: &str = "debug.break-all";

/// The command that steps into a call, and without a session starts one that pauses at the first statement (DEBUGRUN-075).
pub(crate) const STEP_INTO: &str = "debug.step-into";

/// The command that steps over a call, and without a session starts one that pauses at the first statement (DEBUGRUN-075).
pub(crate) const STEP_OVER: &str = "debug.step-over";

/// The command that steps out of the method (DEBUGRUN-075).
pub(crate) const STEP_OUT: &str = "debug.step-out";

/// The commands of a session, in the order of DEBUGRUN-075.
pub(crate) const SESSION_COMMANDS: [&str; 7] = [START, CONTINUE, STOP_DEBUGGING, BREAK_ALL, STEP_INTO, STEP_OVER, STEP_OUT];

/// The request after whose answer a debugger lets the program run. A fake debugger that leaves it without an answer never says that the program runs, so its
/// session stays starting.
pub(crate) const CONFIGURATION_DONE: &str = "configurationDone";

/// The process identifier that the fake debugger reports for every program.
pub(crate) const DEBUGGED_PROCESS_ID: u32 = 4242;

/// The number by which the fake debugger knows the one thread of its program.
pub(crate) const MAIN_THREAD: i64 = 1;

/// What the status bar says once the debugger of the tests has listed no calls for a paused program.
const NO_CALLS: &str = "The debugger listed no calls";

/// The build shell with the solution of the programs Zeta and Alpha open, a debugger that answers by itself, and a starter that takes the programs which are
/// started without the debugger.
pub(crate) struct DebuggingShell {
    /// The shell.
    pub(crate) shell: BuildShell,
    /// What takes the programs that are started without the debugger.
    pub(crate) starter: FakeStarter,
    /// The debugger of every session.
    pub(crate) fake_adapter: FakeDebugAdapter,
}

impl DebuggingShell {
    /// Sets up the shell with a debugger that does what it is asked.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_debugger(FakeDebugAdapter::answering())
    }

    /// Sets up the shell with `fake_adapter` as its debugger, which the test has told how to behave.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_debugger(fake_adapter: FakeDebugAdapter) -> Result<Self, String> {
        let starter = FakeStarter::new();
        let connect = fake_adapter.connector();
        let shell = BuildShell::with_programs(SOLUTION, &projects(), |options| starter.configure(options).with_debugger_connection(connect))?;
        Ok(Self { shell, starter, fake_adapter })
    }

    /// Sets up the shell with a session in `state`, as the state `debug.session` names it: `stopped`, `starting`, `running` or `paused` (DEBUGRUN-076). A
    /// person started the session with Start. Returns the program of the session too, if there is a session.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up, or that the session did not get into the state.
    pub(crate) fn in_state(state: &str) -> Result<(Self, Option<FakeDebuggedProgram>), String> {
        let fake_adapter = FakeDebugAdapter::answering();
        if state == "starting" {
            fake_adapter.leave_unanswered(CONFIGURATION_DONE);
        }
        let debugging = Self::with_debugger(fake_adapter)?;
        let program = match state {
            "stopped" => None,
            "starting" => Some(debugging.start_with(START)?.1),
            "running" => Some(debugging.start_running()?),
            "paused" => Some(debugging.start_paused()?),
            other => return Err(format!("{other} is no state of a session")),
        };
        let is_there = if program.is_some() { debugging.wait_for_session(state) } else { debugging.session().get("state") == Some(&json!(state)) };
        // The debugger is asked for the calls of a paused program, and its answer would come into the status bar at any moment of the test otherwise.
        let is_there = is_there && (state != "paused" || debugging.shell.wait_until(|waiting| waiting.status_bar().contains(NO_CALLS)));
        if is_there { Ok((debugging, program)) } else { Err(format!("the session is not {state}: {}", debugging.session())) }
    }

    /// Returns the state `debug.session`.
    pub(crate) fn session(&self) -> Value {
        self.shell.state("debug.session")
    }

    /// Returns the starts that the state `debug.starts` lists, the newest first.
    pub(crate) fn starts(&self) -> Vec<Value> {
        self.shell.state("debug.starts").get("starts").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the newest start.
    pub(crate) fn newest_start(&self) -> Value {
        self.starts().into_iter().next().unwrap_or_default()
    }

    /// Returns whether a start still waits for its build or for its program, as the state `debug.starts` says; `None` when the state does not say.
    pub(crate) fn is_starting(&self) -> Option<bool> {
        self.shell.state("debug.starts").get("isStarting").and_then(Value::as_bool)
    }

    /// Returns everything that a command which is refused or fails leaves as it is: the session, the starts, the builds, and how many programs and debuggers
    /// were started.
    pub(crate) fn look(&self) -> Value {
        json!({
            "session": self.session(),
            "starts": self.shell.state("debug.starts"),
            "builds": self.shell.state("build.status"),
            "startedProgramCount": self.starter.asked().len(),
            "startedDebuggerCount": self.fake_adapter.start_count(),
        })
    }

    /// Waits until the session is in `state`, and returns whether it got there in time. The state follows what the debugger says on a thread of its own,
    /// so the wait is as patient as every wait for another thread.
    pub(crate) fn wait_for_session(&self, state: &str) -> bool {
        self.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!(state)))
    }

    /// Waits until the session stands still after its pause number `pause_count`, and returns whether it got there in time.
    pub(crate) fn wait_for_pause(&self, pause_count: u64) -> bool {
        self.shell.wait_until(|waiting| {
            let session = waiting.state("debug.session");
            session.get("state") == Some(&json!("paused")) && session.get("pauseCount") == Some(&json!(pause_count))
        })
    }

    /// Waits until the newest start is in `state`, and returns whether it got there in time.
    pub(crate) fn wait_for_start(&self, state: &str) -> bool {
        self.shell.wait_until(|_| self.newest_start().get("state") == Some(&json!(state)))
    }

    /// Returns the build of the start that `outcome`, what a command which starts a session returned, tells of.
    ///
    /// # Errors
    ///
    /// Returns that the command started nothing, or that no build was started.
    pub(crate) fn started_build(&self, outcome: &CommandOutcome) -> Result<PlayedBuild, String> {
        if !matches!(outcome, CommandOutcome::Started { .. }) {
            return Err(format!("the command started nothing: {outcome:?}"));
        }
        self.shell.take_started_build().map_err(|error| error.to_string())
    }

    /// Lets the build of the start that `outcome` tells of succeed, waits until the debugger was started, and returns the program that the debugger got.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn finish_start(&self, outcome: &CommandOutcome) -> Result<FakeDebuggedProgram, String> {
        let started_before = self.fake_adapter.start_count();
        let mut build = self.started_build(outcome)?;
        build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).map_err(|error| error.to_string())?;
        if !self.shell.wait_until(|_| self.fake_adapter.start_count() > started_before) {
            return Err(format!("no debugger was started: {}", self.shell.state("debug.starts")));
        }
        self.fake_adapter.next_program().ok_or_else(|| "the debugger that was started has no program".to_owned())
    }

    /// Runs `command`, which starts a session, as a person does, lets the build of the start succeed, and waits until the debugger was started. Returns what
    /// the command returned and the program that the debugger got.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn start_with(&self, command: &'static str) -> Result<(CommandOutcome, FakeDebuggedProgram), String> {
        let outcome = self.shell.run(command);
        let program = self.finish_start(&outcome)?;
        Ok((outcome, program))
    }

    /// Starts a session as a person does with Start, and waits until its program runs and the debugger has told its process.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn start_running(&self) -> Result<FakeDebuggedProgram, String> {
        let (_, program) = self.start_with(START)?;
        let is_running = self.shell.wait_until(|waiting| {
            let session = waiting.state("debug.session");
            session.get("state") == Some(&json!("running")) && session.get("processId").is_some()
        });
        if is_running { Ok(program) } else { Err(format!("the program does not run: {}", self.session())) }
    }

    /// Starts a session as [`Self::start_running`] does, and pauses its program at a breakpoint.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn start_paused(&self) -> Result<FakeDebuggedProgram, String> {
        let program = self.start_running()?;
        program.pause("breakpoint");
        if self.wait_for_pause(1) { Ok(program) } else { Err(format!("the program does not pause: {}", self.session())) }
    }

    /// Runs the command `id` as an agent does for whom every permission is off, and lets what it started settle.
    pub(crate) fn run_as_agent(&self, id: &'static str) -> CommandOutcome {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
        let outcome = self.shell.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), run));
        self.shell.context.run_until_parked();
        outcome
    }

    /// Switches MCP and Run Programs on, as the user does in the options window, so that they stay on for what a command of an agent leaves for later: a
    /// program starts only when its agent may still run programs then (MCPOPTIONS-066).
    pub(crate) fn let_agents_run_programs(&self) {
        self.shell.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, &[RUN_PROGRAMS.name]);
        });
    }

    /// Runs the command `id` as an agent does for whom the user has turned Run Programs on, and lets what it started settle.
    pub(crate) fn run_as_allowed_agent(&self, id: &'static str) -> CommandOutcome {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
        let outcome = self.shell.context.update(|app| {
            let names_on = BTreeSet::from([RUN_PROGRAMS.name]);
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, run)
        });
        self.shell.context.run_until_parked();
        outcome
    }
}

/// Returns everything that whoever ran a command reads in `outcome`. The form for debugging alone leaves out why a command failed, so a text that must not be
/// told would not be found in it.
pub(crate) fn told_by(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Failed { message } => format!("{outcome:?} {message}"),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => format!("{outcome:?}"),
    }
}

/// Returns whether `outcome` is the refusal of a command that needs Run Programs: it names the permission and says who can turn it on (ADR 0006).
pub(crate) fn is_refused(outcome: &CommandOutcome) -> bool {
    matches!(outcome, CommandOutcome::Failed { message }
        if message.contains("did not run") && message.contains(RUN_PROGRAMS.name) && message.contains("Only the user can turn"))
}

/// Returns what the debugger of `program` was asked to launch, if it was asked.
pub(crate) fn launch_of(program: &FakeDebuggedProgram) -> Option<LaunchRequest> {
    program.requests().into_iter().find_map(|request| if let AdapterRequest::Launch(launch) = request { Some(launch) } else { None })
}

/// Returns what the commands of a session have asked of the debugger of `program` so far, in order: to let the program run on, to pause it, to step and to end.
/// What a session asks by itself, such as the threads or the frames of the program, is left out, so that no test depends on it. A test asks of this list
/// only whether a request that the spec requires is there, or that a command which must change nothing has added none.
pub(crate) fn asked_of_debugger(program: Option<&FakeDebuggedProgram>) -> Vec<AdapterRequest> {
    let is_asked_by_a_command = |request: &AdapterRequest| {
        matches!(
            request,
            AdapterRequest::Resume { .. }
                | AdapterRequest::Pause { .. }
                | AdapterRequest::StepOver { .. }
                | AdapterRequest::StepInto { .. }
                | AdapterRequest::StepOut { .. }
                | AdapterRequest::Disconnect { .. }
        )
    };
    program.map_or_default(FakeDebuggedProgram::requests).into_iter().filter(is_asked_by_a_command).collect()
}
