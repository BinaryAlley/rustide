//! The [`CallFrame`] type.

use crate::{CallFrameId, SourceFile};

/// One call on the call stack of a paused thread, as the debugger lists it. Lines and columns are counted from one; a frame without a source has zeros.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CallFrame {
    /// The frame's identifier.
    pub id: CallFrameId,
    /// The method that was called, as the debugger writes it.
    pub name: String,
    /// The file of the statement that the frame is at, when the debugger knows the source.
    #[serde(default)]
    pub source: Option<SourceFile>,
    /// The line the statement begins in.
    pub line: u32,
    /// The column the statement begins at.
    pub column: u32,
    /// The line the statement ends in.
    pub end_line: u32,
    /// The column behind the statement's end.
    pub end_column: u32,
    /// The identifier of the module that the method belongs to; empty when the debugger does not tell it.
    pub module_id: String,
}

#[cfg(test)]
#[path = "../tests/unit/call_frame.rs"]
mod tests;
