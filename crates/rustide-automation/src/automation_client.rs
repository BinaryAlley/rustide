//! The [`AutomationClient`] trait.

use crate::{AutomationError, AutomationRequest, AutomationResponse};

/// Sends automation requests to a running Rustide and waits for each answer. Implementations exist for a Rustide in
/// the same process and for one reached over a local connection. Calls block the calling thread, never the user
/// interface thread of the Rustide that answers.
pub trait AutomationClient: Send + Sync {
    /// Sends `request` and returns the answer.
    ///
    /// # Errors
    ///
    /// Returns an [`AutomationError`] when the request cannot be delivered or no answer arrives.
    fn send(&self, request: AutomationRequest) -> Result<AutomationResponse, AutomationError>;
}
