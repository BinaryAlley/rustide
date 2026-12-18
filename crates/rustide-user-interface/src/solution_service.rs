//! The [`SolutionService`] type: the open solution, loaded in the background.

use std::{path::PathBuf, sync::Arc};

use gpui::{Context, Task};
use rustide_workspace::{HostLaunchOptions, SolutionLoad, SolutionLoadEvent, SolutionSession, SolutionTree};

use crate::{LanguageHost, NavigationService, StatusMessage};

/// The open solution, its latest tree snapshot and its load. Features observe it.
#[derive(Debug)]
pub struct SolutionService {
    /// How to start the language host.
    host_options: HostLaunchOptions,
    /// The open solution, once its file was read.
    session: Option<SolutionSession>,
    /// The latest tree snapshot of the open solution.
    tree: Option<Arc<SolutionTree>>,
    /// The load in progress; dropping it stops the language host.
    load: Option<SolutionLoad>,
    /// The task that applies the load's events.
    load_task: Option<Task<()>>,
    /// The language host's load of the solution for its language services; dropping it cancels the load.
    workspace_task: Option<Task<()>>,
}

impl SolutionService {
    /// Creates a service with no solution open, that starts the language host with `host_options`.
    pub const fn new(host_options: HostLaunchOptions) -> Self {
        Self { host_options, session: None, tree: None, load: None, load_task: None, workspace_task: None }
    }

    /// Returns the open solution, if any.
    pub const fn session(&self) -> Option<&SolutionSession> {
        self.session.as_ref()
    }

    /// Returns the latest tree snapshot of the open solution, if any.
    pub fn tree(&self) -> Option<Arc<SolutionTree>> {
        self.tree.clone()
    }

    /// Returns whether the solution is still loading.
    pub const fn is_loading(&self) -> bool {
        self.load.is_some()
    }

    /// Closes the open solution, if any, and starts opening the solution at `path` in the background.
    pub fn open(&mut self, path: PathBuf, context: &mut Context<'_, Self>) {
        self.close(context);
        StatusMessage::set(context, format!("Opening {}...", path.display()));
        if let Some(client) = LanguageHost::client(context) {
            let opened = client.open_workspace(&path);
            self.workspace_task = Some(context.spawn(async move |_, _| match opened.await {
                Ok(response) => tracing::debug!(?response, "the language host loaded the solution"),
                Err(error) => tracing::warn!(%error, "the language host could not load the solution"),
            }));
        }
        let load = SolutionLoad::start(path, self.host_options.clone());
        let events = load.events().clone();
        self.load = Some(load);
        self.load_task = Some(context.spawn(async move |service, task_context| {
            while let Ok(event) = events.recv().await {
                if service.update(task_context, |this, update_context| this.apply(event, update_context)).is_err() {
                    break;
                }
            }
        }));
        context.notify();
    }

    /// Closes the open solution, if any, stopping its load, and empties the navigation history (NAVHIST-037).
    pub fn close(&mut self, context: &mut Context<'_, Self>) {
        NavigationService::clear(context);
        if self.session.is_some() || self.load.is_some() {
            self.workspace_task = None;
            if let Some(client) = LanguageHost::client(context) {
                client.close_workspace();
            }
        }
        self.load_task = None;
        self.load = None;
        self.session = None;
        self.tree = None;
        StatusMessage::set(context, StatusMessage::READY);
        context.notify();
    }

    /// Applies one event of the load.
    fn apply(&mut self, event: SolutionLoadEvent, context: &mut Context<'_, Self>) {
        match event {
            SolutionLoadEvent::SolutionRead(solution) => {
                StatusMessage::set(context, format!("Loading the projects of {}...", solution.name()));
                self.session = Some(SolutionSession::new(solution));
            }
            SolutionLoadEvent::ProjectEvaluated { project_path, outcome } => {
                if let Some(session) = &mut self.session {
                    session.apply_project_outcome(&project_path, outcome);
                }
            }
            SolutionLoadEvent::Finished => {
                self.load = None;
                StatusMessage::set(context, StatusMessage::READY);
            }
            SolutionLoadEvent::Failed(error) => {
                self.load = None;
                if let Some(session) = &mut self.session {
                    session.fail_loading_projects(&error.to_string());
                }
                StatusMessage::set(context, format!("The solution could not be loaded: {error}"));
            }
        }
        self.tree = self.session.as_ref().map(|session| Arc::new(session.build_tree()));
        context.notify();
    }
}
