//! The questions before undoing changes (GITCHANGES-062, COMPARE-108, GITBASE-060, GITBASE-061) and before amending a commit that is on the server
//! (GITCHANGES-074).

use std::path::{Path, PathBuf};

use gpui::{App, SharedString};
use rustide_commands::{CommandError, CommandId, CommandOrigin};
use rustide_editor_view::ChosenDifference;
use rustide_platform::RecycleBin;
use rustide_user_interface::{DISCARD_UNSAVED_WORK, Question, QuestionAnswer, QuestionItem, QuestionKind, QuestionService};

use crate::{COMMIT, ChangeSection, RepositoryPath, RepositorySnapshot};

/// The identifier of the undo confirmation question (GITCHANGES-062).
pub(crate) const UNDO_CHANGES_KIND: &str = "git.undo-changes";

/// The identifier of the question before undoing one difference of a comparison (COMPARE-108).
const UNDO_DIFFERENCE_KIND: &str = "git.undo-difference";

/// The identifier of the question before staging files in conflict that still hold conflict markers (GITCONFLICT-021).
pub(crate) const STAGE_WITH_MARKERS_KIND: &str = "git.stage-with-markers";

/// The identifier of the question before amending a commit that is on a server (GITCHANGES-074).
pub(crate) const AMEND_ON_SERVER_KIND: &str = "git.amend-on-server";

/// The answer that undoes the changes.
pub(crate) const UNDO_ANSWER: &str = "undo";

/// The answer that amends the commit.
pub(crate) const AMEND_ANSWER: &str = "amend";

/// The answer that stages files that still hold conflict markers (GITCONFLICT-021).
pub(crate) const STAGE_ANYWAY_ANSWER: &str = "stage-anyway";

/// The answer that starts nothing.
pub(crate) const CANCEL_ANSWER: &str = "cancel";

/// The answer that undoes the changes. For an agent it needs Discard Unsaved Work (GITBASE-084, GITBASE-087).
const UNDO: QuestionAnswer = QuestionAnswer { id: UNDO_ANSWER, permissions: &[&DISCARD_UNSAVED_WORK], is_default: false, is_way_out: false };

/// The answer that amends a commit on the server. For an agent it needs Commit (GITBASE-084, GITBASE-087).
const AMEND: QuestionAnswer = QuestionAnswer { id: AMEND_ANSWER, permissions: &[&COMMIT], is_default: false, is_way_out: false };

/// The answer that stages files that still hold conflict markers. For an agent it needs no permission, because staging is harmless (GITBASE-084).
const STAGE_ANYWAY: QuestionAnswer = QuestionAnswer { id: STAGE_ANYWAY_ANSWER, permissions: &[], is_default: false, is_way_out: false };

/// The default answer and way out of these questions (QUESTION-020, QUESTION-021).
const CANCEL: QuestionAnswer = QuestionAnswer { id: CANCEL_ANSWER, permissions: &[], is_default: true, is_way_out: true };

/// The question before undoing changes (GITCHANGES-062, GITBASE-060, GITBASE-061).
const UNDO_CHANGES: QuestionKind = QuestionKind {
    id: UNDO_CHANGES_KIND,
    description: "Whether the changes of files are undone, which puts them back to their staged or last committed content.",
    answers: &[UNDO, CANCEL],
    user_only: None,
};

/// The question before undoing one difference of a comparison, some of its lines, or what has changed in the selected lines of a document (COMPARE-108).
const UNDO_DIFFERENCE: QuestionKind = QuestionKind {
    id: UNDO_DIFFERENCE_KIND,
    description: "Whether one change that a comparison shows, some of its lines, or what has changed in the selected lines, is undone in the open document.",
    answers: &[UNDO, CANCEL],
    user_only: None,
};

/// The question before amending a commit that is already on a server (GITCHANGES-074).
const AMEND_ON_SERVER: QuestionKind = QuestionKind {
    id: AMEND_ON_SERVER_KIND,
    description: "Whether the last commit is amended although it is already on a server branch.",
    answers: &[AMEND, CANCEL],
    user_only: None,
};

/// The question before staging files in conflict that still hold conflict markers (GITCONFLICT-021).
const STAGE_WITH_MARKERS: QuestionKind = QuestionKind {
    id: STAGE_WITH_MARKERS_KIND,
    description: "Whether files in conflict that still hold conflict markers are staged as they are, which resolves the conflict with the markers in them.",
    answers: &[STAGE_ANYWAY, CANCEL],
    user_only: None,
};

/// Registers the questions of this file.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_change_questions(app: &mut App) -> Result<(), CommandError> {
    [UNDO_CHANGES, UNDO_DIFFERENCE, AMEND_ON_SERVER, STAGE_WITH_MARKERS]
        .into_iter()
        .try_for_each(|kind| QuestionService::register(app, kind).map_err(|_| CommandError::DuplicateId { id: CommandId::new(kind.id) }))
}

/// What the undo question says about the files it names, and what a question that was answered must find again (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UndoFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The commit that is checked out, whose content restoring uses.
    pub(crate) commit: Option<String>,
    /// The files that go back to their staged or last committed content, sorted.
    pub(crate) restore: Vec<RepositoryPath>,
    /// The new files that are deleted, sorted.
    pub(crate) delete: Vec<RepositoryPath>,
}

impl UndoFacts {
    /// Returns the facts of undoing `restore` and `delete` in `snapshot`.
    pub(crate) fn new(snapshot: &RepositorySnapshot, restore: Vec<RepositoryPath>, delete: Vec<RepositoryPath>) -> Self {
        Self { top_folder: snapshot.top_folder.clone(), commit: snapshot.commit.clone(), restore, delete }
    }
}

/// Returns the question before undoing the files of `facts` (GITCHANGES-062, GITBASE-061).
pub(crate) fn undo_question(snapshot: &RepositorySnapshot, facts: &UndoFacts, origin: CommandOrigin) -> Question {
    let total = facts.restore.len().saturating_add(facts.delete.len());
    let new_count = facts.delete.len();
    let text = if total == 1 {
        if let Some(path) = facts.restore.first() {
            format!("The changes to {} will be undone.", path.to_shown_text())
        } else if let Some(path) = facts.delete.first() {
            format!("The new file {} will be deleted.", path.to_shown_text())
        } else {
            "The changes will be undone.".to_owned()
        }
    } else if new_count == 0 {
        format!("The changes to {total} files will be undone.")
    } else if new_count == 1 {
        format!("The changes to {total} files will be undone. One of them is a new file and will be deleted.")
    } else {
        format!("The changes to {total} files will be undone. {new_count} of them are new files and will be deleted.")
    };
    let mut notes = Vec::new();
    if new_count > 0 {
        notes.push(format!("New files go to the {} where there is one.", RecycleBin::name()));
    }
    notes.push("Open files can bring the old text back with Undo.".to_owned());
    Question {
        kind: UNDO_CHANGES_KIND,
        origin,
        title: "Undo Changes".into(),
        text: text.into(),
        items: undo_items(snapshot, facts),
        note: Some(notes.join(" ").into()),
        labels: vec![(UNDO_ANSWER, "Undo Changes".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// What the question before undoing says of the lines, which are called as in "Line 10" (COMPARE-108).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UndoneLines {
    /// They are a whole difference.
    WholeDifference,
    /// They are some lines of one difference.
    PartOfOne(String),
    /// They have lines of several differences.
    OfSeveral(String),
}

impl UndoneLines {
    /// Returns what the question says of `chosen`.
    pub(crate) fn of(chosen: &ChosenDifference) -> Self {
        chosen.name_of_lines().map_or(Self::WholeDifference, Self::PartOfOne)
    }
}

/// Returns the question before undoing the changes in `lines` of the file at `file` (COMPARE-108).
pub(crate) fn undo_difference_question(file: &Path, lines: &UndoneLines, origin: CommandOrigin) -> Question {
    let name = file.file_name().map_or_else(|| file.display().to_string(), |name| name.to_string_lossy().into_owned());
    let (text, undone) = match lines {
        UndoneLines::WholeDifference => (format!("This change to {name} will be undone."), "Change"),
        UndoneLines::PartOfOne(called) => (format!("The change to {} of {name} will be undone.", called.to_lowercase()), called.as_str()),
        UndoneLines::OfSeveral(called) => (format!("The changes in {} of {name} will be undone.", called.to_lowercase()), called.as_str()),
    };
    let item = QuestionItem::new(SharedString::from(name)).with_path(file.to_path_buf());
    let item = match file.parent() {
        Some(folder) => item.with_detail(folder.display().to_string()),
        None => item,
    };
    Question {
        kind: UNDO_DIFFERENCE_KIND,
        origin,
        title: "Undo Change".into(),
        text: text.into(),
        items: vec![item],
        note: Some("While the file is open, Undo brings the text back.".into()),
        labels: vec![(UNDO_ANSWER, format!("Undo {undone}").into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// Returns the list of the files that undoing `facts` changes, each with its folder.
fn undo_items(snapshot: &RepositorySnapshot, facts: &UndoFacts) -> Vec<QuestionItem> {
    let mut places: Vec<&RepositoryPath> = facts.restore.iter().chain(&facts.delete).collect();
    places.sort_unstable();
    places
        .into_iter()
        .map(|path| {
            let shown = path.to_shown_text();
            let name = shown.rsplit('/').next().unwrap_or(&shown).to_owned();
            let item = QuestionItem::new(SharedString::from(name)).with_path(absolute_path(&snapshot.top_folder, path));
            match absolute_folder(&snapshot.top_folder, path) {
                Some(folder) => item.with_detail(folder),
                None => item,
            }
        })
        .collect()
}

/// Returns the absolute path of `path` below `top_folder`.
pub(crate) fn absolute_path(top_folder: &Path, path: &RepositoryPath) -> PathBuf {
    match rustide_platform::path_from_bytes(path.as_bytes()) {
        Some(relative) => relative.components().fold(top_folder.to_path_buf(), |mut full, part| {
            full.push(part.as_os_str());
            full
        }),
        None => top_folder.join(path.to_shown_text()),
    }
}

/// Returns the absolute path of the folder that holds `path`, when `path` lies in a folder.
pub(crate) fn absolute_folder(top_folder: &Path, path: &RepositoryPath) -> Option<String> {
    let end = path.as_bytes().iter().rposition(|byte| *byte == b'/')?;
    let folder = RepositoryPath::from_bytes(path.as_bytes().get(..end).unwrap_or_default().to_vec());
    let mut place = top_folder.to_path_buf();
    for part in folder.to_shown_text().split('/').filter(|part| !part.is_empty()) {
        place.push(part);
    }
    Some(place.display().to_string())
}

/// The files in conflict that still hold conflict markers, with the first line that has one (GITCONFLICT-021, GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StageMarkersFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The files that hold conflict markers, sorted by path, each with its first line.
    pub(crate) files: Vec<(RepositoryPath, usize)>,
}

impl StageMarkersFacts {
    /// Returns the facts of staging `paths`, of which those in conflict in `snapshot` that hold conflict markers are named, or `None` when none does.
    pub(crate) fn of(snapshot: &RepositorySnapshot, paths: &[RepositoryPath]) -> Option<Self> {
        let mut files: Vec<(RepositoryPath, usize)> = paths
            .iter()
            .filter(|path| snapshot.files.iter().any(|file| file.section == ChangeSection::Unmerged && file.path == **path))
            .filter_map(|path| snapshot.conflict_markers.get(path).map(|line| (path.clone(), *line)))
            .collect();
        files.sort_unstable_by(|(one, _), (other, _)| one.as_bytes().cmp(other.as_bytes()));
        files.dedup_by(|(one, _), (other, _)| one == other);
        (!files.is_empty()).then(|| Self { top_folder: snapshot.top_folder.clone(), files })
    }
}

/// Returns the question before staging files that still hold conflict markers (GITCONFLICT-021, GITBASE-061).
pub(crate) fn stage_markers_question(facts: &StageMarkersFacts, origin: CommandOrigin) -> Question {
    let items = facts
        .files
        .iter()
        .map(|(path, line)| {
            let shown = path.to_shown_text();
            let name = shown.rsplit('/').next().unwrap_or(&shown).to_owned();
            QuestionItem::new(SharedString::from(name)).with_path(absolute_path(&facts.top_folder, path)).with_detail(format!("line {line}"))
        })
        .collect();
    let text = match facts.files.as_slice() {
        [(path, line)] => format!(
            "{} still holds a conflict marker in line {line}. Staging it resolves the conflict with the file as it is on disk, markers included.",
            path.to_shown_text()
        ),
        [(path, line), ..] => format!(
            "{} files in conflict still hold conflict markers, the first in {} in line {line}. Staging them resolves the conflicts with the files as they are on disk, markers included.",
            facts.files.len(),
            path.to_shown_text()
        ),
        [] => "Files in conflict still hold conflict markers. Staging them resolves the conflicts with the files as they are on disk, markers included."
            .to_owned(),
    };
    Question {
        kind: STAGE_WITH_MARKERS_KIND,
        origin,
        title: "Stage with Conflict Markers".into(),
        text: text.into(),
        items,
        note: Some("The conflict markers are committed as they are unless you remove them later.".into()),
        labels: vec![(STAGE_ANYWAY_ANSWER, "Stage Anyway".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}

/// What the amend question names, and what a question that was answered must still find (GITBASE-063).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AmendFacts {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The branch that is checked out.
    pub(crate) branch: Option<String>,
    /// The commit that is checked out.
    pub(crate) commit: Option<String>,
}

impl AmendFacts {
    /// Returns the facts of `snapshot`.
    pub(crate) fn of(snapshot: &RepositorySnapshot) -> Self {
        Self { top_folder: snapshot.top_folder.clone(), branch: snapshot.branch.clone(), commit: snapshot.commit.clone() }
    }
}

/// Returns the question before amending the last commit of `snapshot`, which is already on the server (GITCHANGES-074).
pub(crate) fn amend_question(snapshot: &RepositorySnapshot, origin: CommandOrigin) -> Question {
    let branch = snapshot
        .branch
        .clone()
        .or_else(|| snapshot.commit.as_ref().map(|commit| commit.chars().take(8).collect()))
        .unwrap_or_else(|| "the current branch".to_owned());
    let items = snapshot.last_commit.as_ref().map_or_else(Vec::new, |last| {
        let first_line = last.message.lines().next().unwrap_or_default().to_owned();
        vec![QuestionItem::new(SharedString::from(last.short_id.clone())).with_detail(first_line)]
    });
    Question {
        kind: AMEND_ON_SERVER_KIND,
        origin,
        title: "Amend Commit".into(),
        text: format!(
            "The last commit of branch {branch} is already on the server. Amending it replaces that commit, and other people may still have the old one. The branch can then only be pushed by force."
        )
        .into(),
        items,
        note: None,
        labels: vec![(AMEND_ANSWER, "Amend".into()), (CANCEL_ANSWER, "Cancel".into())],
    }
}
