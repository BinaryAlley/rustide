//! The [`ProjectFileChange`] type.

use std::path::{Path, PathBuf};

use rustide_platform::{PathMap, is_same_path};
use rustide_text::EncodingDetection;

use crate::{
    EntryRename, EntryRenameError, LoadedProject, RenamePlanError, SolutionSession,
    project_entries::{EntriesProblem, read_text},
};

/// A name that nothing can have, so that whatever follows a rename to it differs from what is there.
const IMPOSSIBLE_NAME: &str = "/";

/// A project file and the text that it gets when files or a folder that it names get other names (FILEOP-091).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectFileChange {
    /// The project file.
    path: PathBuf,
    /// The text that it has.
    before: String,
    /// The text that it gets.
    after: String,
}

/// What the entries of the project files have to say about the items that get other names. Each file is read once, since every project of a solution can import
/// the same ones.
struct NamingFiles<'items> {
    /// The items, each with the path that it has and the one that it gets.
    items: &'items [(PathBuf, PathBuf)],
    /// Whether they are a folder.
    is_folder: bool,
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
    ) -> Result<Vec<Self>, RenamePlanError> {
        let mut files = NamingFiles { items, is_folder, detection, known: PathMap::default() };
        let mut changes = Vec::new();
        for (project_path, project) in session.projects_in_order() {
            changes.extend(files.change_of(project_path, project)?);
        }
        Ok(changes)
    }
}

impl NamingFiles<'_> {
    /// Returns what changes in the file of the project at `project_path`, which was evaluated as `project`, or `None` when nothing does.
    ///
    /// # Errors
    ///
    /// Returns why the entries of the project cannot follow.
    fn change_of(&mut self, project_path: &Path, project: Option<&LoadedProject>) -> Result<Option<ProjectFileChange>, RenamePlanError> {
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
        let change = own.as_deref().map(|text| self.changed(project_path, project, text)).transpose()?.flatten();
        texts.extend(own);
        for (path, _) in self.items {
            let has_by_entry = |evaluated: &LoadedProject| if self.is_folder { evaluated.has_by_entry_below(path) } else { evaluated.has_by_entry(path) };
            let probe = EntryRename::new(path.clone(), IMPOSSIBLE_NAME.to_owned());
            let is_named = || texts.iter().any(|text| names_item(&probe, project_path, text));
            if project.is_some_and(has_by_entry) && !is_named() {
                return Err(EntryRenameError::Unclear { path: project_path.to_path_buf(), item: name_of(path) }.into());
            }
        }
        Ok(change)
    }

    /// Checks that `text`, that of `file`, which the project at `project_path` imports, needs no change (FILEOP-092).
    ///
    /// # Errors
    ///
    /// Returns which item the file names.
    fn check_import(&self, project_path: &Path, (file, text): (&Path, &str)) -> Result<(), RenamePlanError> {
        let named = self.items.iter().find(|(old, new)| names_item(&EntryRename::new(old.clone(), name_of(new)), project_path, text));
        named.map_or(Ok(()), |(old, _)| Err(RenamePlanError::NamedInImport { item: name_of(old), path: file.to_path_buf() }))
    }

    /// Returns the change of `text`, that of the project file at `project_path`, or `None` when it stays.
    ///
    /// # Errors
    ///
    /// Returns why its entries cannot follow.
    fn changed(&self, project_path: &Path, project: Option<&LoadedProject>, text: &str) -> Result<Option<ProjectFileChange>, EntryRenameError> {
        let is_listing = project.is_some_and(|evaluated| evaluated.item_patterns.is_empty());
        let mut after = text.to_owned();
        // A new name can be the old one of a file that goes along, which has to have made room for it.
        for (old, new) in self.items.iter().rev() {
            let rename = EntryRename::new(old.clone(), name_of(new));
            let rename = if is_listing { rename.in_listing_project() } else { rename };
            if let Some(changed) = rename.change(project_path, &after)? {
                after = changed;
            }
        }
        Ok((after != text).then(|| ProjectFileChange { path: project_path.to_path_buf(), before: text.to_owned(), after }))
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
        // A text that is no valid XML is kept, since the change of it says what is wrong.
        let has_name = |old: &Path| EntryRename::new(old.to_path_buf(), IMPOSSIBLE_NAME.to_owned()).is_name_in(&file.text).unwrap_or(true);
        if !self.items.iter().any(|(old, _)| has_name(old)) {
            return FileContent::Nothing;
        }
        FileContent::Text(file.text)
    }
}

/// Returns whether `text`, read for the project at `project_path`, has an entry that `rename` would change. What is no valid XML is no file that a project can
/// import.
fn names_item(rename: &EntryRename, project_path: &Path, text: &str) -> bool {
    matches!(rename.change(project_path, text), Ok(Some(_)) | Err(EntryRenameError::Unclear { .. }))
}

/// Returns the error that says that the project file at `path` cannot be read.
fn unreadable(path: &Path) -> RenamePlanError {
    EntryRenameError::NotAProject { path: path.to_path_buf(), reason: "Rustide cannot read its text".to_owned() }.into()
}

/// Returns the last name in `path`.
fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

#[cfg(test)]
#[path = "../tests/unit/project_file_change.rs"]
mod tests;
