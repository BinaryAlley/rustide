//! [`ContainersShell`]: the shell with the Containers window in it and a fake program in place of the container engine's client, for the tests of
//! specs/containers/containers-window.md.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, px, size,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_containers_window::{
    EngineLimits, READ_CONTAINER_CONTENTS,
    fixtures::{
        FakeEngineAnswer, FakeEngineProgram, container_description, container_id, container_line, history_line, image_description, image_id, image_line,
        log_line,
    },
    register_containers_window, use_container_engine_clients,
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DefaultPlace, DockingService, DocumentWell, GroupPlace, MainWindow, Setting, SettingsRegistry, SolutionService, StatePart,
    StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId, fixtures::expect_other_threads, install_key_bindings, register_docking_commands,
    register_shell_commands, register_shell_states, register_tool_window, tool_window,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

/// The state of the left pane (CONTAINERS-121).
pub(crate) const WINDOW_STATE: &str = "containers.window";

/// The state of the selected detail tab (CONTAINERS-121).
pub(crate) const DETAILS_STATE: &str = "containers.details";

/// The size of the main window in tests with a window, in logical pixels.
const WINDOW_SIZE: (f32, f32) = (1400.0, 900.0);

/// How long to wait for something the fake client should lead to. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The shell with the Containers window and a fake client of a container engine. No solution is open and no real client is ever run.
pub(crate) struct ContainersShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The program that stands in for the engine's client.
    pub(crate) engine: FakeEngineProgram,
    /// The open solution, which is none.
    solution: Entity<SolutionService>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The open documents, which are none.
    documents: Entity<DocumentWell>,
}

impl ContainersShell {
    /// Sets up the shell with the fake client in use and the limits of the spec.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_limits(EngineLimits::default())
    }

    /// Sets up the shell as [`Self::new`] does, with the client kept to `limits`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_limits(limits: EngineLimits) -> Result<Self, String> {
        let engine = FakeEngineProgram::new().map_err(|error| error.to_string())?;
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let client = engine.client();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let entities = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_other_window(app, &docking)?;
            register_containers_window(app, &docking).map_err(|error| error.to_string())?;
            use_container_engine_clients(app, vec![client], limits);
            Ok::<_, String>((solution, docking, documents))
        })?;
        let (solution, docking, documents) = entities;
        Ok(Self { context, engine, solution, docking, documents })
    }

    /// Keeps the fake client to `limits` from now on. A read or an action that begins after this gets them; one that runs already keeps those that it
    /// began with. A test whose client never ends for one read turns the short time on for that read only, so that the reads which have to succeed are
    /// not ended on a machine that is busy with other work.
    pub(crate) fn use_limits(&self, limits: EngineLimits) {
        let client = self.engine.client();
        self.context.update(|app| use_container_engine_clients(app, vec![client], limits));
    }

    /// Runs the command `command` with the arguments `arguments` of names and values, as the user does, and lets what it started on the UI thread settle.
    /// What the client does in the background is waited for with [`Self::wait_until`].
    pub(crate) fn run(&self, command: &str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let (id, arguments) = (command_id(command), command_arguments(arguments));
        let outcome = self.context.update(|app| CommandDispatcher::run(id, &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command as [`Self::run`] does, but as an AI agent for which exactly the permissions named `permissions` are on.
    pub(crate) fn run_as_agent(&self, permissions: &[&'static str], command: &str, arguments: &[(&str, &str)]) -> CommandOutcome {
        let (id, arguments) = (command_id(command), command_arguments(arguments));
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let outcome = self.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| CommandDispatcher::run(id, &arguments, agent_app))
        });
        self.context.run_until_parked();
        outcome
    }

    /// Returns the value of the state `id` as an AI agent reads it for which no permission is on: for a long state its first part of up to 1,000 rows. It is
    /// `null` when the state is not registered.
    pub(crate) fn state(&self, id: &str) -> Value {
        self.state_with(&[], id)
    }

    /// Returns the value of the state `id` as [`Self::state`] does, for an agent for which exactly the permissions named `permissions` are on.
    pub(crate) fn state_with(&self, permissions: &[&'static str], id: &str) -> Value {
        let names_on: BTreeSet<&'static str> = permissions.iter().copied().collect();
        let part = StatePart::new(None, Some(StatePart::MAXIMUM_COUNT));
        self.context
            .update(|app| {
                CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, |agent_app| {
                    if StateRegistry::is_long(agent_app, id) { StateRegistry::read_part(agent_app, id, part) } else { StateRegistry::read(agent_app, id) }
                })
            })
            .unwrap_or_default()
    }

    /// Returns the value of the state `id` as the user's own automation reads it: a read that names no agent, with the permissions as the user's settings
    /// have them. It gets no more than an agent gets (CONTAINERS-103). For a long state this is its first part of up to 1,000 rows; it is `null` when the
    /// state is not registered.
    pub(crate) fn state_as_user(&self, id: &str) -> Value {
        let part = StatePart::new(None, Some(StatePart::MAXIMUM_COUNT));
        self.context
            .update(|app| if StateRegistry::is_long(app, id) { StateRegistry::read_part(app, id, part) } else { StateRegistry::read(app, id) })
            .unwrap_or_default()
    }

    /// Lets the application work until `is_met` holds, and returns whether that happened in time. The client runs in the background, so real time passes.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + WAIT_LIMIT;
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

    /// Opens the main window at a size that shows the whole Containers window, shows that window in it, waits until its list was read, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)));
        window.run_until_parked();
        let mut window = window.clone();
        self.show();
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }

    /// Returns the text of the status bar.
    pub(crate) fn status_bar(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Gives the setting named `name` the value `value`, as the user does on a page of the options window.
    pub(crate) fn set_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.context.run_until_parked();
    }

    /// Waits until the state `id` says that its content was read or could not be read, and returns whether that happened in time.
    pub(crate) fn wait_for(&self, id: &str) -> bool {
        self.wait_until(|shell| matches!(shell.state(id).get("status").and_then(Value::as_str), Some("read" | "failed")))
    }

    /// Shows the window, waits until its list was read or could not be read, and returns the state of the window then.
    pub(crate) fn show(&self) -> Value {
        let outcome = self.run("view.containers", &[]);
        assert_eq!(outcome, CommandOutcome::Completed, "the window can be shown");
        assert!(self.wait_for(WINDOW_STATE), "the list is read in time");
        self.state(WINDOW_STATE)
    }

    /// Runs the command `command` with `arguments`, which starts a read, waits until the state `id` says how the read went, and returns that state.
    pub(crate) fn run_and_wait(&self, command: &str, arguments: &[(&str, &str)], id: &str) -> Value {
        let outcome = self.run(command, arguments);
        assert_eq!(outcome, CommandOutcome::Completed, "{command} can be run");
        assert!(self.wait_for(id), "{id} is read in time after {command}");
        self.state(id)
    }

    /// Waits until the action with the number `operation` has ended, and returns what the state of the window says about it.
    pub(crate) fn wait_for_operation(&self, operation: u64) -> Value {
        let find = |shell: &Self| {
            let state = shell.state(WINDOW_STATE);
            let operations = state.get("operations").and_then(Value::as_array);
            operations.and_then(|entries| entries.iter().find(|entry| entry.get("number") == Some(&json!(operation))).cloned())
        };
        assert!(self.wait_until(|shell| find(shell).is_some_and(|entry| entry.get("state") != Some(&json!("running")))), "the action {operation} ends in time");
        assert!(self.wait_for(WINDOW_STATE), "the list is read again in time");
        find(self).unwrap_or_default()
    }

    /// Returns the text of each row of the window's list, indented by two spaces for each level.
    pub(crate) fn row_texts(&self) -> Vec<String> {
        rows_of(&self.state(WINDOW_STATE)).iter().map(|row| format!("{}{}", "  ".repeat(depth_of(row)), row["text"].as_str().unwrap_or_default())).collect()
    }

    /// Sets up the shell with a fake client that lists the sample containers and images and describes one of each, with a history and a log.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_samples() -> Result<Self, String> {
        let shell = Self::new()?;
        shell.answer("container ls", sample_containers());
        shell.answer("image ls", sample_images());
        shell.answer("container inspect", container_description(&container_id('a')));
        shell.answer("image inspect", image_description(&image_id('1'), &["sample/web-shop:1.0"]));
        shell.answer("image history", [history_line("CMD [\"dotnet\" \"WebShop.dll\"]", "0B"), history_line("COPY . /app", "87.7MB")].concat());
        let log = FakeEngineAnswer::printing([log_line(1, "listening on port 80"), log_line(3, "request served")].concat())
            .with_error_output(log_line(2, "warning: sample settings in use"));
        shell.engine.answer("container logs", log).map_err(|error| error.to_string())?;
        Ok(shell)
    }

    /// Makes the fake client print `output` for `command` from now on.
    #[expect(clippy::expect_used, reason = "a fake client that cannot be set up must fail the test that needs it")]
    pub(crate) fn answer(&self, command: &str, output: impl Into<Vec<u8>>) {
        self.engine.answer(command, FakeEngineAnswer::printing(output)).expect("the answer of the fake client can be written");
    }

    /// Makes the fake client fail for `command` from now on, with `error` as what it writes about that.
    #[expect(clippy::expect_used, reason = "a fake client that cannot be set up must fail the test that needs it")]
    pub(crate) fn fail(&self, command: &str, error: &str) {
        let answer = FakeEngineAnswer::printing("").with_error_output(error).with_exit_code(1);
        self.engine.answer(command, answer).expect("the answer of the fake client can be written");
    }

    /// Returns every run of the fake client so far whose arguments begin with `command`.
    #[expect(clippy::expect_used, reason = "runs of the fake client that cannot be read must fail the test that asks for them")]
    pub(crate) fn calls_of(&self, command: &str) -> Vec<String> {
        let calls = self.engine.calls().expect("the runs of the fake client can be read");
        calls.into_iter().filter(|call| call.starts_with(command)).collect()
    }

    /// Returns the state of the details as an agent reads it that may read what is inside containers, which is all that the user sees.
    pub(crate) fn details(&self) -> Value {
        self.state_with(&[READ_CONTAINER_CONTENTS.name], DETAILS_STATE)
    }

    /// Selects the container named `container`, waits until its details were read or could not be, and returns them.
    pub(crate) fn select_container(&self, container: &str) -> Value {
        let outcome = self.run("containers.select-container", &[("container", container)]);
        assert_eq!(outcome, CommandOutcome::Completed, "{container} can be selected");
        assert!(self.wait_for(DETAILS_STATE), "the details of {container} are read in time");
        self.details()
    }

    /// Selects the image named `image`, waits until its details were read or could not be, and returns them.
    pub(crate) fn select_image(&self, image: &str) -> Value {
        let outcome = self.run("containers.select-image", &[("image", image)]);
        assert_eq!(outcome, CommandOutcome::Completed, "{image} can be selected");
        assert!(self.wait_for(DETAILS_STATE), "the details of {image} are read in time");
        self.details()
    }

    /// Selects the detail tab that the command `command` stands for, waits until its content was read or could not be, and returns the details.
    pub(crate) fn show_tab(&self, command: &str) -> Value {
        let outcome = self.run(command, &[]);
        assert_eq!(outcome, CommandOutcome::Completed, "{command} can be run");
        assert!(self.wait_for(DETAILS_STATE), "the details are read in time after {command}");
        self.details()
    }

    /// Returns the open question as the state `shell.question` gives it, or `null` when none is open.
    pub(crate) fn question(&self) -> Value {
        self.state("shell.question")
    }

    /// Gives the answer `answer` to the question that `outcome`, the outcome of a command, says is open, as the user does.
    pub(crate) fn answer_question(&self, outcome: &CommandOutcome, answer: &str) -> CommandOutcome {
        let CommandOutcome::Asked { question } = outcome else { return outcome.clone() };
        self.run("window.answer-question", &[("question", &question.to_string()), ("answer", answer)])
    }

    /// Runs the command `command` with `arguments`, which starts an action, waits until the action has ended and the list was read again, and returns what
    /// the state of the window says about the action.
    pub(crate) fn act(&self, command: &str, arguments: &[(&str, &str)]) -> Value {
        let outcome = self.run(command, arguments);
        let CommandOutcome::Started { operation } = outcome else { return json!({ "outcome": format!("{outcome:?}") }) };
        self.wait_for_operation(operation)
    }
}

/// Returns the rows of `state`, a long state.
pub(crate) fn rows_of(state: &Value) -> Vec<Value> {
    state["rows"].as_array().cloned().unwrap_or_default()
}

/// Returns how deep `row` stands in its tree.
fn depth_of(row: &Value) -> usize {
    row["depth"].as_u64().and_then(|depth| usize::try_from(depth).ok()).unwrap_or_default()
}

/// Returns what the client lists for the three sample containers: `web-shop`, which runs, and `shop-database`, which has ended, both of the Compose project
/// `shop`, and `builder`, which was made and never started and belongs to no project.
pub(crate) fn sample_containers() -> String {
    [
        container_line(&container_id('a'), "web-shop", "sample/web-shop:1.0", "running", &[("com.docker.compose.project", "shop")]),
        container_line(&container_id('b'), "shop-database", "sample/database:15", "exited", &[("tier", "data"), ("com.docker.compose.project", "shop")]),
        container_line(&container_id('c'), "builder", "sample/build-tools:latest", "created", &[]),
    ]
    .concat()
}

/// Returns what the client lists for the three sample images: one of the default registry, one of a registry of its own, and one without a name.
pub(crate) fn sample_images() -> String {
    [
        image_line(&image_id('1'), "sample/web-shop", "1.0"),
        image_line(&image_id('2'), "registry.example.test/sample/database", "15"),
        image_line(&image_id('3'), "<none>", "<none>"),
    ]
    .concat()
}

/// Returns the identifier of the command named `name`, which lives as long as the test program.
fn command_id(name: &str) -> CommandId {
    CommandId::new(Box::leak(name.to_owned().into_boxed_str()))
}

/// Returns `pairs` of names and values as the arguments of a command.
fn command_arguments(pairs: &[(&str, &str)]) -> CommandArguments {
    pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value))
}

/// A tool window that shows nothing. It stands before the Containers window below the documents, as the windows of other features do in Rustide, so that
/// the Containers window is not the one that is shown at first.
struct EmptyToolWindow {
    /// What gives it the keyboard.
    focus_handle: FocusHandle,
}

impl Focusable for EmptyToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EmptyToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle)
    }
}

/// Registers the tool window that stands before the Containers window.
fn register_other_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), String> {
    let view = app.new(|context| EmptyToolWindow { focus_handle: context.focus_handle() });
    let registered = tool_window(ToolWindowEntry::new("Other", &view, app), DefaultPlace::BelowDocuments(GroupPlace::new(100)));
    let command = Command::new(CommandId::new("test.show-other"), "Other");
    register_tool_window(app, docking, ToolWindowId::new("other"), registered, command).map_err(|error| error.to_string())
}

/// Returns where the element with the debug selector `selector` is drawn in `window`, or `None` when it is not drawn.
pub(crate) fn bounds_of(window: &mut VisualTestContext, selector: &'static str) -> Option<Bounds<Pixels>> {
    window.run_until_parked();
    window.debug_bounds(selector)
}

/// Presses and releases `button` in the middle of the element with the debug selector `selector`, and returns whether that element is drawn.
fn press_on(window: &mut VisualTestContext, selector: &'static str, button: MouseButton, click_count: usize) -> bool {
    let Some(bounds) = bounds_of(window, selector) else { return false };
    let (position, modifiers) = (bounds.center(), Modifiers::none());
    window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    window.run_until_parked();
    true
}

/// Clicks the middle of the element with the debug selector `selector`, and returns whether that element is drawn.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str) -> bool {
    press_on(window, selector, MouseButton::Left, 1)
}

/// Double-clicks the middle of the element with the debug selector `selector`, and returns whether that element is drawn.
pub(crate) fn double_click(window: &mut VisualTestContext, selector: &'static str) -> bool {
    press_on(window, selector, MouseButton::Left, 1) && press_on(window, selector, MouseButton::Left, 2)
}

/// Clicks the middle of the element with the debug selector `selector` with the right button, and returns whether that element is drawn.
pub(crate) fn right_click(window: &mut VisualTestContext, selector: &'static str) -> bool {
    press_on(window, selector, MouseButton::Right, 1)
}

/// Presses `keys` one after the other, and lets what they started settle.
pub(crate) fn press(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
}
