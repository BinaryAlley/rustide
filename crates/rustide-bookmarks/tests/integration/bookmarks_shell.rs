//! [`BookmarksShell`]: the shell with the text editor and the bookmarks in it, for the tests of specs/editor/bookmarks.md.

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
use rustide_bookmarks::register_bookmarks;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor_view::register_text_editor;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentWell, MainWindow, SolutionService, SolutionState, StateRegistry, StatusMessage,
    install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::Value;

/// The source file of the tests. The first character of line 5 that is not white space is in column 9, and line 6 is empty.
pub(crate) const CART: &str = "class Cart\n{\n    void Add()\n    {\n        count();\n\n        total();\n        done();\n    }\n}\n// end\n";

/// The shell with the text editor and the bookmarks.
pub(crate) struct BookmarksShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The files, of which `Shop` is the folder of the open solution.
    pub(crate) files: SolutionOnDisk,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The tool windows.
    docking: Entity<DockingService>,
}

impl BookmarksShell {
    /// Sets up the shell with a solution open that has the files `Shop/Cart.cs` and `Shop/Order.cs` with [`CART`], which no editor shows yet.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let files = SolutionOnDisk::new();
        files.write("Shop/Cart.cs", CART);
        files.write("Shop/Order.cs", CART);
        let shell = Self::without_solution(files)?;
        shell.open_solution();
        Ok(shell)
    }

    /// Sets up the shell with no solution open, beside `files`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn without_solution(files: SolutionOnDisk) -> Result<Self, String> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, docking) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            SolutionState::start(app, Some(files.key_folder()));
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            register_bookmarks(app, &documents, &docking).map_err(|error| error.to_string())?;
            install_key_bindings(app);
            Ok::<_, String>((solution, documents, docking))
        })?;
        Ok(Self { context, files, solution, documents, docking })
    }

    /// Opens the solution without waiting for what it kept.
    pub(crate) fn begin_opening(&self) {
        let load = self.files.load();
        self.context.update(|app| self.solution.update(app, |service, service_context| service.open_load(load, service_context)));
        // The bookmarks are asked for as soon as the folder of the solution is known.
        while self.context.read(SolutionState::folder).is_none() && self.context.executor().tick() {}
    }

    /// Opens the solution.
    pub(crate) fn open_solution(&self) {
        self.begin_opening();
        self.context.run_until_parked();
    }

    /// Returns the path of the file `name` in the solution's folder.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.files.path(&format!("Shop/{name}"))
    }

    /// Runs the command `id` with the arguments `pairs` for an agent, to which the user has given exactly the permissions called `names_on`.
    pub(crate) fn run_as_agent(&self, names_on: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = arguments_of(pairs);
        let given = names_on.iter().copied().collect();
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
        let outcome = self.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), given, run));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` with the arguments `pairs` as the user does, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments_of(pairs), app));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` for `line` of the file `name`.
    pub(crate) fn run_at(&self, id: &'static str, name: &str, line: u32) -> CommandOutcome {
        self.run(id, &[("file", &self.path(name).to_string_lossy()), ("line", &line.to_string())])
    }

    /// Sets a bookmark on each of `lines` of the file `name`, which have none.
    pub(crate) fn set(&self, name: &str, lines: &[u32]) {
        for line in lines {
            assert_eq!(self.run_at("edit.toggle-bookmark", name, *line), CommandOutcome::Completed);
        }
    }

    /// Opens the file `name` in the editor.
    pub(crate) fn open(&self, name: &str) {
        self.run("file.open-file", &[("path", &self.path(name).to_string_lossy())]);
    }

    /// Selects the text of the file `name` between the byte offsets `anchor` and `head`.
    pub(crate) fn select(&self, name: &str, anchor: usize, head: usize) {
        let (path, anchor, head) = (self.path(name).to_string_lossy().into_owned(), anchor.to_string(), head.to_string());
        self.run("editor.set-selection", &[("path", &path), ("anchor", &anchor), ("head", &head)]);
    }

    /// Puts the caret of the file `name`, which has [`CART`], before the first place of `text` in it.
    pub(crate) fn put_caret(&self, name: &str, text: &str) {
        let offset = CART.find(text).unwrap_or_default();
        self.select(name, offset, offset);
    }

    /// Returns the value of the state `state`, or null when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the value of the state `state` as an agent reads it, or null when it is not registered.
    pub(crate) fn state_for_agent(&self, state: &str) -> Value {
        let read = |app: &mut App| StateRegistry::read(app, state);
        self.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read)).unwrap_or_default()
    }

    /// Returns the name and the line of each bookmark, in order.
    pub(crate) fn bookmarks(&self) -> Vec<(String, u64)> {
        let state = self.state("editor.bookmarks");
        let entry = |value: &Value| {
            let name = value.get("name").and_then(Value::as_str).unwrap_or_default();
            (name.to_owned(), value.get("line").and_then(Value::as_u64).unwrap_or_default())
        };
        state.get("bookmarks").and_then(Value::as_array).into_iter().flatten().map(entry).collect()
    }

    /// Returns the line of each bookmark, in order.
    pub(crate) fn lines(&self) -> Vec<u64> {
        self.bookmarks().into_iter().map(|(_, line)| line).collect()
    }

    /// Returns whether each bookmark is on, in order.
    pub(crate) fn enabled(&self) -> Vec<bool> {
        let state = self.state("editor.bookmarks");
        let entries = state.get("bookmarks").and_then(Value::as_array).into_iter().flatten();
        entries.map(|value| value.get("isEnabled") == Some(&Value::Bool(true))).collect()
    }

    /// Returns the name of the file and the line of the caret in the active document.
    pub(crate) fn caret(&self) -> Option<(String, usize)> {
        self.context.read(|app| {
            let entry = self.documents.read(app).active_view(app)?;
            let surface = entry.text_surface(app).ok()??;
            let line = surface.text_snapshot(app)?.position_of(surface.caret(app)?).line.get();
            Some((Path::file_name(entry.path())?.to_string_lossy().into_owned(), line.saturating_add(1)))
        })
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns whether the command `id` is enabled, and what it is called now.
    pub(crate) fn offers(&self, id: &'static str) -> (bool, String) {
        self.context.read(|app| {
            let command = CommandId::new(id);
            (CommandDispatcher::is_enabled(app, command), CommandDispatcher::label(app, command).to_string())
        })
    }

    /// Opens the main window, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        let (_, opened) = self.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
        opened.simulate_resize(size(px(1_600.0), px(1_000.0)));
        let mut window = opened.clone();
        window.update(|activated, _| activated.activate_window());
        draw(&mut window);
        window
    }
}

/// Returns the arguments with the names and values `pairs`.
fn arguments_of(pairs: &[(&str, &str)]) -> CommandArguments {
    pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value))
}

/// Lets everything that waits happen, and draws `window`.
pub(crate) fn draw(window: &mut VisualTestContext) {
    window.run_until_parked();
    window.update(|drawn, _| drawn.refresh());
    window.run_until_parked();
}
