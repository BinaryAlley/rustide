//! The [`FilesToSearch`] type.

use std::{
    collections::{HashMap, hash_map::Entry},
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
    vec,
};

use rustide_platform::{is_hidden_folder, is_on_another_computer, is_same_path, normalize_lexically};
use rustide_text::TextSnapshot;
use rustide_text_search::SearchedParts;
use rustide_workspace::{NodeId, SolutionTree};

use crate::{
    file_to_search::{FileToSearch, ON_ANOTHER_COMPUTER, TextSource},
    file_type_filter::FileTypeFilter,
    file_types::FileTypes,
    folder_walk::FolderWalk,
    merged_walks::MergedWalks,
    path_key::PathKey,
    search_access::{FOLDER_REFUSAL, SearchAccess},
};

/// What a search looks at, taken from the solution and the open documents at the moment when it began. Nothing of it was looked up on the disk yet.
#[derive(Debug, Clone)]
pub(crate) struct FilesToSearch {
    /// The files of the place to look in.
    pub(crate) listing: FileListing,
    /// Which of them are searched (FINDFILES-070).
    pub(crate) file_types: FileTypes,
    /// The folder of the open solution.
    pub(crate) solution_folder: Option<PathBuf>,
    /// Every open document with its text, or `None` for one that has none, such as while it loads.
    pub(crate) documents: Vec<(PathBuf, Option<TextSnapshot>)>,
}

/// How the files of a place to look in are found.
#[derive(Debug, Clone)]
pub(crate) enum FileListing {
    /// Below a node of the solution.
    Tree {
        /// The solution.
        tree: Arc<SolutionTree>,
        /// The node.
        node_id: NodeId,
        /// Whether the open documents that belong to no project come too (FINDFILES-071).
        has_miscellaneous_files: bool,
    },
    /// In a folder and below it.
    Folder(PathBuf),
    /// In folders that somebody named, and below them.
    Folders(Vec<PathBuf>),
    /// They are these.
    Files(Vec<PathBuf>),
    /// It is a part of an open document.
    Part {
        /// The path of the document.
        path: PathBuf,
        /// Its text.
        text: TextSnapshot,
        /// Where the part is.
        parts: SearchedParts,
    },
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
    Walk(MergedWalks),
}

impl FilesToSearch {
    /// Checks whether `access` allows to look which files there are. A folder can lead elsewhere than its name says, and then not even the number of its files
    /// is for an agent (FINDFILES-064). Call it off the user interface thread, before [`Self::into_ordered`].
    ///
    /// # Errors
    ///
    /// Returns that a folder is closed, or that one that somebody named is not there (FINDFILES-081).
    pub(crate) fn check(&self, access: &SearchAccess) -> Result<(), String> {
        match &self.listing {
            FileListing::Folder(folder) => access.follow(folder).map(drop).map_err(|_| FOLDER_REFUSAL.to_owned()),
            // That a folder is closed comes before everything else, because it must not tell whether the others are there.
            FileListing::Folders(folders) if folders.iter().any(|folder| access.follow(folder).is_err()) => Err(FOLDER_REFUSAL.to_owned()),
            FileListing::Folders(folders) => folders.iter().try_for_each(|folder| check_is_folder(folder)),
            FileListing::Tree { .. } | FileListing::Files(_) | FileListing::Part { .. } => Ok(()),
        }
    }

    /// Finds the files and puts them in order. Call it off the user interface thread. Once `is_stopped` is set it looks into no more folders, because it can
    /// take long until a file comes that the file types let through.
    pub(crate) fn into_ordered(self, is_stopped: &Arc<AtomicBool>) -> OrderedFiles {
        let Self { listing, file_types, solution_folder, documents } = self;
        let folder_key = |folder: &Path| PathKey::new(&normalize_lexically(folder));
        let walk = |folder: PathBuf| {
            let types = FileTypeFilter::new(&file_types, Some(folder_key(&folder)));
            FolderWalk::new(folder, types, Arc::clone(is_stopped))
        };
        let files = match listing {
            FileListing::Tree { tree, node_id, has_miscellaneous_files } => {
                let own_folder = tree.node(node_id).and_then(|node| node.path()).and_then(|path| path.parent());
                let types = FileTypeFilter::new(&file_types, own_folder.map(folder_key));
                let mut files = SolutionFileFilter::new(solution_folder.as_deref()).files(tree.files_below(node_id));
                if has_miscellaneous_files {
                    let belongs_to_no_project = |path: &&Path| !belongs_to(&tree, path);
                    let open_paths = documents.iter().map(|(path, _)| path.as_path());
                    files.extend(open_paths.filter(belongs_to_no_project).map(|path| FileToSearch::new(path, TextSource::Disk)));
                }
                FileSequence::Known(in_order(files, &types).into_iter())
            }
            FileListing::Folder(folder) => FileSequence::Walk(MergedWalks::new(vec![walk(folder)])),
            FileListing::Folders(folders) => FileSequence::Walk(MergedWalks::new(folders.into_iter().map(walk).collect())),
            FileListing::Files(files) => {
                let types = FileTypeFilter::new(&file_types, solution_folder.as_deref().map(folder_key));
                FileSequence::Known(in_order(files.iter().map(|path| FileToSearch::new(path, TextSource::Disk)).collect(), &types).into_iter())
            }
            FileListing::Part { path, text, parts } => FileSequence::Known(vec![FileToSearch::new(&path, TextSource::Part(text, parts))].into_iter()),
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
            if let Some(text) = text.as_ref().filter(|_| !matches!(file.source, TextSource::Part(..))) {
                file.source = TextSource::Document(text.clone());
            }
        }
        Some(file)
    }
}

/// Leaves out the files of a solution that lie in hidden folders (FINDFILES-012).
struct SolutionFileFilter<'folder> {
    /// The folder of the solution and its key. Only folders below it count.
    base: Option<(&'folder Path, PathKey)>,
    /// Which folders are hidden, as far as that was looked up.
    hidden_folders: HashMap<PathBuf, bool>,
}

impl<'folder> SolutionFileFilter<'folder> {
    /// Creates the filter for the solution in `solution_folder`.
    fn new(solution_folder: Option<&'folder Path>) -> Self {
        Self { base: solution_folder.map(|folder| (folder, PathKey::new(&normalize_lexically(folder)))), hidden_folders: HashMap::new() }
    }

    /// Returns those of `paths` that are not left out. One on another computer stays and counts as unread (FINDFILES-018).
    fn files<'path>(mut self, paths: impl Iterator<Item = &'path Path>) -> Vec<FileToSearch> {
        let mut files: Vec<FileToSearch> = Vec::new();
        for path in paths {
            let mut file = FileToSearch::new(path, TextSource::Disk);
            if self.base.as_ref().is_some_and(|(folder, _)| is_on_another_computer(&file.path, folder)) {
                file.source = TextSource::Closed(ON_ANOTHER_COMPUTER.to_owned());
            } else if self.is_in_hidden_folder(&file) {
                continue;
            }
            files.push(file);
        }
        files
    }

    /// Returns whether a folder between the solution's and `file` is hidden.
    fn is_in_hidden_folder(&mut self, file: &FileToSearch) -> bool {
        let Some(folder_count) = self.base.as_ref().and_then(|(_, base)| file.key.folders_below(base)).map(|names| names.len()) else { return false };
        file.path.ancestors().skip(1).take(folder_count).any(|folder| self.is_hidden(folder))
    }

    /// Returns whether `folder` is hidden. A link counts as it is, without a look at what it leads to.
    fn is_hidden(&mut self, folder: &Path) -> bool {
        match self.hidden_folders.entry(folder.to_path_buf()) {
            Entry::Occupied(known) => *known.get(),
            Entry::Vacant(unknown) => *unknown.insert(fs::symlink_metadata(folder).is_ok_and(|metadata| is_hidden_folder(folder, &metadata))),
        }
    }
}

/// Checks that `folder` is there.
///
/// # Errors
///
/// Returns that it is not, or that it is a file.
fn check_is_folder(folder: &Path) -> Result<(), String> {
    match fs::metadata(folder) {
        Ok(metadata) if metadata.is_dir() => Ok(()),
        Ok(_) => Err(format!("{} is not a folder, so nothing was searched.", folder.display())),
        Err(error) if error.kind() == ErrorKind::NotFound => Err(format!("The folder {} does not exist, so nothing was searched.", folder.display())),
        Err(error) => Err(format!("The folder {} cannot be searched: {error}.", folder.display())),
    }
}

/// Returns whether the file at `path` is one of the solution `tree`: the solution file, a project file, or one that a project or a solution folder holds.
fn belongs_to(tree: &SolutionTree, path: &Path) -> bool {
    let is_solution_file = tree.node(tree.root()).and_then(|node| node.path()).is_some_and(|solution_path| is_same_path(solution_path, path));
    is_solution_file || tree.project_of(path).is_some() || tree.contains_file(tree.root(), path)
}

/// Returns those of `files` that `types` let through, in the order of their paths, each once.
fn in_order(mut files: Vec<FileToSearch>, types: &FileTypeFilter) -> Vec<FileToSearch> {
    files.retain(|file| types.is_searched(&file.key));
    files.sort_by(|one, other| one.key.cmp(&other.key));
    files.dedup_by(|one, other| one.key == other.key);
    files
}

#[cfg(test)]
#[path = "../tests/unit/files_to_search.rs"]
mod tests;
