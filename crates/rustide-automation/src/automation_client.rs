//! The [`AutomationClient`] trait.

use std::path::PathBuf;

use rustide_user_interface::WorkGuard;

use crate::{AutomationError, AutomationRequest, AutomationResponse};

/// Sends automation requests to a running Rustide and waits for each answer. Implementations exist for a Rustide in
/// the same process and for one reached over a local connection. Calls block the calling thread, never the user
/// interface thread of the Rustide that answers.
pub trait AutomationClient: Send + Sync {
    /// Says which folders the agent was given that uses this client, by their full paths, so that it may use the files there besides those of the open solution
    /// (MCPOPTIONS-059). It is said once, before anything else is sent, and holds until the connection ends. A client through which no agent is
    /// connected has nobody to say it for, so without an implementation nothing happens.
    ///
    /// # Errors
    ///
    /// Returns [`AutomationError::FoldersRefused`] when one of them is no folder that can be found, or something else was said before, and otherwise why
    /// nothing could be said. The agent gets none of the folders then.
    fn announce_folders(&self, _folders: &[PathBuf]) -> Result<(), AutomationError> {
        Ok(())
    }

    /// Says that an agent works through this client from now on, so that the user sees how many are connected. It is one of them until the connection ends.
    /// A client through which no agent is connected has nobody to say it for, so without an implementation nothing happens.
    fn begin_session(&self) {}

    /// Sends `request` and returns the answer.
    ///
    /// # Errors
    ///
    /// Returns an [`AutomationError`] when the request cannot be delivered or no answer arrives.
    fn send(&self, request: AutomationRequest) -> Result<AutomationResponse, AutomationError>;

    /// Says that somebody has asked for something, and will get the answer from the caller. When the Rustide that answers runs in this process, it does not end
    /// before the returned value is dropped, so that the answer gets out before the connection ends (EXITING-020).
    fn begin_exchange(&self) -> Option<WorkGuard> {
        None
    }
}
