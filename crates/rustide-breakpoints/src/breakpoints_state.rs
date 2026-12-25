//! The state `debug.breakpoints` (BREAKPOINT-051, BREAKPOINT-055, BREAKPOINT-056).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_user_interface::{BreakpointService, FileAccess, ListedBreakpoint, RegistrationError, StateRegistry};
use rustide_workspace::BreakpointBinding;
use serde_json::{Value, json};

/// Returns the state for whoever reads it now.
fn state_of(service: &Entity<BreakpointService>, app: &App) -> Value {
    let access = FileAccess::now(app);
    let breakpoints = service.read(app);
    let told = breakpoints.all().iter().filter(|listed| breakpoints.may_use(listed, &access));
    let entries: Vec<Value> = told.map(|listed| entry_of(breakpoints, listed, app)).collect();
    json!({ "breakpoints": entries })
}

/// Returns the entry of `listed`, one of the breakpoints of `service`.
fn entry_of(service: &BreakpointService, listed: &ListedBreakpoint, app: &App) -> Value {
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
        fields.extend(reason.map(|text| ("reason".to_owned(), json!(text))));
        fields.extend((!breakpoint.labels.is_empty()).then(|| ("labels".to_owned(), json!(breakpoint.labels))));
        fields.extend(breakpoint.group.as_ref().map(|group| ("group".to_owned(), json!(group))));
    }
    entry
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
        "The breakpoints by file and place, each with its file, its line and character counted from one, whether it is enabled, its binding, which is none without a session, pending, bound or notBound with the reason, how often the program has paused there in this session, and its labels and its group where it has any. An agent reads only those in files that it may use.",
        Rc::new(move |reader_app| state_of(&read, reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })
}
