//! The [`TiedFiles`] type.

use std::path::{Path, PathBuf};

use rustide_platform::{PathMap, PathSet};

use crate::{SolutionSession, file_nesting::file_name_of};

/// The files that the projects of a solution tie to others in the same folder, such as those that a designer makes, by the file that they are tied to.
#[derive(Debug, Default)]
pub(crate) struct TiedFiles {
    /// The tied files of each file, whose name is in lower case here, because MSBuild does not tell cases apart.
    by_owner: PathMap<Vec<PathBuf>>,
}

impl TiedFiles {
    /// Collects those of the projects of `session` as they were evaluated last.
    pub(crate) fn of(session: &SolutionSession) -> Self {
        let mut tied = Self::default();
        for item in session.evaluated_projects().flat_map(|project| project.items.iter()) {
            let path = Path::new(&item.path);
            let Some(owner) = item.dependent_upon.as_deref().map(|tie| path.with_file_name(file_name_of(tie).to_lowercase())) else { continue };
            match tied.by_owner.get_mut(&owner) {
                Some(files) => files.push(path.to_path_buf()),
                None => {
                    tied.by_owner.insert(&owner, vec![path.to_path_buf()]);
                }
            }
        }
        tied
    }

    /// Returns the file at `owner`, followed by those of the files tied to it, and to these in turn, that `goes_along` takes. Each comes once.
    pub(crate) fn with_tied(&self, owner: &Path, goes_along: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
        let mut files = vec![owner.to_path_buf()];
        let mut known: PathSet = files.iter().cloned().collect();
        let mut place = 0;
        while let Some(file) = files.get(place).cloned() {
            let name = file.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            for tied in self.by_owner.get(&file.with_file_name(name)).into_iter().flatten().filter(|path| goes_along(path)) {
                if !known.contains(tied) {
                    known.extend([tied.clone()]);
                    files.push(tied.clone());
                }
            }
            place += 1;
        }
        files
    }
}
