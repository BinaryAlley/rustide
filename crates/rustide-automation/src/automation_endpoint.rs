//! The [`AutomationEndpoint`] type: where a running desktop Rustide listens for automation, and the secret a client
//! must present.

use std::{
    collections::hash_map::RandomState,
    env, fs,
    hash::{BuildHasher as _, Hasher as _},
    path::{Path, PathBuf},
};

use rustide_platform::{create_private_folder, is_private_folder, local_state_folder, write_private_file};
use serde::{Deserialize, Serialize};

use crate::{AutomationError, automation_listener::json_line};

/// The name of the endpoint file inside the folder that only the user can open.
const ENDPOINT_FILE_NAME: &str = "rustide-automation-endpoint.json";

/// The name of the folder with the endpoint file inside Rustide's own folder, where the platform has no runtime folder. Nothing else lies in it.
const CONNECTION_FOLDER_NAME: &str = "connection";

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

    /// Returns the default endpoint file (MCPOPTIONS-063): in the user's runtime folder (`XDG_RUNTIME_DIR`) when the platform has one, otherwise in a folder
    /// of Rustide's own, which [`AutomationEndpoint::write`] makes for the user alone. Without a home folder only the temporary folder is left, and in one
    /// that others can use nothing is written.
    pub fn default_file() -> PathBuf {
        env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).or_else(connection_folder).unwrap_or_else(env::temp_dir).join(ENDPOINT_FILE_NAME)
    }

    /// Makes `file` anew with the endpoint, readable only by the user (MCPOPTIONS-063). What is there already is replaced as a whole, a link too, so nobody who
    /// has it open or knows another name of it gets the token.
    ///
    /// # Errors
    ///
    /// Returns [`AutomationError::ConnectionFailed`] when the file cannot be written, or others can use the folder that it is in. Then nothing is.
    pub fn write(&self, file: &Path) -> Result<(), AutomationError> {
        let text = json_line(self)?;
        let failure = |reason: String| AutomationError::ConnectionFailed { reason: format!("cannot write {}: {reason}", file.display()) };
        let folder = file.parent().unwrap_or(file);
        if connection_folder().as_deref() == Some(folder) {
            create_private_folder(folder).map_err(|error| failure(error.to_string()))?;
        }
        if !is_private_folder(folder).map_err(|error| failure(error.to_string()))? {
            return Err(failure("other users of this computer can open its folder".to_owned()));
        }
        write_private_file(file, text.as_bytes()).map_err(|error| failure(error.to_string()))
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

/// Returns the folder of Rustide's own for the endpoint file, whether it exists or not, or `None` when the user has no folder for such things.
fn connection_folder() -> Option<PathBuf> {
    local_state_folder().map(|folder| folder.join(CONNECTION_FOLDER_NAME))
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
