//! Add Watch in the context menu of the editor (VARIABLES-081, VARIABLES-134).

use std::{borrow::Cow, rc::Rc, sync::Arc};

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, MenuItem};
use rustide_editor::{StructureProvider, place_at_hand};
use rustide_editor_view::EDITOR_WATCH_ROWS;
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, DebugPhase, DebugService, RUN_PROGRAMS, RegistrationError, StatusMessage, register_menu_group_rows, show_tool_window,
};
use rustide_workspace::LONGEST_WATCH;

use crate::{variables_service::VariablesService, watch_commands::RUNS_PROGRAM, watch_number::WatchNumber};

/// Adds what is selected in the editor, or the expression at the caret, to Watch 1.
const ADD_WATCH: CommandId = CommandId::new("editor.add-watch");

/// The row below it, which belongs to the debugger's own menu.
const QUICK_WATCH: CommandId = CommandId::new("debug.quick-watch");

/// Why nothing is added where the text has no word.
const NO_EXPRESSION: &str = "There is no expression here that could be watched.";

/// What is watched of a text.
enum WatchedText {
    /// This text, which is selected.
    Selected(String),
    /// What ends with the word at the caret.
    AtWord {
        /// The text.
        snapshot: TextSnapshot,
        /// Where the word begins.
        start: ByteOffset,
        /// The word, for a text whose syntax does not tell more.
        word: String,
        /// What knows the syntax, if anything does.
        provider: Option<Arc<dyn StructureProvider>>,
    },
}

/// Registers the command, which adds to the watches of `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_editor_command(app: &mut App, service: &Entity<VariablesService>) -> Result<(), CommandError> {
    let adding = service.clone();
    let command = Command::new(ADD_WATCH, "Add Watch").with_icon("quick-watch").with_agent_access(RUNS_PROGRAM);
    CommandDispatcher::register(app, command, Some(Rc::new(move |_, handler_app| add_from_editor(&adding, handler_app))))?;
    CommandDispatcher::set_enablement(app, ADD_WATCH, Rc::new(|enabled_app| DebugService::phase(enabled_app) == DebugPhase::Paused));
    Ok(())
}

/// Puts the row of the command and that of Quick Watch into the context menu of the editor, where they are during a session only.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateGroup`] when a feature gives these rows already.
pub(crate) fn register_editor_rows(app: &mut App) -> Result<(), RegistrationError> {
    let rows = |menu_app: &App| {
        let is_session = DebugService::phase(menu_app).is_session();
        if is_session { vec![MenuItem::Command(ADD_WATCH), MenuItem::Command(QUICK_WATCH)] } else { Vec::new() }
    };
    register_menu_group_rows(app, EDITOR_WATCH_ROWS, Rc::new(rows))
}

/// Adds what is selected in the text with the keyboard, or the expression that ends with the word at the caret, to Watch 1. The syntax of the text is looked at
/// in the background, and what goes wrong from then on is told in the status bar.
///
/// # Errors
///
/// Returns why nothing is added: there is no text or no word, an agent may not use the file, or what is selected cannot be a watch.
fn add_from_editor(service: &Entity<VariablesService>, app: &mut App) -> Result<(), String> {
    let (snapshot, start, word, provider) = match watched_text(service, app)? {
        WatchedText::Selected(text) => return add_and_show(service, &text, app),
        WatchedText::AtWord { snapshot, start, word, provider } => (snapshot, start, word, provider),
    };
    let Some(provider) = provider else { return add_and_show(service, &word, app) };
    let finding = app.background_executor().spawn(async move {
        let range = provider.expression_at(&snapshot, start)?;
        snapshot.text_in(range).ok().map(Cow::into_owned)
    });
    let (adding, origin) = (service.clone(), CommandDispatcher::origin(app));
    app.spawn(async move |task_app| {
        let expression = finding.await.unwrap_or(word);
        task_app.update(|added_app| {
            let allowed = AgentPermissions::check_going_on_for(added_app, origin, &[&RUN_PROGRAMS]);
            let added = allowed.and_then(|()| CommandDispatcher::run_for(added_app, origin, |origin_app| add_and_show(&adding, &expression, origin_app)));
            if let Err(reason) = added {
                StatusMessage::set(added_app, reason);
            }
        });
    })
    .detach();
    Ok(())
}

/// Returns what is to be watched of the text with the keyboard.
///
/// # Errors
///
/// Returns that there is no text or no word, or that an agent may not use the file.
fn watched_text(service: &Entity<VariablesService>, app: &App) -> Result<WatchedText, String> {
    let entry = service.read(app).documents.read(app).active_view(app).ok_or("No document is open.")?;
    let surface = entry.text_surface(app)?.ok_or("The document has no text.")?;
    let snapshot = surface.text_snapshot(app).ok_or("The document has no text.")?;
    if let Some(selected) = surface.selected_range(app).filter(|range| !range.is_empty()) {
        return snapshot.text_in(selected).map(|text| WatchedText::Selected(text.into_owned())).map_err(|error| error.to_string());
    }
    let caret = snapshot.position_of(surface.caret(app).ok_or(NO_EXPRESSION)?);
    let place = place_at_hand(&snapshot, (caret, caret), LONGEST_WATCH).ok_or(NO_EXPRESSION)?;
    let word = snapshot.text_in(place.clone()).map_err(|error| error.to_string())?.into_owned();
    Ok(WatchedText::AtWord { start: place.start, word, provider: surface.structure_provider(app), snapshot })
}

/// Adds `text` to Watch 1 and brings that window into view with the focus.
///
/// # Errors
///
/// Returns why it was not added, or why the window cannot be shown.
fn add_and_show(service: &Entity<VariablesService>, text: &str, app: &mut App) -> Result<(), String> {
    let number = WatchNumber::default();
    let docking = service.update(app, |this, context| {
        this.add_watch(number, text, None, context)?;
        Ok::<_, String>(this.watches.services.as_ref().map(|services| services.docking.clone()))
    })?;
    // The windows are shown while nothing of theirs is being changed.
    docking.map_or(Ok(()), |docking| show_tool_window(&docking, number.tool_window(), app))
}
