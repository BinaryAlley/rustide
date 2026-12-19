//! Letting AI agents reach the desktop app exactly while the user has MCP on (MCPOPTIONS-011, MCPOPTIONS-012, MCPOPTIONS-016).

use std::path::{Path, PathBuf};

use gpui::{App, AsyncApp};
use rustide_automation::{AutomationEndpoint, AutomationError, AutomationListener, ChannelAutomationClient};
use rustide_user_interface::{AgentAcceptance, AgentConnections, AgentPermissions, StatusMessage};

/// Lets agents attach through `client` while the user has MCP on, and publishes where in `endpoint_file` for as long. While MCP is off no port is open and
/// nothing is published. Opening the port and the file happen in the background. When that fails, the status bar and the options window say so, and it is
/// tried again when the user switches MCP on the next time.
pub(crate) fn follow_mcp_switch(app: &mut App, client: ChannelAutomationClient, endpoint_file: PathBuf) {
    let changes = AgentPermissions::changes(app);
    app.spawn(async move |task_app| {
        let mut was_on = false;
        let mut listener: Option<AutomationListener> = None;
        loop {
            let is_on = task_app.update(|update_app| AgentPermissions::is_mcp_on(update_app));
            if is_on && !was_on {
                listener = start_listening(client.clone(), endpoint_file.clone(), task_app).await;
            } else if !is_on && was_on {
                stop_listening(listener.take(), endpoint_file.clone(), task_app).await;
            }
            was_on = is_on;
            if changes.recv().await.is_err() {
                return;
            }
        }
    })
    .detach();
}

/// Opens the port and publishes it in `endpoint_file`. Returns nothing when that failed, after telling the user.
async fn start_listening(client: ChannelAutomationClient, endpoint_file: PathBuf, app: &mut AsyncApp) -> Option<AutomationListener> {
    let started = app.update(|update_app| update_app.background_executor().clone()).spawn(async move { listen(client, &endpoint_file) }).await;
    app.update(|update_app| match started {
        Ok(listener) => {
            AgentConnections::set_acceptance(update_app, AgentAcceptance::On);
            Some(listener)
        }
        Err(error) => {
            tracing::warn!(%error, "agents cannot attach to this Rustide");
            let reason = match error {
                AutomationError::ConnectionFailed { reason } => reason,
                AutomationError::Disconnected { .. } | AutomationError::FoldersRefused { .. } | AutomationError::InvalidMessage { .. } => error.to_string(),
            };
            let message = format!("MCP is switched on, but no AI agent can connect, because Rustide could not open a port for it: {reason}");
            StatusMessage::set(update_app, message.clone());
            AgentConnections::set_acceptance(update_app, AgentAcceptance::Failed(message));
            None
        }
    })
}

/// Ends every connection, closes the port of `listener` and takes back what was published in `endpoint_file`.
async fn stop_listening(listener: Option<AutomationListener>, endpoint_file: PathBuf, app: &mut AsyncApp) {
    let background = app.update(|update_app| {
        AgentConnections::set_acceptance(update_app, AgentAcceptance::Off);
        AgentConnections::end_all(update_app);
        update_app.background_executor().clone()
    });
    let Some(listener) = listener else { return };
    background
        .spawn(async move {
            let endpoint = listener.endpoint().clone();
            listener.close();
            withdraw(&endpoint, &endpoint_file);
        })
        .await;
    // An agent can have connected while the port was being closed.
    app.update(AgentConnections::end_all);
}

/// Opens a port for agents and publishes it in `endpoint_file`.
///
/// # Errors
///
/// Returns why agents cannot attach. No port is open then.
fn listen(client: ChannelAutomationClient, endpoint_file: &Path) -> Result<AutomationListener, AutomationError> {
    let listener = AutomationListener::start(client)?;
    match listener.endpoint().write(endpoint_file) {
        Ok(()) => {
            tracing::debug!(file = %endpoint_file.display(), "listening for automation");
            Ok(listener)
        }
        Err(error) => {
            listener.close();
            Err(error)
        }
    }
}

/// Takes back `endpoint`, which was published in `endpoint_file`.
fn withdraw(endpoint: &AutomationEndpoint, endpoint_file: &Path) {
    if let Err(error) = endpoint.withdraw(endpoint_file) {
        tracing::warn!(%error, "the published endpoint of this Rustide could not be removed, but nobody answers there any more");
    }
}
