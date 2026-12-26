//! The [`ImmediateWindow`] type and its registration (specs/debugger/immediate.md).

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, Styled as _, Window, div};
use rustide_commands::{Command, CommandId};
use rustide_user_interface::{
    AgentPermissions, DefaultPlace, DockingService, GroupPlace, READ_PROGRAM_OUTPUT, RegistrationError, StatePart, StateRegistry, ToolWindowEntry,
    ToolWindowId, menu_rows_state, register_tool_window, tool_window,
};
use serde_json::{Map, Value, json};

use crate::{
    immediate_service::ImmediateService,
    sheet::SheetLine,
    window_commands::{COPY, CUT, PASTE, SELECT_ALL, context_menu, register_commands},
};

/// The Immediate window's tool window identifier.
pub const IMMEDIATE_WINDOW: ToolWindowId = ToolWindowId::new("immediate");

/// Where its tab stands among those below the documents.
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(170));

/// The rows of the Edit menu that act on the text while the window is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[
    (CommandId::new("edit.cut"), CUT),
    (CommandId::new("edit.copy"), COPY),
    (CommandId::new("edit.paste"), PASTE),
    (CommandId::new("edit.select-all"), SELECT_ALL),
];

/// What the state `debug.immediate` holds, for whoever reads it.
const STATE_DESCRIPTION: &str = "The Immediate window: what was run in the paused program and the answers, as lines with their text, their kind (input, answer, error for the debugger's words when it refused, or message for a sentence of Rustide's own), the number of the input that they belong to and whether that came from an AI agent. Also the number of all lines and of the older ones that are not kept, the text of the last line, which the user types in, whether an answer is awaited, and the context menu. What the program holds is kept from AI agents without a permission: withheld says so instead and names it.";

/// Adds the Immediate window to `app`: its commands, the state `debug.immediate`, and the tool window in `docking`, which Debug > Windows > Immediate shows.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_immediate_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let service = app.new(ImmediateService::new);
    register_commands(app, &service)?;
    let window = app.new(|context| ImmediateWindow::new(&service, docking, context));
    let shown = window.clone();
    StateRegistry::register_long(app, "debug.immediate", STATE_DESCRIPTION, Rc::new(move |reader_app, part| shown.read(reader_app).state(part, reader_app)))
        .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = tool_window(ToolWindowEntry::new("Immediate Window", &window, app), PLACE).closed_at_first().with_edit_commands(EDIT_COMMANDS);
    let show_command = Command::new(CommandId::new("view.immediate"), "Immediate")
        .with_icon("immediate-window")
        .with_shortcut("Ctrl+D, I")
        .with_more_shortcuts(&["Ctrl+Alt+I"]);
    register_tool_window(app, docking, IMMEDIATE_WINDOW, entry, show_command)?;
    Ok(())
}

/// The Immediate window. Its text belongs to the [`ImmediateService`], so the window only draws that and turns the mouse and the keys into changes of it.
#[derive(Debug)]
pub(crate) struct ImmediateWindow {
    /// The text and what is run.
    pub(crate) service: Entity<ImmediateService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The focus handle of the window.
    pub(crate) focus_handle: FocusHandle,
}

impl ImmediateWindow {
    /// Creates the window that shows the text of `service`.
    fn new(service: &Entity<ImmediateService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        Self { service: service.clone(), docking: docking.clone(), focus_handle: context.focus_handle() }
    }

    /// Returns what a person sees of the window, with the lines of `part` (IMMEDIATE-021). What the program holds is withheld from an agent that may not read
    /// what a program writes, with every number that tells how much there is (IMMEDIATE-023).
    fn state(&self, part: StatePart, app: &App) -> Value {
        let mut state = Map::new();
        state.insert("isShown".to_owned(), json!(self.docking.read(app).is_shown(IMMEDIATE_WINDOW)));
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            state.insert("withheld".to_owned(), json!(withheld));
            return Value::Object(state);
        }
        let service = self.service.read(app);
        let sheet = service.sheet();
        state.insert("lines".to_owned(), Value::Array(part.read_items(sheet.lines_from(part.start()).map(line_state))));
        state.insert("lineCount".to_owned(), json!(sheet.last_index()));
        state.insert("firstLine".to_owned(), json!(part.start()));
        state.insert("removedLineCount".to_owned(), json!(sheet.removed_count()));
        state.insert("lastLine".to_owned(), json!(sheet.last_line()));
        state.insert("isEvaluating".to_owned(), json!(service.is_evaluating()));
        state.insert("contextMenu".to_owned(), menu_rows_state(&context_menu(), app));
        state.insert("isContextMenuOpen".to_owned(), json!(false));
        Value::Object(state)
    }
}

impl Focusable for ImmediateWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ImmediateWindow {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().id("immediate-window").track_focus(&self.focus_handle).size_full()
    }
}

/// Returns `line` as state.
fn line_state(line: &SheetLine) -> Value {
    json!({"text": line.text, "kind": line.kind.name(), "input": line.input.number, "isFromAgent": line.input.is_from_agent})
}
