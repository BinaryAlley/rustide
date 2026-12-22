//! The [`TaskList`] type: the tasks that were found, at one moment, and [`TaskLists`]: those for a person's window and those that automation gives.

use std::{borrow::Cow, collections::HashMap, sync::Arc};

use rustide_user_interface::SortValue;

use crate::{task_column::TaskColumn, task_file::TaskFile, token_finder::FoundTask};

/// The most tasks that the list keeps (TASKLIST-014).
pub(crate) const MOST_TASKS: usize = 100_000;

/// Where the token of a task stands in its file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TaskPlace {
    /// The line, counted from 1.
    pub(crate) line: u32,
    /// The place in the line, counted from 1 in the units of UTF-16.
    pub(crate) column: u32,
}

/// A task of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Task {
    /// What commands call it. It stays while the task stays in its file, and no other task gets it later (TASKLIST-061).
    pub(crate) id: u64,
    /// Its file.
    pub(crate) file: Arc<TaskFile>,
    /// What stands in the file: the token, the text and the place it had when the file was looked through.
    pub(crate) found: FoundTask,
}

/// The tasks that were found, in the order of TASKLIST-030. It never changes: looking again makes another list.
#[derive(Debug, Default)]
pub(crate) struct TaskList {
    /// The tasks, in the order of the list.
    tasks: Vec<Task>,
    /// Where each task is, by its id.
    positions: HashMap<u64, usize>,
    /// How many of its files could not be read as text (TASKLIST-014).
    pub(crate) unread_files: usize,
    /// How many files are not open to agents, so that automation gives no task of them (TASKLIST-064).
    pub(crate) files_left_out: usize,
    /// Whether there were more tasks than the list keeps (TASKLIST-014).
    pub(crate) is_cut_off: bool,
}

/// The tasks at one moment, for the two that read them (TASKLIST-064). A clone shares both lists.
#[derive(Debug, Clone, Default)]
pub(crate) struct TaskLists {
    /// Every task that was found, which a person's window shows.
    pub(crate) everything: Arc<TaskList>,
    /// The tasks of the files open to agents, which automation gives. It is the same list while every file that was read is open to them.
    pub(crate) given: Arc<TaskList>,
}

impl Task {
    /// Returns where the token stood when the file was looked through.
    pub(crate) const fn found_place(&self) -> TaskPlace {
        TaskPlace { line: self.found.line, column: self.found.column }
    }

    /// Returns what the task says in `column` while its token stands at `place`. The priority is its word there, which the window draws as a glyph.
    pub(crate) fn text(&self, column: TaskColumn, place: TaskPlace) -> Cow<'_, str> {
        match column {
            TaskColumn::Priority => Cow::Borrowed(self.found.priority.label()),
            TaskColumn::Description => Cow::Borrowed(&*self.found.description),
            TaskColumn::Project => Cow::Borrowed(self.file.project_name()),
            TaskColumn::Path => Cow::Borrowed(&self.file.folder),
            TaskColumn::File => Cow::Borrowed(&self.file.name),
            TaskColumn::Line => Cow::Owned(place.line.to_string()),
            TaskColumn::Column => Cow::Owned(place.column.to_string()),
        }
    }

    /// Returns what the task is sorted by in `column` (TASKLIST-031): the lines and the columns as numbers, the priority as High, Normal, Low, and the
    /// others as their texts.
    pub(crate) fn sort_value(&self, column: TaskColumn) -> SortValue<'_> {
        match column {
            TaskColumn::Priority => SortValue::Number(self.found.priority.rank()),
            TaskColumn::Description => SortValue::Text(&self.found.description),
            TaskColumn::Project => SortValue::Text(self.file.project_name()),
            TaskColumn::Path => SortValue::Text(&self.file.folder),
            TaskColumn::File => SortValue::Text(&self.file.name),
            TaskColumn::Line => SortValue::Number(u64::from(self.found.line)),
            TaskColumn::Column => SortValue::Number(u64::from(self.found.column)),
        }
    }
}

impl TaskList {
    /// Creates the list of `tasks`, which stand in the order of the list. It keeps the first [`MOST_TASKS`] of them.
    pub(crate) fn new(tasks: impl Iterator<Item = Task>, unread_files: usize, files_left_out: usize) -> Self {
        let mut all = tasks;
        let kept: Vec<Task> = all.by_ref().take(MOST_TASKS).collect();
        let positions = kept.iter().enumerate().map(|(position, task)| (task.id, position)).collect();
        Self { tasks: kept, positions, unread_files, files_left_out, is_cut_off: all.next().is_some() }
    }

    /// Returns the tasks, in the order of the list.
    pub(crate) fn tasks(&self) -> &[Task] {
        &self.tasks
    }

    /// Returns the task at `position` of the list, counted from 0.
    pub(crate) fn at(&self, position: usize) -> Option<&Task> {
        self.tasks.get(position)
    }

    /// Returns the task `id`, or `None` when no task has that id.
    pub(crate) fn task(&self, id: u64) -> Option<&Task> {
        self.at(*self.positions.get(&id)?)
    }
}

#[cfg(test)]
#[path = "../tests/unit/task_list.rs"]
mod tests;
