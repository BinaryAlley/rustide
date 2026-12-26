//! The [`ProjectCreationRecord`] and [`ProjectCreationProgress`] types.

use std::{
    collections::HashSet,
    path::{Path, is_separator},
};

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
    /// Whether the creation has ended or was broken off, after which nothing counts any more.
    is_over: bool,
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
        Self { request, plan: None, is_over: false }
    }

    /// Returns what was asked for.
    pub const fn request(&self) -> &CreateProjectRequest {
        &self.request
    }

    /// Returns the plan by which files and folders may be taken away: the first one, if every place it names is right.
    pub const fn plan(&self) -> Option<&ProjectCreationPlannedNotification> {
        self.plan.as_ref()
    }

    /// Takes the next message of the host and returns what it means. A message about another request, or one after the end, means nothing.
    pub fn take(&mut self, message: MessageFromHost) -> ProjectCreationProgress {
        if self.is_over {
            return ProjectCreationProgress::Nothing;
        }
        let taken = if let MessageFromHost::ProjectCreationPlannedNotification(plan) = message {
            if plan.request_id == self.request.request_id { self.take_plan(plan) } else { Ok(ProjectCreationProgress::Nothing) }
        } else if let MessageFromHost::CreateProjectResponse(response) = message {
            if response.request_id == self.request.request_id { self.take_outcome(response.outcome) } else { Ok(ProjectCreationProgress::Nothing) }
        } else {
            Ok(ProjectCreationProgress::Nothing)
        };
        let progress = taken.unwrap_or_else(|reason| ProjectCreationProgress::Broken { reason });
        self.is_over = progress != ProjectCreationProgress::Nothing;
        progress
    }

    /// Keeps `plan` if it is the first one and all its places are right; otherwise returns which rule it breaks.
    fn take_plan(&mut self, plan: ProjectCreationPlannedNotification) -> Result<ProjectCreationProgress, String> {
        if self.plan.is_some() {
            return Err("The language host planned the project twice.".to_owned());
        }
        if let Some(place) = self.wrong_place(&plan) {
            return Err(format!("The language host planned a place where nothing of the project belongs: {place}"));
        }
        self.plan = Some(plan);
        Ok(ProjectCreationProgress::Nothing)
    }

    /// Returns the end that `outcome` says, or which rule it breaks.
    fn take_outcome(&self, outcome: CreateProjectOutcome) -> Result<ProjectCreationProgress, String> {
        match &outcome {
            CreateProjectOutcome::Created { project_paths, solution_path, file_to_open, .. } => {
                let Some(plan) = &self.plan else {
                    return Err("The language host created a project without saying before what it would write.".to_owned());
                };
                let planned: HashSet<&str> = plan.files.iter().map(String::as_str).collect();
                if let Some(path) = project_paths.iter().chain(solution_path).chain(file_to_open).find(|path| !planned.contains(path.as_str())) {
                    return Err(format!("The language host names a file that it did not plan: {path}"));
                }
                self.check_solution(solution_path.as_deref())?;
            }
            CreateProjectOutcome::Refused { .. } if self.plan.is_some() => {
                return Err("The language host refused the project after it had planned it.".to_owned());
            }
            CreateProjectOutcome::Refused { .. } | CreateProjectOutcome::Cancelled | CreateProjectOutcome::Failed { .. } => {}
        }
        Ok(ProjectCreationProgress::Ended(outcome))
    }

    /// Checks that the response names `solution_path` exactly when a solution was asked for, and that it can be the file of that one: it is written to next.
    fn check_solution(&self, solution_path: Option<&str>) -> Result<(), String> {
        match (solution_path, &self.request.solution) {
            (None, Some(_)) => Err("The language host created the project without the solution that was asked for.".to_owned()),
            (Some(path), _) if !self.is_solution_file(path) => Err(format!("The language host names a solution file that was not asked for: {path}")),
            (Some(_) | None, _) => Ok(()),
        }
    }

    /// Returns the first place of `plan` where nothing of this creation can be.
    fn wrong_place<'plan>(&self, plan: &'plan ProjectCreationPlannedNotification) -> Option<&'plan str> {
        let mut has_solution = false;
        for file in &plan.files {
            let is_right = is_plain_absolute(file) && (self.is_in_project_folder(file) || (!has_solution && self.is_solution_file(file)));
            if !is_right {
                return Some(file);
            }
            has_solution = has_solution || !self.is_in_project_folder(file);
        }
        plan.folders.iter().map(String::as_str).find(|folder| !(is_plain_absolute(folder) && self.is_right_folder(folder)))
    }

    /// Returns whether `path` is below the project's folder, and not that folder itself.
    fn is_in_project_folder(&self, path: &str) -> bool {
        Path::new(path).strip_prefix(&self.request.project_folder).is_ok_and(|inner| inner.components().next().is_some())
    }

    /// Returns whether `path` can be the solution file that was asked for: in the solution's folder, with the solution's name, in one of the two formats.
    fn is_solution_file(&self, path: &str) -> bool {
        let path = Path::new(path);
        self.request.solution.as_ref().is_some_and(|solution| {
            path.parent() == Some(Path::new(&solution.folder))
                && path.file_stem().is_some_and(|name| name == solution.name.as_str())
                && path.extension().is_some_and(|extension| extension == "sln" || extension == "slnx")
        })
    }

    /// Returns whether `path` is a folder inside the project's, or on the way to the project's folder or the solution's, or one of these two.
    fn is_right_folder(&self, path: &str) -> bool {
        let is_on_the_way_to = |folder: &str| Path::new(folder).starts_with(path);
        self.is_in_project_folder(path)
            || is_on_the_way_to(&self.request.project_folder)
            || self.request.solution.as_ref().is_some_and(|solution| is_on_the_way_to(&solution.folder))
    }
}

/// Returns whether `path` is absolute and says plainly where it leads.
///
/// The text is taken apart here because [`Path::components`] leaves out a part `.`. Windows ignores spaces and periods at the end of a name, so no part may
/// consist of these alone.
fn is_plain_absolute(path: &str) -> bool {
    Path::new(path).is_absolute() && path.split(is_separator).all(|part| part.is_empty() || !part.trim_end_matches([' ', '.']).is_empty())
}

#[cfg(test)]
#[path = "../tests/unit/project_creation_record.rs"]
mod tests;
