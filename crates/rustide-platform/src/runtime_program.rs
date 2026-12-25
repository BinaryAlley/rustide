//! The [`RuntimeProgram`] type.

use std::{ffi::OsStr, time::SystemTime};

/// A running .NET program of the user, as [`runtime_programs`](crate::runtime_programs) lists it. Its command line is not told, because that can hold secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeProgram {
    /// The number of the process. Another process can get it once this one has ended.
    pub process_id: u32,
    /// The name of the program's file, which is `dotnet` for one that was started with that.
    pub name: String,
    /// When the process started. It tells two processes with the same number apart.
    pub start: SystemTime,
}

/// Returns the name `name` of a program as one line of text. What is no text or would begin a new line shows as a replacement character.
pub(crate) fn shown_name(name: &OsStr) -> String {
    name.to_string_lossy().replace(char::is_control, "\u{FFFD}")
}

#[cfg(test)]
#[path = "../tests/unit/runtime_program.rs"]
mod tests;
