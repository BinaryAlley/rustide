//! The [`AutomationEndpoint`] type: where a running desktop Rustide listens for automation, and the secret a client
//! must present.

use std::{
    collections::hash_map::RandomState,
    env, fs,
    hash::{BuildHasher as _, Hasher as _},
    io::Write as _,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{AutomationError, automation_listener::json_line};

/// The name of the endpoint file inside the user's runtime folder.
const ENDPOINT_FILE_NAME: &str = "rustide-automation-endpoint.json";

/// Where a running desktop Rustide listens for automation: a port on the loopback interface and a token the client
/// sends first. Written to a file only the user can read, so only the user's own processes can attach. All Rustides of a user share that one file, so agents
/// can attach only to the one that published last, and to none once that one has withdrawn it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AutomationEndpoint {
    /// The loopback port.
    pub port: u16,
    /// The secret a client sends as its first line.
    pub token: String,
}

impl AutomationEndpoint {
    /// Creates an endpoint on `port` with a new random token.
    pub fn new(port: u16) -> Self {
        Self { port, token: random_token() }
    }

    /// Returns the default endpoint file: in the user's runtime folder (`XDG_RUNTIME_DIR`) when the platform has one,
    /// otherwise in the user's temporary folder.
    pub fn default_file() -> PathBuf {
        env::var_os("XDG_RUNTIME_DIR").map_or_else(env::temp_dir, PathBuf::from).join(ENDPOINT_FILE_NAME)
    }

    /// Writes the endpoint to `file`, readable only by the user where the platform supports it.
    ///
    /// # Errors
    ///
    /// Returns [`AutomationError::ConnectionFailed`] when the file cannot be written.
    pub fn write(&self, file: &Path) -> Result<(), AutomationError> {
        let text = json_line(self)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut opened =
            options.open(file).map_err(|error| AutomationError::ConnectionFailed { reason: format!("cannot write {}: {error}", file.display()) })?;
        opened.write_all(text.as_bytes()).map_err(|error| AutomationError::ConnectionFailed { reason: format!("cannot write {}: {error}", file.display()) })
    }

    /// Removes `file` if it still holds this endpoint. A file that another Rustide has written since, or that is gone, stays as it is.
    ///
    /// # Errors
    ///
    /// Returns [`AutomationError::ConnectionFailed`] when the file cannot be removed.
    pub fn withdraw(&self, file: &Path) -> Result<(), AutomationError> {
        if Self::read(file).as_ref() != Ok(self) {
            return Ok(());
        }
        fs::remove_file(file).map_err(|error| AutomationError::ConnectionFailed { reason: format!("cannot remove {}: {error}", file.display()) })
    }

    /// Reads the endpoint from `file`.
    ///
    /// # Errors
    ///
    /// Returns [`AutomationError::ConnectionFailed`] when the file cannot be read, which means no desktop Rustide is
    /// running, and [`AutomationError::InvalidMessage`] when it does not hold an endpoint.
    pub fn read(file: &Path) -> Result<Self, AutomationError> {
        let text = fs::read_to_string(file)
            .map_err(|error| AutomationError::ConnectionFailed { reason: format!("no running Rustide found at {}: {error}", file.display()) })?;
        serde_json::from_str(&text).map_err(|error| AutomationError::InvalidMessage { reason: error.to_string() })
    }
}

/// Returns 128 random bits as hexadecimal text. The randomness comes from the operating system through the standard
/// library's randomly keyed hasher, so no extra dependency is needed.
fn random_token() -> String {
    let first = RandomState::new().build_hasher().finish();
    let second = RandomState::new().build_hasher().finish();
    format!("{first:016x}{second:016x}")
}

#[cfg(test)]
#[path = "../tests/unit/automation_endpoint.rs"]
mod tests;
