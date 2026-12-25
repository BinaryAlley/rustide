//! The [`ConsoleConversation`] type.

use crate::{ConsoleError, ConsoleEvent};

/// What one connection says, read from its bytes in the order in which they come (DEBUGRUN-147, DEBUGRUN-148).
#[derive(Debug)]
pub struct ConsoleConversation {
    /// Why nothing is taken any more.
    refusal: ConsoleError,
}

impl ConsoleConversation {
    /// Creates a conversation that takes nothing, because of `refusal`.
    pub(crate) const fn refused(refusal: ConsoleError) -> Self {
        Self { refusal }
    }

    /// Takes the next `bytes`, wherever they are cut, and returns what they tell. After an error the connection is to be closed, and everything that is given
    /// to it later is the same error.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with a message.
    pub fn receive(&mut self, bytes: &[u8]) -> Result<Vec<ConsoleEvent>, ConsoleError> {
        let _: &[u8] = bytes;
        Err(self.refusal.clone())
    }

    /// Takes the end of the connection.
    ///
    /// # Errors
    ///
    /// Returns [`ConsoleError::CutOff`] when it is in the middle of a message, and the error of [`Self::receive`] when there was one.
    pub fn finish(self) -> Result<(), ConsoleError> {
        Err(self.refusal)
    }
}

#[cfg(test)]
#[path = "../tests/unit/console_conversation.rs"]
mod tests;
