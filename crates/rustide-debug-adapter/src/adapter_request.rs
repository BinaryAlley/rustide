//! The [`AdapterRequest`] type.

use crate::{
    BreakpointLine, CallFrameId, DebuggedThreadId, EvaluatedTextError, ExceptionBreaks, ExceptionFilterOption, LaunchRequest, SourceFile, VariableSetId,
    check_evaluated_text,
};

/// A request of the Debug Adapter Protocol that Rustide sends to the debugger, with its arguments.
///
/// The variants carry our names; the protocol's own names for the commands and the arguments are what is written.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "command", content = "arguments", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum AdapterRequest {
    /// Opens the conversation: says who the client is and how it counts lines and columns.
    Initialize {
        /// The client's identifier.
        #[serde(rename = "clientID")]
        client_id: String,
        /// The identifier of the debugger the client expects.
        #[serde(rename = "adapterID")]
        adapter_id: String,
        /// Whether the client counts lines from one.
        #[serde(rename = "linesStartAt1")]
        are_lines_counted_from_one: bool,
        /// Whether the client counts columns from one.
        #[serde(rename = "columnsStartAt1")]
        are_columns_counted_from_one: bool,
        /// How the client writes the paths of files: `path` for the operating system's own form.
        path_format: String,
    },
    /// Starts a program to debug.
    Launch(LaunchRequest),
    /// Says that everything the debugger must know before the program runs was sent.
    ConfigurationDone,
    /// Asks for the threads of the debugged program.
    Threads,
    /// Lets the paused program run on.
    #[serde(rename = "continue")]
    Resume {
        /// The thread the request is made for; all threads run on.
        thread_id: DebuggedThreadId,
    },
    /// Pauses the running program.
    Pause {
        /// The thread the request is made for; all threads pause.
        thread_id: DebuggedThreadId,
    },
    /// Runs to the next statement, over the methods the current one calls.
    #[serde(rename = "next")]
    StepOver {
        /// The thread that takes the step.
        thread_id: DebuggedThreadId,
    },
    /// Runs to the next statement, into a method the current one calls.
    #[serde(rename = "stepIn")]
    StepInto {
        /// The thread that takes the step.
        thread_id: DebuggedThreadId,
    },
    /// Runs until the current method returns.
    StepOut {
        /// The thread that takes the step.
        thread_id: DebuggedThreadId,
    },
    /// Asks for frames on the call stack of a paused thread, the newest first.
    StackTrace {
        /// The thread whose frames are asked for.
        thread_id: DebuggedThreadId,
        /// How many of the newest frames are left out.
        #[serde(rename = "startFrame")]
        first_frame: u32,
        /// The most frames to return; zero for all.
        #[serde(rename = "levels")]
        frame_limit: u32,
    },
    /// Asks for the exception that a thread is paused at.
    ExceptionInfo {
        /// The thread.
        thread_id: DebuggedThreadId,
    },
    /// Asks for the scopes of a frame of a paused thread: the groups of variables that the frame can see.
    Scopes {
        /// The frame.
        #[serde(rename = "frameId")]
        frame_id: CallFrameId,
    },
    /// Asks for variables of a set: those of a scope, or the members of a value.
    Variables {
        /// The set.
        #[serde(rename = "variablesReference")]
        set: VariableSetId,
        /// How many of the first variables are left out.
        #[serde(rename = "start")]
        first: u32,
        /// The most variables to return; zero for all.
        count: u32,
    },
    /// Asks for the value of an expression in a frame of a paused thread, which can run code of the program.
    Evaluate {
        /// The expression, in the language of the program.
        expression: String,
        /// The frame whose names the expression can use.
        frame_id: CallFrameId,
        /// What the value is for, as the protocol names it.
        context: String,
    },
    /// Gives something in a frame of a paused thread a new value, which can run code of the program.
    SetExpression {
        /// What is set, in the language of the program.
        expression: String,
        /// The new value, an expression too.
        value: String,
        /// The frame whose names both can use.
        frame_id: CallFrameId,
    },
    /// Says which breakpoints a source file has. They take the place of all that the debugger was told for the file before.
    SetBreakpoints {
        /// The file.
        source: SourceFile,
        /// Its breakpoints.
        breakpoints: Vec<BreakpointLine>,
    },
    /// Says at which exceptions the program pauses. They take the place of all that the debugger was told before.
    SetExceptionBreakpoints {
        /// The debugger's names of the occasions at which it pauses at every type. Rustide names each occasion among the options instead.
        filters: Vec<String>,
        /// The occasions at which it pauses, each with its types.
        filter_options: Vec<ExceptionFilterOption>,
    },
    /// Ends the session.
    Disconnect {
        /// Whether the debugged program is ended too, instead of running on without the debugger.
        #[serde(rename = "terminateDebuggee")]
        should_end_program: bool,
    },
    /// Says that the answer to an earlier request is no longer wanted.
    Cancel {
        /// The sequence number the earlier request was sent with.
        request_id: u64,
    },
}

impl AdapterRequest {
    /// Returns the request that opens the conversation as Rustide does: lines and columns counted from one, paths in the operating system's form.
    pub fn initialize() -> Self {
        Self::Initialize {
            client_id: "rustide".to_owned(),
            adapter_id: "coreclr".to_owned(),
            are_lines_counted_from_one: true,
            are_columns_counted_from_one: true,
            path_format: "path".to_owned(),
        }
    }

    /// Returns the request that makes the debugger pause the program at the exceptions of `breaks`, in the names that the debugger has for the occasions.
    pub fn set_exception_breakpoints(breaks: &ExceptionBreaks) -> Self {
        let occasions = [("all", &breaks.thrown), ("user-unhandled", &breaks.unhandled_by_user)];
        let filter_options = occasions.into_iter().filter_map(|(filter_id, selection)| ExceptionFilterOption::of(filter_id, selection)).collect();
        Self::SetExceptionBreakpoints { filters: Vec::new(), filter_options }
    }

    /// Returns the request for the value of `expression` in the frame `frame_id`, for somebody who watches it.
    pub fn evaluate(expression: String, frame_id: CallFrameId) -> Self {
        Self::Evaluate { expression, frame_id, context: "watch".to_owned() }
    }

    /// Returns the request's command, as the protocol names it.
    pub const fn command(&self) -> &'static str {
        match self {
            Self::Initialize { .. } => "initialize",
            Self::Launch(_) => "launch",
            Self::ConfigurationDone => "configurationDone",
            Self::Threads => "threads",
            Self::Resume { .. } => "continue",
            Self::Pause { .. } => "pause",
            Self::StepOver { .. } => "next",
            Self::StepInto { .. } => "stepIn",
            Self::StepOut { .. } => "stepOut",
            Self::StackTrace { .. } => "stackTrace",
            Self::ExceptionInfo { .. } => "exceptionInfo",
            Self::Scopes { .. } => "scopes",
            Self::Variables { .. } => "variables",
            Self::Evaluate { .. } => "evaluate",
            Self::SetExpression { .. } => "setExpression",
            Self::SetBreakpoints { .. } => "setBreakpoints",
            Self::SetExceptionBreakpoints { .. } => "setExceptionBreakpoints",
            Self::Disconnect { .. } => "disconnect",
            Self::Cancel { .. } => "cancel",
        }
    }

    /// Checks every text of the request that the debugger evaluates, now or later. A new kind of request says here which of its texts these are.
    ///
    /// # Errors
    ///
    /// Returns why the debugger must not get the first one that it must not get (DEBUGRUN-151).
    pub(crate) fn check_evaluated_texts(&self) -> Result<(), EvaluatedTextError> {
        match self {
            Self::Evaluate { expression, .. } => check_evaluated_text(expression),
            Self::SetExpression { expression, value, .. } => check_evaluated_text(expression).and_then(|()| check_evaluated_text(value)),
            Self::SetBreakpoints { breakpoints, .. } => {
                breakpoints.iter().filter_map(|breakpoint| breakpoint.condition.as_deref()).try_for_each(check_evaluated_text)
            }
            // The names of types that an exception filter has are compared, not evaluated.
            Self::SetExceptionBreakpoints { .. }
            | Self::Initialize { .. }
            | Self::Launch(_)
            | Self::ConfigurationDone
            | Self::Threads
            | Self::Resume { .. }
            | Self::Pause { .. }
            | Self::StepOver { .. }
            | Self::StepInto { .. }
            | Self::StepOut { .. }
            | Self::StackTrace { .. }
            | Self::ExceptionInfo { .. }
            | Self::Scopes { .. }
            | Self::Variables { .. }
            | Self::Disconnect { .. }
            | Self::Cancel { .. } => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/adapter_request.rs"]
mod tests;
