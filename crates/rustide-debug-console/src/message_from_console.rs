//! The [`MessageFromConsole`] type.

use crate::{ConsoleSecret, HookStep};

/// What the console host or the startup hook says to Rustide, as one line of JSON (DEBUGRUN-147).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum MessageFromConsole {
    /// The greeting, the first message of both.
    Hello {
        /// The version of the messages that the sender speaks.
        version: u32,
        /// The secret that says who the sender is.
        secret: ConsoleSecret,
    },
    /// The host: what the window shows now.
    Screen {
        /// The lines from top to bottom.
        lines: Vec<String>,
    },
    /// The hook: the program is in the window.
    #[expect(clippy::empty_enum_variants_with_brackets, reason = "serde takes unknown fields of a tagged variant that has no brackets")]
    Moved {},
    /// The hook: the program could not be moved into the window and is as it was.
    NotMoved {
        /// What the hook was doing.
        step: HookStep,
        /// The number of the operating system's error, when there is one.
        system_error: Option<u32>,
    },
}

#[cfg(test)]
#[path = "../tests/unit/message_from_console.rs"]
mod tests;
