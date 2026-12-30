//! [`PackagesShell`]: the shell with the NuGet windows in it, for the tests of specs/packages/nuget-window.md.

use std::{
    cell::RefCell,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{App, AppContext as _, Entity, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_host_protocol::MessageToHost;
use rustide_packages_window::{PackagesOptions, register_packages_window};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentWell, SolutionService, StateRegistry, StatusMessage,
    fixtures::{expect_other_threads, switch_agent_permissions_on, switch_mcp},
    register_shell_commands, register_shell_states,
};
use rustide_workspace::{
    HostLaunchOptions, SolutionLoad,
    fixtures::{FakeHostProcess, FakeLanguageHost, SampleSolutionLoad},
};
use serde_json::Value;

use crate::shop_host::ShopHost;

/// How long a test waits for something that has to happen: longer than the slowest computer needs.
pub(crate) const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// How much time passes for the application each time a test looks: as much as for the test, so that no limit of the application is reached by waiting.
const STEP: Duration = Duration::from_millis(5);

/// The name by which the permission is switched on.
pub(crate) const ASK_PACKAGE_SOURCES: &str = "Ask Package Sources";

/// The project whose window most tests open.
pub(crate) const APP: &str = "Sample.App/Sample.App.csproj";
/// Another project of the solution.
pub(crate) const LIBRARY: &str = "Sample.Library/Sample.Library.csproj";

/// The shell with the feature, the sample solution and a host that the test plays.
pub(crate) struct PackagesShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// Where the hosts for packages are started.
    pub(crate) starter: FakeLanguageHost,
    /// The host that runs, once the test has met it.
    pub(crate) process: RefCell<Option<FakeHostProcess>>,
    /// What it answers.
    pub(crate) answers: ShopHost,
    /// The solution.
    pub(crate) sample: SampleSolutionLoad,
    /// The service with it.
    pub(crate) solution: Entity<SolutionService>,
    /// The documents.
    pub(crate) documents: Entity<DocumentWell>,
}

impl PackagesShell {
    /// Sets up the shell with the sample solution, whose projects were restored, and with a host that answers as `answers` say. No window is open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(answers: ShopHost) -> Result<Self, String> {
        let sample = SampleSolutionLoad::new();
        let shell = Self::with_load(answers, sample.load(), || {
            sample.read_solution();
            for name in SampleSolutionLoad::PROJECTS {
                sample.evaluate_restored_project(name, "C:/notes");
            }
            sample.finish();
        })?;
        Ok(Self { sample, ..shell })
    }

    /// Sets up the shell with the solution of `load`, which `tell` reports, and with a host that answers as `answers` say. No window is open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_load(answers: ShopHost, load: SolutionLoad, tell: impl FnOnce()) -> Result<Self, String> {
        let starter = FakeLanguageHost::default();
        let (context, solution, documents) = plain_shell(&PackagesOptions::with_connection(starter.connector()))?;
        context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
        tell();
        context.run_until_parked();
        Ok(Self { context, starter, process: RefCell::new(None), answers, sample: SampleSolutionLoad::new(), solution, documents })
    }

    /// Sets up the shell as [`Self::new`] does, with the window of Sample.App open and everything loaded.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_window(answers: ShopHost) -> Result<Self, String> {
        let shell = Self::new(answers)?;
        shell.run("packages.manage", &[("project", APP)]);
        if shell.titles().is_empty() {
            return Err("no window has opened".to_owned());
        }
        shell.settle();
        Ok(shell)
    }

    /// Runs the command `id` for a person, with the arguments `pairs` of names and values.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.run_for(CommandOrigin::User, id, pairs)
    }

    /// Runs the command `id` on behalf of `origin`.
    pub(crate) fn run_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome =
            self.context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app)));
        self.context.run_until_parked();
        outcome
    }

    /// Switches MCP on for the agents of the test, with the permissions `names`.
    pub(crate) fn allow_agents(&self, names: &[&str]) {
        self.context.update(|app| {
            switch_mcp(app, true);
            switch_agent_permissions_on(app, names);
        });
        self.context.run_until_parked();
    }

    /// Returns what stands at `pointer` in the state of the window in front, or null.
    pub(crate) fn state(&self, pointer: &str) -> Value {
        self.state_for(CommandOrigin::User, "packages.window").pointer(pointer).cloned().unwrap_or_default()
    }

    /// Returns the state `id` as `origin` reads it, a long one with the first part of its list.
    pub(crate) fn state_for(&self, origin: CommandOrigin, id: &str) -> Value {
        let read = |app: &mut App| StateRegistry::read(app, id);
        self.context.update(|app| CommandDispatcher::run_for(app, origin, read)).unwrap_or_default()
    }

    /// Returns what the rows in front have in `field`, without the headings of groups.
    pub(crate) fn column(&self, field: &str) -> Vec<Value> {
        let state = self.state_for(CommandOrigin::User, "packages.rows");
        let rows = state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let packages = rows.iter().filter(|row| row.get("kind") == Some(&Value::from("package")));
        packages.map(|row| row.get(field).cloned().unwrap_or_default()).collect()
    }

    /// Returns the titles of the open documents, in tab order.
    pub(crate) fn titles(&self) -> Vec<String> {
        self.context.read(|app| self.documents.read(app).documents().iter().map(|entry| entry.title(app).to_string()).collect())
    }

    /// Lets the application and the host work once.
    pub(crate) fn work(&self) {
        self.context.run_until_parked();
        let mut process = self.process.borrow_mut();
        if process.is_none() {
            *process = self.starter.try_next_start();
            if let Some(started) = process.as_mut()
                && started.send_ready().is_err()
            {
                *process = None;
            }
        }
        while let Some(message) = process.as_mut().and_then(FakeHostProcess::try_receive) {
            if let Some(answer) = self.answers.answer(&message)
                && let Some(running) = process.as_mut()
                && running.send(&answer).is_err()
            {
                // The client has ended it meanwhile.
                break;
            }
        }
        drop(process);
        thread::park_timeout(STEP);
        self.context.executor().advance_clock(STEP);
        self.context.run_until_parked();
    }

    /// Lets the application and the host work until `is_met` holds.
    ///
    /// # Panics
    ///
    /// Panics when that takes too long, which makes the test fail.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT_LIMIT;
        while !is_met(self) {
            assert!(Instant::now() < deadline, "it did not happen: {}", self.state(""));
            self.work();
        }
    }

    /// Waits until nothing is loaded any more. Without a document nothing is.
    pub(crate) fn settle(&self) {
        self.wait_until(|shell| {
            let is_loading = |pointer| shell.state(pointer) == true;
            let is_shown = shell.titles().is_empty() || shell.state("/document").is_string();
            is_shown && !is_loading("/isLoading") && !is_loading("/isLoadingUpdates") && !is_loading("/selected/isLoading")
        });
    }

    /// Returns those of the messages that the running host has got for which `pick` returns something.
    pub(crate) fn asked<Picked>(&self, pick: impl Fn(&MessageToHost) -> Option<Picked>) -> Vec<Picked> {
        self.process.borrow().as_ref().map_or_default(|process| process.received().iter().filter_map(pick).collect())
    }

    /// Returns the sources and the texts of the searches that the running host was asked for.
    pub(crate) fn searches(&self) -> Vec<(String, String)> {
        self.asked(
            |message| {
                if let MessageToHost::SearchPackagesRequest(request) = message { Some((request.source_name.clone(), request.text.clone())) } else { None }
            },
        )
    }

    /// Returns how many requests that name a source the running host has got.
    pub(crate) fn asked_source_count(&self) -> usize {
        let names_source = |message: &MessageToHost| {
            matches!(message, MessageToHost::SearchPackagesRequest(_) | MessageToHost::CheckPackagesRequest(_) | MessageToHost::ListPackageVersionsRequest(_))
                || matches!(message, MessageToHost::DescribePackageRequest(request) if request.source_name.is_some())
                || matches!(message, MessageToHost::ReadPackageTextRequest(request) if request.source_name.is_some())
                || matches!(message, MessageToHost::ReadPackageIconRequest(request) if request.source_name.is_some())
        };
        self.asked(|message| names_source(message).then_some(())).len()
    }
}

/// Returns an application with the shell and the NuGet windows, which ask the hosts of `options`, and without a solution.
///
/// # Errors
///
/// Returns why it could not be set up.
pub(crate) fn plain_shell(options: &PackagesOptions) -> Result<(TestAppContext, Entity<SolutionService>, Entity<DocumentWell>), String> {
    let context = TestAppContext::single();
    expect_other_threads(&context);
    let language_host = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
    let (solution, documents) = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let solution = app.new(|_| SolutionService::new(language_host));
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
        register_shell_states(app, &solution).map_err(str::to_owned)?;
        register_packages_window(app, &solution, &documents, options).map_err(|error| error.to_string())?;
        Ok::<_, String>((solution, documents))
    })?;
    Ok((context, solution, documents))
}

/// Returns the reason why a command has failed.
///
/// # Panics
///
/// Panics when it has not failed, which makes the test fail.
#[expect(clippy::panic, reason = "a command that did not fail must fail the test")]
pub(crate) fn failure_of(outcome: CommandOutcome) -> String {
    let CommandOutcome::Failed { message } = outcome else { panic!("the command did not fail: {outcome:?}") };
    message
}
