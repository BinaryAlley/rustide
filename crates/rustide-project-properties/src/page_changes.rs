//! What a page has changed and is about to change: [`PageChanges`], and the writing of one change ([`PageWrite`]).

use std::{collections::VecDeque, path::Path};

use gpui::SharedString;
use rustide_commands::{AgentPermission, CommandOrigin};
use rustide_user_interface::{FileAccess, RUN_PROGRAMS, UndoDirection};
use rustide_workspace::{SolutionSaves, TextFile};
use serde_json::{Value, json};

use crate::{
    page_content::file_name,
    project_file::ProjectFile,
    property_change::{PropertyChange, PropertyWork},
    property_row::{BrowsedKind, RowControl, RowSource},
    using_change::{USINGS_ROW, UsingChange},
};

/// How many of the last changes the state lists.
const RECENT_CHANGE_COUNT: usize = 20;

/// How many steps can be taken back.
const MAXIMUM_STEP_COUNT: usize = 200;

/// One change that can be taken back: the whole text before and after it. Project files are small, and so nothing of them can be put back wrongly.
#[derive(Debug, Clone)]
pub(crate) struct PageStep {
    /// What the list of steps calls it.
    pub(crate) name: SharedString,
    /// The row that it changed.
    pub(crate) row: &'static str,
    /// Whether it changed commands that a build runs.
    is_event: bool,
    /// The text before.
    before: String,
    /// The text after.
    after: String,
}

/// What is to be written.
#[derive(Debug, Clone)]
pub(crate) enum PageWork {
    /// A change of a row.
    Change(PropertyChange),
    /// A change of the global usings.
    Using(UsingChange),
    /// A step back, or one forward again. Which one is known when its turn comes.
    Step(UndoDirection),
}

/// A change that waits.
#[derive(Debug)]
pub(crate) struct WaitingWork {
    /// Its number.
    pub(crate) number: u64,
    /// What is to be written.
    pub(crate) work: PageWork,
    /// For whom.
    pub(crate) origin: CommandOrigin,
}

/// How a change went on.
#[derive(Debug, PartialEq, Eq)]
enum ChangeState {
    /// It waits or is being written.
    Writing,
    /// It is in the file.
    Succeeded,
    /// It was not made, for this reason.
    Failed(String),
}

/// The changes of a page: those that wait, how the last ones went, and the steps that can be taken back or made again (PROJPROP-031).
#[derive(Debug, Default)]
pub(crate) struct PageChanges {
    /// The number of the last change.
    last_number: u64,
    /// Those that are not begun.
    waiting: VecDeque<WaitingWork>,
    /// The last ones, the newest first.
    recent: VecDeque<(u64, ChangeState)>,
    /// Whether one is being written.
    pub(crate) is_writing: bool,
    /// The steps that can be taken back, the last one at the end.
    done: Vec<PageStep>,
    /// Those that can be made again.
    undone: Vec<PageStep>,
    /// Grows with each change of the steps.
    pub(crate) step_version: u64,
}

impl PageChanges {
    /// Puts `work` behind what waits, for `origin`, and returns its number.
    pub(crate) fn push(&mut self, work: PageWork, origin: CommandOrigin) -> u64 {
        self.last_number = self.last_number.saturating_add(1);
        self.recent.push_front((self.last_number, ChangeState::Writing));
        while self.recent.len() > RECENT_CHANGE_COUNT && self.recent.back().is_some_and(|(_, state)| *state != ChangeState::Writing) {
            self.recent.pop_back();
        }
        self.waiting.push_back(WaitingWork { number: self.last_number, work, origin });
        self.last_number
    }

    /// Returns the next change that waits, unless one is being written.
    pub(crate) fn next(&mut self) -> Option<WaitingWork> {
        if self.is_writing { None } else { self.waiting.pop_front() }
    }

    /// Returns whether something waits or is being written.
    pub(crate) fn is_busy(&self) -> bool {
        self.is_writing || !self.waiting.is_empty()
    }

    /// Notes how the change `number` ended.
    pub(crate) fn end(&mut self, number: u64, failure: Option<String>) {
        if let Some((_, state)) = self.recent.iter_mut().find(|(known, _)| *known == number) {
            *state = failure.map_or(ChangeState::Succeeded, ChangeState::Failed);
        }
    }

    /// Returns the steps in `direction`, the next one last.
    pub(crate) fn steps(&self, direction: UndoDirection) -> &[PageStep] {
        match direction {
            UndoDirection::Undo => &self.done,
            UndoDirection::Redo => &self.undone,
        }
    }

    /// Returns how many steps in `direction` are still there once everything that waits is done.
    pub(crate) fn free_step_count(&self, direction: UndoDirection) -> usize {
        let taken = self.waiting.iter().filter(|waiting| matches!(waiting.work, PageWork::Step(wanted) if wanted == direction)).count();
        self.steps(direction).len().saturating_sub(taken)
    }

    /// Notes that `write` was made.
    pub(crate) fn note_written(&mut self, write: &PageWrite, written: &WrittenFile) {
        self.step_version = self.step_version.saturating_add(1);
        match write {
            PageWrite::Change(change) => self.add_step(format!("Change {}", change.row.name).into(), write, written),
            PageWrite::Using(change) => self.add_step(change.name().into(), write, written),
            PageWrite::Step(UndoDirection::Undo, _) => self.undone.extend(self.done.pop()),
            PageWrite::Step(UndoDirection::Redo, _) => self.done.extend(self.undone.pop()),
        }
    }

    /// Adds the step `name` for `write`, which made `written`, unless nothing has changed.
    fn add_step(&mut self, name: SharedString, write: &PageWrite, written: &WrittenFile) {
        if written.before == written.after {
            return;
        }
        self.undone.clear();
        self.done.push(PageStep { name, row: write.row(), is_event: write.is_event(), before: written.before.clone(), after: written.after.clone() });
        let too_many = self.done.len().saturating_sub(MAXIMUM_STEP_COUNT);
        self.done.drain(..too_many);
    }

    /// Returns the last changes as the state lists them, the newest first.
    pub(crate) fn state(&self) -> Vec<Value> {
        let state_of = |(number, state): &(u64, ChangeState)| match state {
            ChangeState::Writing => json!({ "number": number, "state": "writing" }),
            ChangeState::Succeeded => json!({ "number": number, "state": "succeeded" }),
            ChangeState::Failed(reason) => json!({ "number": number, "state": "failed", "reason": reason }),
        };
        self.recent.iter().map(state_of).collect()
    }
}

/// What is written now.
#[derive(Debug, Clone)]
pub(crate) enum PageWrite {
    /// A change of a row.
    Change(PropertyChange),
    /// A change of the global usings.
    Using(UsingChange),
    /// This step, back or forward again.
    Step(UndoDirection, PageStep),
}

/// The project file before and after it was written.
#[derive(Debug)]
pub(crate) struct WrittenFile {
    /// The text before.
    pub(crate) before: String,
    /// The text after.
    pub(crate) after: String,
    /// The file as it is now.
    pub(crate) file: ProjectFile,
}

impl PageWrite {
    /// Returns what an agent needs for it: a build runs the commands of its events (PROJPROP-050).
    pub(crate) fn needs(&self) -> &'static [&'static AgentPermission] {
        if self.is_event() { &[&RUN_PROGRAMS] } else { &[] }
    }

    /// Returns whether it is about commands that a build runs.
    const fn is_event(&self) -> bool {
        match self {
            Self::Change(change) => matches!(change.row.source, RowSource::Event(_)),
            Self::Using(_) => false,
            Self::Step(_, step) => step.is_event,
        }
    }

    /// Returns the row that it changes.
    pub(crate) const fn row(&self) -> &'static str {
        match self {
            Self::Change(change) => change.row.id,
            Self::Using(_) => USINGS_ROW,
            Self::Step(_, step) => step.row,
        }
    }

    /// Makes the change in the file of `project` with `saves`, if `access` allows it. The file is written in one piece or not at all. This waits for the disk,
    /// so it runs in the background.
    ///
    /// # Errors
    ///
    /// Returns, as a sentence, why nothing was written.
    pub(crate) fn run(&self, project: &Path, access: &FileAccess, saves: &SolutionSaves) -> Result<WrittenFile, String> {
        let unusable = |reason: String| format!("{} was not changed: {}.", file_name(project), reason.trim_end_matches('.'));
        // What was checked is what is written: a link cannot lead elsewhere meanwhile (FILEOP-212).
        let place = access.place_to_write(project)?;
        if let Self::Change(PropertyChange { row, work: PropertyWork::Set { value, .. } }) = self
            && let RowControl::Browse(BrowsedKind::Packed(kind)) = row.control
        {
            kind.check(value, project, access)?;
        }
        let before = TextFile::read_as(&place, saves.detection()).map_err(|error| unusable(error.reason()))?.text;
        let after = match self {
            Self::Change(change) => change.apply(&ProjectFile::read(project, &before)?)?.text().to_owned(),
            Self::Using(change) => change.apply(&ProjectFile::read(project, &before)?)?.text().to_owned(),
            Self::Step(direction, step) => {
                let (expected, wanted) = match direction {
                    UndoDirection::Undo => (&step.after, &step.before),
                    UndoDirection::Redo => (&step.before, &step.after),
                };
                if before != *expected {
                    return Err(unusable("something else has changed it since, and that would be lost".to_owned()));
                }
                wanted.clone()
            }
        };
        let file = ProjectFile::read(project, &after)?;
        saves.replace_text(&place, &before, &after).map_err(|error| unusable(error.reason()))?;
        Ok(WrittenFile { before, after, file })
    }
}

#[cfg(test)]
#[path = "../tests/unit/page_changes.rs"]
mod tests;
