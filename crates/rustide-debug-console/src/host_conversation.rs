//! The [`HostConversation`] type.

use crate::{CONSOLE_PROTOCOL_VERSION, ConsoleError, MAXIMUM_MESSAGE_LENGTH, MessageToConsoleHost, json_lines::JsonLines};

/// What Rustide says to the console host, read by the host from the bytes in the order in which they come (DEBUGRUN-147, DEBUGRUN-148). It is the other end of
/// [`ConsoleConversation`](crate::ConsoleConversation).
#[derive(Debug, Default)]
pub struct HostConversation {
    /// How far the conversation is.
    stage: Stage,
    /// Reads the messages.
    lines: JsonLines,
}

/// How far a conversation is.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Stage {
    /// The greeting of the host is not answered yet.
    #[default]
    Greeted,
    /// The greeting is answered.
    Welcomed,
    /// The program runs.
    Running,
    /// The program has ended, and nothing follows.
    Ended,
    /// Something was wrong, and nothing is taken any more.
    Refused(ConsoleError),
}

impl HostConversation {
    /// Takes the next `bytes`, wherever they are cut, and returns the messages that end in them. After an error the window is to be closed, and everything
    /// that is given to it later is the same error.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with a message. The messages before it that end in the same `bytes` are not told then.
    pub fn receive(&mut self, bytes: &[u8]) -> Result<Vec<MessageToConsoleHost>, ConsoleError> {
        if let Stage::Refused(error) = &self.stage {
            return Err(error.clone());
        }
        self.take(bytes).inspect_err(|error| {
            self.lines = JsonLines::default();
            self.stage = Stage::Refused(error.clone());
        })
    }

    /// Takes the end of the connection.
    ///
    /// # Errors
    ///
    /// Returns [`ConsoleError::CutOff`] when it is in the middle of a message, and the error of [`Self::receive`] when there was one.
    pub fn finish(self) -> Result<(), ConsoleError> {
        match self.stage {
            Stage::Refused(error) => Err(error),
            Stage::Greeted | Stage::Welcomed | Stage::Running | Stage::Ended if self.lines.is_in_a_line() => Err(ConsoleError::CutOff),
            Stage::Greeted | Stage::Welcomed | Stage::Running | Stage::Ended => Ok(()),
        }
    }

    /// Takes `bytes` as [`Self::receive`] does, while nothing was wrong.
    fn take(&mut self, mut bytes: &[u8]) -> Result<Vec<MessageToConsoleHost>, ConsoleError> {
        let mut messages = Vec::new();
        while let Some(message) = self.lines.next(&mut bytes, MAXIMUM_MESSAGE_LENGTH)? {
            self.stage = self.stage_after(&message)?;
            messages.push(message);
        }
        Ok(messages)
    }

    /// Returns how far the conversation is after `message`, when it may come now.
    fn stage_after(&self, message: &MessageToConsoleHost) -> Result<Stage, ConsoleError> {
        match (&self.stage, message) {
            (Stage::Greeted, MessageToConsoleHost::Welcome { version, .. }) if *version != CONSOLE_PROTOCOL_VERSION => {
                Err(ConsoleError::WrongVersion { version: *version })
            }
            (Stage::Greeted, MessageToConsoleHost::Welcome { .. }) => Ok(Stage::Welcomed),
            (Stage::Welcomed, MessageToConsoleHost::Running { .. }) => Ok(Stage::Running),
            // The debugger does not always tell the process before the program has ended.
            (Stage::Welcomed | Stage::Running, MessageToConsoleHost::Ended { .. }) => Ok(Stage::Ended),
            (
                Stage::Greeted | Stage::Welcomed | Stage::Running | Stage::Ended | Stage::Refused(_),
                MessageToConsoleHost::Welcome { .. } | MessageToConsoleHost::Running { .. } | MessageToConsoleHost::Ended { .. },
            ) => Err(ConsoleError::UnexpectedMessage),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/host_conversation.rs"]
mod tests;
