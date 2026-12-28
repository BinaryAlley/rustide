//! The [`ExpressionFailure`] type.

use std::time::Duration;

use crate::debugger_words::in_one_line;

/// How long the debugger took at least when it ended an evaluation that took too long. The pinned one does that after about 5.5 seconds.
const LONG_EVALUATION: Duration = Duration::from_secs(5);

/// Why the plan of an expression gave no value (EXPREAD-013). [`Self::sentence`] says it to the user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpressionFailure {
    /// The program threw an exception.
    Threw {
        /// The type of the exception, with its namespace.
        type_name: String,
        /// Its message, when it has one and the debugger told it.
        message: Option<String>,
    },
    /// It took longer than the debugger allows, and was ended. Asked again, it takes as long again (VARIABLES-087).
    TimedOut,
    /// It took too long and could not be ended. The session is of no more use: the program can neither run on nor tell anything.
    SessionBroken,
    /// The debugger cannot evaluate this.
    NotEvaluable,
    /// The debugger does not find something in it, which can also be because of a `null` on the way.
    NotReadable,
    /// The debugger did not set the value.
    NotSet,
    /// It waits for another thread, and all of them stand still in a pause.
    NeedsOtherThreads,
    /// The thread is in a call to the operating system, where the debugger can run nothing.
    ThreadInSystem,
    /// There is an answer, but it cannot be shown.
    Unshowable {
        /// Why, as a sentence.
        reason: String,
    },
    /// The debugger or its client refused, with words that are of use to the user.
    Refused {
        /// The words, in one line.
        words: String,
    },
}

impl ExpressionFailure {
    /// Returns why the debugger refused to evaluate something, saying `words` after `elapsed`. Codes, names from inside of the debugger and words that repeat
    /// what it was given are told in our own words: what it was given is not what the user typed (EXPREAD-002).
    pub(crate) fn of_refusal(words: &str, elapsed: Duration) -> Self {
        let line = in_one_line(words.trim());
        let line = line.strip_prefix("error: ").unwrap_or(&line);
        if line.contains("inconsistent state") {
            Self::SessionBroken
        } else if line.starts_with("Evaluation timed out") {
            Self::TimedOut
        } else if line.contains("does not exist in the current context") {
            // Of a property that takes too long the debugger says this too.
            if elapsed >= LONG_EVALUATION { Self::TimedOut } else { Self::NotReadable }
        } else if line.ends_with("cannot be assigned to") {
            Self::NotSet
        } else if line.contains("requires all threads to run") {
            Self::NeedsOtherThreads
        } else if line.contains("thread is in native code") {
            Self::ThreadInSystem
        } else if line.is_empty() || line.contains("not implemented!") || line.contains("Exception: ") || line.contains("NetCoreDbg") || has_code(line) {
            Self::NotEvaluable
        } else {
            Self::Refused { words: line.to_owned() }
        }
    }

    /// Returns the failure as a sentence for the user. Only the message of an exception and the type of it come from the program.
    pub fn sentence(&self) -> String {
        let sentence = match self {
            Self::Threw { type_name, message } => {
                let message = message.as_deref().filter(|message| !message.is_empty());
                return in_one_line(&message.map_or_else(|| type_name.clone(), |message| format!("{type_name}: {message}")));
            }
            Self::Unshowable { reason: said } | Self::Refused { words: said } => said,
            Self::TimedOut => "This took longer than the debugger allows, so it was ended.",
            Self::SessionBroken => "This could not be ended, and the program cannot go on from here. Stop debugging and start it anew.",
            Self::NotEvaluable => "The debugger cannot evaluate this.",
            Self::NotReadable => "The debugger could not read this. Something in it may be null, or not known at this place.",
            Self::NotSet => "The debugger could not set this value.",
            Self::NeedsOtherThreads => "This waits for another thread, and all threads stand still while the program is paused.",
            Self::ThreadInSystem => "The thread is in a call to the operating system, so nothing can be run in it now.",
        };
        sentence.to_owned()
    }
}

/// Returns whether `line` has a code of an error in it, such as `0x80070057`.
fn has_code(line: &str) -> bool {
    line.split("0x").skip(1).any(|behind| behind.bytes().take_while(u8::is_ascii_hexdigit).count() == 8)
}

#[cfg(test)]
#[path = "../tests/unit/expression_failure.rs"]
mod tests;
