//! The [`CommitFileTree`] type: the tree of the files of a commit, as the commit details show them (GITHISTORY-050).

use std::{
    collections::{BTreeMap, BTreeSet},
    path::{MAIN_SEPARATOR_STR, Path},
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
    /// The text of the row: the file's name, or a folder's name, with those of the folders that are joined with it.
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
    /// Whether one of the files in it or in a folder below is shown.
    has_shown: bool,
}

impl CommitFileTree {
    /// Builds the visible rows of `files`; a folder whose key in `collapsed` is present is shown collapsed. A folder that holds nothing but one folder is
    /// joined with it into one row, whose key is that of the last one (GITCHANGES-046).
    pub(crate) fn build<'files>(files: impl IntoIterator<Item = &'files CommitFile>, collapsed: &BTreeSet<String>) -> Self {
        Self::build_filtered(files, collapsed, |_| true)
    }

    /// Builds the rows as [`Self::build`] does, but only those of the files for which `is_shown` holds, with the folders that these are in. The folders are
    /// joined as without a filter, so that rows do not change while a filter is typed.
    pub(crate) fn build_filtered<'files>(
        files: impl IntoIterator<Item = &'files CommitFile>,
        collapsed: &BTreeSet<String>,
        is_shown: impl Fn(&CommitFile) -> bool,
    ) -> Self {
        let mut root = Folder::default();
        for file in files {
            let is_file_shown = is_shown(file);
            let text = file.path.to_shown_text();
            let parts: Vec<&str> = text.split('/').filter(|part| !part.is_empty()).collect();
            let Some((_file_name, folder_parts)) = parts.split_last() else { continue };
            let mut folder = &mut root;
            for part in folder_parts {
                folder = folder.folders.entry((*part).to_owned()).or_default();
                folder.has_shown |= is_file_shown;
            }
            folder.files.push(file);
        }
        let mut rows = Vec::new();
        push_folder(&mut rows, ("", 0), &root, collapsed, &is_shown);
        Self { rows }
    }

    /// Returns the key of the row that the folder at `folder` has in the tree of `files`, also when a folder around it is collapsed: that of the last folder
    /// that is joined with it (GITCHANGES-046). It is `None` when there is no such folder.
    pub(crate) fn key_of_folder(files: &[CommitFile], folder: &str) -> Option<String> {
        if folder.is_empty() {
            return None;
        }
        // What the folders of all files in it begin with: nothing divides them until there.
        let mut shared: Option<String> = None;
        for file in files {
            let text = String::from_utf8_lossy(file.path.as_bytes());
            let Some(below) = text.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')) else { continue };
            let inner = below.rsplit_once('/').map_or("", |(folders, _)| folders);
            let common = match &shared {
                Some(known) => {
                    let same = known.split('/').zip(inner.split('/')).take_while(|(one, other)| one == other);
                    same.map(|(name, _)| name).collect::<Vec<_>>().join("/")
                }
                None => inner.to_owned(),
            };
            if common.is_empty() {
                return Some(folder.to_owned());
            }
            shared = Some(common);
        }
        shared.map(|inner| format!("{folder}/{inner}"))
    }

    /// Returns `files` as a list sorted by `sort`, without folders (GITCHANGES-081).
    pub(crate) fn list<'files>(files: impl IntoIterator<Item = &'files CommitFile>, sort: SectionSort) -> Self {
        let mut sorted: Vec<&CommitFile> = files.into_iter().collect();
        sorted.sort_by(|one, other| compare_in_list(&one.path, &other.path, sort));
        // The rows stand below the headings, which leave the room of one level as in the Git Changes window.
        Self { rows: sorted.into_iter().map(|file| file_row(1, file)).collect() }
    }
}

/// Pushes the rows of `folder`, whose key is `key_prefix`, at `depth`, as far as files are shown there.
fn push_folder(
    rows: &mut Vec<CommitTreeRow>,
    (key_prefix, depth): (&str, usize),
    folder: &Folder<'_>,
    collapsed: &BTreeSet<String>,
    is_shown: &impl Fn(&CommitFile) -> bool,
) {
    for (name, child) in folder.folders.iter().filter(|(_, child)| child.has_shown) {
        let mut key = if key_prefix.is_empty() { name.clone() } else { format!("{key_prefix}/{name}") };
        let (mut text, mut last) = (name.clone(), child);
        while last.files.is_empty()
            && last.folders.len() == 1
            && let Some((inner_name, inner)) = last.folders.first_key_value()
        {
            text = format!("{text}{MAIN_SEPARATOR_STR}{inner_name}");
            key = format!("{key}/{inner_name}");
            last = inner;
        }
        let is_expanded = !collapsed.contains(&key);
        rows.push(CommitTreeRow {
            depth,
            text,
            path: None,
            is_folder: true,
            is_expanded: Some(is_expanded),
            letter: None,
            old_path: None,
            tooltip: key.clone(),
        });
        if is_expanded {
            push_folder(rows, (&key, depth + 1), last, collapsed, is_shown);
        }
    }
    push_files(rows, depth, folder, is_shown);
}

/// Pushes the rows of the files that end in `folder` and are shown at `depth`, sorted by name without regard to case.
fn push_files(rows: &mut Vec<CommitTreeRow>, depth: usize, folder: &Folder<'_>, is_shown: &impl Fn(&CommitFile) -> bool) {
    let mut files: Vec<&CommitFile> = folder.files.iter().copied().filter(|file| is_shown(file)).collect();
    files.sort_by_cached_key(|file| {
        let text = file.path.to_shown_text();
        (text.to_lowercase(), text)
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
