//! The [`TaskRows`] type: the rows of the window at one moment, which are the tasks that the scope and the search leave, sorted and in their groups.

use std::{
    collections::{HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    ops::Range,
    sync::Arc,
};

use rustide_text::TextVersion;
use rustide_user_interface::{ListRows, SortValue, StatePart};
use rustide_workspace::{DocumentEdit, SourcePosition};

use crate::{
    task_column::TaskColumn,
    task_file::{FileKey, TaskFile},
    task_list::{Task, TaskList, TaskPlace},
    task_token::TaskPriority,
    task_view::{GroupColumn, ScopeFiles, TaskView},
};

/// What the group of the tasks without a project is called (TASKLIST-038).
const NO_PROJECT: &str = "No project";

/// How far the tasks of a group are indented, in the steps of a list, so that their texts begin about where the name of their group does.
const LEVEL_IN_GROUP: usize = 2;

/// What tells a row apart from every other one, now and later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TaskRowKey {
    /// The task with this id.
    Task(u64),
    /// The group with this key, which its column and its name make.
    Group(u64),
}

/// A group of tasks (TASKLIST-038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGroup {
    /// What tells its row apart from every other one.
    pub(crate) key: u64,
    /// What commands and the state call it: what its tasks have in the column, the whole path for a file, and nothing for the tasks without a project.
    pub(crate) identity: String,
    /// What its row calls it.
    pub(crate) name: String,
    /// How many tasks it has.
    pub(crate) count: usize,
    /// Whether its tasks are shown.
    pub(crate) is_expanded: bool,
}

/// A row of the window.
#[derive(Debug, Clone, Copy)]
pub(crate) enum TaskRow<'rows> {
    /// A task.
    Task {
        /// The task.
        task: &'rows Task,
        /// Where its token stands now.
        place: TaskPlace,
        /// How far its texts are indented, in the steps of a list.
        level: usize,
    },
    /// The row that stands for a group.
    Group(&'rows TaskGroup),
}

/// The edits of open documents that were made since their tasks were found, by which the tasks stay on their lines until the document is looked through
/// again (TASKLIST-021).
#[derive(Debug, Clone, Default)]
pub(crate) struct PendingEdits(HashMap<FileKey, Vec<(TextVersion, DocumentEdit)>>);

/// Which edits of a file still count once its tasks were found again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeptEdits {
    /// All of them: the tasks were found in the file on the disk, which the edits are not in.
    All,
    /// Those that made a later version of the document than this one, which the tasks were found in.
    After(TextVersion),
    /// None: nothing is known of the file any more.
    None,
}

/// A row as the arrangement keeps it.
#[derive(Debug, Clone, Copy)]
enum ArrangedRow {
    /// The task at this position of the list.
    Task(usize),
    /// The group at this position among the groups.
    Group(usize),
}

/// What the tasks of a group have in common, while the groups are made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum GroupOf<'list> {
    /// Their priority.
    Priority(TaskPriority),
    /// The name of their project or their folder.
    Text(&'list str),
    /// Their file.
    File(&'list FileKey),
}

/// Which tasks of a list are shown, in which order and in which groups. Working it out looks at every task, so it is work for the background
/// (TASKLIST-020).
#[derive(Debug, Default)]
pub(crate) struct Arrangement {
    /// The rows, top down.
    rows: Vec<ArrangedRow>,
    /// Where each row is.
    positions: HashMap<TaskRowKey, usize>,
    /// The groups, in their order.
    groups: Vec<TaskGroup>,
    /// The column in which the name of a group stands, while there are groups.
    label_column: Option<TaskColumn>,
}

/// The rows of the window at one moment. A clone shares everything.
#[derive(Debug, Clone, Default)]
pub(crate) struct TaskRows {
    /// Every task.
    list: Arc<TaskList>,
    /// Which of them are shown, and how.
    arrangement: Arc<Arrangement>,
    /// The edits since the tasks were found.
    edits: Arc<PendingEdits>,
}

impl PendingEdits {
    /// Takes note of `edit`, which made the version `version` of the document of `file`.
    pub(crate) fn add(&mut self, file: FileKey, version: TextVersion, edit: DocumentEdit) {
        self.0.entry(file).or_default().push((version, edit));
    }

    /// Forgets the edits of `file`.
    pub(crate) fn forget(&mut self, file: &FileKey) {
        self.0.remove(file);
    }

    /// Returns how many edits of `file` there are.
    pub(crate) fn count_of(&self, file: &FileKey) -> usize {
        self.0.get(file).map_or(0, Vec::len)
    }

    /// Keeps of the edits of each file those that `kept` says, after its tasks were found again.
    pub(crate) fn keep(&mut self, kept: impl Fn(&FileKey) -> KeptEdits) {
        self.0.retain(|file, edits| {
            match kept(file) {
                KeptEdits::All => {}
                KeptEdits::After(version) => edits.retain(|(made, _)| *made > version),
                KeptEdits::None => edits.clear(),
            }
            !edits.is_empty()
        });
    }

    /// Returns where the token of `task` stands now.
    pub(crate) fn place(&self, task: &Task) -> TaskPlace {
        let found = task.found_place();
        let Some(edits) = self.0.get(&task.file.key) else { return found };
        let start = SourcePosition { line: found.line, column: Some(found.column) };
        let now = edits.iter().fold(start, |position, (_, edit)| edit.map(position));
        TaskPlace { line: now.line, column: now.column.unwrap_or(1) }
    }
}

impl ScopeFiles {
    /// Returns whether the tasks of `file` are shown.
    fn holds(&self, file: &TaskFile) -> bool {
        match self {
            Self::All => true,
            Self::Project(project) => project.is_some() && file.project.as_ref().map(|known| &known.key) == project.as_ref(),
            Self::Files(files) => files.contains(&file.key),
        }
    }
}

impl<'list> GroupOf<'list> {
    /// Returns what `task` has in common with the other tasks of its group by `column`.
    fn new(task: &'list Task, column: GroupColumn) -> Self {
        match column {
            GroupColumn::Priority => Self::Priority(task.found.priority),
            GroupColumn::Project => Self::Text(task.file.project_name()),
            GroupColumn::Path => Self::Text(&task.file.folder),
            GroupColumn::File => Self::File(&task.file.key),
        }
    }
}

impl TaskGroup {
    /// Returns the key of the group of `column` that commands call `identity`.
    pub(crate) fn key_of(column: GroupColumn, identity: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        column.hash(&mut hasher);
        identity.hash(&mut hasher);
        hasher.finish()
    }

    /// Returns what the row of the group says: its name and the number of its tasks.
    pub(crate) fn text(&self) -> String {
        format!("{} ({})", self.name, self.count)
    }

    /// Returns the group by `column` that `task` is one of `count` tasks of, and what the groups are ordered by: the priorities as High, Normal, Low, the
    /// others by their names without regard to capitals, and the tasks without a project last.
    fn of(task: &Task, column: GroupColumn, count: usize, view: &TaskView) -> (Self, (u64, String, String)) {
        let file = &task.file;
        let (identity, name, order) = match column {
            GroupColumn::Priority => {
                let label = task.found.priority.label();
                (label.to_owned(), label.to_owned(), (task.found.priority.rank(), String::new(), String::new()))
            }
            GroupColumn::Project => match &file.project {
                Some(project) => (project.name.clone(), project.name.clone(), (0, project.sort_name.clone(), String::new())),
                None => (String::new(), NO_PROJECT.to_owned(), (1, String::new(), String::new())),
            },
            GroupColumn::Path => (file.folder.clone(), file.folder.clone(), (0, file.folder.to_lowercase(), String::new())),
            GroupColumn::File => (file.path.display().to_string(), file.name.clone(), (0, file.name.to_lowercase(), file.sort_path.clone())),
        };
        let key = Self::key_of(column, &identity);
        (Self { key, identity, name, count, is_expanded: !view.collapsed.contains(&key) }, order)
    }
}

impl Arrangement {
    /// Works out which tasks of `list` the window shows with `view`, in which order and in which groups.
    pub(crate) fn new(list: &TaskList, view: &TaskView) -> Self {
        // The glyph of the priority is no text.
        let searched: Vec<TaskColumn> = view.shown_columns.iter().copied().filter(|column| *column != TaskColumn::Priority).collect();
        let has_text = |task: &Task| searched.iter().any(|column| contains_ignoring_capitals(&task.text(*column, task.found_place()), &view.search));
        let is_shown = |task: &Task| view.scope.holds(&task.file) && (view.search.is_empty() || has_text(task));
        let mut shown: Vec<usize> = list.tasks().iter().enumerate().filter(|(_, task)| is_shown(task)).map(|(position, _)| position).collect();
        let sorted_by = view.sorting.and_then(|sorting| Some((sorting.direction, TaskColumn::from_id(sorting.column)?)));
        if let Some((direction, column)) = sorted_by {
            // A position without a task cannot be: they are those of the list.
            direction.sort_by_key(&mut shown, |position| list.at(*position).map_or(SortValue::Number(0), |task| task.sort_value(column)));
        }
        let (rows, groups) = match view.grouping {
            Some(column) => Self::in_groups(list, &shown, column, view),
            None => (shown.into_iter().map(ArrangedRow::Task).collect(), Vec::new()),
        };
        let key_of = |row: &ArrangedRow| match row {
            ArrangedRow::Task(position) => list.at(*position).map(|task| TaskRowKey::Task(task.id)),
            ArrangedRow::Group(index) => groups.get(*index).map(|group| TaskRowKey::Group(group.key)),
        };
        let positions = rows.iter().enumerate().filter_map(|(position, row)| Some((key_of(row)?, position))).collect();
        let label_column = view.grouping.and_then(|_| label_column(&view.shown_columns));
        Self { rows, positions, groups, label_column }
    }

    /// Returns the rows of the tasks at the positions `shown` of `list` in their groups by `column`, each group with its row before those of its tasks that
    /// are shown, and the groups in their order.
    fn in_groups(list: &TaskList, shown: &[usize], column: GroupColumn, view: &TaskView) -> (Vec<ArrangedRow>, Vec<TaskGroup>) {
        let mut members: Vec<Vec<usize>> = Vec::new();
        let mut index_of: HashMap<GroupOf<'_>, usize> = HashMap::new();
        for (position, task) in shown.iter().filter_map(|position| Some((*position, list.at(*position)?))) {
            let index = *index_of.entry(GroupOf::new(task, column)).or_insert_with(|| {
                members.push(Vec::new());
                members.len().saturating_sub(1)
            });
            if let Some(of_group) = members.get_mut(index) {
                of_group.push(position);
            }
        }
        let first_task = |of_group: &Vec<usize>| of_group.first().and_then(|position| list.at(*position));
        let mut ordered: Vec<_> =
            members.iter().filter_map(|of_group| Some((TaskGroup::of(first_task(of_group)?, column, of_group.len(), view), of_group))).collect();
        ordered.sort_by(|((_, one), _), ((_, other), _)| one.cmp(other));
        let mut rows = Vec::new();
        let mut groups = Vec::new();
        for ((group, _), of_group) in ordered {
            rows.push(ArrangedRow::Group(groups.len()));
            if group.is_expanded {
                rows.extend(of_group.iter().copied().map(ArrangedRow::Task));
            }
            groups.push(group);
        }
        (rows, groups)
    }
}

impl TaskRows {
    /// Creates the rows that `arrangement` shows of `list`, with the tasks where `edits` have moved them to.
    pub(crate) const fn new(list: Arc<TaskList>, arrangement: Arc<Arrangement>, edits: Arc<PendingEdits>) -> Self {
        Self { list, arrangement, edits }
    }

    /// Returns the same rows with the tasks where `edits` have moved them to.
    #[must_use]
    pub(crate) fn with_edits(&self, edits: Arc<PendingEdits>) -> Self {
        Self { list: Arc::clone(&self.list), arrangement: Arc::clone(&self.arrangement), edits }
    }

    /// Returns every task, shown or not.
    pub(crate) const fn list(&self) -> &Arc<TaskList> {
        &self.list
    }

    /// Returns the row at `position`, counted from 0 at the top.
    pub(crate) fn row(&self, position: usize) -> Option<TaskRow<'_>> {
        match *self.arrangement.rows.get(position)? {
            ArrangedRow::Task(in_list) => {
                let task = self.list.at(in_list)?;
                let level = if self.arrangement.label_column.is_some() { LEVEL_IN_GROUP } else { 0 };
                Some(TaskRow::Task { task, place: self.edits.place(task), level })
            }
            ArrangedRow::Group(index) => self.arrangement.groups.get(index).map(TaskRow::Group),
        }
    }

    /// Returns where the token of `task` stands now.
    pub(crate) fn place_of(&self, task: &Task) -> TaskPlace {
        self.edits.place(task)
    }

    /// Returns the group that commands call `identity`, if there is one.
    pub(crate) fn group(&self, identity: &str) -> Option<&TaskGroup> {
        self.arrangement.groups.iter().find(|group| group.identity == identity)
    }

    /// Returns the column in which the name of a group stands, while there are groups.
    pub(crate) fn label_column(&self) -> Option<TaskColumn> {
        self.arrangement.label_column
    }

    /// Returns the tasks shown from the one after the row at `from` on, or backwards from the one before it unless `is_forward`, each with where its token
    /// stands now. They go on at the other end and end with the row they came from (TASKLIST-042). Without a row to come from they begin with the first or
    /// the last task.
    pub(crate) fn tasks_beside(&self, from: Option<usize>, is_forward: bool) -> impl Iterator<Item = (&Task, TaskPlace)> {
        let count = self.arrangement.rows.len();
        let last = count.saturating_sub(1);
        let start = from.map_or(if is_forward { last } else { 0 }, |position| position.min(last));
        let position = move |step: usize| {
            let unwrapped = if is_forward { start.saturating_add(step) } else { start.saturating_add(count).saturating_sub(step) };
            unwrapped.checked_rem(count).unwrap_or(0)
        };
        (1..=count).map(position).filter_map(|at| match self.row(at)? {
            TaskRow::Task { task, place, .. } => Some((task, place)),
            TaskRow::Group(_) => None,
        })
    }

    /// Returns the positions of the rows that the state of the window gives of these, which are the rows that automation gives (TASKLIST-072): the first
    /// [`StatePart::DEFAULT_COUNT`], or, when the row at `selected_last` stands further down, as many that end with that row. Where a person's window is
    /// scrolled to does not count, since that would tell of the rows that are not given.
    pub(crate) fn rows_in_state(&self, selected_last: Option<usize>) -> Range<usize> {
        let count = self.row_count();
        let end = selected_last.map_or(0, |position| position.saturating_add(1)).clamp(count.min(StatePart::DEFAULT_COUNT), count);
        end.saturating_sub(StatePart::DEFAULT_COUNT)..end
    }
}

impl ListRows for TaskRows {
    type Key = TaskRowKey;

    fn row_count(&self) -> usize {
        self.arrangement.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<TaskRowKey> {
        match *self.arrangement.rows.get(position)? {
            ArrangedRow::Task(in_list) => self.list.at(in_list).map(|task| TaskRowKey::Task(task.id)),
            ArrangedRow::Group(index) => self.arrangement.groups.get(index).map(|group| TaskRowKey::Group(group.key)),
        }
    }

    fn position(&self, key: TaskRowKey) -> Option<usize> {
        self.arrangement.positions.get(&key).copied()
    }
}

/// Returns the column in which the name of a group stands when `shown` are the columns shown: the description, or else the first one that has room for a
/// text.
fn label_column(shown: &[TaskColumn]) -> Option<TaskColumn> {
    let with_text = || shown.iter().copied().find(|column| *column != TaskColumn::Priority);
    if shown.contains(&TaskColumn::Description) { Some(TaskColumn::Description) } else { with_text().or_else(|| shown.first().copied()) }
}

/// Returns whether `text` has `needle` in it, whatever the capitals of `text`. `needle` is in small letters and not empty.
fn contains_ignoring_capitals(text: &str, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    if text.is_ascii() {
        // Most texts are, and for them nothing is copied.
        return needle.is_ascii() && text.as_bytes().windows(needle.len()).any(|part| part.eq_ignore_ascii_case(needle.as_bytes()));
    }
    text.to_lowercase().contains(needle)
}

#[cfg(test)]
#[path = "../tests/unit/task_rows.rs"]
mod tests;
