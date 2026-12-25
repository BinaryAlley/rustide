//! The [`ConsoleConversation`] type.

use std::{mem, sync::Arc};

use parking_lot::Mutex;

use crate::{
    CONSOLE_PROTOCOL_VERSION, ConsoleError, ConsoleEvent, ConsoleScreen, MAXIMUM_GREETING_LENGTH, MAXIMUM_MESSAGE_LENGTH, MessageFromConsole,
    expected_secrets::{ExpectedSecrets, Speaker},
};

/// What one connection says, read from its bytes in the order in which they come (DEBUGRUN-147, DEBUGRUN-148).
#[derive(Debug)]
pub struct ConsoleConversation {
    /// The secrets that still let somebody in, which all conversations of a window share.
    secrets: Arc<Mutex<ExpectedSecrets>>,
    /// Whether the other side may be the host: it is not another process than the one that Rustide started.
    can_be_host: bool,
    /// How far the conversation is.
    stage: Stage,
    /// The line that has not ended yet.
    line: Vec<u8>,
}

/// How far a conversation is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stage {
    /// Nobody has greeted.
    New,
    /// The host has greeted, and sends screens.
    HostSpeaks,
    /// The hook has greeted, and says next what became of the program.
    HookSpeaks,
    /// The hook has said everything.
    HookHasSpoken,
    /// Something was wrong, and nothing is taken any more.
    Refused(ConsoleError),
}

impl ConsoleConversation {
    /// Creates the conversation of a connection that was just made.
    pub(crate) const fn new(secrets: Arc<Mutex<ExpectedSecrets>>, can_be_host: bool) -> Self {
        Self { secrets, can_be_host, stage: Stage::New, line: Vec::new() }
    }

    /// Takes the next `bytes`, wherever they are cut, and returns what they tell. After an error the connection is to be closed, and everything that is given
    /// to it later is the same error.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with a message.
    pub fn receive(&mut self, bytes: &[u8]) -> Result<Vec<ConsoleEvent>, ConsoleError> {
        if let Stage::Refused(error) = &self.stage {
            return Err(error.clone());
        }
        self.take(bytes).inspect_err(|error| {
            self.line = Vec::new();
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
            Stage::New | Stage::HostSpeaks | Stage::HookSpeaks | Stage::HookHasSpoken if !self.line.is_empty() => Err(ConsoleError::CutOff),
            Stage::New | Stage::HostSpeaks | Stage::HookSpeaks | Stage::HookHasSpoken => Ok(()),
        }
    }

    /// Takes `bytes` as [`Self::receive`] does, while nothing was wrong.
    fn take(&mut self, bytes: &[u8]) -> Result<Vec<ConsoleEvent>, ConsoleError> {
        let mut events = Vec::new();
        for piece in bytes.split_inclusive(|byte| *byte == b'\n') {
            let (content, has_ended) = piece.strip_suffix(b"\n").map_or((piece, false), |content| (content, true));
            let limit = if self.stage == Stage::New { MAXIMUM_GREETING_LENGTH } else { MAXIMUM_MESSAGE_LENGTH };
            if self.line.len().saturating_add(content.len()) > limit {
                return Err(ConsoleError::TooLong { limit });
            }
            self.line.extend_from_slice(content);
            if has_ended {
                let line = mem::take(&mut self.line);
                // What the parser says about a line can repeat it, so it goes no further (DEBUGRUN-149).
                let message = serde_json::from_slice(&line).map_err(|_| ConsoleError::InvalidMessage)?;
                events.push(self.understand(message)?);
            }
        }
        Ok(events)
    }

    /// Returns what `message` tells at this stage of the conversation, which it may move on.
    fn understand(&mut self, message: MessageFromConsole) -> Result<ConsoleEvent, ConsoleError> {
        match (&self.stage, message) {
            (Stage::New, MessageFromConsole::Hello { version, .. }) if version != CONSOLE_PROTOCOL_VERSION => Err(ConsoleError::WrongVersion { version }),
            (Stage::New, MessageFromConsole::Hello { secret, .. }) => {
                let speaker = self.secrets.lock().take(&secret, self.can_be_host).ok_or(ConsoleError::NotExpected)?;
                let (stage, event) = match speaker {
                    Speaker::Host => (Stage::HostSpeaks, ConsoleEvent::HostGreeted),
                    Speaker::Hook => (Stage::HookSpeaks, ConsoleEvent::HookGreeted),
                };
                self.stage = stage;
                Ok(event)
            }
            (Stage::HostSpeaks, MessageFromConsole::Screen { lines }) => Ok(ConsoleEvent::ScreenChanged(ConsoleScreen::from_lines(lines))),
            (Stage::HookSpeaks, MessageFromConsole::Moved {}) => {
                self.stage = Stage::HookHasSpoken;
                Ok(ConsoleEvent::ProgramMoved)
            }
            (Stage::HookSpeaks, MessageFromConsole::NotMoved { step, system_error }) => {
                self.stage = Stage::HookHasSpoken;
                Ok(ConsoleEvent::ProgramNotMoved { step, system_error })
            }
            (
                Stage::New | Stage::HostSpeaks | Stage::HookSpeaks | Stage::HookHasSpoken | Stage::Refused(_),
                MessageFromConsole::Hello { .. } | MessageFromConsole::Screen { .. } | MessageFromConsole::Moved {} | MessageFromConsole::NotMoved { .. },
            ) => Err(ConsoleError::UnexpectedMessage),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/console_conversation.rs"]
mod tests;
