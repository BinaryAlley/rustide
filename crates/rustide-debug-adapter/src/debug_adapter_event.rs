//! The [`DebugAdapterEvent`] type.

use serde::de::{DeserializeOwned, IgnoredAny};
use serde_json::{Map, Value};

use crate::{BreakpointStatus, DebugAdapterError, DebuggedThreadId, LeftOutEvent, OutputCategory, PauseReason};

/// Something that happened in the debugger or the debugged program, as a [`crate::DebugAdapterClient`] reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugAdapterEvent {
    /// The debugger is ready to be told what the session needs before the program runs.
    Initialized,
    /// The debugged program was started.
    ProcessStarted {
        /// The program's name, as the debugger shows it.
        name: String,
        /// The identifier the operating system gave the program's process.
        process_id: Option<u32>,
    },
    /// The debugged program paused.
    Paused {
        /// Why it paused.
        reason: PauseReason,
        /// The thread that made it pause.
        thread_id: Option<DebuggedThreadId>,
        /// More about the pause, in the debugger's words.
        text: Option<String>,
        /// Whether every thread stands still, not only the one that made it pause.
        are_all_threads_paused: bool,
    },
    /// The debugged program runs on.
    Resumed {
        /// The thread that was let go on.
        thread_id: Option<DebuggedThreadId>,
    },
    /// A thread of the debugged program started.
    ThreadStarted {
        /// The thread.
        thread_id: DebuggedThreadId,
    },
    /// A thread of the debugged program ended.
    ThreadExited {
        /// The thread.
        thread_id: DebuggedThreadId,
    },
    /// The debugged program loaded a module.
    ModuleLoaded {
        /// The debugger's identifier of the module, as the frames have it ([`crate::CallFrame::module_id`]); empty when it is neither a text nor a number.
        id: String,
        /// The module's name.
        name: String,
        /// The module's file.
        path: String,
        /// What the debugger says about the module's symbols.
        symbol_status: Option<String>,
    },
    /// The debugged program unloaded a module.
    ModuleUnloaded {
        /// The module's name.
        name: String,
        /// The module's file.
        path: String,
    },
    /// The debugger or the debugged program wrote something.
    Output {
        /// Where the text comes from.
        category: OutputCategory,
        /// What was written.
        text: String,
    },
    /// Something about a breakpoint changed, such as that the code it belongs to was loaded.
    BreakpointChanged {
        /// What the debugger says about the breakpoint now.
        status: BreakpointStatus,
    },
    /// The debugger dropped a breakpoint.
    BreakpointRemoved {
        /// What the debugger said about the breakpoint last.
        status: BreakpointStatus,
    },
    /// The debugged program ended.
    Exited {
        /// The exit code of the program.
        exit_code: i64,
    },
    /// The debugger is done with the session.
    Terminated,
    /// The debugger reported something in a message that was too long to be kept, so nobody learns more of it than its name tells (DEBUGRUN-026).
    MessageLeftOut {
        /// The length of the message in bytes.
        length: u64,
        /// What the name of the event tells.
        event: LeftOutEvent,
    },
    /// The debugger reported something in a message that was nested too deeply to be read, so nobody learns more of it than its name tells (DEBUGRUN-026).
    DeepMessageLeftOut {
        /// What the name of the event tells.
        event: LeftOutEvent,
    },
    /// The debugger is no longer there: it ended, broke the protocol, did not answer in time, or was stopped.
    AdapterStopped {
        /// Why the debugger stopped.
        reason: String,
    },
}

/// The body of the event that the debugged program was started.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ProcessFields {
    /// The program's name.
    name: String,
    /// The identifier the operating system gave the program's process.
    system_process_id: Option<u32>,
    /// Whether the program runs on this computer; not used.
    #[serde(rename = "isLocalProcess", default)]
    _is_local_process: IgnoredAny,
    /// How the session came to the program; not used.
    #[serde(rename = "startMethod", default)]
    _start_method: IgnoredAny,
}

/// The body of the event that the debugged program paused.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StoppedFields {
    /// Why the program paused.
    reason: PauseReason,
    /// More about the pause.
    text: Option<String>,
    /// The thread that made the program pause.
    thread_id: Option<DebuggedThreadId>,
    /// Whether every thread stands still.
    #[serde(default)]
    all_threads_stopped: bool,
}

/// The body of the event that the debugged program runs on.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ContinuedFields {
    /// The thread that was let go on.
    thread_id: Option<DebuggedThreadId>,
    /// Whether every thread runs on; not used.
    #[serde(rename = "allThreadsContinued", default)]
    _all_threads_continued: IgnoredAny,
}

/// The body of the event that a thread started or ended.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ThreadFields {
    /// What happened to the thread.
    reason: ThreadChange,
    /// The thread.
    thread_id: DebuggedThreadId,
}

/// What an event says happened to a thread.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum ThreadChange {
    /// The thread started.
    Started,
    /// The thread ended.
    Exited,
}

/// The body of the event that a module was loaded, changed or unloaded.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ModuleFields {
    /// What happened to the module.
    reason: ModuleChange,
    /// The module.
    module: ModuleDescription,
}

/// What an event says happened to a module.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum ModuleChange {
    /// The module was loaded.
    New,
    /// Something about the loaded module changed, such as its symbols.
    Changed,
    /// The module was unloaded.
    Removed,
}

/// A module as an event describes it.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ModuleDescription {
    /// The debugger's identifier of the module, for which the protocol allows a text and a number.
    id: Value,
    /// The module's name.
    name: String,
    /// The module's file.
    path: String,
    /// What the debugger says about the module's symbols.
    symbol_status: Option<String>,
}

/// The body of the event that something was written.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct OutputFields {
    /// Where the text comes from.
    category: OutputCategory,
    /// What was written.
    output: String,
    /// The source file the output belongs to; not used.
    #[serde(rename = "source", default)]
    _source: IgnoredAny,
}

/// The body of the event that something about a breakpoint changed.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct BreakpointFields {
    /// What happened to the breakpoint.
    reason: BreakpointChange,
    /// The breakpoint.
    breakpoint: BreakpointStatus,
}

/// What an event says happened to a breakpoint.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
enum BreakpointChange {
    /// The debugger has a breakpoint that it did not have.
    New,
    /// Something about the breakpoint changed.
    Changed,
    /// The debugger dropped the breakpoint.
    Removed,
}

/// The body of the event that the debugged program ended.
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ExitedFields {
    /// The exit code of the program.
    exit_code: i64,
}

impl DebugAdapterEvent {
    /// Reads the event that the protocol names `event` from its `body`. Returns `None` for a kind of event that Rustide has no use for.
    ///
    /// # Errors
    ///
    /// Returns [`DebugAdapterError::MalformedMessage`] when the body is not what the protocol gives for the event.
    pub fn decode(event: &str, body: Option<Value>) -> Result<Option<Self>, DebugAdapterError> {
        let decoded = match event {
            "initialized" => Self::without_fields(event, body.as_ref(), Self::Initialized)?,
            "terminated" => Self::without_fields(event, body.as_ref(), Self::Terminated)?,
            "process" => {
                let fields: ProcessFields = read_fields(event, body)?;
                Self::ProcessStarted { name: fields.name, process_id: fields.system_process_id }
            }
            "stopped" => {
                let fields: StoppedFields = read_fields(event, body)?;
                Self::Paused { reason: fields.reason, thread_id: fields.thread_id, text: fields.text, are_all_threads_paused: fields.all_threads_stopped }
            }
            "continued" => Self::Resumed { thread_id: read_fields::<ContinuedFields>(event, body)?.thread_id },
            "thread" => {
                let fields: ThreadFields = read_fields(event, body)?;
                match fields.reason {
                    ThreadChange::Started => Self::ThreadStarted { thread_id: fields.thread_id },
                    ThreadChange::Exited => Self::ThreadExited { thread_id: fields.thread_id },
                }
            }
            "module" => Self::module_changed(read_fields(event, body)?),
            "output" => {
                let fields: OutputFields = read_fields(event, body)?;
                Self::Output { category: fields.category, text: fields.output }
            }
            "breakpoint" => {
                let fields: BreakpointFields = read_fields(event, body)?;
                match fields.reason {
                    BreakpointChange::New | BreakpointChange::Changed => Self::BreakpointChanged { status: fields.breakpoint },
                    BreakpointChange::Removed => Self::BreakpointRemoved { status: fields.breakpoint },
                }
            }
            "exited" => Self::Exited { exit_code: read_fields::<ExitedFields>(event, body)?.exit_code },
            _ => return Ok(None),
        };
        Ok(Some(decoded))
    }

    /// Returns `decoded` for the event `event` whose `body`, if it has one, must hold nothing.
    fn without_fields(event: &str, body: Option<&Value>, decoded: Self) -> Result<Self, DebugAdapterError> {
        if body.is_none_or(|body| body.as_object().is_some_and(Map::is_empty)) {
            Ok(decoded)
        } else {
            Err(DebugAdapterError::MalformedMessage { reason: format!("the event {event}: a body that should hold nothing") })
        }
    }

    /// Returns the event for what `fields` say happened to a module.
    fn module_changed(fields: ModuleFields) -> Self {
        let ModuleDescription { id, name, path, symbol_status } = fields.module;
        let id = match id {
            Value::String(text) => text,
            Value::Number(number) => number.to_string(),
            Value::Null | Value::Bool(_) | Value::Array(_) | Value::Object(_) => String::new(),
        };
        match fields.reason {
            ModuleChange::New | ModuleChange::Changed => Self::ModuleLoaded { id, name, path, symbol_status },
            ModuleChange::Removed => Self::ModuleUnloaded { name, path },
        }
    }
}

/// Reads the fields of the event `event` from its `body`, which must be an object.
fn read_fields<Fields: DeserializeOwned>(event: &str, body: Option<Value>) -> Result<Fields, DebugAdapterError> {
    let malformed = |reason: String| DebugAdapterError::MalformedMessage { reason: format!("the event {event}: {reason}") };
    let body = body.ok_or_else(|| malformed("no body".to_owned()))?;
    if !body.is_object() {
        return Err(malformed("a body that is not an object".to_owned()));
    }
    serde_json::from_value(body).map_err(|error| malformed(error.to_string()))
}

#[cfg(test)]
#[path = "../tests/unit/debug_adapter_event.rs"]
mod tests;
