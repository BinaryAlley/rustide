//! [`VariablesShell`]: the shell with the variables windows in it and a debugger that the test plays, for the tests of specs/debugger/variables.md.

use std::{
    collections::BTreeMap,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_debug_adapter::{
    AdapterRequest, LaunchRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, AgentConnections, CommandDispatcher, DebugService, DebugServiceError, DebugStart, DockingService, DocumentWell, MainWindow,
    READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS, Setting, SettingsRegistry, SolutionService, StatePart, StateRegistry, StatusMessage,
    fixtures::{expect_other_threads, switch_agent_permissions_off, switch_agent_permissions_on, switch_mcp},
    install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_variables_window::register_variables_windows;
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// How long a test waits for the fake debugger, which answers on a thread of its own. It only guards against a test hanging.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The state of the window Locals.
pub(crate) const LOCALS: &str = "debug.locals";

/// The state of the window Autos.
pub(crate) const AUTOS: &str = "debug.autos";

/// The connection of [`AGENT`].
pub(crate) const CONNECTION: AgentConnectionId = AgentConnectionId::new(7);

/// The agent of the tests about what agents may do.
pub(crate) const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// The shell with the windows.
pub(crate) struct VariablesShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The debugger of every session.
    pub(crate) fake_adapter: FakeDebugAdapter,
    /// The solution, which is not open.
    solution: Entity<SolutionService>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The documents, of which there are none.
    pub(crate) documents: Entity<DocumentWell>,
}

impl VariablesShell {
    /// Sets up the shell with the windows registered and not shown, without a session.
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
            register_variables_windows(app, &documents, &docking).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents, docking))
        })?;
        Ok(Self { context, fake_adapter: FakeDebugAdapter::answering(), solution, docking, documents })
    }

    /// Sets up the shell with a session whose program is paused in the method `Add` with `variables`.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up or did not happen.
    pub(crate) fn paused_with(variables: Vec<Value>) -> Result<(Self, FakeDebuggedProgram), String> {
        let shell = Self::new()?;
        shell.fake_adapter.set_frames(vec![frame(1, "Add"), frame(2, "Main")]);
        shell.fake_adapter.set_variables(1, variables);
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

    /// Lets `program` pause and waits until all variables that are asked for have come.
    ///
    /// # Errors
    ///
    /// Returns that they do not come.
    pub(crate) fn pause(&self, program: &FakeDebuggedProgram) -> Result<(), String> {
        let count = |shell: &Self| shell.state("debug.session").get("pauseCount").and_then(Value::as_u64).unwrap_or_default();
        let before = count(self);
        program.pause("breakpoint");
        if self.wait_until(|waiting| count(waiting) > before) && self.wait_until(Self::is_settled) { Ok(()) } else { Err("no variables come".to_owned()) }
    }

    /// Makes the call at `index` of the paused thread, counted from zero for the newest, the current one, and lets everything that follows come to its end.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be chosen.
    pub(crate) fn choose_frame(&self, index: usize) -> Result<(), DebugServiceError> {
        let chosen = self.context.update(|app| DebugService::global(app).update(app, |service, context| service.choose_frame(index, context)));
        self.context.run_until_parked();
        chosen
    }

    /// Returns whether no row of Locals is dimmed and none says that something is fetched, so that everything is answered.
    pub(crate) fn is_settled(&self) -> bool {
        let is_open = |row: &Value| row.get("isDimmed") == Some(&json!(true)) || text_in(row, "name") == "Loading...";
        !self.state(LOCALS).get("isFetching").is_some_and(|is_fetching| is_fetching == &json!(true)) && !self.rows(LOCALS).iter().any(is_open)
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

    /// Lets the agent [`AGENT`] connect, with MCP on and exactly the permissions called `permitted` switched on by the user. They stay on for what a command
    /// leaves for later, until the test switches them off.
    pub(crate) fn connect_agent(&self, permitted: &[&str]) {
        self.context.update(|app| {
            switch_mcp(app, true);
            AgentConnections::connect(app, CONNECTION);
        });
        self.permit(permitted);
    }

    /// Has exactly the permissions called `permitted`, of those that the variables windows need, switched on by the user.
    pub(crate) fn permit(&self, permitted: &[&str]) {
        self.context.update(|app| {
            switch_agent_permissions_off(app, &[READ_PROGRAM_OUTPUT.name, RUN_PROGRAMS.name, READ_THE_CLIPBOARD.name]);
            switch_agent_permissions_on(app, permitted);
        });
        self.context.run_until_parked();
    }

    /// Runs the command `id` with the arguments `pairs` as [`AGENT`], and lets everything it started come to its end.
    pub(crate) fn run_for_agent(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.run_for_agent_while(id, pairs, |_| {})
    }

    /// Does what [`Self::run_for_agent`] does, with `meanwhile` before anything that the command has left for later goes on.
    pub(crate) fn run_for_agent_while(&self, id: &'static str, pairs: &[(&str, &str)], meanwhile: impl FnOnce(&mut App)) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| {
            let outcome = CommandDispatcher::run_for(app, AGENT, |agent_app| CommandDispatcher::run(CommandId::new(id), &arguments, agent_app));
            meanwhile(app);
            outcome
        });
        self.context.run_until_parked();
        outcome
    }

    /// Returns the state `state` as [`AGENT`] reads it, or null when it is not registered.
    pub(crate) fn state_for_agent(&self, state: &str) -> Value {
        self.context.update(|app| CommandDispatcher::run_for(app, AGENT, |agent_app| StateRegistry::read(agent_app, state))).unwrap_or_default()
    }

    /// Returns every registered state as [`AGENT`] reads it, by its id.
    pub(crate) fn states_for_agent(&self) -> BTreeMap<&'static str, String> {
        let ids: Vec<&'static str> = self.context.read(|app| StateRegistry::states(app).into_iter().map(|(id, _)| id).collect());
        ids.into_iter().map(|id| (id, self.state_for_agent(id).to_string())).collect()
    }

    /// Runs the command `id` with the arguments `pairs` `count` times before anything that it started goes on.
    pub(crate) fn run_together(&self, id: &'static str, pairs: &[(&str, &str)], count: usize) -> Vec<CommandOutcome> {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcomes = self.context.update(|app| (0..count).map(|_| CommandDispatcher::run(CommandId::new(id), &arguments, app)).collect());
        self.context.run_until_parked();
        outcomes
    }

    /// Opens or closes the row of Locals called `name`, and waits until what it fetches is there.
    pub(crate) fn toggle(&self, name: &str) -> CommandOutcome {
        let outcome = self.run("variables.toggle-row", &[("row", &self.id_of(name)), ("window", "locals")]);
        self.wait_until(Self::is_settled);
        outcome
    }

    /// Returns why the command `id` with the arguments `pairs` was refused, or an empty text when it was not.
    pub(crate) fn refusal(&self, id: &'static str, pairs: &[(&str, &str)]) -> String {
        failure(&self.run(id, pairs))
    }

    /// Returns the state `state`, or null when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the part of the long state `state` with `count` rows from `start` on.
    pub(crate) fn part(&self, state: &str, start: usize, count: usize) -> Value {
        self.context.read(|app| StateRegistry::read_part(app, state, StatePart::new(Some(start), Some(count)))).unwrap_or_default()
    }

    /// Returns the rows of `state`, top down, as many as one part has.
    pub(crate) fn rows(&self, state: &str) -> Vec<Value> {
        self.state(state).get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the names in the rows of `state`.
    pub(crate) fn names(&self, state: &str) -> Vec<String> {
        self.rows(state).iter().map(|row| text_in(row, "name")).collect()
    }

    /// Returns the names in the rows of Locals for which `field` is true.
    pub(crate) fn names_with(&self, field: &str) -> Vec<String> {
        self.rows(LOCALS).iter().filter(|row| row.get(field) == Some(&json!(true))).map(|row| text_in(row, "name")).collect()
    }

    /// Returns the value in the first row of Locals called `name`.
    pub(crate) fn value_of(&self, name: &str) -> String {
        self.rows(LOCALS).iter().find(|row| text_in(row, "name") == name).map_or_default(|row| text_in(row, "value"))
    }

    /// Returns what the commands call the first row of Locals called `name`.
    pub(crate) fn id_of(&self, name: &str) -> String {
        self.rows(LOCALS).iter().find(|row| text_in(row, "name") == name).map_or_default(|row| text_in(row, "id"))
    }

    /// Returns the value of the setting `name` as the settings hold it, or null while the user has chosen nothing.
    pub(crate) fn setting(&self, name: &'static str) -> Value {
        self.context.read(|app| SettingsRegistry::get(app, &Setting { name, default: Value::Null, description: "" }))
    }

    /// Opens the solution `files` without waiting for anything.
    pub(crate) fn begin_opening(&self, files: &SolutionOnDisk) {
        let load = files.load();
        self.context.update(|app| self.solution.update(app, |solution, context| solution.open_load(load, context)));
    }

    /// Opens the solution `files` and lets it load.
    pub(crate) fn open_solution(&self, files: &SolutionOnDisk) {
        self.begin_opening(files);
        self.context.run_until_parked();
    }

    /// Closes the open solution and lets everything that follows come to its end.
    pub(crate) fn close_solution(&self) {
        self.context.update(|app| self.solution.update(app, SolutionService::close));
        self.context.run_until_parked();
    }

    /// Returns the text on the clipboard.
    pub(crate) fn clipboard(&self) -> String {
        self.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
    }

    /// Opens the main window, with every command's shortcut bound, shows Locals in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(2_000.0), px(1_600.0)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run("view.locals", &[]);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }
}

/// Returns why the command with `outcome` was refused, or an empty text when it was not.
pub(crate) fn failure(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Failed { message } => message.clone(),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => String::new(),
    }
}

/// Returns the frame `id` of the method `name` as the protocol writes it.
pub(crate) fn frame(id: u32, name: &str) -> Value {
    json!({"id": id, "name": name, "line": 5, "column": 1, "source": {"name": "Cart.cs", "path": "Cart.cs"}})
}

/// Returns a variable without members, as the protocol writes it.
pub(crate) fn plain(name: &str, value: &str, type_name: &str) -> Value {
    json!({"name": name, "value": value, "type": type_name, "evaluateName": name, "variablesReference": 0})
}

/// Returns a variable whose `count` members are the set with the number `set`, as the protocol writes it.
pub(crate) fn with_members(name: &str, type_name: &str, set: u32, count: usize) -> Value {
    json!({"name": name, "value": format!("{{{type_name}}}"), "type": type_name, "evaluateName": name, "variablesReference": set, "namedVariables": count})
}

/// Returns the first and the count of each request of `program` for variables of the set with the number `set`.
pub(crate) fn parts_asked(program: &FakeDebuggedProgram, set: u32) -> Vec<(u32, u32)> {
    let part = |request| {
        if let AdapterRequest::Variables { set: asked_for, first, count } = request { (asked_for.get() == set).then_some((first, count)) } else { None }
    };
    program.requests().into_iter().filter_map(part).collect()
}

/// Returns the text in the field `field` of `value`, or the empty text.
pub(crate) fn text_in(value: &Value, field: &str) -> String {
    value.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Presses `button` on the middle of the element with the debug selector `selector`.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
pub(crate) fn press_on(window: &mut VisualTestContext, selector: &str, button: MouseButton, click_count: usize) {
    let name: &'static str = Box::leak(selector.to_owned().into_boxed_str());
    let position = window.debug_bounds(name).unwrap_or_else(|| panic!("{selector} is not drawn")).center();
    window.simulate_event(MouseDownEvent { button, position, modifiers: Modifiers::none(), click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers: Modifiers::none(), click_count });
    window.run_until_parked();
}
