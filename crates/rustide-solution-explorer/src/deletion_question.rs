//! The [`DeletionQuestion`] type.

use std::path::{Path, PathBuf};

use rustide_commands::{CommandOrigin, ReadingNeeds};
use rustide_platform::{PathSet, RecycleBin};
use rustide_user_interface::{DELETE_FILES, DISCARD_UNSAVED_WORK, FoundEntry, FoundItem, ItemsToDelete, Question, QuestionAnswer, QuestionItem, QuestionKind};
use rustide_workspace::DeletedItem;

use crate::{file_operations::OUTSIDE_ITEM, reference_change::file_name};

/// The answer after which the items are deleted.
const DELETE: QuestionAnswer = QuestionAnswer { id: "delete", permissions: &[&DELETE_FILES], is_default: false, is_way_out: false };

/// The same answer when unsaved edits are lost with it.
const DELETE_UNSAVED: QuestionAnswer =
    QuestionAnswer { id: "delete-unsaved", permissions: &[&DELETE_FILES, &DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer after which nothing happens.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// What is asked before files and folders are deleted (FILEOP-050, FILEOP-215).
pub(crate) const DELETE_ITEMS: QuestionKind = QuestionKind {
    id: "solution-explorer.delete",
    description: "Whether files and folders are deleted.",
    answers: &[DELETE, DELETE_UNSAVED, CANCEL],
    user_only: None,
};

/// What the question before a deletion tells (FILEOP-050, FILEOP-051, FILEOP-053, FILEOP-055, FILEOP-183).
#[derive(Debug)]
pub(crate) struct DeletionQuestion {
    /// What is deleted.
    pub(crate) items: ItemsToDelete,
    /// The folder of the solution, which the folders in the list are told from.
    pub(crate) solution_folder: PathBuf,
    /// The files with unsaved edits among them.
    pub(crate) unsaved: Vec<PathBuf>,
    /// The names of the other projects that lie in the folders.
    pub(crate) projects: Vec<String>,
    /// Whether files that are shown under a deleted one stay.
    pub(crate) has_shown_files: bool,
    /// Why the recycle bin did not take the items, if it was tried.
    pub(crate) refusal: Option<String>,
}

impl DeletionQuestion {
    /// Returns whether `answer` is one after which the items are deleted.
    pub(crate) fn is_yes(answer: &str) -> bool {
        answer == DELETE.id || answer == DELETE_UNSAVED.id
    }

    /// Returns the question that `origin` is asked. It looks at each file that is deleted, so it belongs on a background thread.
    pub(crate) fn build(&self, origin: CommandOrigin) -> Question {
        let chosen = self.items.plan().items();
        let title = match chosen {
            [one] if one.is_folder() => "Delete Folder",
            [_] => "Delete File",
            _ => "Delete Items",
        };
        let answer = if self.unsaved.is_empty() { DELETE } else { DELETE_UNSAVED };
        Question {
            kind: DELETE_ITEMS.id,
            origin,
            title: title.into(),
            text: self.text().into(),
            items: self.list(),
            note: self.note().map(Into::into),
            labels: vec![(answer.id, "Delete".into()), (CANCEL.id, "Cancel".into())],
        }
    }

    /// Returns what will happen, and whether it can be undone.
    fn text(&self) -> String {
        let chosen = self.items.plan().items();
        let count = self.items.found().flat_map(FoundItem::files).count();
        let what = match (chosen, self.items.found().next()) {
            ([one], Some(found)) => {
                let name = file_name(one.path());
                if found.is_link() {
                    format!("The link {name} will be deleted. What it leads to stays.")
                } else if !one.is_folder() {
                    format!("{name} will be deleted.")
                } else if count == 0 {
                    format!("The folder {name}, which has no files in it, will be deleted.")
                } else {
                    format!("The folder {name} and everything in it will be deleted: {}.", counted(count))
                }
            }
            _ if chosen.iter().any(DeletedItem::is_folder) => format!("These {} items will be deleted, with {}.", chosen.len(), counted(count)),
            _ => format!("These {} files will be deleted.", chosen.len()),
        };
        let them = if chosen.len() == 1 { "it" } else { "them" };
        let after = if self.items.has_bin_for_all() {
            format!("You can bring {them} back from the {}.", RecycleBin::name())
        } else {
            format!("Nothing will bring {them} back.")
        };
        let refusal = self.refusal.as_ref().map(|reason| format!("\nThe {} did not take {them}, because {reason}.", RecycleBin::name()));
        format!("{what} {after}{}", refusal.unwrap_or_default())
    }

    /// Returns the files that go, those with unsaved edits first. A single file has a list only when there is more to say than its name.
    fn list(&self) -> Vec<QuestionItem> {
        let is_plain = |entry: &FoundEntry| !entry.is_write_protected();
        let is_one_file = matches!(self.items.plan().items(), [one] if !one.is_folder());
        if is_one_file && self.unsaved.is_empty() && self.items.found().count() == 1 && self.items.found().flat_map(FoundItem::files).all(is_plain) {
            return Vec::new();
        }
        let unsaved: PathSet = self.unsaved.iter().cloned().collect();
        let of_projects: PathSet = self.items.plan().file_paths().iter().cloned().collect();
        let entries = || self.items.found().flat_map(|item| item.files().map(|entry| (entry, item.is_folder())));
        let (mut first, mut others) = (Vec::new(), Vec::new());
        let mut listed = PathSet::default();
        for (entry, is_in_folder) in entries() {
            let is_unsaved = unsaved.contains(entry.path());
            let marks = [
                (is_unsaved, "unsaved edits"),
                (entry.is_write_protected(), "write-protected"),
                (is_in_folder && !of_projects.contains(entry.path()), "not in the project"),
            ];
            let marks: Vec<&str> = marks.into_iter().filter_map(|(has_mark, mark)| has_mark.then_some(mark)).collect();
            if is_unsaved {
                listed.extend([entry.path().to_path_buf()]);
            }
            if is_unsaved { &mut first } else { &mut others }.push(self.item(entry.path(), &marks));
        }
        // A document can lead to one of the files by another path.
        let by_other_paths = self.unsaved.iter().filter(|path| !listed.contains(path)).map(|path| self.item(path, &["unsaved edits"]));
        by_other_paths.chain(first).chain(others).collect()
    }

    /// Returns the row for the file at `path`: its name, then its folder and `marks`.
    fn item(&self, path: &Path, marks: &[&str]) -> QuestionItem {
        let folder = path.parent().unwrap_or(path);
        let folder = folder.strip_prefix(&self.solution_folder).unwrap_or(folder).to_string_lossy();
        let details: Vec<&str> = [folder.as_ref()].into_iter().filter(|text| !text.is_empty()).chain(marks.iter().copied()).collect();
        // An agent reads neither name nor folder of what it may not use (FILEOP-217).
        let needs = ReadingNeeds::of_files([path.to_path_buf()]);
        QuestionItem::new(file_name(path)).with_detail(details.join(", ")).with_path(path.to_path_buf()).guarded(needs, OUTSIDE_ITEM)
    }

    /// Returns what else follows from the deletion.
    fn note(&self) -> Option<String> {
        let projects = match self.projects.as_slice() {
            [] => None,
            [one] => Some(format!("The project {one} is in there, and cannot be loaded any more.")),
            several => Some(format!("The projects {} are in there, and cannot be loaded any more.", several.join(", "))),
        };
        let unsaved = (!self.unsaved.is_empty()).then(|| "Unsaved edits are lost for good.".to_owned());
        let shown = self.has_shown_files.then(|| "The files shown under it stay.".to_owned());
        let lines: Vec<String> = [unsaved, projects, shown].into_iter().flatten().collect();
        (!lines.is_empty()).then(|| lines.join("\n"))
    }
}

/// Returns `count` with its noun.
fn counted(count: usize) -> String {
    let noun = if count == 1 { "file" } else { "files" };
    format!("{count} {noun}")
}
