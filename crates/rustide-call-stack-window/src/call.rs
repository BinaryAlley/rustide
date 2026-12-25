//! The [`Call`] type: a frame as the window shows it (DEBUGRUN-050, DEBUGRUN-110).

use std::{ffi::OsStr, path::Path};

use rustide_debug_adapter::CallFrame;
use rustide_workspace::in_one_line;
use serde_json::{Map, Value, json};

use crate::call_mark::CallMark;

/// A frame of the call stack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Call {
    /// The method with its module and its line, as far as the debugger has told them.
    pub(crate) name: String,
    /// The language of its source file; empty when that is not known.
    pub(crate) language: &'static str,
    /// Its place in a source file; `None` for external code.
    pub(crate) source: Option<CallSource>,
    /// Whether a breakpoint at the call is switched on; `None` when there is none.
    pub(crate) breakpoint: Option<bool>,
    /// Whether it is the current frame.
    pub(crate) is_current: bool,
}

/// Where the statement of a frame is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CallSource {
    /// The path of the file, as the debugger writes it; empty when it is not known, because it was too long to be one (DEBUGRUN-110).
    pub(crate) path: String,
    /// The line, counted from one.
    pub(crate) line: u32,
}

impl Call {
    /// Returns `frame`, which is of the module called `module` when the debugger has told its name, as a frame that is not the current one and has no
    /// breakpoint.
    pub(crate) fn of(frame: &CallFrame, module: Option<&str>) -> Self {
        let source = frame.source.as_ref().map(|file| CallSource { path: file.path.clone(), line: frame.line });
        let module = module.filter(|name| !name.is_empty()).map_or_default(|name| format!("{}!", in_one_line(name)));
        let line = source.as_ref().filter(|place| place.line > 0).map_or_default(|place| format!(" Line {}", place.line));
        Self {
            name: format!("{module}{}{line}", in_one_line(&frame.name)),
            language: source.as_ref().map_or_default(|place| language_of(Path::new(&place.path))),
            source,
            breakpoint: None,
            is_current: false,
        }
    }

    /// Returns the mark of the frame at `index`, counted from zero for the newest.
    pub(crate) fn mark(&self, index: usize) -> Option<CallMark> {
        match (index, self.is_current, self.breakpoint) {
            (0, _, _) => Some(CallMark::Newest),
            (_, true, _) => Some(CallMark::Current),
            (_, false, Some(true)) => Some(CallMark::Breakpoint),
            (_, false, Some(false)) => Some(CallMark::DisabledBreakpoint),
            (_, false, None) => None,
        }
    }

    /// Returns the frame at `index` as state (DEBUGRUN-116).
    pub(crate) fn state(&self, index: usize) -> Value {
        let mut state = Map::new();
        state.insert("frame".to_owned(), json!(index.saturating_add(1)));
        state.insert("name".to_owned(), json!(self.name));
        state.insert("language".to_owned(), json!(self.language));
        state.insert("isExternal".to_owned(), json!(self.source.is_none()));
        state.insert("isNewest".to_owned(), json!(index == 0));
        state.insert("isCurrent".to_owned(), json!(self.is_current));
        state.insert("hasBreakpoint".to_owned(), json!(self.breakpoint.is_some()));
        if let Some(source) = &self.source {
            if !source.path.is_empty() {
                state.insert("path".to_owned(), json!(source.path));
            }
            state.insert("line".to_owned(), json!(source.line));
        }
        Value::Object(state)
    }
}

/// Returns the language of the source file at `path` by its ending, or an empty text for any other file.
fn language_of(path: &Path) -> &'static str {
    let ending = path.extension().and_then(OsStr::to_str).map(str::to_ascii_lowercase);
    match ending.as_deref() {
        Some("cs") => "C#",
        Some("fs" | "fsi" | "fsx") => "F#",
        Some("vb") => "Visual Basic",
        Some(_) | None => "",
    }
}

#[cfg(test)]
#[path = "../tests/unit/call.rs"]
mod tests;
