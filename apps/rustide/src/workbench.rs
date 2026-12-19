//! The [`Workbench`] type: the services and built-in features of one running Rustide.

use std::{
    env,
    path::{Path, PathBuf},
};

use gpui::{App, AppContext as _, Bounds, Context, Entity, Focusable as _, QuitMode, WindowBounds, WindowOptions, px, size};
use rustide_automation::{listen_for_automation, start_automation};
use rustide_build::{BuildOptions, register_build};
use rustide_csharp::register_csharp;
use rustide_editor_view::register_text_editor;
use rustide_error_list_window::register_error_list_window;
use rustide_find_in_files::FindInFiles;
use rustide_git::{GitService, GitServiceOptions};
use rustide_output_window::OutputWindow;
use rustide_solution_explorer::SolutionExplorer;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DockingService, DocumentWell, LanguageHost, MainWindow, SolutionService, StatusMessage, exit_rustide, install_key_bindings,
    register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, LanguageHostClient};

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
}

impl Workbench {
    /// Sets up the services in `app`, registers every built-in command, state and feature, and binds the commands'
    /// shortcuts. The language host and the process of each build are started with `host_options`, and the solution's Git repository is read as `git_options`
    /// say.
    ///
    /// # Errors
    ///
    /// Returns an error when a command or state is registered twice, which means this was called twice, or when the C#
    /// grammar and its highlight query do not load together.
    pub fn create_with_git(app: &mut App, host_options: HostLaunchOptions, git_options: GitServiceOptions) -> anyhow::Result<Self> {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        LanguageHost::set(app, LanguageHostClient::start(host_options.clone()));
        let solution = app.new(|_| SolutionService::new(host_options.clone()));
        let documents = app.new(|_| DocumentWell::new());
        register_shell_commands(app, &solution, &documents)?;
        register_shell_states(app, &solution).map_err(|id| anyhow::anyhow!("the state {id} is registered twice"))?;
        let edge_share = ActiveTheme::of(app).metrics.side_pane_width_fraction;
        let docking = app.new(|_| DockingService::new(edge_share));
        register_docking_commands(app, &docking)?;
        let explorer = SolutionExplorer::create(&solution, app)?;
        SolutionExplorer::register_tool_window(&explorer, &docking, app)?;
        register_text_editor(app)?;
        register_csharp(app)?;
        register_error_list_window(app, &solution, &docking)?;
        let output_window = OutputWindow::create(app)?;
        OutputWindow::register_tool_window(&output_window, &docking, app)?;
        register_build(app, &solution, &documents, &docking, BuildOptions::new(host_options))?;
        FindInFiles::create(&solution, &documents, app)?;
        let git = GitService::create(git_options, &solution, &documents, app)?;
        let bound = install_key_bindings(app);
        tracing::debug!(bound, "key bindings installed");
        Ok(Self { solution, explorer, docking, documents, git })
    }
}

/// Starts the desktop Rustide in `app`: creates the workbench, opens the main window at `bounds`, listens for agents
/// attaching (publishing where in `endpoint_file`), and opens `solution_path` when given. Its Git repository is read as
/// `git_options` say. An agent that cannot attach does not stop the start; it is logged. Closing the last window does not end the process any more; only
/// [`exit_rustide`] does, once every feature has finished.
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
    open_main_window(app, &workbench, bounds);
    let (client, answering) = start_automation(app);
    answering.detach();
    match listen_for_automation(client).and_then(|endpoint| endpoint.write(endpoint_file)) {
        Ok(()) => tracing::debug!(file = %endpoint_file.display(), "listening for automation"),
        Err(error) => tracing::warn!(%error, "agents cannot attach to this Rustide"),
    }
    if let Some(path) = solution_path {
        workbench.solution.update(app, |service, context| service.open(path, context));
    }
    Ok(workbench)
}

/// Returns the bounds of a new main window: centered on the main display, maximized when `is_maximized`.
pub fn main_window_bounds(app: &App, is_maximized: bool) -> WindowBounds {
    let bounds = Bounds::centered(None, size(px(INITIAL_SIZE.0), px(INITIAL_SIZE.1)), app);
    if is_maximized { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) }
}

/// Opens the main window of `workbench` at `bounds`, with the Solution Explorer holding the focus. Each time it becomes active, the state of the Git
/// repository is read again (GITBASE-011). Rustide exits when the window cannot be opened or is gone, however that came about, so that no process is left
/// that nobody sees.
pub fn open_main_window(app: &mut App, workbench: &Workbench, bounds: WindowBounds) {
    let options = WindowOptions { window_bounds: Some(bounds), ..WindowOptions::default() };
    let solution = workbench.solution.clone();
    let docking = workbench.docking.clone();
    let documents = workbench.documents.clone();
    let git = workbench.git.clone();
    let explorer_focus = workbench.explorer.read(app).focus_handle(app);
    let opening = app.open_window(options, move |window, window_app| {
        window.focus(&explorer_focus, window_app);
        window_app.new(|context: &mut Context<'_, MainWindow>| {
            let activation = context.observe_window_activation(window, move |_, changed_window, window_context| {
                if changed_window.is_window_active() {
                    git.update(window_context, GitService::window_activated);
                }
            });
            activation.detach();
            MainWindow::new(solution, docking, documents, window, context)
        })
    });
    app.spawn(async move |task_app| {
        let opened = opening.await;
        task_app.update(|opened_app| match opened {
            Ok(main_window) => {
                let main_window_id = main_window.window_id();
                let exit_with_it = opened_app.on_window_closed(move |closed_app, window_id| {
                    if window_id == main_window_id {
                        exit_rustide(closed_app);
                    }
                });
                exit_with_it.detach();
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
