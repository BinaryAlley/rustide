//! The [`ReplaceQuestion`] type.

use std::path::{Path, PathBuf};

use rustide_commands::{CommandOrigin, ReadingNeeds};
use rustide_platform::{PathSet, RecycleBin};
use rustide_user_interface::{
    DELETE_FILES, DISCARD_UNSAVED_WORK, FilesToTransfer, FoundEntry, FoundItem, Question, QuestionAnswer, QuestionItem, QuestionKind,
};

use crate::{file_operations::OUTSIDE_ITEM, reference_change::file_name};

/// The answer after which the files that are there are replaced.
const REPLACE: QuestionAnswer = QuestionAnswer { id: "replace", permissions: &[&DELETE_FILES], is_default: false, is_way_out: false };

/// The same answer when unsaved edits are lost with them.
const REPLACE_UNSAVED: QuestionAnswer =
    QuestionAnswer { id: "replace-unsaved", permissions: &[&DELETE_FILES, &DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer after which only the other files come.
pub(crate) const KEEP_EXISTING: QuestionAnswer = QuestionAnswer { id: "keep-existing", permissions: &[], is_default: false, is_way_out: false };

/// The answer after which nothing happens.
const CANCEL: QuestionAnswer = QuestionAnswer { id: "cancel", permissions: &[], is_default: true, is_way_out: true };

/// What is asked before files replace others (FILEOP-122, FILEOP-215).
pub(crate) const REPLACE_FILES: QuestionKind = QuestionKind {
    id: "solution-explorer.replace-files",
    description: "Whether files that are pasted, moved or added replace those that have their names already.",
    answers: &[REPLACE, REPLACE_UNSAVED, KEEP_EXISTING, CANCEL],
    user_only: None,
};

/// What the question before files are replaced tells (FILEOP-122).
#[derive(Debug)]
pub(crate) struct ReplaceQuestion {
    /// What comes, with what it replaces.
    pub(crate) files: FilesToTransfer,
    /// The name of the folder or project that it comes into.
    pub(crate) place: String,
    /// The folder of the solution, which the folders in the list are told from.
    pub(crate) solution_folder: PathBuf,
    /// The replaced files with unsaved edits.
    pub(crate) unsaved: Vec<PathBuf>,
}

impl ReplaceQuestion {
    /// Returns whether `answer` is one after which the files are replaced.
    pub(crate) fn is_yes(answer: &str) -> bool {
        answer == REPLACE.id || answer == REPLACE_UNSAVED.id
    }

    /// Returns the question that `origin` is asked. It goes through each file that is replaced, so it belongs on a background thread.
    pub(crate) fn build(&self, origin: CommandOrigin) -> Question {
        let answer = if self.unsaved.is_empty() { REPLACE } else { REPLACE_UNSAVED };
        Question {
            kind: REPLACE_FILES.id,
            origin,
            title: "Replace Files".into(),
            text: self.text().into(),
            items: self.list(),
            note: (!self.unsaved.is_empty()).then(|| "Unsaved edits are lost for good.".into()),
            labels: vec![(answer.id, "Replace".into()), (KEEP_EXISTING.id, "Keep Existing".into()), (CANCEL.id, "Cancel".into())],
        }
    }

    /// Returns what will happen, and whether it can be undone.
    fn text(&self) -> String {
        let is_one = self.files.replaced().take(2).count() == 1;
        let has_bin = self.files.replaced().all(FoundItem::has_bin);
        let place = &self.place;
        let (what, them) = if is_one {
            (format!("This file already exists in {place}. Replacing it deletes the one that is there."), "it")
        } else {
            (format!("These files already exist in {place}. Replacing them deletes the ones that are there."), "them")
        };
        let after = if has_bin { format!("You can bring {them} back from the {}.", RecycleBin::name()) } else { format!("Nothing will bring {them} back.") };
        format!("{what} {after}")
    }

    /// Returns the files that would be replaced, those with unsaved edits first.
    fn list(&self) -> Vec<QuestionItem> {
        let unsaved: PathSet = self.unsaved.iter().cloned().collect();
        let (first, others): (Vec<_>, Vec<_>) = self.files.replacements().partition(|(_, item)| unsaved.contains(item.path()));
        let of =
            |items: Vec<(&Path, &FoundItem)>, is_unsaved: bool| items.into_iter().map(|(from, item)| self.item(from, item, is_unsaved)).collect::<Vec<_>>();
        let mut list = of(first, true);
        list.extend(of(others, false));
        list
    }

    /// Returns the row for `item`, which the file at `from` replaces: its name, then its folder and what is special about it.
    fn item(&self, from: &Path, item: &FoundItem, is_unsaved: bool) -> QuestionItem {
        let path = item.path();
        let folder = path.parent().unwrap_or_else(|| Path::new(""));
        let folder = folder.strip_prefix(&self.solution_folder).unwrap_or(folder).to_string_lossy().into_owned();
        let is_protected = item.files().any(FoundEntry::is_write_protected);
        let marks = [(is_unsaved, "unsaved edits"), (is_protected, "write-protected")].into_iter().filter(|(has_mark, _)| *has_mark);
        let details: Vec<String> = [folder].into_iter().filter(|text| !text.is_empty()).chain(marks.map(|(_, mark)| mark.to_owned())).collect();
        // Both files have the same name, so an agent reads it only when it may use both (FILEOP-217).
        let needs = ReadingNeeds::of_files([from.to_path_buf(), path.to_path_buf()]);
        QuestionItem::new(file_name(path)).with_detail(details.join(", ")).with_path(path.to_path_buf()).guarded(needs, OUTSIDE_ITEM)
    }
}
