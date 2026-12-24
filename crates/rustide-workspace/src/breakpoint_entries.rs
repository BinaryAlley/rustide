//! How a file holds breakpoints and their groups, for [`crate::BreakpointsFile`] and [`crate::SharedBreakpointsFile`].

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use crate::{Breakpoint, KeptBreakpoints, SourcePosition, breakpoint_words::add_label};

/// The field with the breakpoints.
const BREAKPOINTS: &str = "breakpoints";
/// The field with the names of the groups.
const GROUPS: &str = "groups";
/// The field of a breakpoint with its labels.
const LABELS: &str = "labels";
/// The field of a breakpoint with the name of its group.
const GROUP: &str = "group";

/// How many entries of a file are read at most.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EntryLimits {
    /// How many breakpoints.
    pub(crate) breakpoints: usize,
    /// How many groups.
    pub(crate) groups: usize,
}

/// Puts `kept` into `fields`, with the text that `file_of` returns for the path of each breakpoint. One without such a text is left out. Returns how many were.
pub(crate) fn put_entries(fields: &mut Map<String, Value>, kept: &KeptBreakpoints, file_of: impl Fn(&Breakpoint) -> Option<String>) -> usize {
    let entries: Vec<Value> = kept.breakpoints.iter().filter_map(|breakpoint| Some(value_of(breakpoint, &file_of(breakpoint)?))).collect();
    let left_out = kept.breakpoints.len().saturating_sub(entries.len());
    fields.insert(BREAKPOINTS.to_owned(), Value::Array(entries));
    if !kept.groups.is_empty() {
        fields.insert(GROUPS.to_owned(), kept.groups.names().collect());
    }
    left_out
}

/// Returns the breakpoints and groups in `fields`, with the path that `path_of` returns for the text of each file, and how many entries were left out: those
/// that make no sense, those without a path, and those beyond `limits`.
pub(crate) fn entries_in(fields: &Value, limits: EntryLimits, mut path_of: impl FnMut(&str) -> Option<PathBuf>) -> (KeptBreakpoints, usize) {
    let list = |name: &str| fields.get(name).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let mut kept = KeptBreakpoints::default();
    let mut left_out = 0_usize;
    for name in list(GROUPS) {
        let has_room = kept.groups.count() < limits.groups;
        if name.as_str().filter(|_| has_room).and_then(|name| kept.groups.add(name)).is_none() {
            left_out = left_out.saturating_add(1);
        }
    }
    for value in list(BREAKPOINTS) {
        let has_room = kept.breakpoints.len() < limits.breakpoints;
        let Some(mut breakpoint) = Some(value).filter(|_| has_room).and_then(|value| breakpoint_of(value, &mut path_of)) else {
            left_out = left_out.saturating_add(1);
            continue;
        };
        if let Some(name) = value.get(GROUP).and_then(Value::as_str) {
            let known = kept.groups.find(name).map(str::to_owned);
            breakpoint.group = known.or_else(|| if kept.groups.count() < limits.groups { kept.groups.add(name) } else { None });
        }
        kept.breakpoints.push(breakpoint);
    }
    (kept, left_out)
}

/// Returns `breakpoint` as a file holds it, with `file` for its path.
fn value_of(breakpoint: &Breakpoint, file: &str) -> Value {
    let end = breakpoint.statement.end;
    let mut value = json!({
        "file": file,
        "line": breakpoint.line(),
        "column": breakpoint.column(),
        "endLine": end.line,
        "endColumn": end.column,
        "isEnabled": breakpoint.is_enabled,
    });
    if let Some(fields) = value.as_object_mut() {
        if !breakpoint.labels.is_empty() {
            fields.insert(LABELS.to_owned(), json!(breakpoint.labels));
        }
        fields.extend(breakpoint.group.as_ref().map(|group| (GROUP.to_owned(), json!(group))));
    }
    value
}

/// Returns the breakpoint that `value` holds, without its group, when it names a file that `path_of` has a path for, and a statement.
fn breakpoint_of(value: &Value, path_of: &mut impl FnMut(&str) -> Option<PathBuf>) -> Option<Breakpoint> {
    let number = |name: &str| value.get(name)?.as_u64().and_then(|number| u32::try_from(number).ok()).filter(|number| *number > 0);
    let start = SourcePosition { line: number("line")?, column: Some(number("column")?) };
    let end = SourcePosition { line: number("endLine")?, column: Some(number("endColumn")?) };
    if start >= end {
        return None;
    }
    let path = path_of(value.get("file")?.as_str()?)?;
    let is_enabled = value.get("isEnabled").and_then(Value::as_bool).unwrap_or(true);
    let mut labels = Vec::new();
    for label in value.get(LABELS).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
        add_label(&mut labels, label);
    }
    Some(Breakpoint { path, statement: start..end, is_enabled, labels, group: None })
}
