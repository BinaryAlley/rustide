//! The behavior tests of AGENTS.md rule 62 for a debugging session that an agent may drive: once the user has turned MCP and Run Programs on by hand, an agent
//! starts the startup project under the debugger, follows the session, steps, pauses and ends it, through MCP alone, against a real workbench whose debugger
//! is a fake. What an agent may not do while the permission is off is tested beside this file (`debugging_over_mcp.rs`).

use std::{
    fs, iter,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_debug_adapter::{
    AdapterRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_host_protocol::StartTarget;
use rustide_user_interface::{
    CommandDispatcher,
    fixtures::{expect_other_threads, with_mcp_on},
};
use rustide_workspace::fixtures::{FakeHostProgram, FakeMemoryProfiler};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    dangerous_actions_over_mcp::is_refused,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// How long a test waits for what other threads and programs do: the language host, the process of the build and the debugger.
const WAIT_LIMIT: Duration = Duration::from_secs(20);

/// The setting of the permission Run Programs.
pub(crate) const RUN_PROGRAMS_SETTING: &str = "mcp.allow-run-and-profile-programs";

/// The text of the source file in which the program of Zeta pauses. Its seventh and eighth line are statements that begin at the ninth column.
const CART: &str = "namespace Zeta;\n\nclass Cart\n{\n    decimal Total()\n    {\n        var total = Sum(prices);\n        return total;\n    }\n}\n";

/// Where the statement of the seventh line of [`CART`] is, as the debugger tells it: the lines and columns of its beginning and of its end.
const SEVENTH: [u32; 4] = [7, 9, 7, 33];

/// Where the statement of the eighth line of [`CART`] is.
const EIGHTH: [u32; 4] = [8, 9, 8, 22];

/// A real workbench with the solution of the program Zeta open, whose builds succeed and whose debugger is a fake, and an agent that reaches it through MCP
/// after the user has turned MCP and permissions on by hand.
pub(crate) struct DebuggingAgent {
    /// The folder of the solution, which lives as long as this value.
    _folder: TempDir,
    /// The program that stands for the language host and for the process of a build.
    _host: FakeHostProgram,
    /// The project file of Zeta.
    project: PathBuf,
    /// The app.
    context: TestAppContext,
    /// The workbench.
    _workbench: Workbench,
    /// The way of the agent into the app.
    client: ChannelAutomationClient,
    /// The debugger of every session.
    fake_adapter: FakeDebugAdapter,
    /// The computer whose programs the Memory Profiler reaches: none, until a test adds some.
    pub(crate) computer: FakeMemoryProfiler,
}

impl DebuggingAgent {
    /// Sets everything up, and turns MCP and Run Programs on as [`Self::with_permissions_on`] does.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up, or that the user could not turn the permission on.
    fn with_run_programs_on() -> Result<Self, String> {
        Self::with_permissions_on(&[RUN_PROGRAMS_SETTING])
    }

    /// Sets everything up, and turns MCP and the permissions with the settings `permissions` on as the user does: in the options window, on the page of each,
    /// and with OK.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up, or that the user could not turn a permission on.
    pub(crate) fn with_permissions_on(permissions: &[&str]) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        let (solution, project) = (folder.path().join("Shop.slnx"), folder.path().join("Zeta").join("Zeta.csproj"));
        fs::create_dir_all(folder.path().join("Zeta")).map_err(|error| error.to_string())?;
        fs::write(&project, "<Project />").map_err(|error| error.to_string())?;
        fs::write(&solution, r#"<Solution><Project Path="Zeta/Zeta.csproj" /></Solution>"#).map_err(|error| error.to_string())?;
        let zeta = StartTarget { command: "Zeta.exe".to_owned(), arguments: Vec::new(), working_directory: "bin/Zeta".to_owned(), is_console_program: true };
        let host = FakeHostProgram::reporting_programs(&[(&project, Some(zeta))])
            .and_then(FakeHostProgram::succeeding_at_builds)
            .map_err(|error| error.to_string())?;
        let fake_adapter = FakeDebugAdapter::answering();
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let computer = FakeMemoryProfiler::new();
        let profiler = computer.start();
        let (options, connector) = (host.launch_options(), fake_adapter.connector());
        let workbench = context
            .update(|app| Workbench::create_with_debugger_and_profiler(app, options, git_that_reads_nothing(), connector, move || profiler))
            .map_err(|error| error.to_string())?;
        open_solution_as_a_person(&context, &workbench, &solution).map_err(|outcome| format!("the solution does not open: {outcome:?}"))?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let agent = Self { _folder: folder, _host: host, project, context, _workbench: workbench, client, fake_adapter, computer };
        if !agent.wait_until(|waiting| waiting.call("state_debug_startup-items").0.get("itemCount") == Some(&json!(1))) {
            return Err("the solution has no program that can be started".to_owned());
        }
        let switches = permissions.iter().map(|setting| ("mcp.dangerous-actions", *setting));
        for (page, setting) in iter::once(("mcp.general", "mcp.enabled")).chain(switches) {
            let steps =
                [("tools.options", vec![("page", page)]), ("options.set-value", vec![("setting", setting), ("value", "true")]), ("options.accept", vec![])];
            for (id, pairs) in steps {
                let outcome = agent.run_as_a_person(id, &pairs);
                if outcome != CommandOutcome::Completed {
                    return Err(format!("the user cannot turn {setting} on with {id}: {outcome:?}"));
                }
            }
        }
        Ok(agent)
    }

    /// Runs the command `id` with the arguments `pairs` of names and values as a person does, and lets what it started settle.
    fn run_as_a_person(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Calls the MCP tool `name` as the agent, and returns its result and whether it is an error.
    pub(crate) fn call(&self, name: &str) -> (Value, bool) {
        self.call_with(name, &json!({}))
    }

    /// Calls the MCP tool `name` with `arguments` as the agent, and returns its result and whether it is an error.
    pub(crate) fn call_with(&self, name: &str, arguments: &Value) -> (Value, bool) {
        let responses = mcp_session(&self.context, &self.client, Vec::new(), &[tool_call(1, name, arguments)]);
        self.context.run_until_parked();
        tool_result(responses.first())
    }

    /// Reads the open question as the agent does, in the state `shell.question`.
    fn question(&self) -> Value {
        self.call("state_shell_question").0
    }

    /// Gives the question `asked`, as the agent read it, the answer `answer` with the tool of the answer, and returns the tool's result and whether it is
    /// an error.
    fn answer(&self, asked: &Value, answer: &str) -> (Value, bool) {
        let number = asked.get("id").and_then(Value::as_u64).map_or_else(String::new, |number| number.to_string());
        self.call_with("command_window_answer-question", &json!({ "question": number, "answer": answer }))
    }

    /// Returns the state `debug.session` as the agent reads it.
    pub(crate) fn session(&self) -> Value {
        self.call("state_debug_session").0
    }

    /// Returns the state `debug.next-statement` as the agent reads it.
    fn next_statement(&self) -> Value {
        self.call("state_debug_next-statement").0
    }

    /// Returns the newest start of the state `debug.starts` as the agent reads it.
    fn newest_start(&self) -> Value {
        self.call("state_debug_starts").0.pointer("/starts/0").cloned().unwrap_or_default()
    }

    /// Lets what waits happen and time pass until `is_done` holds, which depends on other threads and programs, and returns whether it ever does.
    pub(crate) fn wait_until(&self, is_done: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            self.context.run_until_parked();
            if is_done(self) {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(5));
        }
    }

    /// Waits until the agent reads that the session is in `state` after `pause_count` pauses, and returns whether it got there in time.
    fn wait_for_session(&self, state: &str, pause_count: u64) -> bool {
        self.wait_until(|waiting| {
            let read = waiting.session();
            read.get("state") == Some(&json!(state)) && read.get("pauseCount") == Some(&json!(pause_count))
        })
    }

    /// Starts the startup project under the debugger as the agent, with the tool of Start, and waits until the program runs and the debugger has told its
    /// process. Returns what the tool returned and the program that the debugger got.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn start_debugging(&self) -> Result<((Value, bool), FakeDebuggedProgram), String> {
        let starting = self.call("command_debug_start");
        if !self.wait_until(|waiting| waiting.fake_adapter.start_count() > 0) {
            return Err(format!("no debugger was started: {starting:?}, {}", self.newest_start()));
        }
        let program = self.fake_adapter.next_program().ok_or_else(|| "the debugger that was started has no program".to_owned())?;
        if !self.wait_until(|waiting| waiting.session().get("processId").is_some()) || !self.wait_for_session("running", 0) {
            return Err(format!("the program does not run: {}", self.session()));
        }
        Ok((starting, program))
    }
}

/// Returns the fields `names` of `state`, null for one that is not there.
fn fields(state: &Value, names: &[&str]) -> Vec<Value> {
    names.iter().map(|name| state.get(*name).cloned().unwrap_or_default()).collect()
}

/// Returns how often the debugger of `program` was asked to step over a call.
fn step_over_count(program: &FakeDebuggedProgram) -> usize {
    program.requests().iter().filter(|request| matches!(request, AdapterRequest::StepOver { .. })).count()
}

/// Returns a frame of the call stack as the protocol writes it, whose statement is at `place` of the file at `path`.
fn frame_at(path: &Path, place: [u32; 4]) -> Value {
    let [line, column, end_line, end_column] = place;
    let source = json!({"name": "Cart.cs", "path": path.to_string_lossy()});
    json!({"id": 10, "name": "Zeta.Cart.Total()", "line": line, "column": column, "endLine": end_line, "endColumn": end_column, "moduleId": "m", "source": source})
}

/// Returns what the state `debug.next-statement` tells of a marked statement at `place` of the file at `path`.
fn marked_at(path: &Path, place: [u32; 4]) -> Value {
    let [line, column, end_line, end_column] = place;
    json!({"path": path.to_string_lossy(), "line": line, "column": column, "endLine": end_line, "endColumn": end_column, "isMarked": true})
}

/// Returns whether `state` says that the statement at `place` of the file `path` is marked, and that the step to it took at least a millisecond.
fn is_marked_after_a_step(mut state: Value, path: &Path, place: [u32; 4]) -> bool {
    let elapsed = state.as_object_mut().and_then(|fields| fields.remove("elapsedMilliseconds"));
    elapsed.and_then(|milliseconds| milliseconds.as_u64()).is_some_and(|milliseconds| milliseconds >= 1) && state == marked_at(path, place)
}

/// Covers DEBUGRUN-071, DEBUGRUN-073 and DEBUGRUN-075 to DEBUGRUN-078 through MCP (AGENTS.md rules 61 and 62): once the user has turned MCP and Run Programs
/// on by hand, an agent starts the startup project under the debugger with the tool of Start, reads in `debug.session` and `debug.starts` how far it is, and
/// ends the session with the tool of Stop Debugging. Continue fails before there is a session, and says that the session is stopped.
#[test]
fn serve_mcp_when_the_user_has_turned_run_programs_on_should_let_an_agent_start_and_end_a_debugging_session() {
    // Arrange
    let agent = DebuggingAgent::with_run_programs_on().expect("the agent can be set up");

    // Act
    let too_early = agent.call("command_debug_continue");
    let started = agent.start_debugging();
    let (running, start_while_running) = (agent.session(), agent.newest_start());
    let stopping = agent.call("command_debug_stop-debugging");
    let has_ended = agent.wait_until(|waiting| waiting.session().get("state") == Some(&json!("stopped")));
    let (ended, start_afterwards) = (agent.session(), agent.newest_start());

    // Assert
    assert!(too_early.1 && too_early.0.to_string().contains("stopped"), "continuing without a session: {too_early:?}");
    let (starting, _program) = started.expect("the session starts");
    assert_eq!((starting.0.get("kind"), starting.0.get("operation"), starting.1), (Some(&json!("started")), Some(&json!(1)), false), "{starting:?}");
    let project_text = json!(agent.project.to_string_lossy());
    assert_eq!(fields(&running, &["state", "startNumber", "project", "name"]), [json!("running"), json!(1), project_text, json!("Zeta")], "{running}");
    assert_eq!(fields(&start_while_running, &["number", "state", "withDebugger"]), [json!(1), json!("running"), json!(true)], "{start_while_running}");
    assert_eq!(start_while_running.get("processId"), running.get("processId"), "the start tells the process of the debugged program");
    assert_eq!((stopping.0.get("kind"), stopping.1), (Some(&json!("completed")), false), "{stopping:?}");
    assert!(has_ended, "the session ends: {ended}");
    assert_eq!((ended.pointer("/lastEnd/startNumber"), ended.pointer("/lastEnd/how")), (Some(&json!(1)), Some(&json!("stopped"))), "{ended}");
    assert_eq!(fields(&start_afterwards, &["number", "state"]), [json!(1), json!("ended")], "{start_afterwards}");
    assert_eq!(agent.fake_adapter.start_count(), 1, "one debugger was started");
}

/// Covers DEBUGRUN-030, DEBUGRUN-071 and DEBUGRUN-075 to DEBUGRUN-077 through MCP (AGENTS.md rules 61 and 62): an agent reads why and how often the session
/// has paused, steps over a call, lets the program run on and pauses it, and the debugger is asked each time. The fake debugger pauses by itself after a step
/// and when it is asked to. A step while the program runs fails, says that the session is running, and asks the debugger nothing.
#[test]
fn serve_mcp_when_a_session_pauses_should_let_an_agent_read_why_and_step_continue_and_break() {
    // Arrange
    let agent = DebuggingAgent::with_run_programs_on().expect("the agent can be set up");
    let (_, program) = agent.start_debugging().expect("the session starts");

    // Act
    let too_early = agent.call("command_debug_step-over");
    let step_count_before = step_over_count(&program);
    program.pause("breakpoint");
    let at_breakpoint = (agent.wait_for_session("paused", 1), agent.session());
    let stepping = agent.call("command_debug_step-over");
    let after_step = (agent.wait_for_session("paused", 2), agent.session());
    let continuing = agent.call("command_debug_continue");
    let is_running_on = agent.wait_for_session("running", 2);
    let breaking = agent.call("command_debug_break-all");
    let after_break = (agent.wait_for_session("paused", 3), agent.session());

    // Assert
    assert!(too_early.1 && too_early.0.to_string().contains("running"), "stepping while the program runs: {too_early:?}");
    assert_eq!(step_count_before, 0, "the step that failed asked the debugger nothing");
    for (reason, (is_paused, read)) in [("breakpoint", &at_breakpoint), ("step", &after_step), ("break", &after_break)] {
        assert!(is_paused, "{reason}: {read}");
        assert_eq!(fields(read, &["pauseReason", "pausedThread"]), [json!(reason), json!(1)], "{read}");
    }
    for (name, result) in [("Step Over", &stepping), ("Continue", &continuing), ("Break All", &breaking)] {
        assert_eq!((result.0.get("kind"), result.1), (Some(&json!("completed")), false), "{name}: {result:?}");
    }
    assert!(is_running_on, "the program runs on after Continue: {}", agent.session());
    let requests = program.requests();
    assert_eq!(step_over_count(&program), 1, "the debugger was asked to step once");
    assert!(requests.iter().any(|request| matches!(request, AdapterRequest::Resume { .. })), "the debugger was asked to let the program run on: {requests:?}");
    assert!(requests.iter().any(|request| matches!(request, AdapterRequest::Pause { .. })), "the debugger was asked to pause the program: {requests:?}");
}

/// Covers DEBUGRUN-040, DEBUGRUN-042, DEBUGRUN-043, DEBUGRUN-045 and DEBUGRUN-046 through MCP (AGENTS.md rules 61 and 62): an agent reads in
/// `debug.next-statement` where the paused program is and that the statement is marked, and in `shell.documents` that the file of that place is in front. After
/// a step it reads the place of the next pause and how long the step took, brings the statement into view with the tool of Show Next Statement, and reads no
/// place while the program runs.
#[test]
fn serve_mcp_when_a_session_pauses_should_let_an_agent_read_the_next_statement() {
    // Arrange
    let agent = DebuggingAgent::with_run_programs_on().expect("the agent can be set up");
    let source = agent.project.with_file_name("Cart.cs");
    fs::write(&source, CART).expect("the source file can be written");
    agent.fake_adapter.set_frames(vec![frame_at(&source, SEVENTH)]);
    let (_, program) = agent.start_debugging().expect("the session starts");

    // Act
    let while_running = agent.next_statement();
    program.pause("breakpoint");
    let is_at_seventh = agent.wait_until(|waiting| waiting.next_statement() == marked_at(&source, SEVENTH));
    let in_front = agent.call("state_shell_documents").0.get("active").cloned();
    agent.fake_adapter.set_frames(vec![frame_at(&source, EIGHTH)]);
    let stepping = agent.call("command_debug_step-over");
    let is_at_eighth = agent.wait_until(|waiting| is_marked_after_a_step(waiting.next_statement(), &source, EIGHTH));
    let showing = agent.call("command_debug_show-next-statement");
    let continuing = agent.call("command_debug_continue");
    let is_gone = agent.wait_until(|waiting| waiting.next_statement() == json!({}));

    // Assert
    assert_eq!(while_running, json!({}), "no place is told while the program runs");
    assert!(is_at_seventh && is_at_eighth && is_gone, "the agent reads {} at the end", agent.next_statement());
    assert_eq!(in_front, Some(json!(source.to_string_lossy())), "the file of the next statement is in front");
    for (name, result) in [("Step Over", &stepping), ("Show Next Statement", &showing), ("Continue", &continuing)] {
        assert_eq!((result.0.get("kind"), result.1), (Some(&json!("completed")), false), "{name}: {result:?}");
    }
}

/// Covers DEBUGRUN-120, DEBUGRUN-121, DEBUGRUN-123 and DEBUGRUN-124 through MCP (AGENTS.md rules 61 and 62): an agent names a statement and lets the paused
/// program run to it, reads that the pause there is one of a step, and reads no breakpoint. It forces the program to another statement, and restarts it.
#[test]
fn serve_mcp_when_a_session_is_paused_should_let_an_agent_run_to_a_place_force_it_and_restart() {
    // Arrange
    let agent = DebuggingAgent::with_run_programs_on().expect("the agent can be set up");
    let source = agent.project.with_file_name("Cart.cs");
    fs::write(&source, CART).expect("the source file can be written");
    agent.fake_adapter.set_frames(vec![frame_at(&source, SEVENTH)]);
    let (_, program) = agent.start_debugging().expect("the session starts");
    program.pause("breakpoint");
    let is_paused = agent.wait_for_session("paused", 1);

    // Act
    let running = agent.call_with("command_editor_run-to-cursor", &json!({ "file": source, "line": "8" }));
    let has_run = agent.wait_for_session("running", 1);
    agent.fake_adapter.set_frames(vec![frame_at(&source, EIGHTH)]);
    program.pause("breakpoint");
    let at_place = (agent.wait_for_session("paused", 2), agent.session());
    let breakpoints = agent.call("state_debug_breakpoints").0;
    let forcing = agent.call_with("command_editor_force-run-to-cursor", &json!({ "file": source, "line": "7" }));
    let has_run_again = agent.wait_for_session("running", 2);
    let restarting = agent.call("command_debug_restart");
    let has_restarted = agent.wait_until(|waiting| waiting.fake_adapter.start_count() == 2) && agent.wait_for_session("running", 0);

    // Assert
    assert!(is_paused && has_run && has_run_again, "{running:?} {forcing:?} {}", agent.session());
    assert!(at_place.0 && at_place.1.get("pauseReason") == Some(&json!("step")), "{at_place:?}");
    assert_eq!(breakpoints.get("breakpoints"), Some(&json!([])), "the place is no breakpoint: {breakpoints}");
    for (name, result) in [("Run To Cursor", &running), ("Force Run To Cursor", &forcing)] {
        assert_eq!((result.0.get("kind"), result.1), (Some(&json!("completed")), false), "{name}: {result:?}");
    }
    assert_eq!((restarting.0.get("kind"), restarting.1), (Some(&json!("started")), false), "{restarting:?}");
    assert!(has_restarted, "the program runs again: {}", agent.newest_start());
}

/// Covers DEBUGRUN-028 with QUESTION-061, QUESTION-062 and MCPOPTIONS-043 through MCP (AGENTS.md rules 61 and 62): an agent reads in `shell.question` the
/// question that closing during a session opens, and answers it with the tool of the answer. Before an exit, Stop Debugging is refused to an agent that
/// has Run Programs and Open Solutions but not Exit Rustide, the refusal names only what is missing, and Cancel leaves the session as it is. Before the
/// solution closes, Stop Debugging ends the session with its program, and the solution closes.
#[test]
fn serve_mcp_when_closing_during_a_session_asks_should_let_an_agent_read_the_question_and_answer_it() {
    // Arrange
    let agent = DebuggingAgent::with_permissions_on(&[RUN_PROGRAMS_SETTING, "mcp.allow-open-solutions"]).expect("the agent can be set up");
    let (_, program) = agent.start_debugging().expect("the session starts");

    // Act
    let exiting = agent.run_as_a_person("file.exit", &[]);
    let before_exit = agent.question();
    let refused = agent.answer(&before_exit, "stop");
    let still_asked = agent.question();
    let cancelling = agent.answer(&before_exit, "cancel");
    let after_cancel = (agent.question(), agent.session());
    let closing = agent.run_as_a_person("file.close-solution", &[]);
    let before_closing = agent.question();
    let stopping = agent.answer(&before_closing, "stop");
    let has_ended = agent.wait_until(|waiting| waiting.session().get("state") == Some(&json!("stopped")));
    let has_closed = agent.wait_until(|waiting| waiting.call("state_workspace_solution").0.is_null());
    let ended = agent.session();

    // Assert
    let can_agent_give = |asked: &Value| [0, 1].map(|index| asked.pointer(&format!("/answers/{index}/canAgentGive")).cloned());
    assert!(matches!(exiting, CommandOutcome::Asked { .. }), "{exiting:?}");
    assert_eq!(fields(&before_exit, &["kind", "causedBy"]), [json!("debug.stop-before-exit"), json!("user")], "{before_exit}");
    assert_eq!(can_agent_give(&before_exit), [Some(json!(false)), Some(json!(true))], "Exit Rustide is off: {before_exit}");
    assert!(is_refused(Some(&refused), "Exit Rustide"), "{refused:?}");
    let names_what_is_on = refused.0.get("message").and_then(Value::as_str).is_some_and(|message| message.contains("Run Programs"));
    assert!(!names_what_is_on, "the refusal names a permission that is on: {refused:?}");
    assert_eq!(still_asked, before_exit, "a refused answer leaves the question open");
    assert_eq!((cancelling.0.get("kind"), cancelling.1), (Some(&json!("completed")), false), "{cancelling:?}");
    assert_eq!((after_cancel.0.get("id"), after_cancel.1.get("state")), (Some(&Value::Null), Some(&json!("running"))), "{after_cancel:?}");
    assert!(matches!(closing, CommandOutcome::Asked { .. }), "{closing:?}");
    assert_eq!(fields(&before_closing, &["kind", "causedBy"]), [json!("debug.stop-before-closing"), json!("user")], "{before_closing}");
    assert_eq!(can_agent_give(&before_closing), [Some(json!(true)), Some(json!(true))], "Run Programs and Open Solutions are on: {before_closing}");
    assert_eq!((stopping.0.get("kind"), stopping.1), (Some(&json!("completed")), false), "{stopping:?}");
    assert!(has_ended, "the session ends: {ended}");
    assert_eq!((ended.pointer("/lastEnd/startNumber"), ended.pointer("/lastEnd/how")), (Some(&json!(1)), Some(&json!("stopped"))), "{ended}");
    assert!(has_closed, "the solution is still open");
    let requests = program.requests();
    assert!(!requests.contains(&AdapterRequest::Disconnect { should_end_program: false }), "the program ends with the session: {requests:?}");
}
