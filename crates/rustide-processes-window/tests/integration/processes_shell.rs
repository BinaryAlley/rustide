//! [`ProcessesShell`]: the shell with the window Processes in it and two programs whose debuggers the test plays, for the tests of
//! specs/debugger/processes-window.md.

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome, CommandParameter, ParameterKind};
use rustide_debug_adapter::{
    LaunchRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_processes_window::register_processes_window;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DebugService, DebugStart, DockingService, DocumentWell, MainWindow, SolutionService, StateRegistry, StatusMessage,
    fixtures::expect_other_threads, install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The state of the window.
pub(crate) const WINDOW: &str = "processes.window";

/// The process of the program South, which is started first.
pub(crate) const SOUTH: u32 = 300;

/// The process of the program North, which is started second.
pub(crate) const NORTH: u32 = 40;

/// The shell with the window.
pub(crate) struct ProcessesShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The solution, which is not open.
    solution: Entity<SolutionService>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The documents, of which there are none.
    documents: Entity<DocumentWell>,
}

/// The two debugged programs. A program lives as long as its debugger.
pub(crate) struct TwoPrograms {
    /// The debuggers of both.
    _debuggers: [FakeDebugAdapter; 2],
    /// The program South.
    pub(crate) south: FakeDebuggedProgram,
    /// The program North.
    pub(crate) north: FakeDebuggedProgram,
}

impl ProcessesShell {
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
            register_processes_window(app, &docking).map_err(|error| error.to_string())?;
            register_choice(app)?;
            Ok::<_, String>((solution, documents, docking))
        })?;
        Ok(Self { context, solution, docking, documents })
    }

    /// Sets up the shell with a session of the programs South and North, both of which run.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn with_two_programs() -> Result<(Self, TwoPrograms), String> {
        let shell = Self::new()?;
        let debuggers = [(SOUTH, "South"), (NORTH, "North")].map(|(process_id, name)| {
            let debugger = FakeDebugAdapter::answering();
            debugger.set_process_ids(&[process_id]);
            debugger.set_frames(vec![json!({"id": 1, "name": name, "line": 5, "column": 1})]);
            debugger
        });
        for (debugger, (number, name)) in debuggers.iter().zip([(1, "South"), (2, "North")]) {
            let start = start_of(debugger, number, name);
            shell.context.update(|app| {
                DebugService::global(app).update(app, |service, context| service.begin_beside(start, None, context));
            });
        }
        let [south, north] = debuggers.each_ref().map(FakeDebugAdapter::next_program);
        let programs = TwoPrograms { south: south.ok_or("South was not started")?, north: north.ok_or("North was not started")?, _debuggers: debuggers };
        if shell.wait_until(|waiting| waiting.programs() == [(SOUTH, "running".to_owned()), (NORTH, "running".to_owned())]) {
            Ok((shell, programs))
        } else {
            Err("the programs do not run".to_owned())
        }
    }

    /// Pauses South, with which North is paused too, and waits until both are.
    ///
    /// # Errors
    ///
    /// Returns that they are not.
    pub(crate) fn pause(&self, programs: &TwoPrograms) -> Result<(), String> {
        programs.south.pause("breakpoint");
        let are_paused = self.wait_until(|waiting| waiting.programs() == [(SOUTH, "paused".to_owned()), (NORTH, "paused".to_owned())]);
        if are_paused { Ok(()) } else { Err("the programs are not paused".to_owned()) }
    }

    /// Returns the process and the state of each debugged program whose process is known, in the order of their start.
    pub(crate) fn programs(&self) -> Vec<(u32, String)> {
        let programs = self.context.update(|app| DebugService::global(app).read(app).programs());
        programs.iter().filter_map(|program| Some((program.process_id?, program.phase.name().to_owned()))).collect()
    }

    /// Returns the process of the current program.
    pub(crate) fn current(&self) -> Option<u32> {
        let programs = self.context.update(|app| DebugService::global(app).read(app).programs());
        programs.iter().find(|program| program.is_current)?.process_id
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
        self.run_for(CommandOrigin::User, &[], id, pairs)
    }

    /// Runs the command `id` as [`Self::run`] does, for `origin`, which has exactly the permissions called `permissions`.
    pub(crate) fn run_for(&self, origin: CommandOrigin, permissions: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
        let permitted: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let outcome = self.context.update(|app| CommandDispatcher::run_with_permissions(app, origin, permitted, run));
        self.context.run_until_parked();
        outcome
    }

    /// Returns whether the command `id` can run now.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns the text on the clipboard.
    pub(crate) fn clipboard(&self) -> String {
        self.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
    }

    /// Returns the state of the window.
    pub(crate) fn window_state(&self) -> Value {
        self.context.read(|app| StateRegistry::read(app, WINDOW)).unwrap_or_default()
    }

    /// Returns the field `field` of each row on the screen.
    pub(crate) fn rows(&self, field: &str) -> Value {
        list(&self.window_state(), "rows").iter().map(|row| row.get(field).cloned().unwrap_or_default()).collect()
    }

    /// Opens the main window, with every command's shortcut bound, shows Processes in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(2_000.0), px(1_600.0)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run("view.processes", &[]);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }
}

/// The parameter of `debug.choose-program`, as DEBUGRUN-163 has it.
const CHOICE_PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "processId", description: "The number of the program's process.", kind: ParameterKind::Text, is_required: true }];

/// Registers `debug.choose-program` as the feature that starts programs does, which is not in these tests (DEBUGRUN-163).
fn register_choice(app: &mut App) -> Result<(), String> {
    let choose = |arguments: &CommandArguments, handler_app: &mut App| {
        let process_id = arguments.get("processId").and_then(|text| text.parse::<u32>().ok()).ok_or("no process")?;
        let chosen = DebugService::global(handler_app).update(handler_app, |service, context| service.choose_program(process_id, context));
        chosen.map_err(|error| error.to_string())
    };
    let command = Command::new(CommandId::new("debug.choose-program"), "Switch To Process").with_parameters(CHOICE_PARAMETERS);
    CommandDispatcher::register(app, command, Some(Rc::new(choose))).map_err(|error| error.to_string())
}

/// Returns the start `number` of the project `name` with the debugger `debugger`.
fn start_of(debugger: &FakeDebugAdapter, number: u64, name: &str) -> DebugStart {
    let launch = LaunchRequest {
        program: format!("{name}.dll"),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    DebugStart { number, project: PathBuf::from(format!("{name}.csproj")), name: name.to_owned(), launch, connect: Box::new(debugger.connector()) }
}

/// Returns the items of the list `field` of `value`.
pub(crate) fn list(value: &Value, field: &str) -> Vec<Value> {
    value.get(field).and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Presses `button` on the middle of the element with the debug selector `selector`, with the keys `modifiers` held.
///
/// # Panics
///
/// Panics when the element is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
pub(crate) fn press_on(window: &mut VisualTestContext, selector: &'static str, button: MouseButton, click_count: usize, modifiers: Modifiers) {
    let position = window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn")).center();
    window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    window.run_until_parked();
}
