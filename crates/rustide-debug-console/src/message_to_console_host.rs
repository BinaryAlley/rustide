//! The [`MessageToConsoleHost`] type.

/// What Rustide says to the console host, as one line of JSON (DEBUGRUN-147). The startup hook is told nothing.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase", deny_unknown_fields)]
pub enum MessageToConsoleHost {
    /// The answer to the greeting.
    Welcome {
        /// The version of the messages that Rustide speaks.
        version: u32,
        /// The title that the window has at first.
        title: String,
    },
    /// The program runs, and the debugger has told its process.
    Running {
        /// The number of the process.
        process_id: u32,
    },
    /// The debugging session has ended, and the program with it.
    Ended {
        /// The program's exit code, when it is known.
        exit_code: Option<i64>,
        /// Whether the window closes at once instead of waiting for a key.
        closes: bool,
    },
}

#[cfg(test)]
#[path = "../tests/unit/message_to_console_host.rs"]
mod tests;
