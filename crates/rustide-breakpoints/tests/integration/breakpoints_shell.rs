//! [`BreakpointsShell`]: the shell with the text editor and the breakpoints in it, for the tests of specs/debugger/breakpoints.md.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Entity, TestAppContext, VisualTestContext, px, size};
use rustide_breakpoints::register_breakpoints;
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{LanguageSupport, register_language, register_text_editor};
use rustide_theme::{Theme, ThemeColor, ThemeColors};
use rustide_user_interface::{
    ActiveTheme, BreakpointService, CommandDispatcher, DockingService, DocumentWell, MainWindow, Setting, SettingsRegistry, SolutionService, StateRegistry,
    StatusMessage, install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states, to_color,
};
use rustide_workspace::{HostLaunchOptions, SourcePosition, fixtures::SolutionOnDisk};
use serde_json::Value;

/// The source file of the tests. A program can pause at each line that ends with a brace or a semicolon, as [`FakeStructureProvider`] says.
pub(crate) const CART: &str = "class Cart\n{\n    void Add()\n    {\n        count();\n\n        total();\n        done();\n    }\n}\n// end\n";

/// The shell with the text editor and the breakpoints.
pub(crate) struct BreakpointsShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The files, of which `Shop` is the folder of the open solution.
    pub(crate) files: SolutionOnDisk,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// The tool windows.
    docking: Entity<DockingService>,
}

impl BreakpointsShell {
    /// Sets up the shell with a solution open that has the file `Shop/Cart.cs` with [`CART`], which no editor shows yet.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::keeping_in(None)
    }

    /// Does what [`Self::new`] does, with the breakpoints kept in `folder`, or only in memory without one.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn keeping_in(folder: Option<PathBuf>) -> Result<Self, String> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, docking) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            register_csharp_stand_in(app);
            register_breakpoints(app, &solution, &documents, &docking, folder).map_err(|error| error.to_string())?;
            install_key_bindings(app);
            Ok::<_, String>((solution, documents, docking))
        })?;
        let files = SolutionOnDisk::new();
        files.write("Shop/Cart.cs", CART);
        let load = files.load();
        context.update(|app| solution.update(app, |service, service_context| service.open_load(load, service_context)));
        context.run_until_parked();
        Ok(Self { context, files, solution, documents, docking })
    }

    /// Opens the solution again, after it was closed.
    pub(crate) fn open_solution(&self) {
        let load = self.files.load();
        self.context.update(|app| self.solution.update(app, |service, service_context| service.open_load(load, service_context)));
        self.context.run_until_parked();
    }

    /// Returns the path of the file with [`CART`].
    pub(crate) fn cart(&self) -> PathBuf {
        self.files.path("Shop/Cart.cs")
    }

    /// Runs the command `id` with the arguments `pairs` on behalf of `origin`. What it started has not come to its end yet.
    pub(crate) fn start_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.context.update(|app| CommandDispatcher::run_for(app, origin, |run_app| CommandDispatcher::run(CommandId::new(id), &arguments, run_app)))
    }

    /// Runs the command `id` as [`Self::start_for`] does, and lets everything it started come to its end.
    pub(crate) fn run_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_for(origin, id, pairs);
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` as the user does.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.run_for(CommandOrigin::User, id, pairs)
    }

    /// Runs the command `id` on behalf of `origin`, which has every permission.
    pub(crate) fn run_permitted(&self, origin: CommandOrigin, id: &'static str) -> CommandOutcome {
        let names_on = self.context.read(|app| CommandDispatcher::permissions(app).iter().map(|permission| permission.name).collect());
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &CommandArguments::default(), app);
        let outcome = self.context.update(|app| CommandDispatcher::run_with_permissions(app, origin, names_on, run));
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` with the arguments `pairs` for an agent, to which the user has given exactly the permissions called `names_on`.
    pub(crate) fn run_as_agent(&self, names_on: &[&'static str], id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let given = names_on.iter().copied().collect();
        let run = |app: &mut App| CommandDispatcher::run(CommandId::new(id), &arguments, app);
        let outcome = self.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), given, run));
        self.context.run_until_parked();
        outcome
    }

    /// Returns the value of the state `state` as an agent reads it, or null when it is not registered.
    pub(crate) fn state_for_agent(&self, state: &str) -> Value {
        let read = |app: &mut App| StateRegistry::read(app, state);
        self.context.update(|app| CommandDispatcher::run_for(app, CommandOrigin::Agent(None), read)).unwrap_or_default()
    }

    /// Runs the command `id` for `line` of the file at `path`.
    pub(crate) fn run_at(&self, id: &'static str, path: &Path, line: u32) -> CommandOutcome {
        self.run(id, &[("file", &path.to_string_lossy()), ("line", &line.to_string())])
    }

    /// Sets a breakpoint on the part of `line` between the characters `from` and `to`, where the stand-in for the language finds only whole lines.
    pub(crate) fn set_on_part(&self, line: u32, from: u32, to: u32) {
        let place = |column| SourcePosition { line, column: Some(column) };
        self.context.update(|app| {
            if let Some(service) = BreakpointService::main(app) {
                service.update(app, |this, context| this.set(&self.cart(), place(from)..place(to), context));
            }
        });
        self.context.run_until_parked();
    }

    /// Opens the file with [`CART`] in the editor.
    pub(crate) fn open_cart(&self) {
        self.run("file.open-file", &[("path", &self.cart().to_string_lossy())]);
    }

    /// Puts the caret of the file with [`CART`] before the first place of `text` in it.
    pub(crate) fn put_caret(&self, text: &str) {
        let offset = CART.find(text).unwrap_or_default().to_string();
        self.run("editor.set-selection", &[("path", &self.cart().to_string_lossy()), ("anchor", &offset), ("head", &offset)]);
    }

    /// Returns the value of the state `state`, or null when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the breakpoints as the state lists them.
    pub(crate) fn breakpoints(&self) -> Vec<Value> {
        self.state("debug.breakpoints").get("breakpoints").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns what the rows of the Breakpoints window say in the column Name, with two spaces before those in a group.
    pub(crate) fn rows(&self) -> Vec<String> {
        let window = self.state("breakpoints.window");
        let name = |row: &Value| row.pointer("/texts/name").and_then(Value::as_str).unwrap_or_default().to_owned();
        let is_member = |row: &Value| row.get("level").and_then(Value::as_u64) == Some(1);
        let line = |row: &Value| if is_member(row) { format!("  {}", name(row)) } else { name(row) };
        window.get("rows").and_then(Value::as_array).into_iter().flatten().map(line).collect()
    }

    /// Returns the window that was opened last, which is that of a dialog when one is open.
    pub(crate) fn newest_window(&self) -> Option<VisualTestContext> {
        self.context.run_until_parked();
        self.context.windows().last().map(|handle| VisualTestContext::from_window(*handle, &self.context))
    }

    /// Returns the line of each breakpoint and whether it is enabled.
    pub(crate) fn lines(&self) -> Vec<(u64, bool)> {
        let field = |entry: &Value, name: &str| entry.get(name).cloned().unwrap_or_default();
        self.breakpoints().iter().map(|entry| (field(entry, "line").as_u64().unwrap_or_default(), field(entry, "isEnabled") == Value::Bool(true))).collect()
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns whether the command `id` is enabled, and whether menus list it.
    pub(crate) fn offers(&self, id: &'static str) -> (bool, bool) {
        self.context.read(|app| (CommandDispatcher::is_enabled(app, CommandId::new(id)), CommandDispatcher::is_visible(app, CommandId::new(id))))
    }

    /// Gives the setting `name` the value `value`, as the user chose it.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.context.run_until_parked();
    }

    /// Opens the main window with the file with [`CART`] in the editor, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        self.open_cart();
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        let (_, opened) = self.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
        opened.simulate_resize(size(px(1_600.0), px(1_000.0)));
        let mut window = opened.clone();
        window.update(|activated, _| activated.activate_window());
        draw(&mut window);
        window
    }
}

/// Lets everything that waits happen, and draws `window`.
pub(crate) fn draw(window: &mut VisualTestContext) {
    window.run_until_parked();
    window.update(|drawn, _| drawn.refresh());
    window.run_until_parked();
}

/// Returns how many shapes `window` paints in the color that `color` gives.
pub(crate) fn painted_count(window: &mut VisualTestContext, color: fn(&ThemeColors) -> ThemeColor) -> usize {
    let wanted = to_color(color(&Theme::dark().colors));
    window.update(|drawn, _| drawn.painted_quads()).iter().filter(|quad| quad.background.as_solid() == Some(wanted)).count()
}

/// Registers what knows the statements of files whose names end in `.cs`.
fn register_csharp_stand_in(app: &mut App) {
    register_language(
        app,
        LanguageSupport {
            can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
            structure_provider: Some(Arc::new(FakeStructureProvider)),
            line_comment: None,
            classifier: None,
            language_service: None,
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        },
    );
}
