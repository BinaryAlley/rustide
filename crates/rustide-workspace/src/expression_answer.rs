//! The [`ExpressionAnswer`] type.

use rustide_debug_adapter::DebuggedVariable;

/// The most members of a value that come with it when an expression of the user is evaluated (IMMEDIATE-005).
pub const EVALUATED_MEMBER_LIMIT: u32 = 100;

/// What came of an expression that [`crate::DebugSession::evaluate`] had evaluated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpressionAnswer {
    /// The debugger gave a value.
    Value {
        /// The value in the debugger's words, unchanged.
        text: String,
        /// The first members of the value, at most [`EVALUATED_MEMBER_LIMIT`] of them, or why they are not known, as a sentence. A value without members has
        /// none here.
        members: Result<Vec<DebuggedVariable>, String>,
        /// How many members the value has behind these.
        other_count: u64,
    },
    /// The debugger gave a value with as many members as it was asked for, and did not say how many there are, so there can be more.
    ValueWithMore {
        /// The value in the debugger's words, unchanged.
        text: String,
        /// Its first [`EVALUATED_MEMBER_LIMIT`] members.
        members: Vec<DebuggedVariable>,
    },
    /// The debugger refused.
    Refused {
        /// Its words, unchanged.
        words: String,
    },
    /// The debugger answered, but not with something that can be shown.
    Unreadable {
        /// Why, as a sentence.
        reason: String,
    },
    /// The program was let run on before the answer was there.
    RanOn,
    /// The session ended before the answer was there, which the expression itself can have brought about.
    SessionEnded,
}
