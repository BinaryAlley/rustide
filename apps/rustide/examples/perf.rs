//! The measurement harness behind `cargo xtask perf`: it measures the editor typing and scrolling budgets (AGENTS.md rule 46), typing while the Task List
//! follows the document (TASKLIST-024), typing above many breakpoints (BREAKPOINT-070), huge answers in the Immediate window (IMMEDIATE-005), the Git
//! state budgets (GITBASE-021), those of the Memory Profiler (MEMPROF-131), finding and showing the differences between two texts (COMPARE-110) and a long text
//! with a note beside each line (GITLINK-044), and typing the new name of a symbol (RENAME-011) in a headless Rustide, and prints what it measured as JSON.
//!
//! Every mode runs the real views and services of Rustide in the test application context (a deterministic, headless platform), in a release build. What is
//! timed in each mode is described in `perf/README.md`.

#[path = "perf/annotations.rs"]
mod annotations;
#[path = "perf/comparison.rs"]
mod comparison;
#[path = "perf/comparison_view.rs"]
mod comparison_view;
#[path = "perf/immediate_window.rs"]
mod immediate_window;
#[path = "perf/memory_profiler.rs"]
mod memory_profiler;
#[path = "perf/rename.rs"]
mod rename;

use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, Write as _},
    path::{MAIN_SEPARATOR_STR, Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context as _, anyhow, bail};
use gpui::{AnyWindowHandle, App, AppContext as _, Entity, Keystroke, ScrollDelta, ScrollEvent, TestAppContext, VisualTestContext, point, px, size};
use rustide_breakpoints::register_breakpoints;
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_csharp::register_csharp;
use rustide_debug_adapter::{LaunchRequest, fixtures::FakeDebugAdapter};
use rustide_editor_view::{LanguageSupport, register_language, register_text_editor};
use rustide_git::{
    ChangeKind, ChangeSection, ChangedFile, CommitFile, CommittedVersion, GitConfiguration, GitMessage, GitProgram, GitService, GitServiceOptions,
    HistoryCommit, RepositoryPath, RepositoryReader, RepositoryReading, RepositorySnapshot, RunningBranchRead, RunningRead, fixtures::FakeRepositoryReader,
    measure_state_takeover, register_git_changes_window, register_git_repository_window,
};
use rustide_language::{LanguageService, fixtures::FakeLanguageService};
use rustide_platform::{FolderChangeReporter, FolderWatch, resident_memory_bytes};
use rustide_task_list_window::register_task_list_window;
use rustide_text::EncodingDetection;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, BreakpointService, CommandDispatcher, DebugProgress, DebugService, DebugStart, DockingService, DocumentWell, MainWindow, Setting,
    SettingsRegistry, SolutionService, StatePart, StateRegistry, StatusMessage, fixtures::expect_other_threads, install_key_bindings,
    register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::{
    Breakpoint, BreakpointBinding, BreakpointGroups, HostLaunchOptions, KeptBreakpoints, SolutionFile, SolutionLoad, SolutionLoadEvent, SourcePosition,
};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::{
    annotations::measure_annotations,
    comparison::measure_comparisons,
    comparison_view::measure_comparison_view,
    immediate_window::measure_huge_answers,
    memory_profiler::{HeapShape, measure_snapshot},
    rename::measure_rename,
};

/// How many positions on the large reference file each typing measurement types at.
const LARGE_TYPING_POSITIONS: usize = 120;

/// How many positions on each typical reference file a typing measurement types at.
const TYPICAL_TYPING_POSITIONS: usize = 8;

/// How many scroll steps the large reference file is scrolled.
const LARGE_SCROLL_STEPS: usize = 120;

/// How many scroll steps each typical reference file is scrolled.
const TYPICAL_SCROLL_STEPS: usize = 20;

/// The least length of the line that is scrolled to the right, in bytes.
const LONG_LINE_LENGTH: usize = 1_000_000;

/// The name of the file with that line, which the harness writes beside the large reference file.
const LONG_LINE_FILE: &str = "long_line.cs";

/// How many scroll steps to the right the long line is scrolled.
const LONG_LINE_SCROLL_STEPS: usize = 120;

/// How many columns one scroll step to the right moves.
const SCROLL_COLUMNS_PER_STEP: f32 = -10.0;

/// How many lines one scroll step moves, as a wheel notch does.
const SCROLL_LINES_PER_STEP: f32 = -10.0;

/// The length of a frame at 60 Hz, in milliseconds. A scroll step whose frame takes longer dropped a frame.
const FRAME_60_HZ_MS: f64 = 1_000.0 / 60.0;

/// How many changed files the synthetic state of the Git state measurement has.
const CHANGED_FILE_COUNT: usize = 100_000;

/// How many milliseconds the virtual clock is advanced per step while waiting for the Git service's pause to end.
const VIRTUAL_CLOCK_STEP: Duration = Duration::from_millis(5);

/// The most steps of [`VIRTUAL_CLOCK_STEP`] the harness waits for a read to start.
const VIRTUAL_CLOCK_STEPS: usize = 4_000;

/// The width of the main window the harness opens.
const WINDOW_WIDTH: f32 = 1_600.0;

/// The height of the main window the harness opens.
const WINDOW_HEIGHT: f32 = 1_000.0;

/// The point inside the text area of the document editor where scroll events are sent.
const EDITOR_POINT: (f32, f32) = (800.0, 500.0);

/// The setting with the tokens of the Task List.
const TASK_TOKENS: Setting<Value> = Setting { name: "task-list.tokens", default: Value::Null, description: "" };

/// The setting that colors brackets by how deep they are nested.
const BRACE_PAIR_COLORIZATION: Setting<bool> = Setting { name: "editor.brace-pair-colorization", default: false, description: "" };

/// The word that the comment above each member of the large reference file begins with.
const MEMBER_TOKEN: &str = "Member";

/// How many open documents have breakpoints.
const BREAKPOINT_DOCUMENTS: usize = 20;

/// How many breakpoints each of them has, one on each statement. Together they are as many as BREAKPOINT-070 asks for.
const BREAKPOINTS_IN_DOCUMENT: u32 = 500;

/// How long the harness waits for the fake debugger.
const DEBUGGER_PATIENCE: Duration = Duration::from_secs(600);

/// How long the harness waits for the installed Git. The first reading of a repository that was just generated takes long on a busy computer.
const GIT_PATIENCE: Duration = Duration::from_secs(600);

/// How long the harness sleeps at a time while Git works.
const GIT_WAIT_STEP: Duration = Duration::from_millis(5);

fn main() -> anyhow::Result<()> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let mode = arguments.first().ok_or_else(|| {
        anyhow!("no harness mode given: editor, editor-host, task-list, breakpoints, immediate-window, git-real, git-state, memory-profiler, comparison, comparison-view, annotations or rename")
    })?;
    let options = Options::parse(arguments.get(1..).unwrap_or_default())?;
    let output = match mode.as_str() {
        "editor" => measure_editor(&options)?,
        "editor-host" => measure_editor_host(&options)?,
        "task-list" => measure_task_list(&options)?,
        "breakpoints" => measure_breakpoints()?,
        "immediate-window" => measure_immediate_window()?,
        "git-real" => measure_git_real(&options)?,
        "git-state" => measure_git_state(&options)?,
        "memory-profiler" => measure_memory_profiler()?,
        "comparison" => measure_comparison()?,
        "comparison-view" => measure_shown_comparison()?,
        "annotations" => measure_shown_annotations()?,
        "rename" => measure_open_rename()?,
        unknown => {
            bail!(
                "unknown harness mode `{unknown}`: editor, editor-host, task-list, breakpoints, immediate-window, git-real, git-state, memory-profiler, comparison, comparison-view, annotations or rename"
            )
        }
    };
    let value = serde_json::json!({ "measurements": &output.measurements, "not_measured": &output.not_measured });
    let text = serde_json::to_string(&value).context("writing the harness result as JSON")?;
    writeln!(io::stdout(), "{text}").context("writing the harness result")?;
    Ok(())
}

/// What one harness run reports: the measured values and the measurements that could not be taken on this platform.
#[derive(Debug, Default)]
struct MeasurementOutput {
    /// The measured values, by measurement key.
    measurements: BTreeMap<String, f64>,
    /// The measurements that could not be taken, by key, with the reason.
    not_measured: BTreeMap<String, String>,
}

impl MeasurementOutput {
    /// Records `value` for the measurement `measurement`.
    fn set(&mut self, measurement: &str, value: f64) {
        self.measurements.insert(measurement.to_owned(), value);
    }
}

/// The paths the harness modes measure on, given as arguments by `cargo xtask perf`.
#[derive(Debug, Clone)]
struct Options {
    /// The large C# reference file.
    large_file: PathBuf,
    /// The folder with the typical C# reference files.
    typical_folder: PathBuf,
    /// The folder of the reference Git repository.
    git_repository: PathBuf,
    /// The repository-relative path, with `/`, of the tracked file that a save changes.
    git_saved_path: String,
    /// The solution inside the reference Git repository.
    solution_file: PathBuf,
}

impl Options {
    /// Reads the options from `arguments`, which are names followed by their values.
    fn parse(arguments: &[String]) -> anyhow::Result<Self> {
        let mut values: BTreeMap<&str, &str> = BTreeMap::new();
        let mut remaining = arguments.iter();
        while let Some(name) = remaining.next() {
            let value = remaining.next().ok_or_else(|| anyhow!("the option `{name}` needs a value"))?;
            if values.insert(name.as_str(), value.as_str()).is_some() {
                bail!("the option `{name}` is given twice");
            }
        }
        let take_path =
            |name: &str| -> anyhow::Result<PathBuf> { values.get(name).map(PathBuf::from).ok_or_else(|| anyhow!("the option `{name}` is missing")) };
        let git_saved_path =
            values.get("--git-saved-path").map(|value| (*value).to_owned()).ok_or_else(|| anyhow!("the option `--git-saved-path` is missing"))?;
        for name in values.keys() {
            if !matches!(*name, "--large-file" | "--typical-folder" | "--git-repository" | "--git-saved-path" | "--solution-file") {
                bail!("unknown option `{name}`");
            }
        }
        Ok(Self {
            large_file: take_path("--large-file")?,
            typical_folder: take_path("--typical-folder")?,
            git_repository: take_path("--git-repository")?,
            git_saved_path,
            solution_file: take_path("--solution-file")?,
        })
    }
}

/// Launch options for a language host that never starts: the measurements do not need .NET.
fn host_options_that_start_nothing() -> HostLaunchOptions {
    HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"))
}

/// Returns whether `path` is a C# file.
fn is_csharp_path(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("cs"))
}

/// The headless Rustide shell with the text editor and its main window, for the typing and scrolling measurements.
struct EditorShell {
    /// The test application.
    context: TestAppContext,
    /// The main window.
    window: VisualTestContext,
    /// The handle of the main window, for dispatching single keystrokes.
    window_handle: AnyWindowHandle,
    /// The solution service the commands need.
    solution: Entity<SolutionService>,
    /// The docking service of the main window.
    docking: Entity<DockingService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
}

impl EditorShell {
    /// Creates the shell with the text editor, C# support and, when given, `language_service` as the language service of C# files. It has the Task List
    /// too if `has_task_list` says so.
    fn new(language_service: Option<Arc<dyn LanguageService>>, has_task_list: bool) -> anyhow::Result<Self> {
        let mut context = TestAppContext::single();
        let (solution, docking, documents) = context.update(|app| -> anyhow::Result<_> {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(host_options_that_start_nothing()));
            let docking = app.new(|_| DockingService::new(0.25));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| anyhow!("registering shell commands: {error}"))?;
            register_text_editor(app).map_err(|error| anyhow!("registering the text editor: {error}"))?;
            register_csharp(app).map_err(|error| anyhow!("registering C# support: {error}"))?;
            register_docking_commands(app, &docking).map_err(|error| anyhow!("registering docking commands: {error}"))?;
            register_shell_states(app, &solution).map_err(|error| anyhow!("registering shell states: {error}"))?;
            if has_task_list {
                register_task_list_window(app, &solution, &documents, &docking).map_err(|error| anyhow!("registering the Task List: {error}"))?;
            }
            if let Some(language_service) = language_service {
                register_language(
                    app,
                    LanguageSupport {
                        can_handle: is_csharp_path,
                        structure_provider: None,
                        line_comment: None,
                        classifier: None,
                        language_service: Some(language_service),
                        indentation_provider: None,
                        bracket_pairs: None,
                        opening_brace_style: None,
                        new_file_contents: None,
                    },
                );
            }
            install_key_bindings(app);
            Ok((solution, docking, documents))
        })?;
        let (solution_for_window, docking_for_window, documents_for_window) = (solution.clone(), docking.clone(), documents.clone());
        let (_, opened) =
            context.add_window_view(move |window, context| MainWindow::new(solution_for_window, docking_for_window, documents_for_window, window, context));
        opened.simulate_resize(size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)));
        let mut window = opened.clone();
        window.update(|activated, _| activated.activate_window());
        window.run_until_parked();
        let window_handle = first_window_handle(&context)?;
        Ok(Self { context, window, window_handle, solution, docking, documents })
    }

    /// Runs the command `id` with `arguments` pairs of names and values, without running background tasks.
    fn run_command(&self, id: &'static str, arguments: &[(&str, &str)]) -> anyhow::Result<()> {
        let command_arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &command_arguments, app));
        if outcome == CommandOutcome::Completed { Ok(()) } else { bail!("the command `{id}` ended with {outcome:?}") }
    }

    /// Opens `path` in the editor, waits until it has loaded and gives it the focus.
    fn open_file(&self, path: &Path) -> anyhow::Result<()> {
        let text = path.to_string_lossy().into_owned();
        self.run_command("file.open-file", &[("path", &text)])?;
        self.context.run_until_parked();
        let active = self.active_document_path()?;
        self.run_command("window.activate-document", &[("path", &active)])?;
        self.context.run_until_parked();
        Ok(())
    }

    /// Lets the structure, the syntax colors and any immediate background work settle after opening a file.
    fn settle(&self) {
        for _ in 0..3 {
            self.context.executor().advance_clock(Duration::from_millis(400));
            self.context.run_until_parked();
        }
    }

    /// Returns the path of the active document, as the state `shell.documents` names it.
    fn active_document_path(&self) -> anyhow::Result<String> {
        self.context
            .read(|app| StateRegistry::read(app, "shell.documents"))
            .and_then(|state| state.get("active").and_then(Value::as_str).map(str::to_owned))
            .ok_or_else(|| anyhow!("no document is active"))
    }

    /// Returns the length in bytes of the active document's text.
    fn active_text_length(&self) -> anyhow::Result<usize> {
        let documents = self.documents.clone();
        self.context
            .read(|app| documents.read(app).active().and_then(|entry| entry.text_snapshot(app)).map(|snapshot| snapshot.length().get()))
            .ok_or_else(|| anyhow!("the active document has no text"))
    }

    /// Returns the 1-based number of the first visible line of the active document.
    fn first_visible_line(&self) -> anyhow::Result<u64> {
        self.context
            .read(|app| StateRegistry::read(app, "shell.documents"))
            .and_then(|documents_state| {
                let active = documents_state.get("active").and_then(Value::as_str)?;
                let documents = documents_state.get("documents")?.as_array()?;
                let document = documents.iter().find(|document| document.get("path").and_then(Value::as_str) == Some(active))?.get("state")?;
                document.get("firstVisibleLine")?.as_u64()
            })
            .ok_or_else(|| anyhow!("the active document shows no first visible line"))
    }
}

/// The headless Rustide shell with the Git service and the Git Changes window.
struct GitShell {
    /// The test application.
    context: TestAppContext,
    /// The main window.
    window: VisualTestContext,
    /// The solution service.
    solution: Entity<SolutionService>,
    /// The docking service of the main window.
    _docking: Entity<DockingService>,
    /// The Git service, kept alive for the window.
    _git: Entity<GitService>,
    /// The reader whose reads the harness answers, for the synthetic measurements.
    reader: Option<FakeRepositoryReader>,
    /// Keeps the folder change reporter alive, so that the service's folder watch channel stays open.
    _changes: FolderChangeReporter,
}

impl GitShell {
    /// Creates the shell with `git_options` and its main window, and shows the Git Changes window.
    fn new(git_options: GitServiceOptions, reader: Option<FakeRepositoryReader>, changes: FolderChangeReporter) -> anyhow::Result<Self> {
        let mut context = TestAppContext::single();
        let (solution, docking, documents, git) = context.update(|app| -> anyhow::Result<_> {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(host_options_that_start_nothing()));
            let docking = app.new(|_| DockingService::new(0.25));
            let documents = app.new(|_| DocumentWell::new());
            register_shell_commands(app, &solution, &documents).map_err(|error| anyhow!("registering shell commands: {error}"))?;
            register_text_editor(app).map_err(|error| anyhow!("registering the text editor: {error}"))?;
            register_docking_commands(app, &docking).map_err(|error| anyhow!("registering docking commands: {error}"))?;
            register_shell_states(app, &solution).map_err(|error| anyhow!("registering shell states: {error}"))?;
            let git = GitService::create(git_options, &solution, &documents, app).map_err(|error| anyhow!("creating the Git service: {error}"))?;
            register_git_changes_window(app, &git, &docking).map_err(|error| anyhow!("registering the Git Changes window: {error}"))?;
            register_git_repository_window(app, &git).map_err(|error| anyhow!("registering the Git Repository window: {error}"))?;
            install_key_bindings(app);
            Ok((solution, docking, documents, git))
        })?;
        let (solution_for_window, docking_for_window) = (solution.clone(), docking.clone());
        let (_, opened) = context.add_window_view(move |window, context| MainWindow::new(solution_for_window, docking_for_window, documents, window, context));
        opened.simulate_resize(size(px(WINDOW_WIDTH), px(WINDOW_HEIGHT)));
        let mut window = opened.clone();
        window.update(|activated, _| activated.activate_window());
        window.run_until_parked();
        let shell = Self { context, window, solution, _docking: docking, _git: git, reader, _changes: changes };
        shell.run_command("view.git-changes", &[])?;
        shell.context.run_until_parked();
        Ok(shell)
    }

    /// Runs the command `id` with `arguments` pairs of names and values.
    fn run_command(&self, id: &'static str, arguments: &[(&str, &str)]) -> anyhow::Result<()> {
        let command_arguments = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &command_arguments, app));
        if outcome == CommandOutcome::Completed { Ok(()) } else { bail!("the command `{id}` ended with {outcome:?}") }
    }

    /// Opens `path` in the editor, waits until it has loaded and gives it the focus.
    fn open_file(&self, path: &Path) -> anyhow::Result<()> {
        let text = path.to_string_lossy().into_owned();
        self.run_command("file.open-file", &[("path", &text)])?;
        self.context.run_until_parked();
        let active = self
            .context
            .read(|app| StateRegistry::read(app, "shell.documents"))
            .and_then(|state| state.get("active").and_then(Value::as_str).map(str::to_owned))
            .ok_or_else(|| anyhow!("no document is active after opening {}", path.display()))?;
        self.run_command("window.activate-document", &[("path", &active)])?;
        self.context.run_until_parked();
        Ok(())
    }
}

/// Returns the handle of the first open window, which is the main window of a shell.
fn first_window_handle(context: &TestAppContext) -> anyhow::Result<AnyWindowHandle> {
    context.windows().into_iter().next().ok_or_else(|| anyhow!("the main window did not open"))
}

/// Measures typing on the reference files and scrolling them, in release-mode Rustide views.
fn measure_editor(options: &Options) -> anyhow::Result<MeasurementOutput> {
    let mut shell = EditorShell::new(None, false)?;
    let mut samples = measure_file_typing(&mut shell, &options.large_file, LARGE_TYPING_POSITIONS)?;
    for path in typical_files(&options.typical_folder)? {
        samples.extend(measure_file_typing(&mut shell, &path, TYPICAL_TYPING_POSITIONS)?);
    }
    let p99 = percentile_99(&samples)?;
    let mut scroll_shell = EditorShell::new(None, false)?;
    let dropped = measure_scrolling(&mut scroll_shell, &options.large_file, &typical_files(&options.typical_folder)?)?;
    let long_line_p99 = percentile_99(&measure_long_line(&options.large_file.with_file_name(LONG_LINE_FILE))?)?;
    let mut output = MeasurementOutput::default();
    output.set("editor.typing.p99_ms", p99);
    output.set("editor.scrolling.dropped_frames", count_to_f64(dropped));
    output.set("editor.long_line.frame_p99_ms", long_line_p99);
    Ok(output)
}

/// Measures finding the differences between two texts of 100,000 lines (COMPARE-110).
fn measure_comparison() -> anyhow::Result<MeasurementOutput> {
    let figures = measure_comparisons()?;
    let mut output = MeasurementOutput::default();
    output.set("comparison.all_differences_100k_ms", figures.all_differences);
    output.set("comparison.nothing_equal_100k_ms", figures.nothing_equal);
    Ok(output)
}

/// Measures opening, editing and scrolling the comparison of two texts of 100,000 lines (COMPARE-110).
fn measure_shown_comparison() -> anyhow::Result<MeasurementOutput> {
    let figures = measure_comparison_view()?;
    let mut output = MeasurementOutput::default();
    output.set("comparison_view.open_100k_ms", figures.open);
    output.set("comparison_view.new_differences_100k_ms", figures.new_differences);
    output.set("comparison_view.typing_p99_ms", figures.typing_p99);
    output.set("comparison_view.dropped_frames", count_to_f64(figures.dropped_frames));
    output.set("comparison_view.next_difference_100k_ms", figures.next_difference);
    output.set("comparison_view.mode_change_100k_ms", figures.mode_change);
    output.set("comparison_view.undo_last_100k_ms", figures.undo_last);
    Ok(output)
}

/// Measures typing a new name that is drawn at 10,000 places of a text of 100,000 lines (RENAME-011).
fn measure_open_rename() -> anyhow::Result<MeasurementOutput> {
    let figures = measure_rename()?;
    let mut output = MeasurementOutput::default();
    output.set("rename.first_marks_100k_ms", figures.first_marks);
    output.set("rename.typing_100k_p99_ms", figures.typing_p99);
    Ok(output)
}

/// Measures drawing and scrolling a text of 100,000 lines with a note beside each (GITLINK-044).
fn measure_shown_annotations() -> anyhow::Result<MeasurementOutput> {
    let figures = measure_annotations()?;
    let mut output = MeasurementOutput::default();
    output.set("annotations.drawing_p99_ms", figures.drawing_p99);
    output.set("annotations.dropped_frames", count_to_f64(figures.dropped_frames));
    Ok(output)
}

/// Measures a snapshot of a made heap with a million objects, and all retained sizes of a scattered one too (MEMPROF-131).
fn measure_memory_profiler() -> anyhow::Result<MeasurementOutput> {
    // The heap whose memory is measured comes first, because what the other one leaves free would hide some of its growth.
    let figures = measure_snapshot(HeapShape::Owners)?;
    let scattered = measure_snapshot(HeapShape::Scattered)?;
    let mut output = MeasurementOutput::default();
    output.set("memory_profiler.types_1m_ms", figures.types);
    output.set("memory_profiler.retained_sizes_1m_ms", figures.retained_sizes);
    output.set("memory_profiler.scattered_retained_sizes_1m_ms", scattered.retained_sizes);
    output.set("memory_profiler.what_holds_1m_ms", figures.what_holds);
    output.set("memory_profiler.sorted_objects_1m_ms", figures.sorted_objects);
    let memory = "memory_profiler.most_memory_1m_mb";
    if let Some(bytes) = figures.most_memory {
        output.set(memory, to_f64(bytes) / 1_000_000.0);
    } else {
        let reason = "reading the resident memory of the process is not implemented on this platform yet";
        output.not_measured.insert(memory.to_owned(), reason.to_owned());
    }
    Ok(output)
}

/// Returns how long, on the virtual clock, the editor waits after opening a file before it asks `language_service` for colors (SYNTAX-093).
fn wait_until_colors_are_asked(shell: &EditorShell, language_service: &FakeLanguageService) -> anyhow::Result<Duration> {
    let mut waited = Duration::ZERO;
    for _ in 0..VIRTUAL_CLOCK_STEPS {
        if !language_service.classify_calls().is_empty() {
            return Ok(waited);
        }
        shell.context.executor().advance_clock(VIRTUAL_CLOCK_STEP);
        shell.context.run_until_parked();
        waited += VIRTUAL_CLOCK_STEP;
    }
    bail!("the unresponsive language service received no classify request before typing")
}

/// Writes a C# file with one very long line full of brackets to `path`, and scrolls it to the right from its middle on, with brackets colored by their level
/// (BRACKET-031). Returns one sample per frame.
fn measure_long_line(path: &Path) -> anyhow::Result<Vec<Duration>> {
    const ELEMENT: &str = "f(a[0], (b)), ";
    let text = format!("class Long {{ int[] Values = {{ {}}}; }}\n", ELEMENT.repeat(LONG_LINE_LENGTH.div_ceil(ELEMENT.len())));
    fs::write(path, &text).with_context(|| format!("writing {}", path.display()))?;
    let mut shell = EditorShell::new(None, false)?;
    shell.context.update(|app| SettingsRegistry::set(app, &BRACE_PAIR_COLORIZATION, true));
    shell.open_file(path)?;
    shell.settle();
    let middle = (text.len() / 2).to_string();
    shell.run_command("editor.set-selection", &[("anchor", &middle), ("head", &middle)])?;
    shell.settle();
    let event = ScrollEvent {
        position: point(px(EDITOR_POINT.0), px(EDITOR_POINT.1)),
        delta: ScrollDelta::Lines(point(SCROLL_COLUMNS_PER_STEP, 0.0)),
        ..ScrollEvent::default()
    };
    let mut samples = Vec::with_capacity(LONG_LINE_SCROLL_STEPS);
    for _ in 0..LONG_LINE_SCROLL_STEPS {
        let started = Instant::now();
        shell.window.simulate_event(event.clone());
        samples.push(started.elapsed());
    }
    Ok(samples)
}

/// Measures how soon the large reference file is asked about once it is open, and typing in it while a language service never answers its classification
/// requests.
fn measure_editor_host(options: &Options) -> anyhow::Result<MeasurementOutput> {
    let language_service = Arc::new(FakeLanguageService::default());
    language_service.hold_answers();
    let cloned_service = Arc::clone(&language_service);
    let service: Arc<dyn LanguageService> = cloned_service;
    let mut shell = EditorShell::new(Some(service), false)?;
    let text = read_text(&options.large_file)?;
    shell.open_file(&options.large_file)?;
    let waited = wait_until_colors_are_asked(&shell, &language_service)?;
    shell.settle();
    let samples = type_at_positions(&mut shell, &options.large_file, &text, LARGE_TYPING_POSITIONS)?;
    let p99 = percentile_99(&samples)?;
    let mut output = MeasurementOutput::default();
    output.set("editor.typing.unresponsive_host_p99_ms", p99);
    output.set("editor.opening.colors_asked_ms", waited.as_secs_f64() * 1_000.0);
    Ok(output)
}

/// Measures typing on the large reference file while the Task List is shown and lists a task for each member of the file (TASKLIST-024).
fn measure_task_list(options: &Options) -> anyhow::Result<MeasurementOutput> {
    let mut shell = EditorShell::new(None, true)?;
    shell.context.update(|app| SettingsRegistry::set(app, &TASK_TOKENS, json!([{ "name": MEMBER_TOKEN, "priority": "normal" }])));
    let text = read_text(&options.large_file)?;
    shell.open_file(&options.large_file)?;
    shell.settle();
    shell.run_command("view.task-list", &[])?;
    shell.settle();
    shell.window.run_until_parked();
    let docking = shell.context.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default();
    if docking.get("active") != Some(&json!("task-list")) {
        bail!("the Task List is not shown: {docking}");
    }
    let entries = shell
        .context
        .read(|app| StateRegistry::read_part(app, "task-list.entries", StatePart::new(Some(0), Some(1))))
        .ok_or_else(|| anyhow!("the state task-list.entries is not registered"))?;
    if entries.get("hasBegun") != Some(&Value::Bool(true)) || entries.get("isLooking") != Some(&Value::Bool(false)) {
        bail!("the Task List has not finished looking through the reference file: {entries}");
    }
    // The file is in no solution, so the state gives none of its tasks (TASKLIST-064). Next Task, which fails while the list is empty, tells that the
    // window lists them.
    shell.run_command("view.next-task", &[]).context("the Task List has no task of the reference file")?;
    shell.settle();
    let active = shell.active_document_path()?;
    shell.run_command("window.activate-document", &[("path", &active)])?;
    shell.context.run_until_parked();
    let samples = type_at_positions(&mut shell, &options.large_file, &text, LARGE_TYPING_POSITIONS)?;
    let mut output = MeasurementOutput::default();
    output.set("task_list.typing_p99_ms", percentile_99(&samples)?);
    Ok(output)
}

/// Measures typing above 10,000 breakpoints in 20 open documents, without a debugging session and during one (BREAKPOINT-070).
fn measure_breakpoints() -> anyhow::Result<MeasurementOutput> {
    let folder = TempDir::new().context("creating the folder of the documents")?;
    let statements = (0..BREAKPOINTS_IN_DOCUMENT).map(|number| format!("        count({number});\n")).collect::<Vec<_>>().concat();
    let text = format!("class Shop\n{{\n    void Count()\n    {{\n{statements}    }}\n}}\n");
    let paths: Vec<PathBuf> = (0..BREAKPOINT_DOCUMENTS).map(|number| folder.path().join(format!("Shop{number:02}.cs"))).collect();
    let mut output = MeasurementOutput::default();
    for (measurement, has_session) in [("breakpoints.typing_p99_ms", false), ("breakpoints.typing_in_session_p99_ms", true)] {
        let mut shell = EditorShell::new(None, false)?;
        let service = shell.context.update(|app| {
            register_breakpoints(app, &shell.solution, &shell.documents, &shell.docking, None)
                .map_err(|error| anyhow!("registering the breakpoints: {error}"))?;
            BreakpointService::main(app).ok_or_else(|| anyhow!("there is no breakpoint service"))
        })?;
        for path in &paths {
            fs::write(path, &text).with_context(|| format!("writing {}", path.display()))?;
            shell.open_file(path)?;
        }
        let fake_adapter = FakeDebugAdapter::answering();
        if has_session {
            begin_session(&shell, &fake_adapter)?;
        }
        set_breakpoints(&shell, &service, &paths, has_session)?;
        shell.settle();
        let path = paths.last().ok_or_else(|| anyhow!("no document is open"))?;
        let samples = type_at_positions(&mut shell, path, &text, LARGE_TYPING_POSITIONS)?;
        output.set(measurement, percentile_99(&samples)?);
    }
    Ok(output)
}

/// Measures the work on the UI thread for huge answers in the Immediate window, and the keys in a line of one (IMMEDIATE-005).
fn measure_immediate_window() -> anyhow::Result<MeasurementOutput> {
    let figures = measure_huge_answers()?;
    let mut output = MeasurementOutput::default();
    output.set("immediate_window.huge_answer_ui_work_ms", figures.longest_work.as_secs_f64() * 1_000.0);
    output.set("immediate_window.long_line_keys_p99_ms", percentile_99(&figures.keys)?);
    Ok(output)
}

/// Sets a breakpoint on each statement of the documents at `paths`, and waits until the debugger has bound all of them if `has_session` says that there is one.
fn set_breakpoints(shell: &EditorShell, service: &Entity<BreakpointService>, paths: &[PathBuf], has_session: bool) -> anyhow::Result<()> {
    let place = |line: u32, column: u32| SourcePosition { line, column: Some(column) };
    let of_file = |path: &PathBuf| {
        let file = path.clone();
        (0..BREAKPOINTS_IN_DOCUMENT).map(move |number| {
            // The statements begin on the fifth line, behind eight spaces.
            let line = number.saturating_add(5);
            Breakpoint::new(file.clone(), place(line, 9)..place(line, 18))
        })
    };
    let kept = KeptBreakpoints { breakpoints: paths.iter().flat_map(of_file).collect(), groups: BreakpointGroups::default() };
    let wanted = kept.breakpoints.len();
    let added = shell.context.update(|app| service.update(app, |this, context| this.import(kept, context)));
    if added != wanted {
        bail!("{added} of {wanted} breakpoints were set");
    }
    if !has_session {
        return Ok(());
    }
    wait_for_debugger(shell, "binding the breakpoints", |app| {
        let breakpoints = service.read(app);
        breakpoints.all().iter().all(|listed| matches!(breakpoints.binding_of(listed, app), Some(BreakpointBinding::Bound { .. })))
    })
}

/// Begins a debugging session with `fake_adapter` and waits until its program runs.
fn begin_session(shell: &EditorShell, fake_adapter: &FakeDebugAdapter) -> anyhow::Result<()> {
    expect_other_threads(&shell.context);
    let launch = LaunchRequest {
        program: "Shop.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let start = DebugStart { number: 1, project: PathBuf::from("Shop.csproj"), name: "Shop".to_owned(), launch, connect: Box::new(fake_adapter.connector()) };
    let service = shell.context.update(DebugService::global);
    let begun = shell.context.update(|app| service.update(app, |debug, context| debug.begin(start, context)));
    begun.map_err(|error| anyhow!("beginning the session: {error}"))?;
    wait_for_debugger(shell, "starting the program", |app| matches!(service.read(app).progress_of(1), Some(DebugProgress::Running { process_id: Some(_) })))
}

/// Lets `shell` work until `is_done` holds, which the fake debugger's own thread brings about.
fn wait_for_debugger(shell: &EditorShell, activity: &str, is_done: impl Fn(&App) -> bool) -> anyhow::Result<()> {
    let deadline = Instant::now() + DEBUGGER_PATIENCE;
    while !shell.context.read(&is_done) {
        if Instant::now() > deadline {
            bail!("{activity} with the fake debugger takes too long");
        }
        thread::park_timeout(Duration::from_millis(5));
        shell.context.run_until_parked();
    }
    Ok(())
}
/// Reads the text of the file at `path`.
fn read_text(path: &Path) -> anyhow::Result<String> {
    fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))
}

/// Returns the typical reference files in `folder`, sorted by name.
fn typical_files(folder: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .with_context(|| format!("reading the folder {}", folder.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("cs")))
        .collect();
    files.sort();
    if files.is_empty() {
        bail!("the typical reference folder {} holds no C# files", folder.display());
    }
    Ok(files)
}

/// Opens `path`, lets it settle and types at `position_count` positions spread over its lines.
fn measure_file_typing(shell: &mut EditorShell, path: &Path, position_count: usize) -> anyhow::Result<Vec<Duration>> {
    let text = read_text(path)?;
    shell.open_file(path)?;
    shell.settle();
    type_at_positions(shell, path, &text, position_count)
}

/// Types one letter at `position_count` positions of the open file whose text is `text`, from the bottom up, and returns one sample per keystroke.
fn type_at_positions(shell: &mut EditorShell, path: &Path, text: &str, position_count: usize) -> anyhow::Result<Vec<Duration>> {
    let positions = pick_positions(text, position_count);
    if positions.is_empty() {
        bail!("{} has no lines to type on", path.display());
    }
    let before = shell.active_text_length()?;
    let mut samples = Vec::with_capacity(positions.len());
    for offset in &positions {
        let argument = offset.to_string();
        shell.run_command("editor.set-selection", &[("anchor", &argument), ("head", &argument)])?;
        let keystroke = Keystroke::parse("a").context("parsing a keystroke")?;
        let started = Instant::now();
        shell.context.dispatch_keystroke(shell.window_handle, keystroke);
        samples.push(started.elapsed());
    }
    let expected = before.saturating_add(positions.len());
    let after = shell.active_text_length()?;
    if after != expected {
        bail!("typing on {} changed its text from {before} to {after} bytes instead of {expected}", path.display());
    }
    Ok(samples)
}

/// Returns the byte offsets of `position_count` lines of `text`, spread over the text from the last to the first, so that an insertion at one position does
/// not move the offsets of the positions after it.
fn pick_positions(text: &str, position_count: usize) -> Vec<usize> {
    let mut line_starts = vec![0_usize];
    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' && index.saturating_add(1) < text.len() {
            line_starts.push(index.saturating_add(1));
        }
    }
    let line_count = line_starts.len();
    if line_count == 0 || position_count == 0 {
        return Vec::new();
    }
    let mut positions = Vec::with_capacity(position_count.min(line_count));
    for step in 0..position_count {
        let line = step.saturating_mul(line_count) / position_count;
        if let Some(offset) = line_starts.get(line.min(line_count.saturating_sub(1))).copied() {
            positions.push(offset);
        }
    }
    positions.sort_unstable_by(|first, second| second.cmp(first));
    positions.dedup();
    positions
}

/// Returns the 99th percentile of `samples`, in milliseconds.
fn percentile_99(samples: &[Duration]) -> anyhow::Result<f64> {
    if samples.is_empty() {
        bail!("no keystroke sample was measured");
    }
    let mut milliseconds: Vec<f64> = samples.iter().map(|sample| sample.as_secs_f64() * 1_000.0).collect();
    milliseconds.sort_by(f64::total_cmp);
    let rank = milliseconds.len().saturating_mul(99).saturating_add(99) / 100;
    milliseconds.get(rank.saturating_sub(1)).copied().ok_or_else(|| anyhow!("the 99th percentile sample is missing"))
}

/// Scrolls the large reference file and every typical reference file and returns how many scroll steps took longer than a 60 Hz frame.
fn measure_scrolling(shell: &mut EditorShell, large_file: &Path, typical: &[PathBuf]) -> anyhow::Result<usize> {
    shell.open_file(large_file)?;
    shell.settle();
    let before_line = shell.first_visible_line()?;
    let mut dropped = scroll_steps(shell, LARGE_SCROLL_STEPS);
    let after_line = shell.first_visible_line()?;
    if after_line <= before_line {
        bail!("scrolling {} did not move the view from line {before_line}", large_file.display());
    }
    for path in typical {
        shell.open_file(path)?;
        shell.settle();
        dropped = dropped.saturating_add(scroll_steps(shell, TYPICAL_SCROLL_STEPS));
    }
    Ok(dropped)
}

/// Sends `step_count` wheel scroll steps to the open document and returns how many of their frames took longer than a 60 Hz frame.
fn scroll_steps(shell: &mut EditorShell, step_count: usize) -> usize {
    let mut dropped = 0_usize;
    let event = ScrollEvent {
        position: point(px(EDITOR_POINT.0), px(EDITOR_POINT.1)),
        delta: ScrollDelta::Lines(point(0.0, SCROLL_LINES_PER_STEP)),
        ..ScrollEvent::default()
    };
    for _ in 0..step_count {
        let started = Instant::now();
        shell.window.simulate_event(event.clone());
        if started.elapsed().as_secs_f64() * 1_000.0 > FRAME_60_HZ_MS {
            dropped = dropped.saturating_add(1);
        }
    }
    dropped
}

/// A reader that passes every read to `inner` and remembers that a read was started, so that the harness can tell when the Git service's pause ended.
#[derive(Debug)]
struct StartRecordingReader {
    /// The reader that reads the repository.
    inner: GitProgram,
    /// Whether a read was started since the harness last reset the flag.
    is_started: Arc<AtomicBool>,
}

impl RepositoryReader for StartRecordingReader {
    fn read_configuration(&self, top_folder: &Path) -> Result<GitConfiguration, String> {
        self.inner.read_configuration(top_folder)
    }

    fn start_read(&self, folder: &Path) -> RunningRead {
        self.is_started.store(true, Ordering::SeqCst);
        self.inner.start_read(folder)
    }

    fn start_branch_read(&self, top_folder: &Path) -> RunningBranchRead {
        self.inner.start_branch_read(top_folder)
    }

    fn read_committed_file(&self, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Option<String> {
        self.inner.read_committed_file(top_folder, commit, path)
    }

    fn read_committed_version(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, detection: EncodingDetection, limit: usize) -> CommittedVersion {
        self.inner.read_committed_version(top_folder, commit, path, detection, limit)
    }

    fn is_same_as_committed(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, file: &Path) -> Option<bool> {
        self.inner.is_same_as_committed(top_folder, commit, path, file)
    }

    fn are_same_versions(&self, top_folder: &Path, one: (&str, &RepositoryPath), other: (&str, &RepositoryPath)) -> Option<bool> {
        self.inner.are_same_versions(top_folder, one, other)
    }

    fn read_version_id(&self, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Result<Option<String>, GitMessage> {
        self.inner.read_version_id(top_folder, commit, path)
    }

    fn find_commit(&self, top_folder: &Path, id: &str) -> Result<HistoryCommit, String> {
        self.inner.find_commit(top_folder, id)
    }

    fn read_commit_files(&self, top_folder: &Path, commit: &str) -> Result<Vec<CommitFile>, GitMessage> {
        self.inner.read_commit_files(top_folder, commit)
    }
}

/// Measures the first Git state after opening the reference solution and the time from saving one file to its row, with the installed Git and the reference
/// repository.
fn measure_git_real(options: &Options) -> anyhow::Result<MeasurementOutput> {
    let is_started = Arc::new(AtomicBool::new(false));
    let reader = StartRecordingReader { inner: GitProgram::from_environment(), is_started: Arc::clone(&is_started) };
    let (watch, events, reporter) = FolderWatch::with_reporter();
    let git_options = GitServiceOptions::new(Arc::new(reader)).with_folder_watch(watch, events);
    let mut shell = GitShell::new(git_options, None, reporter)?;
    let solution_path = options.solution_file.to_string_lossy().into_owned();
    let started = Instant::now();
    shell.run_command("file.open-project-solution", &[("path", &solution_path)])?;
    wait_for_git(&shell, "opening the solution", |context| repository_is_ready(&read_repository(context)))?;
    let first_state_ms = started.elapsed().as_secs_f64() * 1_000.0;

    let saved_file = options.git_repository.join(options.git_saved_path.replace('/', MAIN_SEPARATOR_STR));
    let original = fs::read(&saved_file).with_context(|| format!("reading {}", saved_file.display()))?;
    let save_result = measure_save_to_row(&mut shell, &options.git_saved_path, &saved_file, &is_started);
    fs::write(&saved_file, &original).with_context(|| format!("restoring {}", saved_file.display()))?;

    let mut output = MeasurementOutput::default();
    output.set("git.first_state_ms", first_state_ms);
    output.set("git.save_to_row_ms", save_result?);
    Ok(output)
}

/// Saves one edit of `saved_file` and measures from the moment the save has completed until its row is in the Git Changes list, including the pause of
/// GITBASE-013.
///
/// The editor's own write of the file to disk, with its flushes, is not part of the Git budget: the clock starts once the save has finished and the Git service
/// has been told that a file was saved, which is when the pause of GITBASE-013 begins.
fn measure_save_to_row(shell: &mut GitShell, saved_path: &str, saved_file: &Path, is_started: &AtomicBool) -> anyhow::Result<f64> {
    shell.open_file(saved_file)?;
    shell.run_command("editor.set-selection", &[("anchor", "0"), ("head", "0")])?;
    shell.run_command("editor.insert-text", &[("text", "// saved by the performance harness\n")])?;
    shell.context.run_until_parked();
    is_started.store(false, Ordering::SeqCst);
    shell.run_command("file.save", &[])?;
    shell.context.run_until_parked();
    let started = Instant::now();
    let virtual_pause = wait_until_read_starts(shell, is_started)?;
    wait_for_git(shell, "saving a file", |context| saved_row_is_shown(context, saved_path))?;
    Ok(started.elapsed().as_secs_f64() * 1_000.0 + virtual_pause.as_secs_f64() * 1_000.0)
}

/// Advances the test clock step by step until the Git service starts the read that follows a save, and returns how much virtual time it waited.
fn wait_until_read_starts(shell: &GitShell, is_started: &AtomicBool) -> anyhow::Result<Duration> {
    let executor = shell.context.executor();
    let virtual_start = executor.now();
    for _ in 0..VIRTUAL_CLOCK_STEPS {
        shell.context.run_until_parked();
        if is_started.load(Ordering::SeqCst) {
            return Ok(executor.now().saturating_duration_since(virtual_start));
        }
        let repository = read_repository(&shell.context);
        if let Some(problem) = git_problem(&repository) {
            bail!("waiting to read after a save: {problem}");
        }
        executor.advance_clock(VIRTUAL_CLOCK_STEP);
    }
    bail!("the Git service did not start reading after the save")
}

/// Waits until `is_done` says that the Git state is there, letting the test executor run the foreground and background tasks meanwhile.
///
/// It looks again and again. Waiting for a notification of the service with the executor blocked does not work: what the service does with the answer of Git is
/// a foreground task, which an executor that is blocked does not run, so the notification never comes, and after 15 seconds the executor gives up.
fn wait_for_git(shell: &GitShell, activity: &str, is_done: impl Fn(&TestAppContext) -> bool) -> anyhow::Result<()> {
    let deadline = Instant::now() + GIT_PATIENCE;
    shell.context.executor().allow_parking();
    loop {
        shell.context.run_until_parked();
        let repository = read_repository(&shell.context);
        if let Some(problem) = git_problem(&repository) {
            bail!("{activity}: {problem}");
        }
        if is_done(&shell.context) {
            return Ok(());
        }
        if Instant::now() > deadline {
            bail!("{activity}: Git takes longer than {GIT_PATIENCE:?}");
        }
        thread::park_timeout(GIT_WAIT_STEP);
        shell.context.executor().advance_clock(GIT_WAIT_STEP);
    }
}

/// Returns the state `git.repository`.
fn read_repository(context: &TestAppContext) -> Value {
    context.read(|app| StateRegistry::read(app, "git.repository")).unwrap_or_default()
}

/// Returns whether the repository state is `ready`.
fn repository_is_ready(repository: &Value) -> bool {
    repository.get("status").and_then(Value::as_str) == Some("ready") && !repository_is_reading(repository)
}

/// Returns whether a read is running, as `git.repository` says.
fn repository_is_reading(repository: &Value) -> bool {
    matches!(repository.get("isReading"), Some(Value::Bool(true)))
}

/// Returns why the repository could not be read, when its state says that it failed, or `None` while it can still become ready.
fn git_problem(repository: &Value) -> Option<String> {
    let status = repository.get("status").and_then(Value::as_str)?;
    if !matches!(status, "no-repository" | "git-not-found" | "git-too-old" | "unreadable") {
        return None;
    }
    let problem = repository.get("problem").and_then(Value::as_str).unwrap_or(status);
    Some(format!("the repository could not be read ({status}): {problem}"))
}

/// Returns whether the Git Changes list shows the row of `saved_path` in its first rows.
fn saved_row_is_shown(context: &TestAppContext, saved_path: &str) -> bool {
    let repository = read_repository(context);
    if !repository_is_ready(&repository) {
        return false;
    }
    let changes = context.read(|app| StateRegistry::read_part(app, "git.changes", StatePart::new(Some(0), Some(10)))).unwrap_or_default();
    changes.get("rows").and_then(Value::as_array).is_some_and(|rows| rows.iter().any(|row| row.get("path").and_then(Value::as_str) == Some(saved_path)))
}

/// Measures the UI-thread work for a state of 100,000 changed files and the resident memory the state adds, with a synthetic snapshot and the real Git
/// Changes window.
fn measure_git_state(options: &Options) -> anyhow::Result<MeasurementOutput> {
    let reader = FakeRepositoryReader::default();
    let (watch, events, reporter) = FolderWatch::with_reporter();
    let git_options = GitServiceOptions::new(Arc::new(reader.clone())).with_folder_watch(watch, events);
    let mut shell = GitShell::new(git_options, Some(reader), reporter)?;
    let top_folder = options.git_repository.clone();
    open_solution_manually(&mut shell, &top_folder)?;
    answer_next_read(&shell, RepositoryReading::Ready(Box::new(snapshot_with_files(&top_folder, Vec::new()))))?;
    wait_for_git(&shell, "reading an empty repository", |context| repository_is_ready(&read_repository(context)))?;

    let baseline_bytes = resident_memory_bytes();
    shell.run_command("git.refresh", &[])?;
    let snapshot = snapshot_with_files(&top_folder, changed_files(CHANGED_FILE_COUNT));
    answer_next_read(&shell, RepositoryReading::Ready(Box::new(snapshot)))?;
    wait_for_git(&shell, "reading 100,000 changed files", |context| repository_is_ready(&read_repository(context)))?;
    shell.context.run_until_parked();
    let after_bytes = resident_memory_bytes();

    let takeover = measure_state_takeover(&top_folder, changed_files(CHANGED_FILE_COUNT));
    let frame_ms = measure_frame_redraw(&mut shell)?;
    let ui_work_ms = takeover.follow_trees_ms + takeover.row_sources_ms + frame_ms;
    let mut output = MeasurementOutput::default();
    output.set("git.ui_thread_state_work_ms", ui_work_ms);
    match (baseline_bytes, after_bytes) {
        (Some(before), Some(after)) => {
            let megabytes = to_f64(after.saturating_sub(before)) / (1024.0 * 1024.0);
            output.set("git.memory_100k_changed_files_mb", megabytes);
        }
        (Some(_) | None, Some(_) | None) => {
            output.not_measured.insert(
                "git.memory_100k_changed_files_mb".to_owned(),
                "reading the resident memory of the process is not implemented on this platform yet".to_owned(),
            );
        }
    }
    Ok(output)
}

/// Opens a solution file made on the fly at `folder` with the given solution load events, without reading a file from disk.
fn open_solution_manually(shell: &mut GitShell, folder: &Path) -> anyhow::Result<()> {
    let path = folder.join("Solution.slnx");
    let solution_file = SolutionFile::parse(&path, "<Solution />").map_err(|error| anyhow!("parsing the solution: {error}"))?;
    let (sender, events) = async_channel::unbounded();
    let _first = sender.try_send(SolutionLoadEvent::SolutionRead(solution_file)).is_ok();
    let _second = sender.try_send(SolutionLoadEvent::Finished).is_ok();
    let solution = shell.solution.clone();
    shell.context.update(|app| {
        solution.update(app, |service, context| service.open_load(SolutionLoad::with_events(events), context));
    });
    shell.context.run_until_parked();
    Ok(())
}

/// Answers the next read that the fake reader received with `reading`.
fn answer_next_read(shell: &GitShell, reading: RepositoryReading) -> anyhow::Result<()> {
    shell.context.run_until_parked();
    let read = shell
        .reader
        .as_ref()
        .ok_or_else(|| anyhow!("the shell has no fake repository reader"))?
        .next_read()
        .ok_or_else(|| anyhow!("the Git service started no read"))?;
    if !read.answer(reading) {
        bail!("the Git service no longer wanted the read result");
    }
    shell.context.run_until_parked();
    Ok(())
}

/// Returns a snapshot of the repository at `top_folder` with `files` changed.
fn snapshot_with_files(top_folder: &Path, files: Vec<ChangedFile>) -> RepositorySnapshot {
    RepositorySnapshot {
        top_folder: top_folder.to_path_buf(),
        data_folders: vec![top_folder.join(".git")],
        branch: Some("main".to_owned()),
        commit: Some("0".repeat(40)),
        followed_branch: None,
        commit_counts: None,
        ongoing_operation: None,
        prepared_message: None,
        files,
        ignored_folders: Vec::new(),
        all_ignored_folders: Vec::new(),
        ignored_files: Vec::new(),
        stashes: Vec::new(),
        tags: Vec::new(),
        remotes: Vec::new(),
        push_remote: None,
        server_ahead: Vec::new(),
        conflict_hashes: BTreeMap::new(),
        conflict_markers: BTreeMap::new(),
        local_branch_names: Vec::new(),
        remote_branch_names: Vec::new(),
        last_commit: None,
    }
}

/// Returns `count` modified files in the layout of the reference repository (`src/sXX/file_YYYYY.cs`), sorted by path.
fn changed_files(count: usize) -> Vec<ChangedFile> {
    let folder_count = count.min(10);
    let per_folder = if folder_count == 0 { 0 } else { count.div_ceil(folder_count) };
    let mut files = Vec::with_capacity(count);
    for folder_index in 0..folder_count {
        let start = folder_index.saturating_mul(per_folder);
        let end = start.saturating_add(per_folder).min(count);
        for index in start..end {
            let within_folder = index.saturating_sub(start);
            let path = format!("src/s{folder_index:02}/file_{within_folder:05}.cs");
            files.push(ChangedFile {
                path: RepositoryPath::from_bytes(path.into_bytes()),
                old_path: None,
                section: ChangeSection::Changes,
                kind: ChangeKind::Modified,
            });
        }
    }
    files
}

/// Redraws the main window with the 100,000-row Git Changes tree shown and returns the median frame time in milliseconds.
fn measure_frame_redraw(shell: &mut GitShell) -> anyhow::Result<f64> {
    let mut samples = Vec::with_capacity(3);
    for _ in 0..3 {
        let started = Instant::now();
        shell.window.update(|window, _| window.refresh());
        samples.push(started.elapsed().as_secs_f64() * 1_000.0);
    }
    samples.sort_by(f64::total_cmp);
    samples.get(1).copied().ok_or_else(|| anyhow!("no frame redraw was measured"))
}

/// Converts a byte count to a float without losing precision, for the memory budget in megabytes.
#[expect(clippy::cast_precision_loss, reason = "memory sizes in measurements stay far below 2^53 bytes")]
fn to_f64(bytes: u64) -> f64 {
    bytes as f64
}

/// Converts a small step or sample count to a float, for the measurement output.
fn count_to_f64(count: usize) -> f64 {
    f64::from(u32::try_from(count).unwrap_or(u32::MAX))
}
