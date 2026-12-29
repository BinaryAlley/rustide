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

use crate::{quick_watch_commands::QUICK_WATCH, variables_service::VariablesService, watch_commands::RUNS_PROGRAM, watch_number::WatchNumber};

/// Adds what is selected in the editor, or the expression at the caret, to Watch 1.
const ADD_WATCH: CommandId = CommandId::new("editor.add-watch");

/// Why nothing is added where the text has no word.
const NO_EXPRESSION: &str = "There is no expression here that could be watched.";

/// What is watched of a text.
pub(crate) enum WatchedText {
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
    let watched = watched_text(service, app)?.ok_or(NO_EXPRESSION)?;
    let adding = service.clone();
    use_watched_text(watched, move |text, added_app| add_and_show(&adding, text, added_app), app)
}

/// Gives the expression that `watched` is to `take`, at once, or after its syntax was looked at in the background: then on behalf of whoever asked, and only
/// when an agent may still run programs (MCPOPTIONS-041). What goes wrong then is told in the status bar.
///
/// # Errors
///
/// Returns what `take` returns when it is called at once.
pub(crate) fn use_watched_text(watched: WatchedText, take: impl FnOnce(&str, &mut App) -> Result<(), String> + 'static, app: &mut App) -> Result<(), String> {
    let (snapshot, start, word, provider) = match watched {
        WatchedText::Selected(text) => return take(&text, app),
        WatchedText::AtWord { snapshot, start, word, provider } => (snapshot, start, word, provider),
    };
    let Some(provider) = provider else { return take(&word, app) };
    let finding = app.background_executor().spawn(async move {
        let range = provider.expression_at(&snapshot, start)?;
        snapshot.text_in(range).ok().map(Cow::into_owned)
    });
    let origin = CommandDispatcher::origin(app);
    app.spawn(async move |task_app| {
        let expression = finding.await.unwrap_or(word);
        task_app.update(|working_app| {
            let allowed = AgentPermissions::check_going_on_for(working_app, origin, &[&RUN_PROGRAMS]);
            let taken = allowed.and_then(|()| CommandDispatcher::run_for(working_app, origin, |origin_app| take(&expression, origin_app)));
            if let Err(reason) = taken {
                StatusMessage::set(working_app, reason);
            }
        });
    })
    .detach();
    Ok(())
}

/// Returns what is to be watched of the text with the keyboard; `None` when there is no text or no word.
///
/// # Errors
///
/// Returns that an agent may not use the file.
pub(crate) fn watched_text(service: &Entity<VariablesService>, app: &App) -> Result<Option<WatchedText>, String> {
    let Some(entry) = service.read(app).documents.read(app).active_view(app) else { return Ok(None) };
    let Some(surface) = entry.text_surface(app)? else { return Ok(None) };
    let Some(snapshot) = surface.text_snapshot(app) else { return Ok(None) };
    if let Some(selected) = surface.selected_range(app).filter(|range| !range.is_empty()) {
        return snapshot.text_in(selected).map(|text| Some(WatchedText::Selected(text.into_owned()))).map_err(|error| error.to_string());
    }
    let caret = surface.caret(app).map(|caret| snapshot.position_of(caret));
    let Some(place) = caret.and_then(|caret| place_at_hand(&snapshot, (caret, caret), LONGEST_WATCH)) else { return Ok(None) };
    let word = snapshot.text_in(place.clone()).map_err(|error| error.to_string())?.into_owned();
    Ok(Some(WatchedText::AtWord { start: place.start, word, provider: surface.structure_provider(app), snapshot }))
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
