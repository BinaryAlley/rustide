//! [`ImmediateShell`]: the shell with the Immediate window in it and a debugger that the test plays, for the tests of specs/debugger/immediate.md.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{AppContext as _, ClipboardItem, Entity, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_debug_adapter::{
    AdapterRequest, LaunchRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_immediate_window::register_immediate_window;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DebugService, DebugStart, DockingService, DocumentWell, MainWindow, SolutionService, StatePart, StateRegistry,
    StatusMessage, fixtures::expect_other_threads, install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The state of the sheet.
pub(crate) const SHEET: &str = "debug.immediate";

/// The shell with the window.
pub(crate) struct ImmediateShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The debugger of every session.
    pub(crate) fake_adapter: FakeDebugAdapter,
    /// The solution, which is not open.
    solution: Entity<SolutionService>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The documents, of which there are none.
    documents: Entity<DocumentWell>,
}

impl ImmediateShell {
    /// Sets up the shell with the window registered and not shown, without a session.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, docking) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_immediate_window(app, &docking).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents, docking))
        })?;
        Ok(Self { context, fake_adapter: FakeDebugAdapter::answering(), solution, docking, documents })
    }

    /// Sets up the shell with a session whose program is paused in the method `Main`, where `depth` is 4 and `name` is "Tamsel".
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused() -> Result<(Self, FakeDebuggedProgram), String> {
        let shell = Self::new()?;
        shell.fake_adapter.set_frames(vec![json!({"id": 1, "name": "Main", "line": 5, "column": 1, "source": {"name": "Program.cs", "path": "Program.cs"}})]);
        shell.fake_adapter.set_values("depth", &["4"]);
        shell.fake_adapter.set_values("name", &["\"Tamsel\""]);
        let program = shell.begin()?;
        program.pause("breakpoint");
        let has_frame = |waiting: &Self| waiting.context.update(|app| DebugService::global(app).read(app).current_frame().is_some());
        if shell.wait_until(has_frame) { Ok((shell, program)) } else { Err("the program does not pause".to_owned()) }
    }

    /// Begins a session and waits until its program runs.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn begin(&self) -> Result<FakeDebuggedProgram, String> {
        let launch = LaunchRequest {
            program: "River.Gate.dll".to_owned(),
            arguments: Vec::new(),
            working_directory: "river".to_owned(),
            environment: BTreeMap::new(),
            should_stop_at_entry: false,
            is_limited_to_user_code: true,
            should_step_over_properties: true,
        };
        let connect = Box::new(self.fake_adapter.connector());
        let start = DebugStart { number: 1, project: PathBuf::from("Gate.csproj"), name: "Gate".to_owned(), launch, connect };
        let begun = self.context.update(|app| DebugService::global(app).update(app, |service, context| service.begin(start, context)));
        begun.map_err(|error| error.to_string())?;
        let program = self.fake_adapter.next_program().ok_or("the debugger was not started")?;
        if self.wait_for_session("running") { Ok(program) } else { Err("no session".to_owned()) }
    }

    /// Waits until the session is `state`, and returns whether that happened in time.
    pub(crate) fn wait_for_session(&self, state: &str) -> bool {
        self.wait_until(|waiting| waiting.read("debug.session").get("state") == Some(&json!(state)))
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.context.run_until_parked();
            if is_met(self) {
                return true;
            }
            thread::park_timeout(Duration::from_millis(5));
        }
        false
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Returns why the command `id` with the arguments `pairs` was refused, or an empty text when it was not.
    pub(crate) fn refusal(&self, id: &'static str, pairs: &[(&str, &str)]) -> String {
        if let CommandOutcome::Failed { message } = self.run(id, pairs) { message } else { String::new() }
    }

    /// Returns whether the command `id` is enabled.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Puts `text` in the last line and presses Enter, without waiting for the answer. Returns how both commands ended.
    pub(crate) fn begin_input(&self, text: &str) -> [CommandOutcome; 2] {
        [self.run("immediate.set-last-line", &[("text", text)]), self.run("immediate.run-last-line", &[])]
    }

    /// Puts `text` in the last line, presses Enter, waits for the answer and returns the lines that the sheet got.
    pub(crate) fn enter(&self, text: &str) -> Vec<(String, String)> {
        let before = self.lines().len();
        assert_eq!(self.begin_input(text), [CommandOutcome::Completed, CommandOutcome::Completed], "{text}");
        assert!(self.wait_for_the_answer(), "{text}: {}", self.sheet());
        self.lines().split_off(before)
    }

    /// Waits until no answer is awaited, and returns whether that happened in time.
    pub(crate) fn wait_for_the_answer(&self) -> bool {
        self.wait_until(|waiting| waiting.sheet().get("isEvaluating") == Some(&json!(false)))
    }

    /// Returns the state `id`, or null when it is not registered.
    pub(crate) fn read(&self, id: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default()
    }

    /// Returns the state of the sheet with as many lines as one part can have.
    pub(crate) fn sheet(&self) -> Value {
        self.part(0, 1_000)
    }

    /// Returns the state of the sheet with `count` lines from `start` on.
    pub(crate) fn part(&self, start: usize, count: usize) -> Value {
        self.context.read(|app| StateRegistry::read_part(app, SHEET, StatePart::new(Some(start), Some(count)))).unwrap_or_default()
    }

    /// Returns the text and the kind of each line of the sheet.
    pub(crate) fn lines(&self) -> Vec<(String, String)> {
        let lines = self.sheet().get("lines").and_then(Value::as_array).cloned().unwrap_or_default();
        lines.iter().map(|line| (text_in(line, "text"), text_in(line, "kind"))).collect()
    }

    /// Returns the text of the last line.
    pub(crate) fn last_line(&self) -> String {
        text_in(&self.sheet(), "lastLine")
    }

    /// Puts `text` on the clipboard.
    pub(crate) fn set_clipboard(&self, text: &str) {
        self.context.update(|app| app.write_to_clipboard(ClipboardItem::new_string(text.to_owned())));
    }

    /// Returns the text on the clipboard, with a line feed at the end of each of its lines.
    pub(crate) fn clipboard(&self) -> String {
        self.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default().replace("\r\n", "\n")
    }

    /// Opens the main window, with every command's shortcut bound, shows the Immediate window in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(1_200.0), px(900.0)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run("view.immediate", &[]);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }
}

/// Returns a line of the sheet with the text `text` and the kind `kind`, as [`ImmediateShell::lines`] does.
pub(crate) fn line(text: &str, kind: &str) -> (String, String) {
    (text.to_owned(), kind.to_owned())
}

/// Returns the text in the field `field` of `value`, or the empty text.
pub(crate) fn text_in(value: &Value, field: &str) -> String {
    value.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Returns a member as the protocol writes it.
pub(crate) fn member(name: &str, value: &str) -> Value {
    json!({"name": name, "value": value, "type": "int", "evaluateName": name, "variablesReference": 0})
}

/// Returns the expressions that the debugger of `program` was asked to evaluate so far, the oldest first.
pub(crate) fn evaluated(program: &FakeDebuggedProgram) -> Vec<String> {
    let expression = |request| if let AdapterRequest::Evaluate { expression, .. } = request { Some(expression) } else { None };
    program.requests().into_iter().filter_map(expression).collect()
}
