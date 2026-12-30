//! The [`Workbench`] type: the services and built-in features of one running Rustide.

use std::{
    convert, env,
    path::{Path, PathBuf},
    process,
    rc::Rc,
    time::{SystemTime, UNIX_EPOCH},
};

use gpui::{App, AppContext as _, Bounds, Context, Entity, Focusable as _, QuitMode, Task, WindowBounds, WindowOptions, px, size};
use rustide_automation::start_automation;
use rustide_bookmarks::register_bookmarks;
use rustide_breakpoints::register_breakpoints;
use rustide_build::{BuildOptions, register_build, use_console_windows};
use rustide_call_stack_window::register_call_stack_window;
use rustide_code_coverage::{CodeCoverageOptions, register_code_coverage};
use rustide_commands::CommandOrigin;
use rustide_containers_window::register_containers_window;
use rustide_csharp::register_csharp;
use rustide_debug_adapter::{AdapterConnection, DebugAdapterError};
use rustide_debug_console::ConsoleWindowOpener;
use rustide_diagnostic_tools_window::register_diagnostic_tools_window;
use rustide_editor_view::{register_symbol_results_window, register_text_editor, use_inserted_file_picker};
use rustide_error_list_window::register_error_list_window;
use rustide_exception_settings_window::register_exception_settings_window;
use rustide_find_in_files::{FindInFiles, register_find_windows};
use rustide_git::{GitService, GitServiceOptions, register_git_changes_window, register_git_repository_window};
use rustide_go_to_all::GoToAll;
use rustide_immediate_window::register_immediate_window;
use rustide_memory_profiler_window::{MemoryProfilerService, register_memory_profiler};
use rustide_new_project::{ProjectCreationOptions, register_new_project, register_project_creation};
use rustide_output_window::OutputWindow;
use rustide_packages_window::{PackagesOptions, register_packages_window};
use rustide_platform::{can_show_console_window, local_state_folder, show_console_window, system_code_page, windows_bring_an_icon};
use rustide_processes_window::register_processes_window;
use rustide_project_properties::register_project_properties;
use rustide_quick_find::{register_quick_find, register_quick_find_options};
use rustide_solution_explorer::{SOLUTION_EXPLORER_WINDOW, SolutionExplorer};
use rustide_task_list_window::register_task_list_window;
use rustide_test_explorer::{TestExplorerOptions, register_test_explorer};
use rustide_text::TextEncoding;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentWell, ExitProgress, FloatingHost, LanguageHost, MainWindow, PathDialog, ProgramIcon,
    RecoveryService, RememberedWindows, SolutionDocuments, SolutionService, StatusMessage, SystemEncoding, UnsavedWork, WindowLayout, configuration_folder,
    exit_progress, exit_rustide, exit_rustide_unasked, install_key_bindings, program_window_options, register_application_menu_entry,
    register_docking_commands, register_documents_page, register_environment_general_page, register_mcp, register_recovery_page, register_shell_commands,
    register_shell_states, register_unfinished_saves,
};
use rustide_variables_window::register_variables_windows;
use rustide_workspace::{HostLaunchOptions, LanguageHostClient, MemoryProfiler};

use crate::{agent_access::follow_mcp_switch, announced_options::announce_options, taskbar_connection::connect_taskbar_button};

/// The environment variable that names the assets folder, overriding the one next to the executable.
const ASSETS_VARIABLE: &str = "RUSTIDE_ASSETS_PATH";

/// The size of the main window before it is maximized.
const INITIAL_SIZE: (f32, f32) = (1280.0, 800.0);

/// The services and built-in features of one running Rustide, with or without a window.
#[derive(Debug, Clone)]
pub struct Workbench {
    /// The open solution.
    pub solution: Entity<SolutionService>,
    /// The Solution Explorer.
    pub explorer: Entity<SolutionExplorer>,
    /// The tool windows and where they are.
    pub docking: Entity<DockingService>,
    /// The open documents.
    pub documents: Entity<DocumentWell>,
    /// The Git repository of the open solution.
    pub git: Entity<GitService>,
    /// The documents of the Memory Profiler.
    pub memory_profiler: Entity<MemoryProfilerService>,
}

impl Workbench {
    /// Sets up the services in `app`, registers every built-in command, state and feature, and binds the commands'
    /// shortcuts. The language host and the process of each build and of each run of tests are started with `host_options`, and the solution's Git
    /// repository is read as `git_options` say.
    ///
    /// # Errors
    ///
    /// Returns an error when a command or state is registered twice, which means this was called twice, or when the C#
    /// grammar and its highlight query do not load together.
    pub fn create_with_git(app: &mut App, host_options: HostLaunchOptions, git_options: GitServiceOptions) -> anyhow::Result<Self> {
        Self::create_with_build_options(app, host_options, git_options, convert::identity, real_profiler)
    }

    /// Sets up the services as [`Workbench::create_with_git`] does, with the debugger of each debugging session reached over the connection that `connect`
    /// returns, instead of the debugger that stands beside Rustide: for tests that start no real debugger. `connect` is called on a background thread, once
    /// for each session.
    ///
    /// Such a debugger makes up the numbers of its processes, and the Memory Profiler here reaches real ones. A test that takes snapshots uses
    /// [`Workbench::create_with_debugger_and_profiler`].
    ///
    /// # Errors
    ///
    /// Returns the error of [`Workbench::create_with_git`].
    pub fn create_with_debugger(
        app: &mut App,
        host_options: HostLaunchOptions,
        git_options: GitServiceOptions,
        connect: impl Fn() -> Result<AdapterConnection, DebugAdapterError> + Send + Sync + 'static,
    ) -> anyhow::Result<Self> {
        Self::create_with_build_options(app, host_options, git_options, |build_options| build_options.with_debugger_connection(connect), real_profiler)
    }

    /// Sets up the services as [`Workbench::create_with_debugger`] does, with the profiler that `start_profiler` returns in place of the one that reaches the
    /// programs of this computer, so that no made-up number of a process leads to a real one. It is called when the Memory Profiler is first needed.
    ///
    /// # Errors
    ///
    /// Returns the error of [`Workbench::create_with_git`].
    pub fn create_with_debugger_and_profiler(
        app: &mut App,
        host_options: HostLaunchOptions,
        git_options: GitServiceOptions,
        connect: impl Fn() -> Result<AdapterConnection, DebugAdapterError> + Send + Sync + 'static,
        start_profiler: impl FnOnce() -> MemoryProfiler + 'static,
    ) -> anyhow::Result<Self> {
        Self::create_with_build_options(app, host_options, git_options, |build_options| build_options.with_debugger_connection(connect), start_profiler)
    }

    /// Sets up the services as [`Workbench::create_with_git`] says, with builds, starts and debugging sessions run as `configure` makes of the options
    /// that this workbench would use, and with the profiler that `start_profiler` returns.
    #[expect(clippy::too_many_lines, reason = "every feature is registered here, one after the other, which reads best in order")]
    fn create_with_build_options(
        app: &mut App,
        host_options: HostLaunchOptions,
        git_options: GitServiceOptions,
        configure: impl FnOnce(BuildOptions) -> BuildOptions,
        start_profiler: impl FnOnce() -> MemoryProfiler + 'static,
    ) -> anyhow::Result<Self> {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        SystemEncoding::set(app, system_code_page().map_or(TextEncoding::Utf8, TextEncoding::of_code_page));
        LanguageHost::set(app, LanguageHostClient::start(host_options.clone()));
        let solution = app.new(|_| SolutionService::new(host_options.clone()));
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents)?;
        register_shell_states(app, &solution).map_err(|id| anyhow::anyhow!("the state {id} is registered twice"))?;
        register_unfinished_saves(app)?;
        register_mcp(app)?;
        announce_options(app)?;
        register_recovery_page(app)?;
        register_documents_page(app)?;
        let edge_share = ActiveTheme::of(app).metrics.side_pane_width_fraction;
        let floating_host = FloatingHost::of(app);
        let docking = app.new(|_| DockingService::new(edge_share).with_floating_host(floating_host));
        register_docking_commands(app, &docking)?;
        register_environment_general_page(app)?;
        register_application_menu_entry(app)?;
        let explorer = SolutionExplorer::create(&solution, app)?;
        SolutionExplorer::register_tool_window(&explorer, &docking, app)?;
        SolutionExplorer::register_options(app)?;
        register_text_editor(app)?;
        use_inserted_file_picker(app, Rc::new(|picker_app, take| PathDialog::File("Insert").ask(picker_app, take)));
        register_symbol_results_window(app, &docking)?;
        register_csharp(app)?;
        register_error_list_window(app, &solution, &docking)?;
        register_task_list_window(app, &solution, &documents, &docking)?;
        register_projects(app, &solution, &host_options)?;
        register_project_properties(app, &solution, &documents)?;
        let output_window = OutputWindow::create(app)?;
        OutputWindow::register_tool_window(&output_window, &docking, app)?;
        let configuration_folder = configuration_folder(app);
        let build_options =
            configure(BuildOptions::new(host_options.clone()).with_configuration_folder(configuration_folder.clone()).with_console_host(console_host()));
        register_build(app, &solution, &documents, &docking, build_options)?;
        register_breakpoints(app, &solution, &documents, &docking, configuration_folder)?;
        register_bookmarks(app, &documents, &docking)?;
        register_exception_settings_window(app, &docking)?;
        register_call_stack_window(app, &docking)?;
        register_processes_window(app, &docking)?;
        register_variables_windows(app, &documents, &docking)?;
        register_immediate_window(app, &docking)?;
        // It follows the debugging sessions by itself.
        register_diagnostic_tools_window(app, &docking)?;
        let memory_profiler = register_memory_profiler(app, &solution, &documents, start_profiler)?;
        let packages_options = PackagesOptions::new(host_options.clone());
        register_test_explorer(app, &solution, &docking, TestExplorerOptions::new(host_options))?;
        register_code_coverage(app, &solution, &documents, &docking, code_coverage_options(app))?;
        let find_in_files = FindInFiles::create(&solution, &documents, app)?;
        GoToAll::create(app, &solution, &documents)?;
        register_find_windows(&find_in_files, &docking, app)?;
        register_quick_find(app, &documents)?;
        register_quick_find_options(app)?;
        let git = GitService::create(git_options, &solution, &documents, app)?;
        register_git_changes_window(app, &git, &docking)?;
        register_git_repository_window(app, &git)?;
        register_containers_window(app, &docking)?;
        register_packages_window(app, &solution, &documents, &packages_options)?;
        let bound = install_key_bindings(app);
        tracing::debug!(bound, "key bindings installed");
        Ok(Self { solution, explorer, docking, documents, git, memory_profiler })
    }
}

/// Starts the profiler that reaches the programs of this computer.
fn real_profiler() -> MemoryProfiler {
    let profiler = MemoryProfiler::start(env::temp_dir());
    if let Some(folder) = local_state_folder() {
        profiler.set_default_storage_folder(folder.join("memory-snapshots"));
    }
    profiler
}

/// Registers what adds projects to the open solution of `solution` and creates new ones, with hosts that are started with `host_options`.
///
/// # Errors
///
/// Returns an error when something of it is registered already.
fn register_projects(app: &mut App, solution: &Entity<SolutionService>, host_options: &HostLaunchOptions) -> anyhow::Result<()> {
    register_new_project(app, solution, Rc::new(|picker_app, take| PathDialog::File("Add").ask(picker_app, take)))?;
    // Without a folder for settings, as in tests, nothing of this user is read and nothing is kept in the user's folders.
    let has_a_user = configuration_folder(app).is_some();
    let kept_folder = local_state_folder().filter(|_| has_a_user).map(|folder| folder.join("project-kinds"));
    let cache_folder = kept_folder.unwrap_or_else(|| env::temp_dir().join(unforeseen_folder_name()));
    let sdk_home = env::var_os("DOTNET_CLI_HOME").map(PathBuf::from).or_else(env::home_dir).filter(|_| has_a_user);
    let options = ProjectCreationOptions::new(host_options.clone(), cache_folder, sdk_home.map(|home| home.join(".templateengine")));
    let options = match env::home_dir().filter(|_| has_a_user) {
        Some(home) => options.with_projects_folder(home.join("source").join("repos")),
        None => options,
    };
    let options = match configuration_folder(app) {
        Some(folder) => options.with_choices_folder(folder),
        None => options,
    };
    register_project_creation(app, solution, &options)?;
    Ok(())
}

/// Returns where code coverage finds what it needs. Without a folder for settings, as in tests, nothing is kept in the user's folders.
fn code_coverage_options(app: &App) -> CodeCoverageOptions {
    let kept_folder = local_state_folder().filter(|_| configuration_folder(app).is_some());
    CodeCoverageOptions::from_environment(&kept_folder.unwrap_or_else(|| env::temp_dir().join(unforeseen_folder_name())))
}

/// Returns a name for a folder among those of other users' that none of them can know beforehand and prepare something in.
fn unforeseen_folder_name() -> String {
    let moment = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("rustide-project-kinds-{}-{}", process::id(), moment.as_nanos())
}

/// Returns where Rustide's console host stands, under which the console programs that it starts run: `rustide-cli` beside this executable, which may be
/// this executable itself (STARTBAR-023). `None` when the system does not tell where this executable is.
fn console_host() -> Option<PathBuf> {
    let executable = env::current_exe().ok()?;
    Some(executable.with_file_name(format!("rustide-cli{}", env::consts::EXE_SUFFIX)))
}

/// The name of the startup hook that moves a debugged program into its console window. It stands beside the language host, with which it is built.
const CONSOLE_HOOK: &str = "Rustide.ConsoleHook.dll";

/// Lets the console programs that are debugged in `app` have real windows, where the system has them (DEBUGRUN-140). The console host is `rustide-cli` beside
/// this executable, and the startup hook stands beside the language host. Only the two executables call this, before anything else is set up, so that no test
/// opens a window.
pub fn use_real_console_windows(app: &mut App) {
    if let Some((host, hook)) = console_window_files().filter(|_| can_show_console_window()) {
        use_console_windows(app, ConsoleWindowOpener::new(host, hook, show_console_window));
    }
}

/// Returns where the console host and the startup hook stand, as the scripts in `build/` put them; `None` when the system does not tell where this executable
/// is.
fn console_window_files() -> Option<(PathBuf, PathBuf)> {
    Some((console_host()?, HostLaunchOptions::from_environment().host_assembly_path().with_file_name(CONSOLE_HOOK)))
}

/// Starts the desktop Rustide in `app`: creates the workbench, listens for agents attaching while the user has MCP on (publishing where in `endpoint_file`),
/// and, once the tool windows are where they were when Rustide ran last ([`WindowLayout::loaded`]), opens the main window at `bounds` and `solution_path` when
/// given. Its Git repository is read as `git_options` say. An agent that cannot attach does not stop the start; the status bar says why. Closing the last
/// window does not end the process any more; only [`exit_rustide`] does, once every feature has finished.
///
/// # Errors
///
/// Returns the error of [`Workbench::create_with_git`].
pub fn start_desktop(
    app: &mut App,
    solution_path: Option<PathBuf>,
    endpoint_file: &Path,
    bounds: WindowBounds,
    git_options: GitServiceOptions,
) -> anyhow::Result<Workbench> {
    let workbench = Workbench::create_with_git(app, HostLaunchOptions::from_environment(), git_options)?;
    app.set_quit_mode(QuitMode::Explicit);
    WindowLayout::follow(app, &workbench.docking);
    SolutionDocuments::start(app, &workbench.solution, &workbench.documents);
    RememberedWindows::start(app);
    UnsavedWork::start(app, &workbench.solution, &workbench.documents);
    workbench.memory_profiler.update(app, |profiler, context| profiler.start(context));
    let layout_loaded = WindowLayout::loaded(app);
    // Read while the layout is, so that the main window hardly ever waits for it.
    let icon_loaded = if windows_bring_an_icon() { ProgramIcon::load(app, assets_folder()) } else { Task::ready(()) };
    let opened_workbench = workbench.clone();
    app.spawn(async move |task_app| {
        layout_loaded.await;
        icon_loaded.await;
        task_app.update(|loaded_app| {
            if exit_progress(loaded_app) != ExitProgress::Running {
                return;
            }
            open_main_window(loaded_app, &opened_workbench, bounds);
            if let Some(path) = solution_path {
                // A person has started Rustide with it (MCPOPTIONS-067).
                CommandDispatcher::run_for(loaded_app, CommandOrigin::User, |person_app| {
                    opened_workbench.solution.update(person_app, |service, context| service.open(path, context));
                });
            }
        });
    })
    .detach();
    let (client, answering) = start_automation(app);
    answering.detach();
    follow_mcp_switch(app, client, endpoint_file.to_path_buf());
    Ok(workbench)
}

/// Does what [`start_desktop`] does and brings Rustide to the front, or exits when it fails, so that no process is left that nobody sees (EXITING-001).
pub fn start_desktop_or_exit(app: &mut App, solution_path: Option<PathBuf>, endpoint_file: &Path, bounds: WindowBounds, git_options: GitServiceOptions) {
    match start_desktop(app, solution_path, endpoint_file, bounds, git_options) {
        Ok(_) => app.activate(true),
        Err(error) => {
            tracing::error!(%error, "Rustide could not start");
            exit_rustide(app);
        }
    }
}

/// Returns the bounds of a new main window: centered on the main display, maximized when `is_maximized`.
pub fn main_window_bounds(app: &App, is_maximized: bool) -> WindowBounds {
    let bounds = Bounds::centered(None, size(px(INITIAL_SIZE.0), px(INITIAL_SIZE.1)), app);
    if is_maximized { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) }
}

/// Opens the main window of `workbench` where it was when Rustide ran last ([`WindowLayout::main_window_bounds`]), or at `bounds`, with the Solution Explorer
/// holding the focus if it is docked there. Each time it becomes active, the state of the Git repository is read again (GITBASE-011). Rustide exits when the
/// window cannot be opened or is gone, however that came about, so that no process is left that nobody sees.
pub fn open_main_window(app: &mut App, workbench: &Workbench, bounds: WindowBounds) {
    let (kept_bounds, display_id) = WindowLayout::main_window_bounds(app, bounds);
    let options = WindowOptions { window_bounds: Some(kept_bounds), display_id, ..program_window_options(app) };
    let solution = workbench.solution.clone();
    let docking = workbench.docking.clone();
    let documents = workbench.documents.clone();
    let git = workbench.git.clone();
    let layout = workbench.docking.read(app).layout();
    let is_explorer_docked = workbench.docking.read(app).is_shown(SOLUTION_EXPLORER_WINDOW) && !layout.is_floating(SOLUTION_EXPLORER_WINDOW);
    let explorer_focus = is_explorer_docked.then(|| workbench.explorer.read(app).focus_handle(app));
    let opening = app.open_window(options, move |window, window_app| {
        let main_window = window_app.new(|context: &mut Context<'_, MainWindow>| {
            let activation = context.observe_window_activation(window, move |_, changed_window, window_context| {
                if changed_window.is_window_active() {
                    git.update(window_context, GitService::window_activated);
                }
            });
            activation.detach();
            WindowLayout::follow_main_window(window, kept_bounds, context);
            MainWindow::new(solution, docking, documents, window, context)
        });
        let focus = explorer_focus.unwrap_or_else(|| main_window.focus_handle(window_app));
        window.focus(&focus, window_app);
        main_window
    });
    app.spawn(async move |task_app| {
        let opened = opening.await;
        if let Ok(main_window) = &opened {
            WindowLayout::place_main_window(*main_window, task_app);
        }
        task_app.update(|opened_app| match opened {
            Ok(main_window) => {
                let main_window_id = main_window.window_id();
                let exit_with_it = opened_app.on_window_closed(move |closed_app, window_id| {
                    if window_id == main_window_id {
                        // Whoever was asked about unsaved changes has made Rustide exit already.
                        exit_rustide_unasked(closed_app);
                    }
                });
                exit_with_it.detach();
                connect_taskbar_button(main_window.into(), opened_app);
                RecoveryService::offer(opened_app);
            }
            Err(error) => {
                tracing::error!(%error, "the main window could not be opened");
                exit_rustide(opened_app);
            }
        });
    })
    .detach();
}

/// Returns the folder the assets are served from: the one `RUSTIDE_ASSETS_PATH` names, otherwise `assets` next to
/// the executable.
pub fn assets_folder() -> PathBuf {
    env::var_os(ASSETS_VARIABLE).map_or_else(
        || env::current_exe().ok().and_then(|executable| executable.parent().map(|folder| folder.join("assets"))).unwrap_or_else(|| PathBuf::from("assets")),
        PathBuf::from,
    )
}

#[cfg(test)]
#[path = "../tests/unit/workbench.rs"]
mod tests;
