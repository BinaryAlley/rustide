//! [`ConfigShell`]: the shell with the build feature and a solution whose projects are loaded, with their configurations read from the project files.

use std::{
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use gpui::{AnyWindowHandle, AppContext as _, Entity, TestAppContext, VisualTestContext};
use rustide_build::{BuildOptions, register_build};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentWell, MainWindow, SolutionService, StatePart, StateRegistry, StatusMessage, install_key_bindings,
    register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::fixtures::{FakeHostProgram, FakeLanguageHost};
use serde_json::{Value, json};
use tempfile::TempDir;

/// The standard solution text with Debug and Release, Any CPU and x64, and the projects App and Lib.
pub(crate) const SOLUTION: &str = "<Solution>\n  <Configurations>\n    <BuildType Name=\"Debug\" />\n    <BuildType Name=\"Release\" />\n    <Platform Name=\"Any CPU\" />\n    <Platform Name=\"x64\" />\n  </Configurations>\n  <Project Path=\"App/App.csproj\" />\n  <Project Path=\"Lib/Lib.csproj\" />\n</Solution>\n";

/// A project file that names Debug and Release and `AnyCPU` and x64.
pub(crate) const PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <PropertyGroup>\n    <Configurations>Debug;Release</Configurations>\n    <Platforms>AnyCPU;x64</Platforms>\n  </PropertyGroup>\n  <PropertyGroup Condition=\"'$(Configuration)|$(Platform)' == 'Debug|AnyCPU'\">\n    <DefineConstants>DEBUG</DefineConstants>\n  </PropertyGroup>\n</Project>\n";

/// A shell whose projects the test's host program reports as loaded, so that their rows can be changed.
pub(crate) struct ConfigShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// Where the tool windows are.
    docking: Entity<DockingService>,
    /// The solution's folder.
    folder: PathBuf,
    /// The temporary folder of the solution, when the shell made it.
    _temp: Option<TempDir>,
    /// The program that reports the projects as loaded; it lives as long as the shell.
    _program: FakeHostProgram,
    /// The build host, kept alive.
    _host: FakeLanguageHost,
}

impl ConfigShell {
    /// Creates the shell with `solution` in Shop.slnx and the project files `projects`, opens the solution and waits until its projects are loaded.
    #[expect(clippy::expect_used, reason = "a temporary folder that cannot be created must fail the test setup")]
    #[expect(clippy::used_underscore_binding, reason = "the underscore field keeps the temporary folder alive only for the shell's lifetime")]
    pub(crate) fn new(solution: &str, projects: &[(&str, &str)], configuration_folder: Option<PathBuf>) -> Self {
        let temporary = tempfile::tempdir().expect("a temporary folder can be created");
        let mut shell = Self::with_folder(temporary.path(), solution, projects, configuration_folder);
        shell._temp = Some(temporary);
        shell
    }

    /// Creates the shell in the existing folder `folder_path`, with `solution` in Shop.slnx and the project files `projects`, opens the solution and waits
    /// until its projects are loaded.
    pub(crate) fn with_folder(folder_path: &Path, solution: &str, projects: &[(&str, &str)], configuration_folder: Option<PathBuf>) -> Self {
        Self::build(folder_path, solution, projects, configuration_folder, false)
    }

    /// Creates the shell as [`Self::with_folder`] does, with its projects reported as web projects.
    pub(crate) fn with_web_folder(folder_path: &Path, solution: &str, projects: &[(&str, &str)], configuration_folder: Option<PathBuf>) -> Self {
        Self::build(folder_path, solution, projects, configuration_folder, true)
    }

    /// Builds the shell in `folder_path`, with `solution` in Shop.slnx and `projects` written for a web project when `is_web` is true.
    #[expect(clippy::expect_used, reason = "files and commands that cannot be set up must fail the test that needs them")]
    #[expect(clippy::too_many_lines, reason = "setting up the shell writes its files, builds its host and opens the solution in order")]
    fn build(folder_path: &Path, solution: &str, projects: &[(&str, &str)], configuration_folder: Option<PathBuf>, is_web: bool) -> Self {
        fs::write(folder_path.join("Shop.slnx"), solution).expect("the solution file can be written");
        let mut paths: Vec<PathBuf> = Vec::new();
        for (relative, text) in projects {
            let path = folder_path.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("the project folder can be made");
            }
            fs::write(&path, text).expect("the project file can be written");
            paths.push(path);
        }
        let project_refs: Vec<&Path> = paths.iter().map(PathBuf::as_path).collect();
        let program = if is_web {
            FakeHostProgram::reporting_web(&project_refs).expect("the host program can be written")
        } else {
            let named: Vec<(&Path, Vec<&Path>)> = project_refs.iter().map(|path| (*path, Vec::new())).collect();
            FakeHostProgram::reporting(&named).expect("the host program can be written")
        };
        let solution_launch = program.launch_options();
        let host = FakeLanguageHost::default();
        let options = BuildOptions::with_connection(host.connector()).with_configuration_folder(configuration_folder);
        let context = TestAppContext::single();
        context.executor().allow_parking();
        let (opened_solution, documents, docking) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution_service = app.new(|_| SolutionService::new(solution_launch));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution_service, &documents).expect("the shell commands register");
            register_shell_states(app, &solution_service).expect("the shell states register");
            register_docking_commands(app, &docking).expect("the docking commands register");
            register_build(app, &solution_service, &documents, &docking, options).expect("the build registers");
            (solution_service, documents, docking)
        });
        context.update(|app| opened_solution.update(app, |service, solution_context| service.open(folder_path.join("Shop.slnx"), solution_context)));
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut loaded = false;
        while Instant::now() < deadline {
            context.run_until_parked();
            loaded = context.read(|app| {
                let part = StatePart::new(None, Some(StatePart::MAXIMUM_COUNT));
                StateRegistry::read_part(app, "workspace.solution", part)
                    .or_else(|| StateRegistry::read(app, "workspace.solution"))
                    .and_then(|state| {
                        state
                            .get("projects")
                            .and_then(Value::as_array)
                            .map(|loaded_projects| loaded_projects.iter().all(|project| project["state"] == json!("loaded")))
                    })
                    .unwrap_or(false)
            });
            if loaded {
                break;
            }
            thread::park_timeout(Duration::from_millis(5));
            context.executor().advance_clock(Duration::from_millis(5));
        }
        assert!(
            loaded,
            "the solution loads its projects: {} status {}",
            {
                let part = StatePart::new(None, Some(StatePart::MAXIMUM_COUNT));
                context
                    .read(|app| StateRegistry::read_part(app, "workspace.solution", part).or_else(|| StateRegistry::read(app, "workspace.solution")))
                    .unwrap_or_default()
            },
            context.read(|app| StatusMessage::text(app).to_string())
        );
        let shell =
            Self { context, solution: opened_solution, documents, docking, folder: folder_path.to_path_buf(), _temp: None, _program: program, _host: host };
        assert!(
            shell.wait_until(|shell| {
                let state = shell.state("build.configuration-manager");
                state.get("rowCount").and_then(Value::as_u64).is_some_and(|count| count == u64::try_from(projects.len()).unwrap_or(u64::MAX))
                    && state
                        .get("rows")
                        .and_then(Value::as_array)
                        .is_some_and(|rows| rows.iter().all(|row| row.get("configurations").is_some_and(|names| names == &json!(["Debug", "Release"]))))
                    && shell.state("build.configurations").get("isEvaluating") == Some(&json!(false))
            }),
            "the projects' configurations are read, and nothing is evaluated any more"
        );
        shell
    }

    /// Returns the path of `relative` in the solution's folder.
    pub(crate) fn path_of(&self, relative: &str) -> PathBuf {
        self.folder.join(relative)
    }

    /// Returns the state `id`.
    pub(crate) fn state(&self, id: &str) -> Value {
        let part = StatePart::new(None, Some(StatePart::MAXIMUM_COUNT));
        self.context.read(|app| StateRegistry::read_part(app, id, part).or_else(|| StateRegistry::read(app, id))).unwrap_or_default()
    }

    /// Runs `id` with `arguments`.
    pub(crate) fn run_with(&self, id: &'static str, arguments: &CommandArguments) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs `id` without arguments.
    pub(crate) fn run(&self, id: &'static str) -> CommandOutcome {
        self.run_with(id, &CommandArguments::default())
    }

    /// Waits until `is_met` holds, and returns whether that happened in time.
    pub(crate) fn wait_until(&self, is_met: impl Fn(&Self) -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(20);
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

    /// Opens the main window, with every command's shortcut bound, and lets it draw.
    pub(crate) fn open_window(&mut self) -> (VisualTestContext, AnyWindowHandle) {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.run_until_parked();
        let handle = window.update(|window, _| window.window_handle());
        (window.clone(), handle)
    }

    /// Lets a modal dialog open its window and returns it.
    #[expect(clippy::expect_used, reason = "a dialog that does not open must fail the test that works in it")]
    pub(crate) fn dialog_window(&self, main: AnyWindowHandle) -> VisualTestContext {
        self.context.run_until_parked();
        let handle = self.context.windows().into_iter().find(|handle| *handle != main).expect("the dialog opens a window of its own");
        let dialog = VisualTestContext::from_window(handle, &self.context);
        dialog.run_until_parked();
        dialog
    }

    /// Lets a dialog on top of the open dialogs open its window and returns it.
    #[expect(clippy::expect_used, reason = "a dialog that does not open must fail the test that works in it")]
    pub(crate) fn last_dialog_window(&self, main: AnyWindowHandle) -> VisualTestContext {
        self.context.run_until_parked();
        let handle = self.context.windows().into_iter().rfind(|handle| *handle != main).expect("the dialog opens a window of its own");
        let dialog = VisualTestContext::from_window(handle, &self.context);
        dialog.run_until_parked();
        dialog
    }
}
