//! The state `debug.breakpoint-settings`: the open boxes Breakpoint Settings (BREAKPOINT-103, BREAKPOINT-104).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_user_interface::{DocumentEntry, DocumentWell, FileAccess, ListedBreakpoint, RegistrationError, StateRegistry};
use serde_json::{Map, Value, json};

use crate::{
    settings_box::{ShownCondition, ShownMessage},
    settings_box_commands::box_in,
};

/// Returns the state for whoever reads it now.
fn state_of(documents: &Entity<DocumentWell>, app: &App) -> Value {
    let access = FileAccess::now(app);
    // An agent is not told of the box of a file that it may not use.
    let usable = documents.read(app).documents().into_iter().filter(|entry| entry.check_access(app).is_ok());
    let boxes: Vec<Value> = usable.filter_map(|entry| entry_of(entry, &access, app)).collect();
    json!({ "boxes": boxes })
}

/// Returns the entry of the box that the document `entry` shows, for the one with `access`.
fn entry_of(entry: &DocumentEntry, access: &FileAccess, app: &App) -> Option<Value> {
    let (editor, shown) = box_in(entry, app)?;
    let (host, open) = (editor.read(app), shown.read(app));
    let listed = open.listed(app)?;
    let service = open.service.read(app);
    let may_use = |other: &&ListedBreakpoint| service.may_use(other, access);
    let place = |other: &ListedBreakpoint| {
        let breakpoint = &other.breakpoint;
        json!({ "file": breakpoint.path.to_string_lossy(), "line": breakpoint.line(), "character": breakpoint.column() })
    };
    let awaited = open.awaited(app).filter(may_use).map(place);
    let mut state = place(listed);
    if let Some(fields) = state.as_object_mut() {
        let conditions: Vec<Value> = open.conditions(app).into_iter().map(condition_state).collect();
        let parts = [
            ("location", json!(open.location(app))),
            ("rows", json!(host.embedded_place().map(|(_, rows)| rows))),
            ("hasKeyboard", json!(host.has_keyboard_inside())),
            ("conditions", json!(conditions)),
            ("canAddCondition", json!(open.can_add_condition(app))),
            ("message", open.message(app).map_or_default(message_state)),
            ("isDisabledOnceHit", json!(open.is_disabled_once_hit(app))),
            ("isWaiting", json!(awaited.is_some() || open.has_empty_wait())),
            ("waitsFor", awaited.unwrap_or_default()),
            ("canWaitForCount", json!(open.awaitable(app).filter(may_use).count())),
        ];
        fields.extend(parts.map(|(name, value)| (name.to_owned(), value)));
    }
    Some(state)
}

/// Returns what the state says of `condition`.
fn condition_state(condition: ShownCondition) -> Value {
    let ShownCondition { row, is_editing, problem } = condition;
    let fields = json!({ "kind": row.kind.name(), "comparison": row.comparison.name(), "text": row.text, "isEditing": is_editing });
    with_problem(fields, problem)
}

/// Returns what the state says of `message`.
fn message_state(message: ShownMessage) -> Value {
    let ShownMessage { text, should_go_on, is_editing, problem } = message;
    with_problem(json!({ "text": text, "continue": should_go_on, "isEditing": is_editing }), problem)
}

/// Returns `fields` with `problem`, if there is one.
fn with_problem(mut fields: Value, problem: Option<String>) -> Value {
    if let Some(known) = fields.as_object_mut() {
        known.extend(problem.map(|reason| ("problem".to_owned(), json!(reason))).into_iter().collect::<Map<String, Value>>());
    }
    fields
}

/// Registers the state of the boxes in the editors of `documents`.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when it is registered already.
pub(crate) fn register_settings_box_state(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), RegistrationError> {
    let read = documents.clone();
    StateRegistry::register(
        app,
        "debug.breakpoint-settings",
        "The open boxes Breakpoint Settings, at most one in each document: the file, line and character of its breakpoint; location, as the box writes it; rows, how many rows of the document it takes; hasKeyboard; conditions, each with kind, which is expression or hitCount, comparison, text and isEditing; canAddCondition; message, null or with text, continue and isEditing; isDisabledOnceHit; isWaiting with waitsFor, null or the file, line and character of the breakpoint that has to be hit before; and canWaitForCount, how many breakpoints it can wait for. What is edited has problem while its text makes no sense. An agent reads only the boxes of files that it may use.",
        Rc::new(move |reader_app| state_of(&read, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}
