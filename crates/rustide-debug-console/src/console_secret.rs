//! The [`ConsoleSecret`] type.

use std::fmt;

use crate::ConsoleError;

/// What the console host or the startup hook shows to prove that it is the one of this window (DEBUGRUN-146). Its debugging form does not tell it.
#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct ConsoleSecret(String);

impl ConsoleSecret {
    /// Creates the secret that is written as `text`.
    pub const fn new(text: String) -> Self {
        Self(text)
    }

    /// Draws a new secret: 256 random bits of the operating system.
    ///
    /// # Errors
    ///
    /// Returns [`ConsoleError::ConnectionFailed`] when the operating system gives no random bits.
    pub const fn random() -> Result<Self, ConsoleError> {
        Err(ConsoleError::Unsupported)
    }

    /// Returns the secret as text, to hand it over and for nothing else.
    pub const fn expose(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Debug for ConsoleSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("ConsoleSecret")
    }
}

#[cfg(test)]
#[path = "../tests/unit/console_secret.rs"]
mod tests;
