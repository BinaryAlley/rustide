//! The [`ChannelAutomationClient`] type and [`start_automation`].

use gpui::{App, Task};

use crate::{AutomationClient, AutomationError, AutomationRequest, AutomationResponse, answer_request};

/// A request on its way to the user interface thread, with where to send the answer.
type PendingRequest = (AutomationRequest, async_channel::Sender<AutomationResponse>);

/// An [`AutomationClient`] for a Rustide in the same process. Requests are answered on the user interface thread,
/// between frames, so they never block it (AGENTS.md rule 63). Calls block the calling thread until the answer
/// arrives, so they MUST NOT be made from the user interface thread itself.
#[derive(Debug, Clone)]
pub struct ChannelAutomationClient {
    /// Where requests go.
    sender: async_channel::Sender<PendingRequest>,
}

/// Starts answering automation requests in `app`. Returns a client and the task that answers; the task ends when
/// every clone of the client is dropped.
pub fn start_automation(app: &mut App) -> (ChannelAutomationClient, Task<()>) {
    let (sender, receiver) = async_channel::unbounded::<PendingRequest>();
    let task = app.spawn(async move |task_app| {
        while let Ok((request, reply)) = receiver.recv().await {
            let response = task_app.update(|update_app| answer_request(request, update_app));
            if reply.send(response).await.is_err() {
                tracing::debug!("an automation client stopped waiting for its answer");
            }
        }
    });
    (ChannelAutomationClient { sender }, task)
}

impl AutomationClient for ChannelAutomationClient {
    fn send(&self, request: AutomationRequest) -> Result<AutomationResponse, AutomationError> {
        let (reply_sender, reply_receiver) = async_channel::bounded(1);
        self.sender.send_blocking((request, reply_sender)).map_err(|_| AutomationError::Disconnected { reason: "Rustide stopped answering".to_owned() })?;
        reply_receiver.recv_blocking().map_err(|_| AutomationError::Disconnected { reason: "Rustide stopped before answering".to_owned() })
    }
}
