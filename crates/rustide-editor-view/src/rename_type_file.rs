//! The file that is renamed with its type (specs/editor/rename.md, RENAME-008, RENAME-021 and RENAME-037): whether it can have the new name, and what the check
//! box about it says.

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, AsyncApp, Context, Task, WeakEntity};
use rustide_language::{RenameTypeFile, RenamedSymbol};
use rustide_platform::PathDestination;
use rustide_user_interface::{DocumentView as _, FileAccess, FileChangesError, FileRename, FileRenameError, SolutionService, TextByReader};
use rustide_workspace::SolutionSession;
use serde_json::{Value, json};

use crate::{
    EditorView,
    quick_action_failures::change_failure,
    rename_application::NOTHING_RENAMED,
    rename_box::{RenameBox, can_be_name},
};

/// What an agent reads in place of a reason with the name of a file that it may not use.
const FILE_IN_THE_WAY: &str = "A file stands in the way.";

/// Whether a rename gives the file of the type the new name too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeFileWish {
    /// The file keeps its name.
    Leave,
    /// It is renamed where its check box would be on.
    WhereItCan,
    /// It is renamed, or nothing is.
    Always,
}

/// Why the file does not get the new name.
#[derive(Debug, Clone)]
enum TypeFileObstacle {
    /// What is renamed is no type.
    NoType,
    /// The file has another name than the type.
    OtherName,
    /// The document has no file yet.
    NeverSaved,
    /// The disk, or the name itself, says so.
    File(FileRenameError),
    /// A project names this file in an entry of its own, which Rustide cannot change yet (FILEOP-091).
    Entry(PathBuf),
}

impl TypeFileObstacle {
    /// Returns the reason as the end of a sentence.
    fn words(&self) -> String {
        match self {
            Self::NoType => "only a type has a file that is renamed with it".to_owned(),
            Self::OtherName => "the file has another name than the type".to_owned(),
            Self::NeverSaved => "the document has never been saved".to_owned(),
            Self::File(error) => error.to_string(),
            Self::Entry(path) => {
                let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                format!("a project names '{name}' in an entry of its own, which Rustide cannot change yet")
            }
        }
    }

    /// Returns the path of the file that the reason names, if it names one.
    fn path(&self) -> Option<&Path> {
        match self {
            Self::NoType | Self::OtherName | Self::NeverSaved => None,
            Self::File(error) => error.path(),
            Self::Entry(path) => Some(path),
        }
    }

    /// Returns why the check box cannot be on. The new path leads to `destination`.
    fn sentence(&self, destination: Option<&PathDestination>) -> TextByReader {
        let words = self.words();
        let mut characters = words.chars();
        let capital = characters.next().map_or_default(|first| first.to_uppercase().to_string());
        let text = TextByReader::new(format!("{capital}{}.", characters.as_str()));
        let Some(path) = self.path() else { return text };
        let guarded = text.or_without(vec![path.to_path_buf()], FILE_IN_THE_WAY);
        destination.into_iter().fold(guarded, |all, place| all.or_without_place(place.clone(), FILE_IN_THE_WAY))
    }

    /// Returns that nothing was renamed because of this.
    async fn failure(self, context: &AsyncApp) -> TextByReader {
        let text = TextByReader::new(format!("{NOTHING_RENAMED}: {}.", self.words()));
        match self {
            Self::NoType | Self::OtherName | Self::NeverSaved => text,
            Self::File(error) => change_failure(NOTHING_RENAMED, FileChangesError::Rename(error), context).await,
            Self::Entry(path) => text.or_without(vec![path], format!("{NOTHING_RENAMED}: a file stands in the way.")),
        }
    }
}

/// A question about the file of a type, for a background thread.
#[derive(Debug)]
pub(crate) struct TypeFileCheck {
    /// The name that it would get.
    rename: FileRename,
    /// Whether the document has no file yet.
    is_never_saved: bool,
    /// The solution whose projects can name the file, if there is one.
    session: Option<SolutionSession>,
    /// Whether one does, when that is known already. It does not depend on the new name.
    has_entry: Option<bool>,
}

impl TypeFileCheck {
    /// Returns the path that the file would get.
    pub(crate) fn new_path(&self) -> &Path {
        self.rename.new_path()
    }

    /// Looks at the disk and at the project files.
    fn run(self) -> CheckedTypeFile {
        let Self { rename, is_never_saved, session, mut has_entry } = self;
        // The file itself has the name that it keeps.
        let is_kept = rename.old_path() == rename.new_path();
        let in_the_way = |error: &FileRenameError| !(is_kept && matches!(error, FileRenameError::AlreadyExists { .. }));
        let obstacle = if is_never_saved {
            Some(TypeFileObstacle::NeverSaved)
        } else if let Some(error) = rename.check().err().filter(in_the_way) {
            Some(TypeFileObstacle::File(error))
        } else {
            let is_named = has_entry.unwrap_or_else(|| session.is_some_and(|solution| solution.has_entry_for(rename.old_path())));
            has_entry = Some(is_named);
            is_named.then(|| TypeFileObstacle::Entry(rename.old_path().to_path_buf()))
        };
        CheckedTypeFile { destination: PathDestination::of(rename.new_path()), rename, obstacle, has_entry }
    }

    /// Returns the rename of the file for `wish`, or `None` when the file keeps its name.
    ///
    /// # Errors
    ///
    /// Returns what is in the way of a file that has to be renamed.
    pub(crate) async fn settle(self, wish: TypeFileWish, context: &AsyncApp) -> Result<Option<FileRename>, TextByReader> {
        let checked = context.background_spawn(async move { self.run() }).await;
        match (checked.obstacle, wish) {
            (None, TypeFileWish::WhereItCan | TypeFileWish::Always) => Ok(Some(checked.rename)),
            (Some(obstacle), TypeFileWish::Always) => Err(obstacle.failure(context).await),
            (Some(_), TypeFileWish::WhereItCan) | (_, TypeFileWish::Leave) => Ok(None),
        }
    }
}

/// What was found out about the file of a type.
#[derive(Debug)]
struct CheckedTypeFile {
    /// The name that it would get.
    rename: FileRename,
    /// Where that path leads.
    destination: PathDestination,
    /// What is in the way.
    obstacle: Option<TypeFileObstacle>,
    /// Whether a project names the file, once somebody has looked.
    has_entry: Option<bool>,
}

impl CheckedTypeFile {
    /// Returns whether no file may have the new name, wherever it is. That tells nothing about files, and the path of such a name can lead to a device.
    const fn is_name_at_fault(&self) -> bool {
        matches!(self.obstacle, Some(TypeFileObstacle::File(FileRenameError::Name { .. })))
    }
}

/// What an answer said about the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TypeFileKind {
    /// What is renamed is no type.
    NoType,
    /// The file has the name of the type.
    Same,
    /// It has another one.
    Different,
}

/// The check box about the file of a type in an open rename.
#[derive(Debug)]
pub(crate) struct TypeFileOption {
    /// What the last answer said about the file, or `None` before the first. It stays while the places are asked for again.
    kind: Option<TypeFileKind>,
    /// Whether the user wants the file renamed, whether it can be or not.
    is_wanted: bool,
    /// What the last check said. It stays while the next one is made, so that the box does not flicker.
    checked: Option<CheckedTypeFile>,
    /// The check for the name in the field. Dropping it gives it up.
    checking: Option<Task<()>>,
}

impl TypeFileOption {
    /// Creates the check box of a rename that has just opened, which is on for a file that can be renamed if `is_wanted`.
    pub(crate) const fn new(is_wanted: bool) -> Self {
        Self { kind: None, is_wanted, checked: None, checking: None }
    }

    /// Returns whether the box is shown.
    pub(crate) const fn is_shown(&self) -> bool {
        matches!(self.kind, Some(TypeFileKind::Same | TypeFileKind::Different))
    }

    /// Returns what stands beside the box.
    pub(crate) const fn label(&self) -> &'static str {
        if matches!(self.kind, Some(TypeFileKind::Different)) { "Rename file (type does not match file name)" } else { "Rename symbol's file" }
    }

    /// Returns what keeps the box off, as far as is known.
    fn obstacle(&self) -> Option<&TypeFileObstacle> {
        match self.kind {
            Some(TypeFileKind::NoType) => Some(&TypeFileObstacle::NoType),
            Some(TypeFileKind::Different) => Some(&TypeFileObstacle::OtherName),
            Some(TypeFileKind::Same) => self.checked.as_ref()?.obstacle.as_ref(),
            None => None,
        }
    }

    /// Returns whether the box is on.
    pub(crate) fn is_on(&self) -> bool {
        self.is_shown() && self.is_wanted && self.obstacle().is_none()
    }

    /// Turns the box on or off. It stays off for as long as the file cannot be renamed.
    pub(crate) const fn turn(&mut self, is_on: bool) {
        self.is_wanted = is_on;
    }

    /// Checks that the box can be changed.
    ///
    /// # Errors
    ///
    /// Returns what is in the way.
    pub(crate) fn check_changeable(&self) -> Result<(), TextByReader> {
        self.obstacle().map_or(Ok(()), |obstacle| Err(obstacle.sentence(self.checked.as_ref().map(|checked| &checked.destination))))
    }

    /// Checks that the box can be turned on by whoever has `access`, who is told what is in the way only when they may use the new path. While that is being
    /// looked at the box can be turned on.
    ///
    /// # Errors
    ///
    /// Returns why not.
    pub(crate) fn check_can_be_on(&self, access: &FileAccess) -> Result<(), TextByReader> {
        if self.is_being_checked() {
            return Ok(());
        }
        if let Some(checked) = self.checked.as_ref().filter(|checked| !checked.is_name_at_fault()) {
            access.check(checked.rename.new_path(), Some(&checked.destination)).map_err(TextByReader::new)?;
        }
        self.check_changeable()
    }

    /// Returns whether it is being looked at whether the file can have the name in the field.
    pub(crate) const fn is_being_checked(&self) -> bool {
        self.checking.is_some()
    }

    /// Returns what the rename does with the file.
    pub(crate) fn wish(&self) -> TypeFileWish {
        if self.is_on() { TypeFileWish::Always } else { TypeFileWish::Leave }
    }

    /// Takes over what an answer said about the file. Everything else is looked at again.
    pub(crate) fn note_kind(&mut self, type_file: Option<RenameTypeFile>) {
        let kind = match type_file {
            None => TypeFileKind::NoType,
            Some(RenameTypeFile::Same) => TypeFileKind::Same,
            Some(RenameTypeFile::Different) => TypeFileKind::Different,
        };
        self.kind = Some(kind);
        self.checking = None;
        self.checked.take_if(|_| kind != TypeFileKind::Same);
        if let Some(checked) = &mut self.checked {
            checked.has_entry = None;
        }
    }

    /// Returns the state for whoever has `access`. While the places are searched, and `is_searching`, nothing is told.
    pub(crate) fn state(&self, is_searching: bool, access: &FileAccess) -> Value {
        let kind = self.kind.filter(|_| !is_searching);
        let name = kind.map(|known| match known {
            TypeFileKind::NoType => "none",
            TypeFileKind::Same => "same",
            TypeFileKind::Different => "different",
        });
        let may_be_told = |checked: &&CheckedTypeFile| access.check_told_file(checked.rename.new_path(), Some(&checked.destination)).is_ok();
        match kind {
            Some(TypeFileKind::Same) => {
                let known = self.checked.as_ref().filter(|_| !self.is_being_checked());
                let told = known.filter(|checked| checked.is_name_at_fault() || may_be_told(checked));
                json!({
                    "kind": name,
                    "isOn": told.map(|_| self.is_on()),
                    "isEnabled": told.map(|checked| checked.obstacle.is_none()),
                    "newPath": known.filter(may_be_told).map(|checked| checked.rename.new_path().to_string_lossy()),
                })
            }
            Some(TypeFileKind::Different | TypeFileKind::NoType) => json!({ "kind": name, "isOn": false, "isEnabled": false, "newPath": null }),
            None => json!({ "kind": null, "isOn": null, "isEnabled": null, "newPath": null }),
        }
    }
}

impl EditorView {
    /// Returns the question whether the file of this document can be called as the type is with `new_name`: that name and the last extension (RENAME-037).
    fn type_file_check(&self, new_name: Option<&str>, has_entry: Option<bool>, app: &App) -> TypeFileCheck {
        let old = self.file_path().to_path_buf();
        let extension = old.extension().map_or_default(|extension| format!(".{}", extension.to_string_lossy()));
        let new = new_name.map_or_else(|| old.clone(), |name| old.with_file_name(format!("{name}{extension}")));
        let session = SolutionService::main(app).filter(|_| has_entry.is_none()).and_then(|solution| solution.read(app).session().cloned());
        TypeFileCheck { rename: FileRename::new(old, new), is_never_saved: !self.is_file_document(), session, has_entry }
    }

    /// Looks in the background whether the file can have the name in the field, in place of an earlier check. A name that cannot be one, and none, ask about
    /// the name that the file has.
    pub(crate) fn check_type_file(&mut self, context: &mut Context<'_, Self>) {
        let Some(option) = self.rename_box.as_ref().map(RenameBox::type_file).filter(|option| option.kind == Some(TypeFileKind::Same)) else { return };
        let has_entry = option.checked.as_ref().and_then(|checked| checked.has_entry);
        let name = self.rename_box.as_ref().map(|open| open.new_name.as_str()).filter(|name| !name.is_empty() && can_be_name(name));
        let check = self.type_file_check(name, has_entry, context);
        let running = context.background_spawn(async move { check.run() });
        let task = context.spawn(async move |view, task_context| {
            let checked = running.await;
            let taken = view.update(task_context, |this, update_context| {
                if let Some(open) = this.rename_box.as_mut() {
                    let shown = open.type_file_mut();
                    shown.checked = Some(checked);
                    shown.checking = None;
                }
                this.go_on_with_rename(update_context);
                update_context.notify();
            });
            if let Err(error) = taken {
                tracing::debug!(%error, "an editor closed before it was known whether its file can be renamed");
            }
        });
        if let Some(open) = self.rename_box.as_mut() {
            open.type_file_mut().checking = Some(task);
        }
    }
}

/// Returns the question whether the file of the editor `view` can go along when `symbol` gets the name `new_name`, or `None` when it keeps its name in any
/// case.
///
/// # Errors
///
/// Returns why a file that has to be renamed is not that of a type, or that no file may have the name.
pub(crate) async fn question_for(
    view: &WeakEntity<EditorView>,
    symbol: &RenamedSymbol,
    (new_name, wish): (&str, TypeFileWish),
    context: &mut AsyncApp,
) -> Result<Option<TypeFileCheck>, TextByReader> {
    let obstacle = match (wish, symbol.type_file) {
        (TypeFileWish::Leave, _) | (TypeFileWish::WhereItCan, Some(RenameTypeFile::Different) | None) => return Ok(None),
        (TypeFileWish::Always, None) => TypeFileObstacle::NoType,
        (TypeFileWish::Always, Some(RenameTypeFile::Different)) => TypeFileObstacle::OtherName,
        (TypeFileWish::WhereItCan | TypeFileWish::Always, Some(RenameTypeFile::Same)) => {
            let check = view.update(context, |this, app| this.type_file_check(Some(new_name), None, app)).ok();
            // Where only the text has the letters in another case, the file has the name already.
            let Some(check) = check.filter(|check| check.rename.old_path() != check.rename.new_path()) else { return Ok(None) };
            // This comes before the folders of an agent are looked at: the path of a name that no file may have can lead to a device.
            match (check.rename.check_name(), wish) {
                (Ok(()), _) => return Ok(Some(check)),
                (Err(error), TypeFileWish::Always) => TypeFileObstacle::File(error),
                (Err(_), TypeFileWish::Leave | TypeFileWish::WhereItCan) => return Ok(None),
            }
        }
    };
    Err(obstacle.failure(context).await)
}

#[cfg(test)]
#[path = "../tests/unit/rename_type_file.rs"]
mod tests;
