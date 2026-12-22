//! [`ContainersShell`]: the shell with the Containers window in it and a fake program in place of the container engine's client, for the tests of
//! specs/containers/containers-window.md.

use std::{
    collections::BTreeSet,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{AppContext as _, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_containers_window::{EngineLimits, fixtures::FakeEngineProgram, register_containers_window, use_container_engine_clients};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentWell, SolutionService, StatePart, StateRegistry, StatusMessage, register_docking_commands,
    register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::Value;

/// The state of the left pane (CONTAINERS-121).
pub(crate) const WINDOW_STATE: &str = "containers.window";

/// The state of the selected detail tab (CONTAINERS-121).
pub(crate) const DETAILS_STATE: &str = "containers.details";

/// How long to wait for something the fake client should lead to. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The shell with the Containers window and a fake client of a container engine. No solution is open and no real client is ever run.
pub(crate) struct ContainersShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The program that stands in for the engine's client.
    pub(crate) engine: FakeEngineProgram,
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
        let client = engine.client();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_containers_window(app, &docking).map_err(|error| error.to_string())?;
            use_container_engine_clients(app, vec![client], limits);
            Ok::<_, String>(())
        })?;
        Ok(Self { context, engine })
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

    /// Returns the text of the status bar.
    pub(crate) fn status_bar(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }
}

/// Returns the identifier of the command named `name`, which lives as long as the test program.
fn command_id(name: &str) -> CommandId {
    CommandId::new(Box::leak(name.to_owned().into_boxed_str()))
}

/// Returns `pairs` of names and values as the arguments of a command.
fn command_arguments(pairs: &[(&str, &str)]) -> CommandArguments {
    pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value))
}
