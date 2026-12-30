//! The [`PlannedChanges`] type: one change of packages for one project, or for several projects of the solution at once (NUGET-098).

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_commands::{CommandOrigin, ReadingNeeds};
use rustide_host_protocol::{OtherProjectChange, PackageChange, PackageMessageLimits};
use rustide_platform::{PathMap, is_same_path, normalize_lexically};
use rustide_workspace::{PackageFileNote, ProjectState, SolutionSession};

use crate::{packages_permission::ASK_PACKAGE_SOURCES, planned_change::PlannedChange};

/// A change that is carried out in the background for all of its projects or for none.
#[derive(Debug, Clone)]
pub(crate) struct PlannedChanges {
    /// What changes in each project, in the order of their names. There is at least one.
    parts: Arc<[PlannedChange]>,
    /// The solution as it was when this was planned, which says who builds on whom. A change of one project does not need it.
    session: Option<Arc<SolutionSession>>,
    /// Who wants it.
    origin: CommandOrigin,
    /// What the change is about when it does the same in several projects: the one package and version, or how many packages there are.
    subject: Arc<str>,
    /// Whether packages are taken out of the projects.
    is_uninstalling: bool,
    /// What an agent needs to read what it does.
    reading_needs: ReadingNeeds,
}

impl PlannedChanges {
    /// Returns the change of the one project of `part`.
    pub(crate) fn of_project(part: PlannedChange) -> Self {
        let origin = part.origin;
        Self::of(Arc::new([part]), None, origin)
    }

    /// Returns the change of the projects of `parts` in the solution of `session`, which `origin` wants. It looks at every change, so it belongs in the
    /// background when there are many.
    pub(crate) fn of_solution(parts: Vec<PlannedChange>, session: SolutionSession, origin: CommandOrigin) -> Self {
        Self::of(parts.into(), Some(Arc::new(session)), origin)
    }

    /// Creates the change with what is said about it, which is asked for on the user interface thread.
    fn of(parts: Arc<[PlannedChange]>, session: Option<Arc<SolutionSession>>, origin: CommandOrigin) -> Self {
        let changes = || parts.iter().flat_map(|part| &part.changes);
        let subject = subject_of(changes()).into();
        let is_uninstalling = changes().all(|change| matches!(change, PackageChange::Uninstall { .. }));
        let files: BTreeSet<&Path> = parts.iter().flat_map(PlannedChange::files).collect();
        let reading_needs = ReadingNeeds::of_files(files.into_iter().map(Path::to_path_buf)).and(Some(&ASK_PACKAGE_SOURCES));
        Self { parts, session, origin, subject, is_uninstalling, reading_needs }
    }

    /// Returns what changes in each project.
    pub(crate) fn parts(&self) -> &[PlannedChange] {
        &self.parts
    }

    /// Returns who wants it.
    pub(crate) const fn origin(&self) -> CommandOrigin {
        self.origin
    }

    /// Returns what an agent needs to read what is said about the whole change: Ask Package Sources, and the use of every file of it (NUGET-100).
    pub(crate) const fn reading_needs(&self) -> &ReadingNeeds {
        &self.reading_needs
    }

    /// Returns whether several projects change, so that what is said has to name them.
    pub(crate) fn has_several_projects(&self) -> bool {
        self.parts.len() > 1
    }

    /// Returns the files that the change looks at, and may write, each once.
    pub(crate) fn files(&self) -> BTreeSet<&Path> {
        self.parts.iter().flat_map(PlannedChange::files).collect()
    }

    /// Returns the projects whose packages change by what `notes` say, one list for each part, and each project once.
    pub(crate) fn changed_projects(&self, notes: &[Vec<PackageFileNote>]) -> Vec<PathBuf> {
        let mut known = PathMap::default();
        let projects = self.parts.iter().zip(notes).flat_map(|(part, part_notes)| part.changed_projects(part_notes));
        projects.filter(|project| known.insert(project, ()).is_none()).collect()
    }

    /// Returns whether it installs something, whose name a person can have found at a source.
    pub(crate) fn is_installing(&self) -> bool {
        self.parts.iter().any(PlannedChange::is_installing)
    }

    /// Returns for each part what the host has to know about the others (NUGET-069): what changes in the projects that this one builds on, and in those that
    /// change the central version of a package that this one installs. The time this takes grows with the solution, so it belongs in the background.
    pub(crate) fn others_by_part(&self) -> Vec<Vec<OtherProjectChange>> {
        let of_part = |part: &PlannedChange| {
            let built_on = if self.has_several_projects() { self.built_on_by(&part.project) } else { PathMap::default() };
            let others = self.parts.iter().filter(|other| other.project != part.project);
            let concerning = others.filter(|other| built_on.contains(&other.project) || changes_central_version(other, part));
            let told =
                concerning.map(|other| OtherProjectChange { project_path: other.project.to_string_lossy().into_owned(), changes: other.changes.clone() });
            told.take(PackageMessageLimits::CENTRAL_PROJECT_COUNT).collect()
        };
        self.parts.iter().map(of_part).collect()
    }

    /// Returns the projects of the solution that the one at `project` references, and those that these reference, and so on.
    fn built_on_by(&self, project: &Path) -> PathMap<()> {
        let mut found = PathMap::default();
        let Some(session) = &self.session else { return found };
        let mut waiting = vec![project.to_path_buf()];
        while let Some(next) = waiting.pop() {
            let Some(evaluated) = session.project_state(&next).and_then(ProjectState::last_evaluated) else { continue };
            for reference in &evaluated.project_references {
                let referenced = normalize_lexically(Path::new(reference));
                if found.insert(&referenced, ()).is_none() {
                    waiting.push(referenced);
                }
            }
        }
        found
    }

    /// Returns where the packages change: the name of the project, or how many there are.
    pub(crate) fn place(&self) -> String {
        match &*self.parts {
            [only] => only.project_name.clone(),
            several => format!("{} projects", several.len()),
        }
    }

    /// Returns what is said when it begins.
    pub(crate) fn beginning(&self) -> String {
        match &*self.parts {
            [only] => only.beginning(),
            _ if self.is_uninstalling => format!("Uninstalling {} from {}...", self.subject, self.place()),
            _ => format!("Bringing {} to {}...", self.subject, self.place()),
        }
    }

    /// Returns what is said when it has succeeded and led to `notes`, one list for each part.
    pub(crate) fn success(&self, notes: &[Vec<PackageFileNote>]) -> String {
        match (&*self.parts, notes) {
            ([only], [only_notes]) => only.clone().with_kept_versions(only_notes).success(),
            _ if self.is_uninstalling => format!("{} was uninstalled from {}.", self.subject, self.place()),
            _ => format!("{} was brought to {}.", self.subject, self.place()),
        }
    }

    /// Returns what is said when it was not made.
    pub(crate) fn failure(&self) -> String {
        match &*self.parts {
            [only] => only.failure(),
            _ if self.is_uninstalling => format!("{} was not uninstalled from {}.", self.subject, self.place()),
            _ => format!("{} was not brought to {}.", self.subject, self.place()),
        }
    }
}

/// Returns whether `other` gives a package that `part` installs another version in the central file that both follow. That one counts for `part` then.
fn changes_central_version(other: &PlannedChange, part: &PlannedChange) -> bool {
    let Some((followed, own)) = other.central_file().zip(part.central_file()) else { return false };
    let is_installed = |name: &str| part.changes.iter().any(|change| matches!(change, PackageChange::Install { package } if is_same_name(&package.name, name)));
    is_same_path(followed, own) && other.changes.iter().any(|change| matches!(change, PackageChange::Update { package } if is_installed(&package.name)))
}

/// Returns what `changes` are about: the one package and version, or how many packages there are.
fn subject_of<'changes>(changes: impl Iterator<Item = &'changes PackageChange> + Clone) -> String {
    let names: BTreeSet<String> = changes.clone().map(|change| name_of(change).to_lowercase()).collect();
    match changes.into_iter().next().filter(|_| names.len() == 1) {
        Some(PackageChange::Install { package } | PackageChange::Update { package }) => format!("{} {}", package.name, package.version),
        Some(PackageChange::Uninstall { package_name }) => package_name.clone(),
        None => format!("{} packages", names.len()),
    }
}

/// Returns why nothing was written when the project `name` of a change was removed from the solution (NUGET-099).
pub(crate) fn gone_text(name: &str) -> String {
    format!("{name} is not in the solution any more, so nothing was written.")
}

/// Returns whether `first` and `second` name the same package.
pub(crate) fn is_same_name(first: &str, second: &str) -> bool {
    first.to_lowercase() == second.to_lowercase()
}

/// Returns the name of the package that `change` is about.
pub(crate) fn name_of(change: &PackageChange) -> &str {
    match change {
        PackageChange::Install { package } | PackageChange::Update { package } => &package.name,
        PackageChange::Uninstall { package_name } => package_name,
    }
}

#[cfg(test)]
#[path = "../tests/unit/planned_changes.rs"]
mod tests;
