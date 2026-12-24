//! [`ExceptionShell`]: the shell with the window Exception Settings in it, for the tests of specs/debugger/running-and-stepping.md, DEBUGRUN-064 to
//! DEBUGRUN-069.

use std::path::PathBuf;

use gpui::{AppContext as _, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_exception_settings_window::register_exception_settings_window;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentWell, MainWindow, Setting, SettingsRegistry, SolutionService, StateRegistry, StatusMessage,
    install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

/// The shell with the window.
pub(crate) struct ExceptionShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The solution, which is not open.
    solution: Entity<SolutionService>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The documents, of which there are none.
    documents: Entity<DocumentWell>,
}

impl ExceptionShell {
    /// Sets up the shell with the window registered and not shown, when the settings have `choices` as `debug.exceptions` already.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_choices(choices: Option<Value>) -> Result<Self, String> {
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
            if let Some(chosen) = choices {
                SettingsRegistry::set(app, &setting("debug.exceptions"), chosen);
            }
            register_exception_settings_window(app, &docking).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents, docking))
        })?;
        Ok(Self { context, solution, docking, documents })
    }

    /// Sets up the shell with nothing chosen yet.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_choices(None)
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Returns why the command `id` with the arguments `pairs` was refused, or an empty text when it was not.
    pub(crate) fn refusal(&self, id: &'static str, pairs: &[(&str, &str)]) -> String {
        match self.run(id, pairs) {
            CommandOutcome::Failed { message } => message,
            CommandOutcome::Completed
            | CommandOutcome::Started { .. }
            | CommandOutcome::Asked { .. }
            | CommandOutcome::NotImplemented { .. }
            | CommandOutcome::Unknown => String::new(),
        }
    }

    /// Returns whether the command `id` is enabled.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns the value of the setting `name` as the settings hold it, or null while the user has chosen nothing.
    pub(crate) fn setting(&self, name: &'static str) -> Value {
        self.context.read(|app| SettingsRegistry::get(app, &setting(name)))
    }

    /// Gives the setting `name` the value `value`, as another part of Rustide does.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        self.context.update(|app| SettingsRegistry::set(app, &setting(name), value));
        self.context.run_until_parked();
    }

    /// Returns the state `debug.exception-settings`' only group.
    pub(crate) fn group(&self) -> Value {
        let state = self.context.read(|app| StateRegistry::read(app, "debug.exception-settings")).unwrap_or_default();
        state.pointer("/groups/0").cloned().unwrap_or_default()
    }

    /// Returns the types of that group for which `field` is true.
    pub(crate) fn types_with(&self, field: &str) -> Vec<String> {
        let types = self.group().get("types").and_then(Value::as_array).cloned().unwrap_or_default();
        types.iter().filter(|listed| listed.get(field) == Some(&json!(true))).map(|listed| text_in(listed, "type")).collect()
    }

    /// Returns the field `field` of the state of the window, or null.
    pub(crate) fn window_state(&self, field: &str) -> Value {
        let state = self.context.read(|app| StateRegistry::read(app, "exception-settings.window")).unwrap_or_default();
        state.get(field).cloned().unwrap_or_default()
    }

    /// Returns the rows on the screen, top down.
    pub(crate) fn rows(&self) -> Vec<Value> {
        self.window_state("rows").as_array().cloned().unwrap_or_default()
    }

    /// Returns what the first column of each row on the screen says.
    pub(crate) fn row_texts(&self) -> Vec<String> {
        self.rows().iter().map(|row| text_in(row, "break-when-thrown")).collect()
    }

    /// Returns what the commands call the selected row on the screen: its type or its group.
    pub(crate) fn selected(&self) -> Option<String> {
        let selected = self.rows().into_iter().find(|row| row.get("isSelected") == Some(&json!(true)))?;
        Some(text_in(&selected, if selected.get("type").is_some() { "type" } else { "group" }))
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Opens the main window, with every command's shortcut bound, shows Exception Settings in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(2_000.0), px(1_600.0)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run("view.exception-settings", &[]);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }
}

/// Returns the setting `name` as it stands in the settings file.
fn setting(name: &'static str) -> Setting<Value> {
    Setting { name, default: Value::Null, description: "" }
}

/// Returns the text in the field `field` of `value`, or the empty text.
pub(crate) fn text_in(value: &Value, field: &str) -> String {
    value.get(field).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Presses `button` on the middle of the element with the debug selector `selector`.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
pub(crate) fn press_on(window: &mut VisualTestContext, selector: &str, button: MouseButton, click_count: usize) {
    let name: &'static str = Box::leak(selector.to_owned().into_boxed_str());
    let position = window.debug_bounds(name).unwrap_or_else(|| panic!("{selector} is not drawn")).center();
    window.simulate_event(MouseDownEvent { button, position, modifiers: Modifiers::none(), click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers: Modifiers::none(), click_count });
    window.run_until_parked();
}

/// Clicks the middle of the element with the debug selector `selector`.
pub(crate) fn click(window: &mut VisualTestContext, selector: &str) {
    press_on(window, selector, MouseButton::Left, 1);
}
