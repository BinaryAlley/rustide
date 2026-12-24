//! The [`TaskRows`] type: the rows of the window at one moment, which are the tasks that the scope and the search leave, sorted and in their groups.

use std::{
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    ops::Range,
    sync::Arc,
};

use rustide_user_interface::{ListRows, SortValue, StatePart};
use rustide_workspace::{EditLog, SourcePosition};

use crate::{
    task_column::TaskColumn,
    task_file::{FileKey, TaskFile},
    task_list::{Task, TaskList, TaskPlace},
    task_token::TaskPriority,
    task_view::{GroupColumn, ScopeFiles, TaskView},
};

/// What the group of the tasks without a project is called (TASKLIST-038).
const NO_PROJECT: &str = "No project";

/// What stands between the name of a group and that of the group around it, in what commands and the state call it (TASKLIST-038).
const INSIDE: &str = " > ";

/// What tells a row apart from every other one, now and later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum TaskRowKey {
    /// The task with this id.
    Task(u64),
    /// The group with this key, which its column, its name and the groups around it make.
    Group(u64),
}

/// A group of tasks (TASKLIST-038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TaskGroup {
    /// What tells its row apart from every other one.
    pub(crate) key: u64,
    /// What commands and the state call it: what its tasks have in the column, the whole path for a file, and nothing for the tasks without a project,
    /// behind what they call the group around it, if it is inside one.
    pub(crate) identity: String,
    /// What its row calls it.
    pub(crate) name: String,
    /// How many tasks it has.
    pub(crate) count: usize,
    /// How many groups are around it.
    pub(crate) level: usize,
    /// Whether what is in it is shown.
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
    },
    /// The row that stands for a group.
    Group(&'rows TaskGroup),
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
    /// The groups that have a row, in their order.
    groups: Vec<TaskGroup>,
    /// How many levels of groups stand inside each other.
    group_levels: usize,
}

/// The rows of the groups, while they are made.
#[derive(Debug)]
struct GroupedRows<'work> {
    /// The tasks.
    list: &'work TaskList,
    /// The groups that are collapsed, by their keys.
    collapsed: &'work HashSet<u64>,
    /// The rows so far, top down.
    rows: Vec<ArrangedRow>,
    /// The groups so far, in their order.
    groups: Vec<TaskGroup>,
}

/// The rows of the window at one moment. A clone shares everything.
#[derive(Debug, Clone, Default)]
pub(crate) struct TaskRows {
    /// Every task.
    list: Arc<TaskList>,
    /// Which of them are shown, and how.
    arrangement: Arc<Arrangement>,
    /// The edits of the documents by the keys of their files, for each file only those since its tasks were found. By them the tasks stay on their lines
    /// until the document is looked through again (TASKLIST-021).
    edits: Arc<EditLog>,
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
    /// Returns the key of the outermost group of `column` whose tasks have `identity` there.
    pub(crate) fn key_of(column: GroupColumn, identity: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        column.hash(&mut hasher);
        identity.hash(&mut hasher);
        hasher.finish()
    }

    /// Returns the key of the group of `column` whose tasks have `identity` there, inside the group with the key `around`.
    pub(crate) fn key_inside(around: u64, column: GroupColumn, identity: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        around.hash(&mut hasher);
        Self::key_of(column, identity).hash(&mut hasher);
        hasher.finish()
    }

    /// Returns what the row of the group says: its name and the number of its tasks.
    pub(crate) fn text(&self) -> String {
        format!("{} ({})", self.name, self.count)
    }

    /// Returns the group by `column` inside the group `around`, if there is one, that `task` is one of `count` tasks of, and what the groups beside it are
    /// ordered by: the priorities as High, Normal, Low, the others by their names without regard to capitals, and the tasks without a project last. It is
    /// expanded.
    fn of((task, count): (&Task, usize), column: GroupColumn, around: Option<&Self>) -> (Self, (u64, String, String)) {
        let file = &task.file;
        let (own, name, order) = match column {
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
        let (key, identity, level) = match around {
            Some(outer) => (Self::key_inside(outer.key, column, &own), format!("{}{INSIDE}{own}", outer.identity), outer.level.saturating_add(1)),
            None => (Self::key_of(column, &own), own, 0),
        };
        (Self { key, identity, name, count, level, is_expanded: true }, order)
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
        let columns: Vec<GroupColumn> = view.grouping.levels().collect();
        let mut grouped = GroupedRows { list, collapsed: &view.collapsed, rows: Vec::with_capacity(shown.len()), groups: Vec::new() };
        grouped.add(&shown, &columns, None);
        let GroupedRows { rows, groups, .. } = grouped;
        let key_of = |row: &ArrangedRow| match row {
            ArrangedRow::Task(position) => list.at(*position).map(|task| TaskRowKey::Task(task.id)),
            ArrangedRow::Group(index) => groups.get(*index).map(|group| TaskRowKey::Group(group.key)),
        };
        let positions = rows.iter().enumerate().filter_map(|(position, row)| Some((key_of(row)?, position))).collect();
        Self { rows, positions, groups, group_levels: columns.len() }
    }
}

impl GroupedRows<'_> {
    /// Adds the rows of the tasks at the positions `shown` of the list, in their groups by the first of `columns`, inside which they stand in their groups by
    /// the next one, and so on. Each group has its row before those of what is in it, which are left out while it is collapsed. All of it is inside the group
    /// `around`, if there is one. It goes no deeper than there are columns.
    fn add(&mut self, shown: &[usize], columns: &[GroupColumn], around: Option<&TaskGroup>) {
        let Some((column, inner)) = columns.split_first() else {
            self.rows.extend(shown.iter().copied().map(ArrangedRow::Task));
            return;
        };
        for (group, members) in self.groups_of(shown, *column, around) {
            self.rows.push(ArrangedRow::Group(self.groups.len()));
            self.groups.push(group.clone());
            if group.is_expanded {
                self.add(&members, inner, Some(&group));
            }
        }
    }

    /// Returns the groups by `column` of the tasks at the positions `shown` of the list, in their order, each with the positions of its tasks. They are inside
    /// the group `around`, if there is one.
    fn groups_of(&self, shown: &[usize], column: GroupColumn, around: Option<&TaskGroup>) -> Vec<(TaskGroup, Vec<usize>)> {
        let list = self.list;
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
        let with_order = |of_group: Vec<usize>| {
            let first = list.at(*of_group.first()?)?;
            let (group, order) = TaskGroup::of((first, of_group.len()), column, around);
            Some((TaskGroup { is_expanded: !self.collapsed.contains(&group.key), ..group }, order, of_group))
        };
        let mut ordered: Vec<_> = members.into_iter().filter_map(with_order).collect();
        ordered.sort_by(|(_, one, _), (_, other, _)| one.cmp(other));
        ordered.into_iter().map(|(group, _, of_group)| (group, of_group)).collect()
    }
}

impl TaskRows {
    /// Creates the rows that `arrangement` shows of `list`, with the tasks where `edits` have moved them to. These are kept by the keys of the files
    /// ([`FileKey::as_path`]), and hold none that the text had already in which the tasks of its file were found.
    pub(crate) const fn new(list: Arc<TaskList>, arrangement: Arc<Arrangement>, edits: Arc<EditLog>) -> Self {
        Self { list, arrangement, edits }
    }

    /// Returns the same rows with the tasks where `edits` have moved them to.
    #[must_use]
    pub(crate) fn with_edits(&self, edits: Arc<EditLog>) -> Self {
        Self { list: Arc::clone(&self.list), arrangement: Arc::clone(&self.arrangement), edits }
    }

    /// Returns every task, shown or not.
    pub(crate) const fn list(&self) -> &Arc<TaskList> {
        &self.list
    }

    /// Returns which tasks are shown, in which order and in which groups.
    pub(crate) const fn arrangement(&self) -> &Arc<Arrangement> {
        &self.arrangement
    }

    /// Returns the row at `position`, counted from 0 at the top.
    pub(crate) fn row(&self, position: usize) -> Option<TaskRow<'_>> {
        match *self.arrangement.rows.get(position)? {
            ArrangedRow::Task(in_list) => {
                let task = self.list.at(in_list)?;
                Some(TaskRow::Task { task, place: self.place_of(task) })
            }
            ArrangedRow::Group(index) => self.arrangement.groups.get(index).map(TaskRow::Group),
        }
    }

    /// Returns where the token of `task` stands now.
    pub(crate) fn place_of(&self, task: &Task) -> TaskPlace {
        let found = task.found_place();
        let now = self.edits.map(task.file.key.as_path(), SourcePosition { line: found.line, column: Some(found.column) }, 0);
        TaskPlace { line: now.line, column: now.column.unwrap_or(1) }
    }

    /// Returns the group that commands call `identity`, if it has a row.
    pub(crate) fn group(&self, identity: &str) -> Option<&TaskGroup> {
        self.arrangement.groups.iter().find(|group| group.identity == identity)
    }

    /// Returns how many levels of groups stand inside each other, which is 0 without groups.
    pub(crate) fn group_levels(&self) -> usize {
        self.arrangement.group_levels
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
            TaskRow::Task { task, place } => Some((task, place)),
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
