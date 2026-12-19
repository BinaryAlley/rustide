//! The [`FilesToSearch`] type.

use std::{
    collections::{HashMap, hash_map::Entry},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    vec,
};

use rustide_platform::{is_hidden_folder, is_on_another_computer, normalize_lexically};
use rustide_text::TextSnapshot;
use rustide_workspace::{NodeId, SolutionTree};

use crate::{
    file_to_search::{FileToSearch, ON_ANOTHER_COMPUTER, TextSource},
    folder_walk::{FolderWalk, is_left_out},
    path_key::PathKey,
    search_access::{FOLDER_REFUSAL, SearchAccess},
};

/// What a search looks at, taken from the solution and the open documents at the moment when it began. Nothing of it was looked up on the disk yet.
#[derive(Debug, Clone)]
pub(crate) struct FilesToSearch {
    /// The files of the place to look in.
    pub(crate) listing: FileListing,
    /// The folder of the open solution.
    pub(crate) solution_folder: Option<PathBuf>,
    /// Every open document with its text, or `None` for one that has none, such as while it loads.
    pub(crate) documents: Vec<(PathBuf, Option<TextSnapshot>)>,
}

/// How the files of a place to look in are found.
#[derive(Debug, Clone)]
pub(crate) enum FileListing {
    /// Below a node of the solution.
    Tree(Arc<SolutionTree>, NodeId),
    /// In a folder and below it.
    Folder(PathBuf),
    /// They are these.
    Files(Vec<PathBuf>),
}

/// The files that a search goes through, in the order of their paths, each once (FINDFILES-041). Taking the next one can read a folder.
#[derive(Debug)]
pub(crate) struct OrderedFiles {
    /// The files, as the place to look in gives them.
    files: FileSequence,
    /// The texts of the open documents, with the paths by which they are open.
    documents: HashMap<PathKey, (PathBuf, Option<TextSnapshot>)>,
}

/// The files of a place to look in, in order.
#[derive(Debug)]
enum FileSequence {
    /// They are known.
    Known(vec::IntoIter<FileToSearch>),
    /// They are found on the way.
    Walk(FolderWalk),
}

impl FilesToSearch {
    /// Checks whether `access` allows to look which files there are. A folder can lead elsewhere than its name says, and then not even the number of its files
    /// is for an agent (FINDFILES-064). Call it off the user interface thread, before [`Self::into_ordered`].
    ///
    /// # Errors
    ///
    /// Returns that the folder is closed.
    pub(crate) fn check(&self, access: &SearchAccess) -> Result<(), String> {
        match &self.listing {
            FileListing::Folder(folder) => access.follow(folder).map(drop).map_err(|_| FOLDER_REFUSAL.to_owned()),
            FileListing::Tree(..) | FileListing::Files(_) => Ok(()),
        }
    }

    /// Finds the files and puts them in order. Call it off the user interface thread.
    pub(crate) fn into_ordered(self) -> OrderedFiles {
        let Self { listing, solution_folder, documents } = self;
        let files = match listing {
            FileListing::Tree(tree, node_id) => {
                let files = FileFilter::new(solution_folder.as_deref());
                FileSequence::Known(files.in_order(tree.files_below(node_id)).into_iter())
            }
            FileListing::Folder(folder) => FileSequence::Walk(FolderWalk::new(folder)),
            FileListing::Files(files) => {
                FileSequence::Known(in_order(files.iter().map(|path| FileToSearch::new(path, TextSource::Disk)).collect()).into_iter())
            }
        };
        let documents = documents.into_iter().map(|(path, text)| (PathKey::new(&normalize_lexically(&path)), (path, text))).collect();
        OrderedFiles { files, documents }
    }
}

impl Iterator for OrderedFiles {
    type Item = FileToSearch;

    fn next(&mut self) -> Option<FileToSearch> {
        let mut file = match &mut self.files {
            FileSequence::Known(files) => files.next(),
            FileSequence::Walk(walk) => walk.next(),
        }?;
        if let Some((path, text)) = self.documents.get(&file.key) {
            // What goes to a result finds the document by the path by which it is open.
            file.path.clone_from(path);
            if let Some(text) = text {
                file.source = TextSource::Document(text.clone());
            }
        }
        Some(file)
    }
}

/// Leaves out the files of a solution that the default file types and hidden folders exclude (FINDFILES-012, FINDFILES-018).
struct FileFilter<'folder> {
    /// The folder of the solution and its key. Only folders below it count.
    base: Option<(&'folder Path, PathKey)>,
    /// Which folders are hidden, as far as that was looked up.
    hidden_folders: HashMap<PathBuf, bool>,
}

impl<'folder> FileFilter<'folder> {
    /// Creates the filter for the solution in `solution_folder`.
    fn new(solution_folder: Option<&'folder Path>) -> Self {
        Self { base: solution_folder.map(|folder| (folder, PathKey::new(&normalize_lexically(folder)))), hidden_folders: HashMap::new() }
    }

    /// Returns those of `paths` that are not left out, in order and each once.
    fn in_order<'path>(mut self, paths: impl Iterator<Item = &'path Path>) -> Vec<FileToSearch> {
        let mut files: Vec<FileToSearch> = Vec::new();
        for path in paths {
            let mut file = FileToSearch::new(path, TextSource::Disk);
            if self.base.as_ref().is_some_and(|(folder, _)| is_on_another_computer(&file.path, folder)) {
                file.source = TextSource::Closed(ON_ANOTHER_COMPUTER.to_owned());
            } else if self.is_excluded(&file) {
                continue;
            }
            files.push(file);
        }
        in_order(files)
    }

    /// Returns whether a folder between the solution's and `file` is left out.
    fn is_excluded(&mut self, file: &FileToSearch) -> bool {
        let Some(folder_names) = self.base.as_ref().and_then(|(_, base)| file.key.folders_below(base)) else { return false };
        let folder_count = folder_names.len();
        folder_names.into_iter().any(is_left_out) || file.path.ancestors().skip(1).take(folder_count).any(|folder| self.is_hidden(folder))
    }

    /// Returns whether `folder` is hidden. A link counts as it is, without a look at what it leads to.
    fn is_hidden(&mut self, folder: &Path) -> bool {
        match self.hidden_folders.entry(folder.to_path_buf()) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(unknown) => *unknown.insert(fs::symlink_metadata(folder).is_ok_and(|metadata| is_hidden_folder(folder, &metadata))),
        }
    }
}

/// Returns `files` in the order of their paths, each once.
fn in_order(mut files: Vec<FileToSearch>) -> Vec<FileToSearch> {
    files.sort_by(|one, other| one.key.cmp(&other.key));
    files.dedup_by(|one, other| one.key == other.key);
    files
}

#[cfg(test)]
#[path = "../tests/unit/files_to_search.rs"]
mod tests;
