//! The [`SolutionService`] type: the open solution, loaded in the background.

use std::{iter, path::PathBuf, sync::Arc};

use gpui::{AppContext as _, AsyncApp, Context, SharedString, Task, WeakEntity};
use rustide_workspace::{HostLaunchOptions, SolutionLoad, SolutionLoadEvent, SolutionSession, SolutionTree};

use crate::{LanguageHost, NavigationService, StatusMessage};

/// How many events of a load the UI thread applies before it turns to input and painting, when many arrive at once.
const EVENTS_PER_TURN: usize = 64;

/// The open solution, its latest tree snapshot and its load. Features observe it.
///
/// Each event of the load changes the [`SolutionSession`] at once, on the UI thread. The tree follows: it is built from a
/// snapshot of the session in the background, one build at a time, and a build that finishes when the session has changed
/// again starts the next one. So the tree may be older than the session while the solution loads, and it is complete once
/// [`Self::is_loading`] returns `false`.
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
    /// What the status bar says about how the load ended, from the load's last event until the tree covers that event.
    outcome: Option<SharedString>,
    /// The task that applies the load's events.
    load_task: Option<Task<()>>,
    /// The build of the next tree, while one runs; dropping it drops its tree.
    build_task: Option<Task<()>>,
    /// The language host's load of the solution for its language services; dropping it cancels the load.
    workspace_task: Option<Task<()>>,
}

impl SolutionService {
    /// Creates a service with no solution open, that starts the language host with `host_options`.
    pub const fn new(host_options: HostLaunchOptions) -> Self {
        Self { host_options, session: None, tree: None, load: None, outcome: None, load_task: None, build_task: None, workspace_task: None }
    }

    /// Returns the open solution, if any.
    pub const fn session(&self) -> Option<&SolutionSession> {
        self.session.as_ref()
    }

    /// Returns the latest tree snapshot of the open solution, if any. While the solution loads it may be older than
    /// [`Self::session`].
    pub fn tree(&self) -> Option<Arc<SolutionTree>> {
        self.tree.clone()
    }

    /// Returns whether the solution is still loading, which it is until the tree shows everything the load reported.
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
        self.follow(SolutionLoad::start(path, self.host_options.clone()), context);
    }

    /// Closes the open solution, if any, and follows `load`, which is under way already. The language host does not open the
    /// solution for its language services, as it does for [`Self::open`].
    pub fn open_load(&mut self, load: SolutionLoad, context: &mut Context<'_, Self>) {
        self.close(context);
        StatusMessage::set(context, "Opening a solution...");
        self.follow(load, context);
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
        self.build_task = None;
        self.load = None;
        self.outcome = None;
        let closed = self.session.take().map(|session| (session, self.tree.take()));
        StatusMessage::set(context, StatusMessage::READY);
        context.notify();
        drop_in_background(closed, context);
    }

    /// Applies the events of `load` as they arrive.
    fn follow(&mut self, load: SolutionLoad, context: &mut Context<'_, Self>) {
        let events = load.events().clone();
        self.load = Some(load);
        self.load_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            while let Ok(event) = events.recv().await {
                let arrived = iter::once(event).chain(iter::from_fn(|| events.try_recv().ok())).take(EVENTS_PER_TURN);
                let Ok(applied_count) = service.update(task_context, |this, update_context| this.apply(arrived, update_context)) else { break };
                if applied_count == EVENTS_PER_TURN {
                    // Waiting for a task that does nothing lets the UI thread do what came in meanwhile.
                    task_context.spawn(async |_| ()).await;
                }
            }
        }));
        context.notify();
    }

    /// Applies `events` of the load, in order, and returns how many there were.
    fn apply(&mut self, events: impl Iterator<Item = SolutionLoadEvent>, context: &mut Context<'_, Self>) -> usize {
        let mut applied_count = 0;
        for event in events {
            applied_count += 1;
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
                SolutionLoadEvent::Finished => self.outcome = Some(StatusMessage::READY.into()),
                SolutionLoadEvent::Failed(error) => {
                    if let Some(session) = &mut self.session {
                        session.fail_loading_projects(&error.to_string());
                    }
                    self.outcome = Some(format!("The solution could not be loaded: {error}").into());
                }
            }
        }
        self.catch_up(context);
        context.notify();
        applied_count
    }

    /// Starts building the session's tree when the latest one is older, and ends the load when nothing is left to build after
    /// its last event. While a build runs it does neither: the end of that build comes back here.
    fn catch_up(&mut self, context: &mut Context<'_, Self>) {
        if self.build_task.is_some() {
            return;
        }
        let shown_version = self.tree.as_ref().map(|tree| tree.version());
        if let Some(session) = self.session.as_ref().filter(|session| Some(session.version()) != shown_version) {
            let snapshot = session.clone();
            let build = context.background_spawn(async move { Arc::new(snapshot.build_tree()) });
            self.build_task = Some(context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let tree = build.await;
                if service.update(task_context, |this, update_context| this.show_tree(tree, update_context)).is_err() {
                    tracing::debug!("a solution tree was built after its service was gone");
                }
            }));
        } else if let Some(outcome) = self.outcome.take() {
            self.load = None;
            StatusMessage::set(context, outcome);
        }
    }

    /// Makes `tree`, whose build just ended, the latest one.
    fn show_tree(&mut self, tree: Arc<SolutionTree>, context: &mut Context<'_, Self>) {
        self.build_task = None;
        let replaced = self.tree.replace(tree);
        self.catch_up(context);
        context.notify();
        drop_in_background(replaced, context);
    }
}

/// Drops `value`, if any, off the UI thread, because freeing a large solution takes long. It waits until the observers that
/// were just notified have let go of what they share with it.
fn drop_in_background<T: Send + 'static>(value: Option<T>, context: &mut Context<'_, SolutionService>) {
    if let Some(value) = value {
        context.defer(move |app| app.background_spawn(async move { drop(value) }).detach());
    }
}
