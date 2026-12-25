//! [`CallStackShell`]: the shell with the Call Stack in it and a debugger that the test plays, for the tests of the Call Stack in
//! specs/debugger/running-and-stepping.md.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext, px, size};
use rustide_call_stack_window::register_call_stack_window;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{
    LaunchRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, BreakpointService, CommandDispatcher, DebugService, DebugStart, DockingService, DocumentWell, MainWindow, SolutionService, StatePart,
    StateRegistry, StatusMessage, fixtures::expect_other_threads, install_key_bindings, register_docking_commands, register_shell_commands,
    register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, SourcePosition};
use serde_json::{Value, json};

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The state with the frames.
pub(crate) const FRAMES: &str = "debug.call-stack";

/// The state of the window.
pub(crate) const WINDOW: &str = "call-stack.window";

/// The shell with the window.
pub(crate) struct CallStackShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The debugger of every session.
    pub(crate) fake_adapter: FakeDebugAdapter,
    /// The breakpoints, of which there are none at first.
    pub(crate) breakpoints: Entity<BreakpointService>,
    /// The solution, which is not open.
    solution: Entity<SolutionService>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The documents, of which there are none.
    documents: Entity<DocumentWell>,
}

impl CallStackShell {
    /// Sets up the shell with the window registered and not shown, without a session.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, docking, breakpoints) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            let breakpoints = BreakpointService::register(app, &solution, None).map_err(|error| error.to_string())?;
            register_call_stack_window(app, &docking).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents, docking, breakpoints))
        })?;
        Ok(Self { context, fake_adapter: FakeDebugAdapter::answering(), breakpoints, solution, docking, documents })
    }

    /// Sets up the shell with a session whose program is paused with `frames`.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused_with(frames: Vec<Value>) -> Result<(Self, FakeDebuggedProgram), String> {
        let shell = Self::new()?;
        shell.fake_adapter.set_frames(frames);
        let program = shell.begin()?;
        shell.pause(&program)?;
        Ok((shell, program))
    }

    /// Begins a session and waits until its program runs.
    ///
    /// # Errors
    ///
    /// Returns what did not happen.
    pub(crate) fn begin(&self) -> Result<FakeDebuggedProgram, String> {
        let launch = LaunchRequest {
            program: "Shop.App.dll".to_owned(),
            arguments: Vec::new(),
            working_directory: "shop".to_owned(),
            environment: BTreeMap::new(),
            should_stop_at_entry: false,
            is_limited_to_user_code: true,
            should_step_over_properties: true,
        };
        let connect = Box::new(self.fake_adapter.connector());
        let start = DebugStart { number: 1, project: PathBuf::from("Shop.csproj"), name: "Shop".to_owned(), launch, connect };
        let begun = self.context.update(|app| DebugService::global(app).update(app, |service, context| service.begin(start, context)));
        begun.map_err(|error| error.to_string())?;
        let program = self.fake_adapter.next_program().ok_or("the debugger was not started")?;
        if self.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("running"))) {
            Ok(program)
        } else {
            Err("no session".to_owned())
        }
    }

    /// Lets `program` pause and waits until the debugger has said something of the frames.
    ///
    /// # Errors
    ///
    /// Returns that it does not.
    pub(crate) fn pause(&self, program: &FakeDebuggedProgram) -> Result<(), String> {
        let count = |shell: &Self| shell.state("debug.session").get("pauseCount").and_then(Value::as_u64).unwrap_or_default();
        let before = count(self);
        program.pause("breakpoint");
        let is_answered = |shell: &Self| shell.state(FRAMES).as_object().is_some_and(|fields| !fields.is_empty());
        if self.wait_until(|waiting| count(waiting) > before && is_answered(waiting)) { Ok(()) } else { Err("no frames come".to_owned()) }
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
        self.run_for(CommandOrigin::User, id, pairs)
    }

    /// Runs the command `id` as [`Self::run`] does, for `origin`, which has no permission.
    pub(crate) fn run_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
        let outcome = self.context.update(|app| CommandDispatcher::run_for(app, origin, run));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` without arguments for `origin`, which has exactly the permission called `permission`.
    pub(crate) fn run_permitted(&self, origin: CommandOrigin, permission: &'static str, id: &'static str) -> CommandOutcome {
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
        let outcome = self.context.update(|app| CommandDispatcher::run_with_permissions(app, origin, BTreeSet::from([permission]), run));
        self.context.run_until_parked();
        outcome
    }

    /// Returns the text on the clipboard.
    pub(crate) fn clipboard(&self) -> String {
        self.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
    }

    /// Returns the state `state`, or null when it is not registered. A long one has as many items as an answer can hold.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| read_longest(app, state))
    }

    /// Returns the state `state` as `origin` reads it, otherwise as [`Self::state`] does.
    pub(crate) fn state_for(&self, origin: CommandOrigin, state: &str) -> Value {
        self.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| read_longest(origin_app, state)))
    }

    /// Returns the number of the current frame as the state tells it, counted from one; `None` without one.
    pub(crate) fn current(&self) -> Option<u64> {
        let state = self.state(FRAMES);
        list(&state, "frames").iter().find(|frame| frame.get("isCurrent") == Some(&json!(true)))?.get("frame")?.as_u64()
    }

    /// Returns the field `field` of each row on the screen.
    pub(crate) fn rows(&self, field: &str) -> Vec<Value> {
        list(&self.state(WINDOW), "rows").iter().map(|row| row.get(field).cloned().unwrap_or_default()).collect()
    }

    /// Returns what the status bar says.
    pub(crate) fn status_bar(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Sets a breakpoint in the line `line` of the file at `path`, which is on or off.
    pub(crate) fn set_breakpoint(&self, path: &Path, line: u32, is_enabled: bool) {
        let at = |column| SourcePosition { line, column: Some(column) };
        self.context.update(|app| {
            self.breakpoints.update(app, |service, context| {
                let id = service.set(path, at(1)..at(9), context);
                service.set_enabled(&[id], is_enabled, context);
            });
        });
        self.context.run_until_parked();
    }

    /// Opens the main window, with every command's shortcut bound, shows the Call Stack in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(2_000.0), px(1_600.0)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run("view.call-stack", &[]);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }
}

/// Returns the state `state` as whoever `app` runs something for reads it, with as many items as an answer can hold when it is a long one.
fn read_longest(app: &App, state: &str) -> Value {
    let longest = StatePart::new(None, Some(StatePart::MAXIMUM_COUNT));
    StateRegistry::read_part(app, state, longest).or_else(|| StateRegistry::read(app, state)).unwrap_or_default()
}

/// Returns the frame of the method `name` in the line `line` of the file at `path`, as the protocol writes it. The module is the one with the identifier `m`.
pub(crate) fn frame(name: &str, path: &str, line: u32) -> Value {
    json!({"id": 10, "name": name, "line": line, "column": 1, "moduleId": "m", "source": {"name": "a name of the debugger", "path": path}})
}

/// Returns a frame of the method `name` whose source the debugger does not know.
pub(crate) fn external(name: &str) -> Value {
    json!({"id": 10, "name": name, "line": 0, "column": 0, "moduleId": "m"})
}

/// Returns the items of the list `field` of `value`.
pub(crate) fn list(value: &Value, field: &str) -> Vec<Value> {
    value.get(field).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the message with which `outcome` says that the command failed, or an empty text for every other outcome.
pub(crate) fn failure(outcome: &CommandOutcome) -> &str {
    match outcome {
        CommandOutcome::Failed { message } => message,
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => "",
    }
}

/// Presses `button` on the middle of the element with the debug selector `selector`.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
pub(crate) fn press_on(window: &mut VisualTestContext, selector: &'static str, button: MouseButton, click_count: usize) {
    press_with(window, selector, button, click_count, Modifiers::none());
}

/// Presses `button` as [`press_on`] does, with the keys `modifiers` held.
///
/// # Panics
///
/// Panics when the element is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
pub(crate) fn press_with(window: &mut VisualTestContext, selector: &'static str, button: MouseButton, click_count: usize, modifiers: Modifiers) {
    let position = window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn")).center();
    window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    window.run_until_parked();
}
