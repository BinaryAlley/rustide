//! Asks for the packages of every project of the solution (NUGET-094, NUGET-099, NUGET-102).

use std::{
    collections::HashMap,
    convert::Infallible,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{AsyncApp, Entity};
use rustide_commands::CommandOrigin;
use rustide_host_protocol::PackageFailure;
use rustide_workspace::{LoadedProject, ProjectKind, ProjectState, SolutionSession};

use crate::{
    bounded_work::{PROJECTS_AT_ONCE, try_bounded},
    installed_packages::InstalledPackages,
    package_answers::read_installed,
    package_host::PackageHost,
    package_question::PackageQuestion,
    package_trouble::PackageTrouble,
    solution_packages::{ProjectPackages, SolutionPackages},
};

/// The packages of a project, or why they are not known.
type ListedProject = Result<Arc<InstalledPackages>, PackageTrouble>;

/// What was listed for each project, with the project as it was then.
type KnownProjects = HashMap<PathBuf, (Arc<LoadedProject>, ListedProject)>;

/// What is known about the packages of the solution.
#[derive(Debug, Clone, Default)]
pub(crate) struct SolutionListing {
    /// What was listed for each project. One that has not changed since is not asked for again.
    known: Arc<KnownProjects>,
    /// The packages of all projects together.
    pub(crate) packages: Arc<SolutionPackages>,
    /// The projects whose packages are not known, with the reasons.
    pub(crate) troubles: Arc<[ProjectTrouble]>,
}

/// A project whose packages are not known.
#[derive(Debug, Clone)]
pub(crate) struct ProjectTrouble {
    /// The project file.
    pub(crate) path: PathBuf,
    /// The name of the project.
    pub(crate) name: String,
    /// Why they are not known.
    pub(crate) trouble: PackageTrouble,
}

/// What there is to do for a new list.
struct ListingPlan {
    /// The projects that are asked for.
    asked: Vec<(PathBuf, Arc<LoadedProject>)>,
    /// What stays as it is known.
    kept: KnownProjects,
    /// The projects that could not be evaluated, with the reasons.
    failed: Vec<ProjectTrouble>,
}

impl SolutionListing {
    /// Returns the list with the packages as they are shown, and nothing known, so that every project is asked for again.
    pub(crate) fn forgotten(&self) -> Self {
        Self { packages: Arc::clone(&self.packages), ..Self::default() }
    }

    /// Lists the packages of the solution of `session`, on behalf of `origin`, and asks `host` only for the projects that have changed since this list.
    /// Returns `None` while a project is still being read: its end is a change of the solution, after which this is asked for once more.
    pub(crate) async fn renewed(self, session: SolutionSession, host: &Entity<PackageHost>, origin: CommandOrigin, app: &AsyncApp) -> Option<Self> {
        let known = Arc::clone(&self.known);
        let plan = app.background_executor().spawn(async move { ListingPlan::of(&session, &known) }).await?;
        let ListingPlan { asked, kept, failed } = plan;
        let works = asked.into_iter().map(|(path, evaluated)| list_project(path, evaluated, host, origin, app)).collect();
        let Ok(listed) = try_bounded(works, PROJECTS_AT_ONCE).await;
        Some(app.background_executor().spawn(async move { Self::of(kept.into_iter().chain(listed).collect(), failed) }).await)
    }

    /// Brings `known` together with the projects that have `failed` before.
    fn of(known: KnownProjects, mut failed: Vec<ProjectTrouble>) -> Self {
        let mut projects = Vec::new();
        for (path, (evaluated, listed)) in &known {
            let name = name_of(path);
            match listed {
                Ok(packages) => {
                    projects.push(ProjectPackages { path: path.clone(), name, evaluated: Arc::clone(evaluated), packages: Arc::clone(packages) });
                }
                Err(trouble) => failed.push(ProjectTrouble { path: path.clone(), name, trouble: trouble.clone() }),
            }
        }
        failed.sort_by_cached_key(|project| project.name.to_lowercase());
        Self { known: Arc::new(known), packages: Arc::new(SolutionPackages::of(projects)), troubles: failed.into() }
    }
}

impl ListingPlan {
    /// Returns what has to be done for the solution of `session` when `known` was listed before, or `None` while a project is being read.
    fn of(session: &SolutionSession, known: &KnownProjects) -> Option<Self> {
        let mut plan = Self { asked: Vec::new(), kept: HashMap::new(), failed: Vec::new() };
        for path in session.solution().project_paths() {
            let path: PathBuf = path;
            // A container project has no packages, whatever became of it (SETREE-047).
            if ProjectKind::is_container_project(&path) {
                continue;
            }
            match session.project_state(&path) {
                Some(ProjectState::Loading) => return None,
                Some(ProjectState::Failed { message }) => {
                    let trouble = PackageTrouble::Failed(PackageFailure::Failed { message: message.clone() });
                    plan.failed.push(ProjectTrouble { name: name_of(&path), path, trouble });
                }
                Some(ProjectState::Loaded(evaluated) | ProjectState::Outdated { project: evaluated, .. }) => match known.get(&path) {
                    Some((before, listed)) if Arc::ptr_eq(before, evaluated) && listed.is_ok() => {
                        plan.kept.insert(path, (Arc::clone(before), listed.clone()));
                    }
                    Some(_) | None => plan.asked.push((path, Arc::clone(evaluated))),
                },
                // The packages of an unloaded project are nobody's concern until it is loaded again (SECTX-058).
                Some(ProjectState::Unloaded) | None => {}
            }
        }
        Some(plan)
    }
}

/// Lists the packages of the project at `path`, which was `evaluated`: what its last restore wrote, or what it names when there was none (NUGET-050). A project
/// for which nothing is restored has what it names.
async fn list_project(
    path: PathBuf,
    evaluated: Arc<LoadedProject>,
    host: &Entity<PackageHost>,
    origin: CommandOrigin,
    app: &AsyncApp,
) -> Result<(PathBuf, (Arc<LoadedProject>, ListedProject)), Infallible> {
    let named = Arc::clone(&evaluated);
    let listed = match evaluated.restore.as_ref().map(|restore| restore.folder.clone()) {
        None => Ok(InstalledPackages::named(&named.package_references)),
        Some(restore_folder) => {
            let question = PackageQuestion::Installed { project_path: path.to_string_lossy().into_owned(), restore_folder };
            let pending = app.update(|ask_app| host.update(ask_app, |asked, context| asked.ask(question, origin, context)));
            let answer = pending.wait().await;
            let read = async move {
                answer.and_then(|message| read_installed(&message)).map(|listed| listed.unwrap_or_else(|| InstalledPackages::named(&named.package_references)))
            };
            app.background_executor().spawn(read).await
        }
    };
    Ok((path, (evaluated, listed.map(Arc::new))))
}

/// Returns the name of the project at `path`.
fn name_of(path: &Path) -> String {
    path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}
