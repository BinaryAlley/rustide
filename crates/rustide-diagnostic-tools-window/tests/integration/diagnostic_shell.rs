//! [`DiagnosticShell`]: the shell with the window Diagnostic Tools in it, for the tests of specs/debugger/diagnostic-tools.md.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    path::PathBuf,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, TestAppContext,
    VisualTestContext, px, size,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_debug_adapter::LaunchRequest;
use rustide_diagnostic_tools_window::{DiagnosticTools, EventPlace, Pause, PauseKind, register_diagnostic_tools_window};
use rustide_platform::PathDestination;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DebugService, DebugServiceError, DebugStart, DebuggerStarter, DockingService, DocumentEditorFactory, DocumentEntry,
    DocumentWell, MainWindow, SolutionService, StatePart, StateRegistry, StatusMessage, fixtures::expect_other_threads, install_key_bindings,
    register_docking_commands, register_document_editor, register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::Value;

use crate::sample_document::SampleDocument;

/// The file that every pause of these tests is in. It does not exist, and the editor of the shell opens it all the same.
pub(crate) const ORDERS: &str = if cfg!(windows) { "C:/shop/Orders.cs" } else { "/shop/Orders.cs" };

/// How long a test waits for something that has to happen: longer than the slowest computer needs.
const WAIT_LIMIT: Duration = Duration::from_secs(180);

/// The shell with the window.
pub(crate) struct DiagnosticShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// What the window shows.
    pub(crate) tools: Entity<DiagnosticTools>,
    /// The solution, which is not open.
    solution: Entity<SolutionService>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The documents.
    documents: Entity<DocumentWell>,
    /// The views of the documents opened so far.
    opened: Rc<RefCell<Vec<Entity<SampleDocument>>>>,
}

impl DiagnosticShell {
    /// Sets up the shell with the window registered and not shown.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let opened: Rc<RefCell<Vec<Entity<SampleDocument>>>> = Rc::default();
        let editor_opened = Rc::clone(&opened);
        let (solution, documents, docking, tools) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            let open = move |path: PathBuf, open_app: &mut App| {
                let view = open_app.new(|view_context| SampleDocument::new(path, view_context));
                editor_opened.borrow_mut().push(view.clone());
                DocumentEntry::new(&view, open_app)
            };
            register_document_editor(app, DocumentEditorFactory { id: "sample", can_open: |_| true, open: Rc::new(open) });
            let tools = register_diagnostic_tools_window(app, &docking).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents, docking, tools))
        })?;
        Ok(Self { context, tools, solution, docking, documents, opened })
    }

    /// Begins a debugging session of the program that `launch` starts, with the debugger that `connect` starts.
    ///
    /// # Errors
    ///
    /// Returns why there is no session.
    pub(crate) fn begin_debugging(&self, launch: LaunchRequest, connect: DebuggerStarter) -> Result<(), String> {
        let start = DebugStart { number: 1, project: PathBuf::from("Shop.csproj"), name: "Shop".to_owned(), launch, connect };
        self.debug(|service, context| service.begin(start, context)).map_err(|error| error.to_string())
    }

    /// Asks the debug service to do `work`.
    ///
    /// # Errors
    ///
    /// Returns why it does not do it.
    pub(crate) fn debug(
        &self,
        work: impl FnOnce(&mut DebugService, &mut Context<'_, DebugService>) -> Result<(), DebugServiceError>,
    ) -> Result<(), DebugServiceError> {
        let outcome = self.context.update(|app| DebugService::global(app).update(app, work));
        self.context.run_until_parked();
        outcome
    }

    /// Lets the application work until `is_met` holds, which depends on other threads and programs, and returns whether that happened in time.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
        while Instant::now() < deadline {
            self.work();
            if is_met(self) {
                return true;
            }
        }
        false
    }

    /// Lets the application work through many of its moments, in which something could arrive that must not.
    pub(crate) fn work_for_a_while(&self) {
        (0..100).for_each(|_| self.work());
    }

    /// Lets the application work for a moment, in which its timers go on.
    fn work(&self) {
        thread::park_timeout(Duration::from_millis(5));
        self.context.executor().advance_clock(Duration::from_millis(250));
        self.context.run_until_parked();
    }

    /// Changes what was collected, as the debugger and the measuring do.
    pub(crate) fn collect(&self, work: impl FnOnce(&mut DiagnosticTools, &mut Context<'_, DiagnosticTools>)) {
        self.context.update(|app| self.tools.update(app, work));
        self.context.run_until_parked();
    }

    /// Runs a session that has come to `milliseconds`, with 100 megabytes and a processor share of 25 percent every quarter of a second.
    pub(crate) fn run_session(&self, milliseconds: u64) {
        self.collect(|tools, context| {
            tools.begin_session(context);
            for step in 0..=milliseconds / 250 {
                let time = Duration::from_millis(step * 250);
                tools.add_memory(time, 100 * 1024 * 1024, context);
                tools.add_processor_share(time, 25.0, context);
            }
            tools.advance(Duration::from_millis(milliseconds), context);
        });
    }

    /// Pauses the program after `milliseconds` of session time, for the reason `kind`, at `line` of `Orders.cs`, whose path leads to itself.
    pub(crate) fn pause(&self, milliseconds: u64, kind: PauseKind, line: u32) {
        let place = EventPlace { file: PathBuf::from(ORDERS), line };
        let destination = PathDestination::of(&place.file);
        self.collect(|tools, context| {
            tools.pause(Duration::from_millis(milliseconds), Pause { kind, place: Some(place), thread: Some(24_060) }, context);
            tools.follow_place(destination, context);
        });
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Returns whether the command `id` is enabled.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns what stands at `pointer` in the state `id`, or null.
    pub(crate) fn state(&self, id: &str, pointer: &str) -> Value {
        let state = self.context.read(|app| StateRegistry::read(app, id)).unwrap_or_default();
        state.pointer(pointer).cloned().unwrap_or_default()
    }

    /// Returns what stands at `pointer` in the state of what was collected, or null.
    pub(crate) fn collected(&self, pointer: &str) -> Value {
        self.state("debug.diagnostic-tools", pointer)
    }

    /// Returns what stands at `pointer` in the state of the window, or null.
    pub(crate) fn window(&self, pointer: &str) -> Value {
        self.state("diagnostic-tools.window", pointer)
    }

    /// Returns the state `id` with `count` items from the one at `start` on.
    pub(crate) fn part(&self, id: &str, start: usize, count: usize) -> Value {
        self.context.read(|app| StateRegistry::read_part(app, id, StatePart::new(Some(start), Some(count)))).unwrap_or_default()
    }

    /// Returns in which line the caret of the document opened last is, counted from 1, or `None` when none was opened.
    pub(crate) fn opened_line(&self) -> Option<usize> {
        self.context.read(|app| self.opened.borrow().last().map(|view| view.read(app).caret.line.get() + 1))
    }

    /// Returns the texts of the rows of the tab Events.
    pub(crate) fn events(&self) -> Vec<String> {
        texts(&self.part("debug.diagnostic-events", 0, 200), "/events", "event")
    }

    /// Opens the main window, with every command's shortcut bound, shows Diagnostic Tools in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(2_000.0), px(1_200.0)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run("view.diagnostic-tools", &[]);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }
}

/// Returns how the debugger starts `program` with `arguments`.
pub(crate) fn launch_of(program: &str, arguments: Vec<String>) -> LaunchRequest {
    LaunchRequest {
        program: program.to_owned(),
        arguments,
        working_directory: env!("CARGO_MANIFEST_DIR").to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    }
}

/// Returns the text `field` of each item of the list at `pointer` in `value`.
pub(crate) fn texts(value: &Value, pointer: &str, field: &str) -> Vec<String> {
    let items = value.pointer(pointer).and_then(Value::as_array).cloned().unwrap_or_default();
    items.iter().map(|item| item.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()).collect()
}

/// Returns where the element with the debug selector `selector` is drawn.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
pub(crate) fn drawn(window: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
}

/// Presses the left button at `from`, moves the pointer to `to` if that is another place, and releases the button there.
pub(crate) fn drag(window: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>) {
    let (button, modifiers) = (MouseButton::Left, Modifiers::none());
    window.simulate_event(MouseDownEvent { button, position: from, modifiers, click_count: 1, first_mouse: false });
    window.run_until_parked();
    if from != to {
        window.simulate_event(MouseMoveEvent { position: to, pressed_button: Some(button), modifiers });
        window.run_until_parked();
    }
    window.simulate_event(MouseUpEvent { button, position: to, modifiers, click_count: 1 });
    window.run_until_parked();
}

/// Clicks the middle of the element with the debug selector `selector`.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str) {
    let middle = drawn(window, selector).center();
    drag(window, middle, middle);
}

/// Moves the pointer to `position` with no button held.
pub(crate) fn hover(window: &mut VisualTestContext, position: Point<Pixels>) {
    window.simulate_event(MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::none() });
    window.run_until_parked();
}
