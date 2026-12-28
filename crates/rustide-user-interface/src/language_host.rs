//! The [`LanguageHost`] type.

use std::path::PathBuf;

use gpui::{App, AppContext as _, Global};
use rustide_workspace::{LanguageHostClient, LanguageHostEvent};

use crate::{LanguageHostStops, LanguageKnowledge, SolutionService, StatusMessage, language_knowledge::SolutionGap};

/// The application's language host, which language services send their requests to. The shell sets it at start;
/// [`crate::SolutionService`] opens and closes the host's workspace with the solution, and the status bar shows when the
/// host stops (AGENTS.md rule 26).
#[derive(Debug, Clone)]
pub struct LanguageHost(pub LanguageHostClient);

impl Global for LanguageHost {}

impl LanguageHost {
    /// Makes `client` the application's language host, and shows in the status bar each time it stops: that it will be
    /// started again when needed, or that the client gave up starting it. Each time the host says that it knows more, [`LanguageKnowledge`] changes, and
    /// [`LanguageHostStops`] each time it stops. When the
    /// host goes without the solution because of what an agent has changed, [`SolutionService`] loads it once a person goes on (MCPOPTIONS-065).
    pub fn set(app: &mut App, client: LanguageHostClient) {
        let events = client.events();
        app.set_global(Self(client));
        app.spawn(async move |task_app| {
            while let Ok(event) = events.recv().await {
                let (reason, is_given_up) = match event {
                    LanguageHostEvent::Started => continue,
                    LanguageHostEvent::KnowledgeChanged => {
                        task_app.update(LanguageKnowledge::mark_changed);
                        continue;
                    }
                    LanguageHostEvent::WorkspaceRepeating => {
                        task_app.update(|loading_app| LanguageKnowledge::note_gap(loading_app, SolutionGap::NewHost));
                        continue;
                    }
                    LanguageHostEvent::WorkspaceRepeated => {
                        task_app.update(|loaded_app| LanguageKnowledge::forget_gap(loaded_app, SolutionGap::NewHost));
                        continue;
                    }
                    LanguageHostEvent::WorkspaceWaits => {
                        task_app.update(|waiting_app| {
                            if let Some(solution) = SolutionService::main(waiting_app) {
                                solution.update(waiting_app, SolutionService::put_off_load);
                            }
                        });
                        continue;
                    }
                    LanguageHostEvent::Stopped { reason, is_given_up } => (reason, is_given_up),
                };
                let text = if is_given_up {
                    format!("The language host stopped too often and is no longer started; code coloring by meaning is off. {reason}")
                } else {
                    format!("The language host stopped and will be started again when it is needed. {reason}")
                };
                task_app.update(|status_app| {
                    StatusMessage::set(status_app, text);
                    LanguageKnowledge::forget_gap(status_app, SolutionGap::NewHost);
                    // Whoever gives something up over the stop can say so in place of that text.
                    LanguageHostStops::mark_stopped(status_app);
                });
            }
        })
        .detach();
    }

    /// Tells the language host, if the shell set one, that Rustide has changed, made, replaced or deleted the files at `paths`, as
    /// [`LanguageHostClient::tell_of_changed_files`] does it (DIAG-016). Call it after the last of them was written. There can be tens of thousands, so the
    /// messages are made in the background.
    pub fn tell_of_changed_files(app: &App, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let Some(client) = Self::client(app) else { return };
        app.background_spawn(async move { client.tell_of_changed_files(&paths) }).detach();
    }

    /// Returns the application's language host client, if the shell set one.
    pub fn client(app: &App) -> Option<LanguageHostClient> {
        app.try_global::<Self>().map(|host| host.0.clone())
    }
}
