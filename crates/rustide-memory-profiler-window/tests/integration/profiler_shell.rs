//! [`ProfilerShell`]: the shell with the Memory Profiler in it, for the tests of specs/debugger/memory-profiler.md.

use std::{
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

use gpui::{AppContext as _, Entity, TestAppContext};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor_view::{register_language, register_text_editor};
use rustide_memory_profiler_window::register_memory_profiler;
use rustide_process_diagnostics::{
    ObjectAddress, RuntimeTypeId, ToldObject,
    fixtures::{FakeHeapRuntime, FakeHeapStep},
};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DebugService, DebuggedProgramEvent, DocumentWell, SolutionService, StatePart, StateRegistry, StatusMessage,
    fixtures::expect_other_threads, register_shell_commands, register_shell_states,
};
use rustide_workspace::{
    HostLaunchOptions,
    fixtures::{FakeMemoryProfiler, SolutionOnDisk},
};
use serde_json::Value;

use crate::shop_language::shop_language;

/// How long a test waits for something that has to happen: longer than the slowest computer needs.
const WAIT_LIMIT: Duration = Duration::from_secs(120);

/// Returns the shell with a session of a program with the process number 30 whose runtime tells `steps`.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a test cannot go on without its shell")]
pub(crate) fn profiling(steps: &[FakeHeapStep]) -> ProfilerShell {
    let computer = FakeMemoryProfiler::new();
    computer.add_program(30, "Shop", FakeHeapRuntime::telling(steps));
    let shell = ProfilerShell::new(computer).expect("the shell starts");
    shell.open_with_programs(1);
    shell.run("memory-profiler.attach", &[("process", "30")]);
    shell
}

/// Returns a computer with the programs Shop and Bank.
pub(crate) fn two_programs() -> FakeMemoryProfiler {
    let computer = FakeMemoryProfiler::new();
    computer.add_program(30, "Shop", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    computer.add_program(31, "Bank", FakeHeapRuntime::telling(&FakeHeapStep::small_heap()));
    computer
}

/// Returns the small heap with one more array of 1,000 bytes, which nothing holds.
pub(crate) fn grown_heap() -> Vec<FakeHeapStep> {
    let added = ToldObject { address: ObjectAddress::new(0x50_000), size: 1_000, type_id: RuntimeTypeId::new(0x12), reference_count: 0 };
    FakeHeapStep::small_heap_with(&[FakeHeapStep::Objects(2, vec![added])], FakeHeapStep::is_collection_end)
}

/// The shell with the feature, on a computer whose programs the test makes up.
pub(crate) struct ProfilerShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The computer.
    pub(crate) computer: FakeMemoryProfiler,
    /// The documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// The solution, of which none is open at first.
    pub(crate) solution: Entity<SolutionService>,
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
        let (documents, solution) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            register_language(app, shop_language());
            register_memory_profiler(app, &solution, &documents, move || profiler).map_err(|error| error.to_string())?;
            Ok::<_, String>((documents, solution))
        })?;
        Ok(Self { context, computer, documents, solution })
    }

    /// Opens the solution `files` and waits until it has loaded.
    pub(crate) fn open_solution(&self, files: &SolutionOnDisk) {
        let load = files.load();
        self.context.update(|app| self.solution.update(app, |service, context| service.open_load(load, context)));
        self.wait_until(|shell| shell.context.read(|app| shell.solution.read(app).tree().is_some_and(|tree| tree.files_below(tree.root()).count() > 0)));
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

    /// Returns `count` rows of the present table from the one at `start` on, with how many there are.
    pub(crate) fn rows(&self, start: usize, count: usize) -> Value {
        let part = StatePart::new(Some(start), Some(count));
        self.context.read(|app| StateRegistry::read_part(app, "memory-profiler.rows", part)).unwrap_or_default()
    }

    /// Returns what the first rows of the present table have in the field `field`, up to a hundred.
    pub(crate) fn column(&self, field: &str) -> Vec<Value> {
        let rows = self.rows(0, 100);
        let listed = rows.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        listed.iter().map(|row| row.get(field).cloned().unwrap_or_default()).collect()
    }

    /// Lets the application work until `is_met` holds, which depends on other threads.
    ///
    /// # Panics
    ///
    /// Panics when that takes too long, which makes the test fail.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) {
        let deadline = Instant::now() + WAIT_LIMIT;
        while !is_met(self) {
            assert!(Instant::now() < deadline, "it did not happen: {} {}", self.state(""), self.rows(0, 10));
            thread::park_timeout(Duration::from_millis(5));
            self.context.executor().advance_clock(Duration::from_millis(250));
            self.context.run_until_parked();
        }
    }

    /// Opens the document and waits until its list has a program in each of `count` rows.
    pub(crate) fn open_with_programs(&self, count: u64) {
        self.run("debug.memory-profiler", &[]);
        self.wait_until(|shell| shell.rows(0, 1).get("rowCount") == Some(&count.into()));
    }

    /// Waits until nothing is being worked on in the document in front any more: neither a snapshot, nor a comparison, nor what is in view.
    pub(crate) fn settle(&self) {
        self.wait_until(|shell| {
            let snapshots = shell.state("/snapshots").as_array().cloned().unwrap_or_default();
            let is_working = snapshots.iter().any(|snapshot| snapshot.get("state") == Some(&"working".into()));
            let is_quiet =
                ["/table/isArranging", "/isOpening", "/overview/isWorking", "/examples/isWorking"].iter().all(|pointer| shell.state(pointer) != true);
            !is_working && is_quiet && shell.state("/comparison/state") != "working"
        });
    }

    /// Returns the number by which the commands know the snapshot at `place` of the list.
    pub(crate) fn snapshot_id(&self, place: usize) -> String {
        self.state(&format!("/snapshots/{place}/snapshot")).to_string()
    }

    /// Opens the snapshot at `place` of the list and shows its types.
    pub(crate) fn open_snapshot(&self, place: usize) {
        self.run("memory-profiler.open-snapshot", &[("snapshot", &self.snapshot_id(place))]);
        self.run("memory-profiler.show-types", &[]);
        self.wait_until(|shell| shell.state("/table/isArranging") == false);
    }

    /// Gives `answer` to the question that a command has asked with `outcome`.
    ///
    /// # Panics
    ///
    /// Panics when it has asked none, which makes the test fail.
    #[expect(clippy::panic, reason = "a question that is not asked must fail the test")]
    pub(crate) fn answer(&self, outcome: &CommandOutcome, answer: &str) {
        let CommandOutcome::Asked { question } = outcome else { panic!("nothing was asked: {outcome:?}") };
        self.run("window.answer-question", &[("question", &question.to_string()), ("answer", answer)]);
    }

    /// Tells what happens to a program that is debugged, as the debugger does.
    pub(crate) fn debugger_tells(&self, events: impl IntoIterator<Item = DebuggedProgramEvent>) {
        for event in events {
            self.context.update(|app| DebugService::global(app).update(app, |_, service_context| service_context.emit(event)));
            self.context.run_until_parked();
        }
    }

    /// Returns the titles of the open documents, in tab order.
    pub(crate) fn titles(&self) -> Vec<String> {
        self.context.read(|app| self.documents.read(app).documents().iter().map(|entry| entry.title(app).to_string()).collect())
    }
}
