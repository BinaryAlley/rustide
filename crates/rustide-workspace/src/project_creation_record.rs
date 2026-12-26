//! The [`ProjectCreationRecord`] and [`ProjectCreationProgress`] types.

use rustide_host_protocol::{CreateProjectOutcome, CreateProjectRequest, MessageFromHost, ProjectCreationPlannedNotification};

/// What a host has said about the creation of one project, and what of it can be trusted (NEWPROJ-087 in specs/shell/new-project.md).
///
/// It does not touch the disk. Whoever takes away what a broken off creation left goes by [`ProjectCreationRecord::plan`] and nothing else: a plan that names a
/// wrong place never gets there, so a host that lies cannot make Rustide delete a file elsewhere.
#[derive(Debug)]
pub struct ProjectCreationRecord {
    /// What was asked for.
    request: CreateProjectRequest,
    /// The first plan, if all its places are right.
    plan: Option<ProjectCreationPlannedNotification>,
}

/// What a message of the host means for the creation of a project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectCreationProgress {
    /// The creation goes on, or the message is not about it or came after its end.
    Nothing,
    /// The creation has ended as the host says.
    Ended(CreateProjectOutcome),
    /// The host broke the rules. The creation counts as failed, and nothing that the host still says counts.
    Broken {
        /// Which rule, as a sentence.
        reason: String,
    },
}

impl ProjectCreationRecord {
    /// Starts the record of what a host says about `request`.
    pub const fn new(request: CreateProjectRequest) -> Self {
        Self { request, plan: None }
    }

    /// Returns what was asked for.
    pub const fn request(&self) -> &CreateProjectRequest {
        &self.request
    }

    /// Returns the plan by which files and folders may be taken away: the first one, if every place it names is right.
    pub const fn plan(&self) -> Option<&ProjectCreationPlannedNotification> {
        self.plan.as_ref()
    }

    /// Takes the next message of the host. This is not implemented yet: no message has a meaning.
    pub fn take(&mut self, message: MessageFromHost) -> ProjectCreationProgress {
        tracing::warn!(request_id = %self.request.request_id, "ignored a message about creating a project, which is not implemented yet");
        drop(message);
        ProjectCreationProgress::Nothing
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_creation_record.rs"]
mod tests;
