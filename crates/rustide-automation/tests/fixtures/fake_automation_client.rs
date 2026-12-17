//! The [`FakeAutomationClient`] type.

use parking_lot::Mutex;

use crate::{AutomationClient, AutomationError, AutomationRequest, AutomationResponse};

/// An [`AutomationClient`] that answers from a list of prepared responses, in order, and records every request.
#[derive(Debug, Default)]
pub struct FakeAutomationClient {
    /// The answers still to give, first first.
    responses: Mutex<Vec<Result<AutomationResponse, AutomationError>>>,
    /// Every request received, in order.
    requests: Mutex<Vec<AutomationRequest>>,
}

impl FakeAutomationClient {
    /// Adds `response` to the end of the answers to give.
    pub fn push_response(&self, response: Result<AutomationResponse, AutomationError>) {
        self.responses.lock().push(response);
    }

    /// Returns every request received so far.
    pub fn requests(&self) -> Vec<AutomationRequest> {
        self.requests.lock().clone()
    }
}

impl AutomationClient for FakeAutomationClient {
    fn send(&self, request: AutomationRequest) -> Result<AutomationResponse, AutomationError> {
        self.requests.lock().push(request);
        let mut responses = self.responses.lock();
        if responses.is_empty() {
            return Err(AutomationError::Disconnected { reason: "the fake has no more responses".to_owned() });
        }
        responses.remove(0)
    }
}
