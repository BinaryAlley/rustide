//! The [`DependentProjects`] type.

use std::{
    collections::VecDeque,
    iter,
    path::{Path, PathBuf},
};

use rustide_platform::{PathMap, normalize_lexically};

use crate::{ProjectState, SolutionSession};

/// The projects of a solution that depend on one project, directly or through others, and on which way (REFS-009). A reference from that project to one of
/// them would close a circle.
#[derive(Debug, Clone)]
pub struct DependentProjects {
    /// For each of them the project that it references on the shortest way. The project they depend on leads to itself.
    next: PathMap<PathBuf>,
}

impl DependentProjects {
    /// Finds the projects of `session` that depend on the project file at `target`, by what the language host said about the loaded ones. This visits every
    /// reference of the solution, so it belongs on a background thread.
    pub fn find(session: &SolutionSession, target: &Path) -> Self {
        let mut references_to: PathMap<Vec<PathBuf>> = PathMap::default();
        for path in session.solution().project_paths() {
            let Some(ProjectState::Loaded(project)) = session.project_state(&path) else { continue };
            for referenced in &project.project_references {
                let referenced = normalize_lexically(Path::new(referenced));
                match references_to.get_mut(&referenced) {
                    Some(sources) => sources.push(path.clone()),
                    None => drop(references_to.insert(&referenced, vec![path.clone()])),
                }
            }
        }
        let mut next = PathMap::default();
        next.insert(target, target.to_path_buf());
        let mut waiting = VecDeque::from([target.to_path_buf()]);
        while let Some(reached) = waiting.pop_front() {
            for source in references_to.get(&reached).into_iter().flatten() {
                if !next.contains(source) {
                    next.insert(source, reached.clone());
                    waiting.push_back(source.clone());
                }
            }
        }
        Self { next }
    }

    /// Returns the projects on the way from the project file at `project` to the one it depends on, with both of these, or `None` when it does not depend on
    /// it.
    pub fn way_from(&self, project: &Path) -> Option<Vec<PathBuf>> {
        let next = self.next.get(project)?;
        // The project at the end leads to itself.
        let following = |path: &PathBuf| self.next.get(path).filter(|following| *following != path).cloned();
        let rest = iter::successors(Some(next.clone()), following);
        Some(if next == project { vec![next.clone()] } else { iter::once(project.to_path_buf()).chain(rest).collect() })
    }
}

#[cfg(test)]
#[path = "../tests/unit/dependent_projects.rs"]
mod tests;
