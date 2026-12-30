//! The [`CentralVersions`] and [`CentralFollower`] types.

use std::{
    collections::{BTreeSet, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_host_protocol::{PackageChange, PackageReference};
use rustide_platform::{PathMap, is_same_path};
use rustide_workspace::{LoadedProject, ProjectState, SolutionSession};

use crate::planned_changes::name_of;

/// The central file with the versions of packages that a project follows, usually `Directory.Packages.props`, and who else follows it (NUGET-057).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CentralVersions {
    /// The file, as evaluating the project names it.
    pub(crate) file: PathBuf,
    /// Whether the change looks at it. Uninstalling, and changing a version of the project's own, leave it alone.
    pub(crate) is_concerned: bool,
    /// The projects of the solution that follow it, if it is concerned. When several projects change at once they share the list, so that it can hold the
    /// changing one itself.
    pub(crate) followers: Arc<[CentralFollower]>,
}

/// A project that follows a central file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CentralFollower {
    /// The project file.
    pub(crate) project: PathBuf,
    /// The changed packages, in lowercase, that it references in the central version.
    pub(crate) packages: BTreeSet<String>,
}

impl CentralVersions {
    /// Returns the central file of the project at `project`, which was `evaluated`, for `changes` of its packages in the solution of `session`. A project whose
    /// versions stand in its own file has none. The followers are only those that `is_usable` lets through (NUGET-100).
    pub(crate) fn of(
        session: &SolutionSession,
        is_usable: &impl Fn(&Path) -> bool,
        project: &Path,
        evaluated: &LoadedProject,
        changes: &[PackageChange],
    ) -> Option<Self> {
        let file = central_file_of(evaluated)?;
        let is_concerned = concerned_file(evaluated, changes).is_some();
        let names: BTreeSet<String> = changes.iter().map(|change| name_of(change).to_lowercase()).collect();
        let mut followers = if is_concerned { followers_of(session, is_usable, file, &names) } else { Vec::new() };
        followers.retain(|follower| follower.project != project);
        Some(Self { file: file.to_path_buf(), is_concerned, followers: followers.into() })
    }

    /// Returns the central files of `projects`, each with its evaluation and the changes of its packages, in their order. This looks at the solution of
    /// `session` once for each file and not once for each project. The followers are only those that `is_usable` lets through.
    pub(crate) fn of_all(session: &SolutionSession, is_usable: &impl Fn(&Path) -> bool, projects: &[(&LoadedProject, &[PackageChange])]) -> Vec<Option<Self>> {
        let names: BTreeSet<String> = projects.iter().flat_map(|(_, changes)| *changes).map(|change| name_of(change).to_lowercase()).collect();
        let mut followers_by_file: PathMap<Arc<[CentralFollower]>> = PathMap::default();
        let mut central_of = |(evaluated, changes): &(&LoadedProject, &[PackageChange])| {
            let file = central_file_of(evaluated)?;
            let is_concerned = concerned_file(evaluated, changes).is_some();
            let known = followers_by_file.get(file).filter(|_| is_concerned).map(Arc::clone);
            let followers = match known {
                Some(followers) => followers,
                None if is_concerned => {
                    let found: Arc<[CentralFollower]> = followers_of(session, is_usable, file, &names).into();
                    followers_by_file.insert(file, Arc::clone(&found));
                    found
                }
                None => Arc::default(),
            };
            Some(Self { file: file.to_path_buf(), is_concerned, followers })
        };
        projects.iter().map(&mut central_of).collect()
    }

    /// Returns the other projects that get another version when that of `package` changes in the file.
    pub(crate) fn reached_by<'versions>(&'versions self, package: &str) -> impl Iterator<Item = &'versions Path> {
        let key = package.to_lowercase();
        self.followers.iter().filter(move |follower| follower.packages.contains(&key)).map(|follower| follower.project.as_path())
    }
}

/// Returns the projects of `session` that follow the central file at `file` and that `is_usable` lets through, with those of the packages `names`, in
/// lowercase, that they take from it.
fn followers_of(session: &SolutionSession, is_usable: &impl Fn(&Path) -> bool, file: &Path, names: &BTreeSet<String>) -> Vec<CentralFollower> {
    let follower = |project: PathBuf| {
        let state = session.project_state(&project).and_then(ProjectState::last_evaluated)?;
        let is_following = central_file_of(state).is_some_and(|followed| is_same_path(followed, file));
        (is_following && is_usable(&project)).then(|| CentralFollower { packages: central_packages(&state.package_references, names), project })
    };
    session.solution().project_paths().into_iter().filter_map(follower).collect()
}

/// Returns the central file that the project `evaluated` follows.
fn central_file_of(evaluated: &LoadedProject) -> Option<&Path> {
    evaluated.restore.as_ref()?.central_versions_file.as_deref().map(Path::new)
}

/// Returns the central file that the project `evaluated` follows, if `changes` of its packages look at it: installing does, and so does updating a package
/// without a version of the project's own.
pub(crate) fn concerned_file<'project>(evaluated: &'project LoadedProject, changes: &[PackageChange]) -> Option<&'project Path> {
    let file = central_file_of(evaluated)?;
    let mut updated = Vec::new();
    for change in changes {
        match change {
            PackageChange::Install { .. } => return Some(file),
            PackageChange::Update { package } => updated.push(package.name.to_lowercase()),
            PackageChange::Uninstall { .. } => {}
        }
    }
    if updated.is_empty() {
        return None;
    }
    let references = evaluated.package_references.iter().filter(|reference| reference.version.is_some());
    let with_own_version: HashSet<String> = references.map(|reference| reference.name.to_lowercase()).collect();
    updated.iter().any(|name| !with_own_version.contains(name)).then_some(file)
}

/// Returns those of the packages `names`, in lowercase, that `references` name without a version of their own.
fn central_packages(references: &[PackageReference], names: &BTreeSet<String>) -> BTreeSet<String> {
    references.iter().filter(|reference| reference.version.is_none()).map(|reference| reference.name.to_lowercase()).filter(|key| names.contains(key)).collect()
}
