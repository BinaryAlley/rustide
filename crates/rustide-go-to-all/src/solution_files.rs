//! The [`SolutionFiles`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::PathMap;
use rustide_workspace::{NodeKind, SolutionTree};

/// A project, as the rows name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamedProject {
    /// Its name.
    pub(crate) name: String,
    /// The path of its file.
    pub(crate) path: PathBuf,
}

/// A file of the solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SolutionFile {
    /// Its path.
    pub(crate) path: PathBuf,
    /// Its name.
    pub(crate) name: String,
    /// Its path from the folder of the solution on, or the whole one when it lies elsewhere.
    pub(crate) place: String,
    /// The project that holds it, the first when several do.
    pub(crate) project: Option<Arc<NamedProject>>,
    /// The other projects that it is linked into.
    pub(crate) further_projects: Vec<Arc<NamedProject>>,
}

/// Every file of the solution once, in the order of the paths, with the project files and the solution file itself.
#[derive(Debug, Default)]
pub(crate) struct SolutionFiles {
    /// The files.
    pub(crate) files: Vec<Arc<SolutionFile>>,
    /// The folder of the solution.
    pub(crate) folder: PathBuf,
    /// The place of each file in the list.
    positions: PathMap<usize>,
}

impl SolutionFiles {
    /// Collects the files of `tree`. It walks the tree, so it is work for the background.
    pub(crate) fn of(tree: &SolutionTree) -> Self {
        let folder = tree.node(tree.root()).and_then(|root| root.path()).and_then(|path| path.parent()).map(Path::to_path_buf).unwrap_or_default();
        let mut found: Vec<(String, SolutionFile)> = Vec::new();
        let mut waiting: Vec<(_, Option<Arc<NamedProject>>)> = vec![(tree.root(), None)];
        while let Some((node_id, around)) = waiting.pop() {
            let Some(node) = tree.node(node_id) else { continue };
            let is_project = matches!(node.kind(), NodeKind::Project(_) | NodeKind::FailedProject);
            let project = match node.path() {
                Some(path) if is_project => Some(Arc::new(NamedProject { name: node.text().to_owned(), path: path.clone() })),
                Some(_) | None => around,
            };
            waiting.extend(node.children().iter().map(|child| (*child, project.clone())));
            let is_file = is_project || matches!(node.kind(), NodeKind::Solution | NodeKind::File(_));
            if let Some(path) = node.path().filter(|_| is_file) {
                found.push(named_file(path, &folder, project));
            }
        }
        found.sort_by(|(one, _), (other, _)| one.cmp(other));
        let (mut once, mut positions): (Vec<SolutionFile>, _) = (Vec::with_capacity(found.len()), PathMap::default());
        for (_, file) in found {
            match positions.get(&file.path).and_then(|position: &usize| once.get_mut(*position)) {
                Some(known) => known.further_projects.extend(file.project),
                None => {
                    positions.insert(&file.path, once.len());
                    once.push(file);
                }
            }
        }
        Self { files: once.into_iter().map(Arc::new).collect(), folder, positions }
    }

    /// Returns the file at `path`, if it is one of the solution.
    pub(crate) fn get(&self, path: &Path) -> Option<&Arc<SolutionFile>> {
        self.files.get(*self.positions.get(path)?)
    }

    /// Returns the file at `path` alone, whether or not it is one of the solution.
    pub(crate) fn only(&self, path: &Path) -> Self {
        let file = self.get(path).cloned().unwrap_or_else(|| Arc::new(named_file(path, &self.folder, None).1));
        let mut positions = PathMap::default();
        positions.insert(path, 0);
        Self { files: vec![file], folder: self.folder.clone(), positions }
    }

    /// Returns how the rows write `path`: from the folder of the solution on when it is below it.
    pub(crate) fn place_of(&self, path: &Path) -> String {
        path.strip_prefix(&self.folder).unwrap_or(path).display().to_string()
    }
}

/// Returns the file at `path` with what it is sorted by.
fn named_file(path: &Path, folder: &Path, project: Option<Arc<NamedProject>>) -> (String, SolutionFile) {
    let place = path.strip_prefix(folder).unwrap_or(path).display().to_string();
    let name = path.file_name().map_or_else(|| place.clone(), |name| name.to_string_lossy().into_owned());
    (place.to_lowercase(), SolutionFile { path: path.to_path_buf(), name, place, project, further_projects: Vec::new() })
}

#[cfg(test)]
#[path = "../tests/unit/solution_files.rs"]
mod tests;
