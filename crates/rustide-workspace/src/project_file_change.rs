//! The [`ProjectFileChange`] type.

use std::path::{Path, PathBuf};

use rustide_platform::{PathMap, PathSet, is_same_path};
use rustide_text::EncodingDetection;

use crate::{
    EntryChangeError, EntryRemoval, EntryRename, ItemPlanError, LoadedProject, SolutionSession,
    project_entries::{EntriesProblem, read_text},
};

/// A name that nothing can have, so that whatever follows a rename to it differs from what is there.
const IMPOSSIBLE_NAME: &str = "/";

/// A project file and the text that it gets when files or folders that it names get other names or go (FILEOP-091).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFileChange {
    /// The project file.
    path: PathBuf,
    /// The text that it has.
    before: String,
    /// The text that it gets.
    after: String,
}

/// What happens to the items that entries name.
#[derive(Debug, Clone, Copy)]
enum ItemsChange<'items> {
    /// They get other names.
    Renames {
        /// The items, each with the path that it has and the one that it gets.
        items: &'items [(PathBuf, PathBuf)],
        /// Whether they are a folder.
        is_folder: bool,
    },
    /// They go.
    Removal(&'items EntryRemoval),
}

/// What the entries of the project files have to say about the items that change. Each file is read once, since every project of a solution can import the same
/// ones.
struct NamingFiles<'items> {
    /// What happens to the items.
    change: ItemsChange<'items>,
    /// How the encoding of a file is found.
    detection: EncodingDetection,
    /// What was read so far.
    known: PathMap<FileContent>,
}

/// What a project file, or a file that projects import, holds.
#[derive(Debug, Clone)]
enum FileContent {
    /// Nothing about any of the items, or the file is not there.
    Nothing,
    /// This text, which has the name of one of the items somewhere.
    Text(String),
    /// Nobody knows, because the file cannot be read.
    Unreadable,
    /// Something that is no project file.
    NotAProject,
}

impl ProjectFileChange {
    /// Creates the change of the project file at `path` from the text `before` to `after`.
    pub(crate) const fn new(path: PathBuf, before: String, after: String) -> Self {
        Self { path, before, after }
    }

    /// Returns the project file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the text that it has.
    pub fn before(&self) -> &str {
        &self.before
    }

    /// Returns the text that it gets.
    pub fn after(&self) -> &str {
        &self.after
    }

    /// Returns what changes in the project files of `session` when each of `items` gets the second path instead of the first, in the order of their paths. They
    /// are files, or one folder when `is_folder`. This reads the project files, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why the entries cannot follow: one lies in a file that a project imports (FILEOP-092), only MSBuild can tell what one names, or a file cannot be
    /// read (FILEOP-097).
    pub(crate) fn of_renames(
        session: &SolutionSession,
        items: &[(PathBuf, PathBuf)],
        is_folder: bool,
        detection: EncodingDetection,
    ) -> Result<Vec<Self>, ItemPlanError> {
        Self::of_items(session, ItemsChange::Renames { items, is_folder }, detection)
    }

    /// Returns what changes in the project files of `session` when the files and folders of `removal` go, in the order of their paths. This reads the project
    /// files, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::of_renames`] does.
    pub(crate) fn of_removal(session: &SolutionSession, removal: &EntryRemoval, detection: EncodingDetection) -> Result<Vec<Self>, ItemPlanError> {
        Self::of_items(session, ItemsChange::Removal(removal), detection)
    }

    /// Returns what changes in the file of the project at `project_path` alone when it does not have the file at `link` any more, which stays on the disk
    /// (FILEOP-170). This reads project files, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::of_renames`] does.
    pub fn of_removed_links(
        session: &SolutionSession,
        project_path: &Path,
        links: &[PathBuf],
        detection: EncodingDetection,
    ) -> Result<Option<Self>, ItemPlanError> {
        Self::of_project_removal(session, project_path, &EntryRemoval::new(links.iter().cloned()), detection)
    }

    /// Returns what `removal` changes in the file of the project at `project_path` alone. This reads project files, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::of_renames`] does.
    pub(crate) fn of_project_removal(
        session: &SolutionSession,
        project_path: &Path,
        removal: &EntryRemoval,
        detection: EncodingDetection,
    ) -> Result<Option<Self>, ItemPlanError> {
        let mut files = NamingFiles { change: ItemsChange::Removal(removal), detection, known: PathMap::default() };
        let project = session.projects_in_order().into_iter().find(|(path, _)| is_same_path(path, project_path)).and_then(|(_, project)| project);
        files.change_of(project_path, project)
    }

    /// Returns what has to be written after this change when only what `removal` has is gone in the end, or `None` when that is nothing. An entry of what
    /// stayed on the disk so comes back as it was.
    ///
    /// # Errors
    ///
    /// Returns what [`EntryRemoval::change`] does.
    pub fn corrected(&self, removal: &EntryRemoval) -> Result<Option<Self>, EntryChangeError> {
        let after = removal.change(&self.path, &self.before)?.unwrap_or_else(|| self.before.clone());
        Ok((after != self.after).then(|| Self { path: self.path.clone(), before: self.after.clone(), after }))
    }

    /// Returns what `change` changes in the project files of `session`, in the order of their paths.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::of_renames`] does.
    fn of_items(session: &SolutionSession, change: ItemsChange<'_>, detection: EncodingDetection) -> Result<Vec<Self>, ItemPlanError> {
        let mut files = NamingFiles { change, detection, known: PathMap::default() };
        let mut changes = Vec::new();
        for (project_path, project) in session.projects_in_order() {
            changes.extend(files.change_of(project_path, project)?);
        }
        Ok(changes)
    }
}

impl ItemsChange<'_> {
    /// Returns whether `text`, that of a project file or of a file that projects import, has the name of an item somewhere. A text that is no valid XML counts
    /// too, since the change of it says what is wrong.
    fn is_name_in(self, text: &str) -> bool {
        match self {
            Self::Renames { items, .. } => items.iter().any(|(old, _)| probe_of(old).is_name_in(text).unwrap_or(true)),
            Self::Removal(removal) => removal.is_name_in(text).unwrap_or(true),
        }
    }

    /// Returns the name of an item that `text`, read for the project at `project_path`, has an entry for, if there is one. What is no valid XML is no file
    /// that a project can import.
    fn first_named_in(self, project_path: &Path, text: &str) -> Option<String> {
        match self {
            Self::Renames { items, .. } => {
                let named = items.iter().find(|(old, new)| names_item(&EntryRename::new(old.clone(), name_of(new)), project_path, text));
                named.map(|(old, _)| name_of(old))
            }
            Self::Removal(removal) => removal.first_named_in(project_path, text),
        }
    }

    /// Returns `text`, that of the project file at `project_path`, with the change, or `None` when it stays.
    ///
    /// # Errors
    ///
    /// Returns why its entries cannot follow.
    fn change(self, project_path: &Path, project: Option<&LoadedProject>, text: &str) -> Result<Option<String>, EntryChangeError> {
        let items = match self {
            Self::Renames { items, .. } => items,
            Self::Removal(removal) => return removal.change(project_path, text),
        };
        let is_listing = project.is_some_and(|evaluated| evaluated.item_patterns.is_empty());
        let mut after = text.to_owned();
        // A new name can be the old one of a file that goes along, which has to have made room for it.
        for (old, new) in items.iter().rev() {
            let rename = EntryRename::new(old.clone(), name_of(new));
            let rename = if is_listing { rename.in_listing_project() } else { rename };
            if let Some(changed) = rename.change(project_path, &after)? {
                after = changed;
            }
        }
        Ok((after != text).then_some(after))
    }

    /// Returns the name of an item that `project`, whose file is at `project_path`, must have by an entry, but that none of `texts` names; or `None` when
    /// there is no such item.
    fn first_missing_in(self, project_path: &Path, project: &LoadedProject, texts: &[String]) -> Option<String> {
        match self {
            Self::Renames { items, is_folder } => {
                let has_by_entry = |path: &Path| if is_folder { project.has_by_entry_below(path) } else { project.has_by_entry(path) };
                let is_named = |path: &Path| texts.iter().any(|text| names_item(&probe_of(path), project_path, text));
                items.iter().find(|(path, _)| has_by_entry(path) && !is_named(path)).map(|(path, _)| name_of(path))
            }
            Self::Removal(removal) => {
                let paths = project.paths_by_entry(|path| removal.covers(path));
                if paths.is_empty() {
                    return None;
                }
                let named: Vec<PathSet> = texts.iter().map(|text| removal.paths_named_in(project_path, text)).collect();
                paths.into_iter().find(|path| !named.iter().any(|known| known.contains(path))).and_then(|path| removal.item_of(path))
            }
        }
    }
}

impl NamingFiles<'_> {
    /// Returns what changes in the file of the project at `project_path`, which was evaluated as `project`, or `None` when nothing does.
    ///
    /// # Errors
    ///
    /// Returns why the entries of the project cannot follow.
    fn change_of(&mut self, project_path: &Path, project: Option<&LoadedProject>) -> Result<Option<ProjectFileChange>, ItemPlanError> {
        let imported = project.and_then(|evaluated| evaluated.input_files.as_deref()).unwrap_or_default().iter().map(Path::new);
        let mut texts = Vec::new();
        for file in imported.filter(|file| !is_same_path(file, project_path)) {
            match self.content_of(file) {
                FileContent::Text(text) => {
                    self.check_import(project_path, (file, &text))?;
                    texts.push(text);
                }
                FileContent::Unreadable => return Err(unreadable(file)),
                // The conditions of a project look for files of every kind.
                FileContent::Nothing | FileContent::NotAProject => {}
            }
        }
        let own = match self.content_of(project_path) {
            FileContent::Text(text) => Some(text),
            FileContent::Nothing => None,
            FileContent::Unreadable | FileContent::NotAProject => return Err(unreadable(project_path)),
        };
        let after = own.as_deref().map(|text| self.change.change(project_path, project, text)).transpose()?.flatten();
        let change = own.clone().zip(after).map(|(before, after)| ProjectFileChange { path: project_path.to_path_buf(), before, after });
        texts.extend(own);
        match project.and_then(|evaluated| self.change.first_missing_in(project_path, evaluated, &texts)) {
            Some(item) => Err(EntryChangeError::Unclear { path: project_path.to_path_buf(), item }.into()),
            None => Ok(change),
        }
    }

    /// Checks that `text`, that of `file`, which the project at `project_path` imports, needs no change (FILEOP-092).
    ///
    /// # Errors
    ///
    /// Returns which item the file names.
    fn check_import(&self, project_path: &Path, (file, text): (&Path, &str)) -> Result<(), ItemPlanError> {
        let named = self.change.first_named_in(project_path, text);
        named.map_or(Ok(()), |item| Err(ItemPlanError::NamedInImport { item, path: file.to_path_buf() }))
    }

    /// Returns what the file at `path` holds, reading it the first time.
    fn content_of(&mut self, path: &Path) -> FileContent {
        if let Some(known) = self.known.get(path) {
            return known.clone();
        }
        let content = self.read(path);
        self.known.insert(path, content.clone());
        content
    }

    /// Reads what the file at `path` holds.
    fn read(&self, path: &Path) -> FileContent {
        let file = match read_text(path, self.detection) {
            Ok(Some(file)) => file,
            Ok(None) => return FileContent::Nothing,
            Err(EntriesProblem::Unreadable) => return FileContent::Unreadable,
            Err(EntriesProblem::NotAProject) => return FileContent::NotAProject,
        };
        if self.change.is_name_in(&file.text) { FileContent::Text(file.text) } else { FileContent::Nothing }
    }
}

/// Returns a rename of the item at `path` that changes every entry with its path.
fn probe_of(path: &Path) -> EntryRename {
    EntryRename::new(path.to_path_buf(), IMPOSSIBLE_NAME.to_owned())
}

/// Returns whether `text`, read for the project at `project_path`, has an entry that `rename` would change. What is no valid XML is no file that a project can
/// import.
fn names_item(rename: &EntryRename, project_path: &Path, text: &str) -> bool {
    matches!(rename.change(project_path, text), Ok(Some(_)) | Err(EntryChangeError::Unclear { .. }))
}

/// Returns the error that says that the project file at `path` cannot be read.
fn unreadable(path: &Path) -> ItemPlanError {
    EntryChangeError::NotAProject { path: path.to_path_buf(), reason: "Rustide cannot read its text".to_owned() }.into()
}

/// Returns the last name in `path`.
fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/project_file_change.rs"]
mod tests;
