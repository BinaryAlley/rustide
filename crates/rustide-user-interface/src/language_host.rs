//! The [`LanguageHost`] type.

use gpui::{App, Global};
use rustide_workspace::{LanguageHostClient, LanguageHostEvent};

use crate::StatusMessage;

/// The application's language host, which language services send their requests to. The shell sets it at start;
/// [`crate::SolutionService`] opens and closes the host's workspace with the solution, and the status bar shows when the
/// host stops (AGENTS.md rule 26).
#[derive(Debug, Clone)]
pub struct LanguageHost(pub LanguageHostClient);

impl Global for LanguageHost {}

impl LanguageHost {
    /// Makes `client` the application's language host, and shows in the status bar each time it stops: that it will be
    /// started again when needed, or that the client gave up starting it.
    pub fn set(app: &mut App, client: LanguageHostClient) {
        let events = client.events();
        app.set_global(Self(client));
        app.spawn(async move |task_app| {
            while let Ok(event) = events.recv().await {
                let LanguageHostEvent::Stopped { reason, is_given_up } = event else { continue };
                let text = if is_given_up {
                    format!("The language host stopped too often and is no longer started; code coloring by meaning is off. {reason}")
                } else {
                    format!("The language host stopped and will be started again when it is needed. {reason}")
                };
                task_app.update(|status_app| StatusMessage::set(status_app, text));
            }
        })
        .detach();
    }

    /// Returns the application's language host client, if the shell set one.
    pub fn client(app: &App) -> Option<LanguageHostClient> {
        app.try_global::<Self>().map(|host| host.0.clone())
    }
}
