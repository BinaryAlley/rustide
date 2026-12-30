//! [`RealHostShell`]: a workbench with a solution of one project and the real language host, in which a person works and an agent uses MCP.

use std::{
    error::Error,
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::TestAppContext;
use rustide::Workbench;
use rustide_automation::{ChannelAutomationClient, start_automation};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{
    CommandDispatcher, LanguageKnowledge,
    fixtures::{expect_other_threads, with_mcp_on},
};
use serde_json::Value;
use tempfile::TempDir;

use crate::{
    new_projects_over_mcp::real_host,
    workbench_over_mcp::{git_that_reads_nothing, mcp_session, open_solution_as_a_person, tool_call, tool_result},
};

/// How long the host may take. It is started for the test, on a computer that may be busy.
const WAIT_LIMIT: Duration = Duration::from_secs(150);

/// How long a test waits before it looks again.
const LOOK_INTERVAL: Duration = Duration::from_millis(20);

/// The project file of Shop.
const PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <TargetFramework>net11.0</TargetFramework>\n    <Nullable>enable</Nullable>\n  </PropertyGroup>\n</Project>\n";

/// The workbench with the solution Shop, whose project Shop has the file `Shelf.cs`.
pub(crate) struct RealHostShell {
    /// The application.
    context: TestAppContext,
    /// The agent's connection.
    client: ChannelAutomationClient,
    /// What is in the application, which lives as long as this does.
    _workbench: Workbench,
    /// The folder with the solution.
    folder: TempDir,
}

impl RealHostShell {
    /// Opens the solution, whose file `Shelf.cs` has the text `shelf`, and waits until the language services know it. No package source is asked.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up, also that the host was not built.
    pub(crate) fn new(shelf: &str) -> Result<Self, Box<dyn Error>> {
        let folder = tempfile::tempdir()?;
        for (name, text) in [
            ("nuget.config", "<configuration><packageSources><clear /></packageSources></configuration>"),
            ("Shop.slnx", "<Solution><Project Path=\"Shop.csproj\" /></Solution>"),
            ("Shop.csproj", PROJECT),
            ("Shelf.cs", shelf),
        ] {
            fs::write(folder.path().join(name), text)?;
        }
        Self::with_solution_in(folder)
    }

    /// Opens the solution `Shop.slnx` that is in `folder`, and waits until the language services know it.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up, also that the host was not built.
    pub(crate) fn with_solution_in(folder: TempDir) -> Result<Self, Box<dyn Error>> {
        let host = real_host()?;
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let workbench = context.update(|app| Workbench::create_with_git(app, host, git_that_reads_nothing()))?;
        open_solution_as_a_person(&context, &workbench, &folder.path().join("Shop.slnx")).map_err(|outcome| format!("{outcome:?}"))?;
        let (client, answering) = context.update(with_mcp_on(start_automation));
        answering.detach();
        let opened = Self { context, client, _workbench: workbench, folder };
        opened.wait_until("the language services have the solution", || !opened.context.read(LanguageKnowledge::lacks_solution));
        Ok(opened)
    }

    /// Returns the path of the file `name` of the solution.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Calls the tool `name` with `arguments` as an agent, and returns its result and whether it is an error.
    pub(crate) fn agent_call(&self, name: &str, arguments: &Value) -> (Value, bool) {
        let responses = mcp_session(&self.context, &self.client, Vec::new(), &[tool_call(1, name, arguments)]);
        self.context.run_until_parked();
        tool_result(responses.first())
    }

    /// Runs the command `id` with the arguments `pairs`, as a person does.
    pub(crate) fn person_runs(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Lets everything go on until `is_met` holds.
    ///
    /// # Panics
    ///
    /// Panics when that takes too long, which makes the test fail.
    pub(crate) fn wait_until(&self, what: &str, is_met: impl Fn() -> bool) {
        self.context.executor().allow_parking();
        let deadline = Instant::now() + WAIT_LIMIT;
        loop {
            self.context.run_until_parked();
            if is_met() {
                return;
            }
            assert!(Instant::now() < deadline, "not in time: {what}");
            let before = Instant::now();
            thread::park_timeout(LOOK_INTERVAL);
            self.context.executor().advance_clock(before.elapsed());
        }
    }
}
