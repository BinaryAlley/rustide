//! The [`DebugSessionEvent`] and [`BreakpointPart`] types.

use rustide_debug_adapter::{CallFrameId, DebuggedThreadId, DebuggedVariable, OutputCategory, VariableScope, VariableSetId};

use crate::ExpressionAnswer;

/// Something that happened in a debugging session, for whoever shows the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugSessionEvent {
    /// The session is in another state, or more is known of its program: read it from the session.
    StateChanged,
    /// What the session knows of the frames of the current thread changed.
    FramesChanged,
    /// What the session knows of the threads of the paused program changed.
    ThreadsChanged,
    /// What the session knows of the exception that the program paused at changed.
    ExceptionChanged,
    /// What the session knows of breakpoints changed: which there are, or what the debugger says about one.
    BreakpointsChanged,
    /// A breakpoint wrote its message (BREAKPOINT-084).
    BreakpointMessage {
        /// The message with the values in it, as one line.
        text: String,
    },
    /// The debugger could not evaluate what a breakpoint asks for, so the program pauses there (BREAKPOINT-083).
    BreakpointFailed {
        /// The part of the breakpoint that could not be evaluated.
        part: BreakpointPart,
        /// Why, in one line with the debugger's own words, which can repeat the expression.
        reason: String,
    },
    /// The debugger answered to [`crate::DebugSession::list_scopes`], and the program has not run on since.
    ScopesListed {
        /// The frame whose scopes were asked for.
        frame_id: CallFrameId,
        /// The scopes, or why the debugger did not list them.
        scopes: Result<Vec<VariableScope>, String>,
    },
    /// The debugger answered to [`crate::DebugSession::list_variables`], and the program has not run on since.
    VariablesListed {
        /// The set whose variables were asked for.
        set: VariableSetId,
        /// How many of the set's first variables were left out.
        first: u32,
        /// The variables, or why the debugger did not list them.
        variables: Result<Vec<DebuggedVariable>, String>,
    },
    /// The debugger refused to let the program run on or take a step, for which what was asked about scopes and variables had been cancelled. The program is
    /// still in the same pause, so whoever still wants an answer asks again (DEBUGRUN-027).
    VariablesCancelled,
    /// The evaluation of an expression that [`crate::DebugSession::evaluate`] began is over.
    ExpressionEvaluated {
        /// The number that the evaluation was given.
        number: u64,
        /// What came of it.
        answer: ExpressionAnswer,
    },
    /// The program or the debugger wrote `text`: whole lines, and at the end perhaps a line that has not ended yet, which the next text of the category goes on
    /// with (DEBUGRUN-006).
    Output {
        /// Who wrote it, and where.
        category: OutputCategory,
        /// What was written.
        text: String,
    },
    /// The program loaded a module (DEBUGRUN-025).
    ModuleLoaded {
        /// The module's file name.
        name: String,
        /// Where the module was loaded from.
        path: String,
        /// What the debugger says about the module's symbols, in its own words, when it says anything.
        symbol_status: Option<String>,
    },
    /// A thread of the program ended (DEBUGRUN-025).
    ThreadEnded {
        /// The thread.
        thread_id: DebuggedThreadId,
    },
    /// The debugger reported something in a message that was too long to be kept, so it was left out. Either this or [`Self::DeepMessageLeftOut`] is told, once
    /// in a session (DEBUGRUN-026).
    MessageLeftOut {
        /// The length of the message in bytes.
        length: u64,
    },
    /// The debugger reported something in a message that was nested too deeply to be read, so it was left out.
    DeepMessageLeftOut,
    /// The program was found to stand still because of the debugger, or to run after all: [`crate::DebugSession::is_standing_still`] says which
    /// (DEBUGRUN-130). When it pauses or ends, only [`Self::StateChanged`] tells so.
    StandstillChanged,
    /// The debugger refused to do what a command asked for. The session goes on as it was.
    CommandRefused {
        /// What was not done and why, as a sentence with the debugger's own words.
        reason: String,
    },
}

/// A part of a breakpoint that holds an expression of the program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreakpointPart {
    /// Its condition.
    Condition,
    /// Its message.
    Message,
}
