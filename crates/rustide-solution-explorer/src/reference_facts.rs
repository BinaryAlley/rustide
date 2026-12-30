//! The [`ReferenceFacts`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::{PathSet, is_same_path, normalize_lexically};
use rustide_text::EncodingDetection;
use rustide_workspace::{DependentProjects, ProjectKind, ProjectReferences, ProjectState, SolutionEntry, SolutionSession, TextFile};

use crate::reference_rows::{BlockedReason, OtherProject};

/// What is known about one of the other projects.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ProjectFact {
    /// Whether the project references it already.
    pub(crate) is_referenced: bool,
    /// Why that cannot be changed, if it cannot.
    pub(crate) blocked: Option<BlockedReason>,
    /// Whether its file is missing.
    pub(crate) is_missing: bool,
}

impl ProjectFact {
    /// Returns whether the dialog has a row for it. One whose file is missing cannot be added, but a reference to it can go.
    pub(crate) const fn can_be_listed(&self) -> bool {
        self.is_referenced || !self.is_missing
    }
}

/// What the solution, and once it was read the project file, say about the projects that a project can reference.
#[derive(Debug)]
pub(crate) struct ReferenceFacts {
    /// The version of the solution that it is about ([`SolutionSession::version`]).
    pub(crate) version: u64,
    /// All other projects of the solution, by name.
    pub(crate) projects: Arc<[OtherProject]>,
    /// What is known about each of them, in the same order.
    pub(crate) known: Arc<[ProjectFact]>,
    /// Why the project file cannot be changed, if that shows already.
    pub(crate) problem: Option<String>,
}

impl ReferenceFacts {
    /// Returns what `session` alone knows about the projects that the one at `target` can reference. This asks nobody, so the dialog opens with it.
    pub(crate) fn of_session(session: &SolutionSession, target: &Path) -> Self {
        let mut projects = Vec::new();
        add_projects(session.solution().entries(), &mut projects);
        let referenced: PathSet = evaluated_references(session, target).into_iter().collect();
        // A container project cannot be referenced (SETREE-047), but a reference to one that is there can go.
        let can_be_offered = |path: &Path| !ProjectKind::is_container_project(path) || referenced.contains(path);
        projects.retain(|project| !is_same_path(&project.path, target) && can_be_offered(&project.path));
        projects.sort_by_cached_key(|project| (project.name.to_lowercase(), project.path.clone()));
        let known = projects.iter().map(|project| ProjectFact { is_referenced: referenced.contains(&project.path), ..ProjectFact::default() }).collect();
        Self { version: session.version(), projects: projects.into(), known, problem: None }
    }

    /// Returns the same with what the project file itself names (REFS-012), the projects that depend on this one (REFS-009) and those whose files are missing.
    /// It reads the disk and visits every reference of the solution, so it belongs on a background thread.
    pub(crate) fn look_up(session: &SolutionSession, target: &Path, detection: EncodingDetection) -> Self {
        let facts = Self::of_session(session, target);
        let dependent = DependentProjects::find(session, target);
        let read = TextFile::read_as(target, detection).map_err(|error| error.reason());
        let references = read.and_then(|file| ProjectReferences::parse(target, &file.text).map_err(|error| error.to_string()));
        let known = facts.projects.iter().zip(facts.known.iter()).map(|(project, fact)| {
            let is_evaluated = fact.is_referenced;
            let is_referenced = is_evaluated || references.as_ref().is_ok_and(|named| named.names(&project.path));
            let elsewhere = references.as_ref().ok().filter(|_| is_evaluated).and_then(|named| named.check_can_remove(&project.path).err());
            let blocked = if is_referenced {
                elsewhere.map(|error| BlockedReason::NamedElsewhere(error.to_string()))
            } else {
                dependent.way_from(&project.path).map(BlockedReason::Circle)
            };
            ProjectFact { is_referenced, blocked, is_missing: !project.path.is_file() }
        });
        let known = known.collect();
        Self { known, problem: references.err(), ..facts }
    }
}

/// Returns the project files that the project at `target` references, each once, as the language host found them; none while it is not loaded.
pub(crate) fn evaluated_references(session: &SolutionSession, target: &Path) -> Vec<PathBuf> {
    let Some(ProjectState::Loaded(project)) = session.project_state(target) else { return Vec::new() };
    let mut seen = PathSet::default();
    let mut found: Vec<PathBuf> = project.project_references.iter().map(|path| normalize_lexically(Path::new(path))).collect();
    found.retain(|path| {
        let is_new = !seen.contains(path);
        seen.extend([path.clone()]);
        is_new
    });
    found
}

/// Adds the projects of `entries`, at any depth, to `projects`.
pub(crate) fn add_projects(entries: &[SolutionEntry], projects: &mut Vec<OtherProject>) {
    for entry in entries {
        match entry {
            SolutionEntry::Folder { entries: inner, .. } => add_projects(inner, projects),
            SolutionEntry::Project { name, path } => projects.push(OtherProject { name: name.clone(), path: path.clone() }),
            SolutionEntry::File { .. } => {}
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/reference_facts.rs"]
mod tests;
