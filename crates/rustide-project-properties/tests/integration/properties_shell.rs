//! [`PropertiesShell`]: the shell with the pages of project properties in it, for the tests of specs/projects/project-properties.md.

use std::{
    collections::BTreeSet,
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::{AgentPermission, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_project_properties::register_project_properties;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentWell, SolutionService, StateRegistry, StatusMessage,
    fixtures::{expect_other_threads, switch_mcp},
    register_shell_commands, register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::Value;

/// How long a test waits for something that has to happen: longer than the slowest computer needs.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// The project file of River.Gate as a new console program has it, with Windows line ends.
pub(crate) const GATE: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\r\n\r\n  <PropertyGroup>\r\n    <OutputType>Exe</OutputType>\r\n    <TargetFramework>net9.0</TargetFramework>\r\n    <Nullable>enable</Nullable>\r\n  </PropertyGroup>\r\n\r\n</Project>\r\n";

/// The shell with the feature and a solution with the projects River.Gate and River.Core. No language host runs, so a page shows what the files say.
pub(crate) struct PropertiesShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The solution on the disk.
    pub(crate) files: SolutionOnDisk,
    /// The documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
}

impl PropertiesShell {
    /// Sets up the shell and opens the solution, whose project River.Gate has the file `gate`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(gate: &str) -> Result<Self, String> {
        Self::with_files(SolutionOnDisk::new(), gate)
    }

    /// Sets up the shell as [`Self::new`] does, with the container project River.Stack in the solution too, whose path is returned.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_container_project(gate: &str) -> Result<(Self, PathBuf), String> {
        let mut files = SolutionOnDisk::new();
        files.add_container_project("River.Stack", &[]);
        let project = files.solution_folder().join("River.Stack").join("River.Stack.dcproj");
        Ok((Self::with_files(files, gate)?, project))
    }

    /// Sets up the shell and opens the solution in `files`, to which the two projects are added.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    fn with_files(mut files: SolutionOnDisk, gate: &str) -> Result<Self, String> {
        files.add_project("River.Gate", &[]);
        files.add_project("River.Core", &[]);
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (documents, solution) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_project_properties(app, &solution, &documents).map_err(|error| error.to_string())?;
            // Nothing that an agent began goes on while MCP is off (MCPOPTIONS-043).
            switch_mcp(app, true);
            Ok::<_, String>((documents, solution))
        })?;
        let shell = Self { context, files, documents, solution };
        fs::write(shell.project("River.Gate"), gate).map_err(|error| error.to_string())?;
        let load = shell.files.load();
        shell.context.update(|app| shell.solution.update(app, |service, service_context| service.open_load(load, service_context)));
        shell.wait_until(|waiting| waiting.context.read(|app| waiting.solution.read(app).tree().is_some()));
        Ok(shell)
    }

    /// Sets up the shell as [`Self::new`] does, opens the page of River.Gate and waits until it shows its rows.
    ///
    /// # Errors
    ///
    /// Returns what did not work.
    pub(crate) fn with_page(gate: &str) -> Result<Self, String> {
        let shell = Self::new(gate)?;
        let outcome = shell.run("project-properties.open", &[("project", "River.Gate")]);
        if outcome != CommandOutcome::Completed {
            return Err(format!("the page does not open: {outcome:?}"));
        }
        shell.wait_until(|waiting| !waiting.properties().is_empty());
        Ok(shell)
    }

    /// Returns the path of the file of the project `name`.
    pub(crate) fn project(&self, name: &str) -> PathBuf {
        self.files.solution_folder().join(name).join(format!("{name}.csproj"))
    }

    /// Returns the text of the file of River.Gate.
    pub(crate) fn gate(&self) -> String {
        fs::read_to_string(self.project("River.Gate")).unwrap_or_default()
    }

    /// Runs the command `id` with the arguments `pairs` of names and values.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.run_as(CommandOrigin::User, &[], (id, pairs))
    }

    /// Runs a command, its identifier and its arguments, for `origin`, for whom the user has turned `permissions` on.
    pub(crate) fn run_as(
        &self,
        origin: CommandOrigin,
        permissions: &[&'static AgentPermission],
        (id, pairs): (&'static str, &[(&str, &str)]),
    ) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let names: BTreeSet<&'static str> = permissions.iter().map(|permission| permission.name).collect();
        let outcome = self.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, origin, names, |origin_app| CommandDispatcher::run(CommandId::new(id), &arguments, origin_app))
        });
        self.context.run_until_parked();
        outcome
    }

    /// Runs a command that changes the project file, and waits until that has ended.
    pub(crate) fn change(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.run(id, pairs);
        self.wait_until_written();
        outcome
    }

    /// Waits until no change is being written.
    pub(crate) fn wait_until_written(&self) {
        self.wait_until(|waiting| waiting.page("/isBusy") != true);
    }

    /// Returns what stands at `pointer` in the state of the page in front last, or null.
    pub(crate) fn page(&self, pointer: &str) -> Value {
        let state = self.context.read(|app| StateRegistry::read(app, "project-properties.pages")).unwrap_or_default();
        let last = state.get("pages").and_then(Value::as_array).and_then(|pages| pages.last().cloned()).unwrap_or_default();
        last.pointer(pointer).cloned().unwrap_or_default()
    }

    /// Returns the identifiers of the properties that the page shows.
    pub(crate) fn properties(&self) -> Vec<String> {
        let shown = self.page("/properties").as_array().cloned().unwrap_or_default();
        shown.iter().filter_map(|property| property.get("property").and_then(Value::as_str).map(str::to_owned)).collect()
    }

    /// Returns what stands at `pointer` in the property `id`, or null.
    pub(crate) fn property(&self, id: &str, pointer: &str) -> Value {
        let shown = self.page("/properties").as_array().cloned().unwrap_or_default();
        shown.iter().find(|property| property.get("property") == Some(&id.into())).and_then(|property| property.pointer(pointer)).cloned().unwrap_or_default()
    }

    /// Returns the text in the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns the titles of the open documents, in tab order.
    pub(crate) fn titles(&self) -> Vec<String> {
        self.context.read(|app| self.documents.read(app).documents().iter().map(|entry| entry.title(app).to_string()).collect())
    }

    /// Lets the application work until `is_met` holds, which depends on other threads.
    ///
    /// # Panics
    ///
    /// Panics when that takes too long, which makes the test fail.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT_LIMIT;
        self.context.run_until_parked();
        while !is_met(self) {
            assert!(Instant::now() < deadline, "it did not happen: {}", self.page(""));
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(250));
            self.context.run_until_parked();
        }
    }
}
