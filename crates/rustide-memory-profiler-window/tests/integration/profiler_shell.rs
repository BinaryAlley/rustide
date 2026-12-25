//! [`ProfilerShell`]: the shell with the Memory Profiler in it, for the tests of specs/debugger/memory-profiler.md.

use std::path::PathBuf;

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_memory_profiler_window::register_memory_profiler;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentWell, SolutionService, StateRegistry, StatusMessage, fixtures::expect_other_threads, register_shell_commands,
    register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, fixtures::FakeMemoryProfiler};
use serde_json::Value;

/// The shell with the feature, on a computer whose programs the test makes up.
pub(crate) struct ProfilerShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The computer.
    pub(crate) computer: FakeMemoryProfiler,
    /// The documents.
    pub(crate) documents: Entity<DocumentWell>,
}

impl ProfilerShell {
    /// Sets up the shell on `computer`, with no document open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(computer: FakeMemoryProfiler) -> Result<Self, String> {
        let context = TestAppContext::single();
        expect_other_threads(&context);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let profiler = computer.start();
        let documents = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_memory_profiler(app, &documents, move || profiler).map_err(|error| error.to_string())?;
            Ok::<_, String>(documents)
        })?;
        Ok(Self { context, computer, documents })
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, and lets everything it started on this thread come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Returns what stands at `pointer` in the state of the Memory Profiler, or null.
    pub(crate) fn state(&self, pointer: &str) -> Value {
        let state = self.context.read(|app| StateRegistry::read(app, "debug.memory-profiler")).unwrap_or_default();
        state.pointer(pointer).cloned().unwrap_or_default()
    }

    /// Returns the titles of the open documents, in tab order.
    pub(crate) fn titles(&self) -> Vec<String> {
        self.context.read(|app| self.documents.read(app).documents().iter().map(|entry| entry.title(app).to_string()).collect())
    }
}
