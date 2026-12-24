//! The state `debug.breakpoints` (BREAKPOINT-051, BREAKPOINT-055, BREAKPOINT-056).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_user_interface::{BreakpointService, FileAccess, ListedBreakpoint, RegistrationError, StateRegistry};
use rustide_workspace::{BreakpointBinding, BreakpointSettings};
use serde_json::{Map, Value, json};

/// Returns the state for whoever reads it now.
fn state_of(service: &Entity<BreakpointService>, app: &App) -> Value {
    let access = FileAccess::now(app);
    let breakpoints = service.read(app);
    let told = breakpoints.all().iter().filter(|listed| breakpoints.may_use(listed, &access));
    let entries: Vec<Value> = told.map(|listed| entry_of(breakpoints, listed, &access, app)).collect();
    json!({ "breakpoints": entries })
}

/// Returns the entry of `listed`, one of the breakpoints of `service`, for the one with `access`.
fn entry_of(service: &BreakpointService, listed: &ListedBreakpoint, access: &FileAccess, app: &App) -> Value {
    let breakpoint = &listed.breakpoint;
    let (binding, reason) = match service.binding_of(listed, app) {
        None => ("none", None),
        Some(BreakpointBinding::Unknown) => ("pending", None),
        Some(BreakpointBinding::Bound { .. }) => ("bound", None),
        Some(BreakpointBinding::NotBound { reason }) => ("notBound", Some(reason)),
    };
    let mut entry = json!({
        "file": breakpoint.path.to_string_lossy(),
        "line": breakpoint.line(),
        "character": breakpoint.column(),
        "isEnabled": breakpoint.is_enabled,
        "binding": binding,
        "hits": service.hit_count(listed.id),
    });
    if let Some(fields) = entry.as_object_mut() {
        fields.extend(reason.map(|reason| ("reason".to_owned(), json!(reason))));
        add_settings(fields, &breakpoint.settings);
        // An agent is not told of a breakpoint in a file that it may not use.
        let awaited = breakpoint.settings.waits_for.and_then(|id| service.get(id)).filter(|awaited| service.may_use(awaited, access));
        let place = |other: &ListedBreakpoint| json!({ "file": other.breakpoint.path.to_string_lossy(), "line": other.breakpoint.line() });
        fields.extend(awaited.map(|awaited| ("waitsFor".to_owned(), place(awaited))));
        fields.extend((!breakpoint.labels.is_empty()).then(|| ("labels".to_owned(), json!(breakpoint.labels))));
        fields.extend(breakpoint.group.as_ref().map(|group| ("group".to_owned(), json!(group))));
    }
    entry
}

/// Adds the parts of `settings` that there are to `fields`, besides what the breakpoint waits for (BREAKPOINT-089).
fn add_settings(fields: &mut Map<String, Value>, settings: &BreakpointSettings) {
    if let Some(expression) = &settings.expression {
        fields.insert("expression".to_owned(), json!(expression.text()));
        fields.insert("when".to_owned(), json!(expression.kind().name()));
    }
    let hit_condition = settings.hit_condition.map(|condition| json!({ "hits": condition.comparison().name(), "count": condition.count() }));
    fields.extend(hit_condition.map(|condition| ("hitCondition".to_owned(), condition)));
    if let Some(action) = &settings.action {
        fields.insert("message".to_owned(), json!(action.message.text()));
        fields.insert("continue".to_owned(), json!(action.should_go_on));
    }
    if settings.is_disabled_once_hit {
        fields.insert("isDisabledOnceHit".to_owned(), json!(true));
    }
}

/// Registers the state of `service`.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateState`] when it is registered already.
pub(crate) fn register_breakpoints_state(app: &mut App, service: &Entity<BreakpointService>) -> Result<(), RegistrationError> {
    let read = service.clone();
    StateRegistry::register(
        app,
        "debug.breakpoints",
        "The breakpoints by file and place, each with its file, its line and character counted from one, whether it is enabled, its binding, which is none without a session, pending, bound or notBound with the reason, and how often it was hit in this session. Where it has them, also: expression with when, which is isTrue or hasChanged; hitCondition with hits, which is equal, multiple or atLeast, and count; message with continue, which says whether the program goes on after it; isDisabledOnceHit; and waitsFor with the file and line of the breakpoint that has to be hit before; its labels; and its group. An agent reads only those in files that it may use.",
        Rc::new(move |reader_app| state_of(&read, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}
