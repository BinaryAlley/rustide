//! The [`ProfiledProgram`] type.

use std::time::SystemTime;

/// A running .NET program whose memory the user looks at, or could look at (MEMPROF-010, MEMPROF-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfiledProgram {
    /// The number of its process.
    pub process_id: u32,
    /// Its name.
    pub name: String,
    /// When its process started, which tells it from a later one with the same number. `None` when nobody has told, as for the program of a debugging session,
    /// whose process the debugger holds.
    pub start: Option<SystemTime>,
}
