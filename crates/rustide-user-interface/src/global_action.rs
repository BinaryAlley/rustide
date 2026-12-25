//! The [`ChangedFile`] type, and what is kept of a global action (UNDOREDO-045).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, EntityId, SharedString};
use rustide_commands::{CommandOrigin, ReadingNeeds};
use rustide_editor::StepId;
use rustide_platform::PathDestination;
use rustide_text::{ReversibleEdits, TextSnapshot};
use rustide_workspace::{FileChange, KnownText};

use crate::{
    AgentPermissions, DocumentEdits, DocumentEntry, FileAccess, UndoDirection,
    files_in_change::{FileKey, file_key},
};

/// A file that an action has changed, with all that is needed to take the change back and to make it again, for as long as Rustide runs. Copying it costs the
/// same however much was changed.
#[derive(Debug, Clone)]
pub struct ChangedFile {
    /// What was changed.
    content: Arc<ChangedContent>,
    /// Where the file was changed.
    pub(crate) place: ChangePlace,
}

/// What an action has changed in a file, which stays as it is.
#[derive(Debug)]
struct ChangedContent {
    /// The path by which the file was changed, which is what people read.
    path: PathBuf,
    /// Where that leads.
    destination: PathDestination,
    /// What tells the file from others.
    key: FileKey,
    /// The edits.
    change: ReversibleEdits,
    /// The text before them.
    before: KnownText,
    /// The text after them.
    after: KnownText,
}

/// Where a file was changed.
#[derive(Debug, Clone)]
pub(crate) enum ChangePlace {
    /// On disk. This is also what becomes of a document that is closed and whose file has the change.
    Disk,
    /// In an open document.
    Document(ChangedDocument),
}

/// An open document that was changed, and what its file holds of that.
#[derive(Debug, Clone)]
pub(crate) struct ChangedDocument {
    /// Its view.
    pub(crate) view: EntityId,
    /// The step in its history.
    pub(crate) step: StepId,
    /// Each time that the change was made in the document or taken back in it: how many edits the document had then, and whether the change was made.
    turns: Vec<(usize, bool)>,
    /// Whether the file on disk has the change.
    is_on_disk: bool,
}

impl ChangedFile {
    /// Returns the file at `path` that was changed on disk, where the path leads to `destination`. `change` was made of the text `before`, which gave `after`.
    pub fn on_disk(path: PathBuf, destination: PathDestination, change: ReversibleEdits, (before, after): (KnownText, KnownText)) -> Self {
        let key = file_key(destination.path().unwrap_or(&path));
        Self { content: Arc::new(ChangedContent { path, destination, key, change, before, after }), place: ChangePlace::Disk }
    }

    /// Returns the file that was changed in the open document of `entry` just now, as its step `step`. `change` was made of the text `before`, which gave
    /// `after`.
    pub fn in_document(entry: &DocumentEntry, step: StepId, change: ReversibleEdits, (before, after): (TextSnapshot, TextSnapshot), app: &App) -> Self {
        let destination = entry.destination(app).unwrap_or_else(|| PathDestination::by_name(entry.path()));
        let texts = (KnownText::Document(before), KnownText::Document(after));
        let on_disk = Self::on_disk(entry.path().to_path_buf(), destination, change, texts);
        Self { place: ChangePlace::Document(ChangedDocument::new(entry, step, UndoDirection::Redo, app)), ..on_disk }
    }

    /// Returns the path by which the file was changed, which is what people read.
    pub(crate) fn path(&self) -> &Path {
        &self.content.path
    }

    /// Returns where that leads.
    pub(crate) fn destination(&self) -> &PathDestination {
        &self.content.destination
    }

    /// Returns the path that leads to the file without links, as far as somebody found it out.
    pub(crate) fn real_path(&self) -> &Path {
        self.destination().path().unwrap_or_else(|| self.path())
    }

    /// Returns what tells the file from others.
    pub(crate) fn key(&self) -> &FileKey {
        &self.content.key
    }

    /// Returns the edits, with those that take them back.
    pub(crate) fn change(&self) -> &ReversibleEdits {
        &self.content.change
    }

    /// Returns what `direction` does to the file on disk.
    pub(crate) fn on_disk_change(&self, direction: UndoDirection) -> FileChange<'_> {
        match direction {
            UndoDirection::Undo => FileChange { expected: &self.content.after, edits: self.content.change.inverse() },
            UndoDirection::Redo => FileChange { expected: &self.content.before, edits: self.content.change.edits() },
        }
    }

    /// Returns the document in which the file was changed, while it is kept as one.
    pub(crate) const fn document(&self) -> Option<&ChangedDocument> {
        match &self.place {
            ChangePlace::Document(document) => Some(document),
            ChangePlace::Disk => None,
        }
    }

    /// Returns the document in which the file was changed for changing what is kept of it.
    pub(crate) const fn document_mut(&mut self) -> Option<&mut ChangedDocument> {
        match &mut self.place {
            ChangePlace::Document(document) => Some(document),
            ChangePlace::Disk => None,
        }
    }
}

impl ChangedDocument {
    /// Returns the open document of `entry`, in which `direction` was just done with the step `step` and whose file does not have that yet.
    pub(crate) fn new(entry: &DocumentEntry, step: StepId, direction: UndoDirection, app: &App) -> Self {
        let is_made = direction == UndoDirection::Redo;
        let turns = vec![(DocumentEdits::edit_count(app, entry.path()), is_made)];
        Self { view: entry.view().entity_id(), step, turns, is_on_disk: !is_made }
    }

    /// Takes note that `direction` was just done with the step, when the document has had `edit_count` edits.
    pub(crate) fn turn(&mut self, direction: UndoDirection, edit_count: usize) {
        self.turns.push((edit_count, direction == UndoDirection::Redo));
    }

    /// Takes note that the document was saved as it was after its first `saved_count` edits.
    pub(crate) fn mark_saved(&mut self, saved_count: usize) {
        let is_saved = |(edit_count, _): &(usize, bool)| *edit_count <= saved_count;
        if let Some((_, is_made)) = self.turns.iter().rev().find(|turn| is_saved(turn)) {
            self.is_on_disk = *is_made;
        }
        let last = self.turns.len().saturating_sub(1);
        let mut place = 0_usize;
        self.turns.retain(|turn| {
            let is_kept = place == last || !is_saved(turn);
            place = place.saturating_add(1);
            is_kept
        });
    }

    /// Returns whether the file on disk has what `direction` did last.
    pub(crate) const fn is_on_disk_after(&self, direction: UndoDirection) -> bool {
        self.is_on_disk == matches!(direction, UndoDirection::Redo)
    }
}

/// One action of the user that changed the text of several files, or of a closed one (UNDOREDO-045).
#[derive(Debug)]
pub(crate) struct GlobalAction {
    /// Its number, which no other one has.
    pub(crate) id: u64,
    /// What it is called (UNDOREDO-047).
    pub(crate) description: SharedString,
    /// The files that belong to it.
    pub(crate) files: Vec<ChangedFile>,
}

impl GlobalAction {
    /// Returns what an agent needs to read what the action is called: no agent may when it has changed a file in a folder that is closed to agents, because the
    /// name can repeat some of its text (MCPOPTIONS-054, UNDOREDO-063). This looks at every file, so it is for when an agent reads or a message is made.
    pub(crate) fn reading_needs(&self, app: &App) -> ReadingNeeds {
        let agents = FileAccess::of(app, CommandOrigin::Agent(None));
        let is_closed = |file: &ChangedFile| agents.check_not_closed(file.path(), Some(file.destination())).is_err();
        if self.files.iter().any(is_closed) { ReadingNeeds::of_closed_file() } else { ReadingNeeds::default() }
    }

    /// Checks whether whoever asks right now may read what the action is called.
    ///
    /// # Errors
    ///
    /// Returns what stands in the place of the name.
    pub(crate) fn check_told(&self, app: &App) -> Result<(), String> {
        if FileAccess::now(app).is_unrestricted() { Ok(()) } else { AgentPermissions::check_needs(app, &self.reading_needs(app)) }
    }

    /// Returns the steps that it has in the document with the view `view`.
    pub(crate) fn steps_in(&self, view: EntityId) -> impl Iterator<Item = StepId> + '_ {
        self.files.iter().filter_map(ChangedFile::document).filter(move |document| document.view == view).map(|document| document.step)
    }
}
