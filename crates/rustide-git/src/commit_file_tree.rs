//! The [`CommitFileTree`] type: the tree of the files of a commit, as the commit details show them (GITHISTORY-050).

use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

use rustide_user_interface::file_icon;
use rustide_workspace::FileKind;

use crate::{
    CommitFile, RepositoryPath,
    changes_model::{SectionSort, compare_in_list},
};

/// One row of the tree of a commit's files (GITHISTORY-050).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CommitTreeRow {
    /// How deep the row stands; top-level rows are 0.
    pub(crate) depth: usize,
    /// The text of the row: a folder's name, or the file's name.
    pub(crate) text: String,
    /// The path of the file below the repository's top folder, or `None` for a folder.
    pub(crate) path: Option<RepositoryPath>,
    /// Whether the row is a folder.
    pub(crate) is_folder: bool,
    /// For a folder, whether its children are shown.
    pub(crate) is_expanded: Option<bool>,
    /// The letter of a file: A, M, D, R or C.
    pub(crate) letter: Option<&'static str>,
    /// The old path of a renamed or copied file.
    pub(crate) old_path: Option<RepositoryPath>,
    /// The tooltip: the whole path, or the folder's path.
    pub(crate) tooltip: String,
}

impl CommitTreeRow {
    /// Returns the icon that the row has in the Git Changes window.
    pub(crate) fn icon_name(&self) -> &'static str {
        match self.is_expanded {
            Some(true) => "folder-open",
            Some(false) => "folder-closed",
            None => file_icon(FileKind::of_path(Path::new(&self.text))),
        }
    }
}

/// The tree of the files of a commit, with the folders that are collapsed (GITHISTORY-050).
#[derive(Debug, Clone, Default)]
pub(crate) struct CommitFileTree {
    /// The rows that are shown, top to bottom.
    pub(crate) rows: Vec<CommitTreeRow>,
}

/// A folder of the tree under construction.
#[derive(Debug, Default)]
struct Folder<'files> {
    /// Subfolders by name.
    folders: BTreeMap<String, Self>,
    /// The files that end at this folder.
    files: Vec<&'files CommitFile>,
}

impl CommitFileTree {
    /// Builds the visible rows of `files`; a folder whose key in `collapsed` is present is shown collapsed.
    pub(crate) fn build<'files>(files: impl IntoIterator<Item = &'files CommitFile>, collapsed: &BTreeSet<String>) -> Self {
        let mut root = Folder::default();
        for file in files {
            let text = file.path.to_shown_text();
            let parts: Vec<&str> = text.split('/').filter(|part| !part.is_empty()).collect();
            let Some((_file_name, folder_parts)) = parts.split_last() else { continue };
            let mut folder = &mut root;
            for part in folder_parts {
                folder = folder.folders.entry((*part).to_owned()).or_default();
            }
            folder.files.push(file);
        }
        let mut rows = Vec::new();
        push_folder(&mut rows, "", 0, &root, collapsed);
        Self { rows }
    }

    /// Returns whether the tree of `files` has the folder whose key is `folder`, also when a folder around it is collapsed.
    pub(crate) fn has_folder(files: &[CommitFile], folder: &str) -> bool {
        let is_around = |file: &CommitFile| file.path.to_shown_text().strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
        !folder.is_empty() && files.iter().any(is_around)
    }

    /// Returns `files` as a list sorted by `sort`, without folders (GITCHANGES-081).
    pub(crate) fn list<'files>(files: impl IntoIterator<Item = &'files CommitFile>, sort: SectionSort) -> Self {
        let mut sorted: Vec<&CommitFile> = files.into_iter().collect();
        sorted.sort_by(|one, other| compare_in_list(&one.path, &other.path, sort));
        // The rows stand below the headings, which leave the room of one level as in the Git Changes window.
        Self { rows: sorted.into_iter().map(|file| file_row(1, file)).collect() }
    }
}

/// Pushes the rows of `folder`, whose key is `key_prefix`, at `depth`.
fn push_folder(rows: &mut Vec<CommitTreeRow>, key_prefix: &str, depth: usize, folder: &Folder<'_>, collapsed: &BTreeSet<String>) {
    for (name, child) in &folder.folders {
        let key = if key_prefix.is_empty() { name.clone() } else { format!("{key_prefix}/{name}") };
        let is_expanded = !collapsed.contains(&key);
        rows.push(CommitTreeRow {
            depth,
            text: name.clone(),
            path: None,
            is_folder: true,
            is_expanded: Some(is_expanded),
            letter: None,
            old_path: None,
            tooltip: key.clone(),
        });
        if is_expanded {
            push_folder(rows, &key, depth + 1, child, collapsed);
        }
    }
    push_files(rows, depth, folder);
}

/// Pushes the rows of the files that end in `folder` at `depth`, sorted by name without regard to case.
fn push_files(rows: &mut Vec<CommitTreeRow>, depth: usize, folder: &Folder<'_>) {
    let mut files = folder.files.clone();
    files.sort_by(|one, other| {
        let one_text = one.path.to_shown_text();
        let other_text = other.path.to_shown_text();
        one_text.to_lowercase().cmp(&other_text.to_lowercase()).then_with(|| one_text.cmp(&other_text))
    });
    rows.extend(files.into_iter().map(|file| file_row(depth, file)));
}

/// Returns the row of `file` at `depth`.
fn file_row(depth: usize, file: &CommitFile) -> CommitTreeRow {
    let shown = file.path.to_shown_text();
    CommitTreeRow {
        depth,
        text: shown.rsplit('/').next().unwrap_or(&shown).to_owned(),
        path: Some(file.path.clone()),
        is_folder: false,
        is_expanded: None,
        letter: Some(file.letter()),
        old_path: file.old_path.clone(),
        tooltip: shown,
    }
}

#[cfg(test)]
#[path = "../tests/unit/commit_file_tree.rs"]
mod tests;
