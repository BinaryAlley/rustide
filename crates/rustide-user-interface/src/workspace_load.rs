//! The [`WorkspaceLoad`] type.

use std::{
    cell::RefCell,
    future,
    path::Path,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll},
    time::SystemTime,
};

use gpui::{App, AsyncApp, Task};
use rustide_host_protocol::MessageFromHost;
use rustide_workspace::{EvaluationClearance, LanguageHostClient, PendingResponse, WorkspaceError};

use crate::{LanguageKnowledge, language_knowledge::SolutionGap};

/// The request to the language host to load a solution for its language services, shared with the task that waits for its answer.
type SharedRequest = Rc<RefCell<Option<PendingResponse>>>;

/// The language host's load of a solution for its language services. Dropping it tells the host at once to give the load up. gpui drops what a cancelled task
/// holds only a moment later, when the next load may have been asked for already (RESTORE-012).
#[derive(Debug)]
pub(crate) struct WorkspaceLoad {
    /// The request, until it is given up.
    request: SharedRequest,
    /// When it was asked for.
    start: SystemTime,
    /// Takes in how the load ends.
    _following: Task<()>,
}

impl WorkspaceLoad {
    /// Has the language host behind `client` load the solution at `path`, as `clearance` allows.
    pub(crate) fn start(client: &LanguageHostClient, path: &Path, clearance: EvaluationClearance, app: &App) -> Self {
        let start = SystemTime::now();
        let request: SharedRequest = Rc::new(RefCell::new(Some(client.open_workspace(path, clearance))));
        let awaited = Rc::clone(&request);
        let following = app.spawn(async move |task_context: &mut AsyncApp| {
            match future::poll_fn(|poll_context| poll(&awaited, poll_context)).await {
                Ok(response) => tracing::debug!(?response, "the language host loaded the solution"),
                Err(error) => tracing::warn!(%error, "the language host could not load the solution"),
            }
            task_context.update(|told_app| {
                LanguageKnowledge::set_loading(told_app, false);
                LanguageKnowledge::forget_gap(told_app, SolutionGap::Loading);
            });
        });
        Self { request, start, _following: following }
    }

    /// Returns when the load was asked for. What was on the disk before is in it.
    pub(crate) const fn start_time(&self) -> SystemTime {
        self.start
    }
}

impl Drop for WorkspaceLoad {
    fn drop(&mut self) {
        drop(self.request.take());
    }
}

/// Returns the answer to `request` once it is there. Nobody waits any more for one that was given up.
fn poll(request: &SharedRequest, context: &mut Context<'_>) -> Poll<Result<MessageFromHost, WorkspaceError>> {
    request.borrow_mut().as_mut().map_or(Poll::Pending, |pending| Pin::new(pending).poll(context))
}
