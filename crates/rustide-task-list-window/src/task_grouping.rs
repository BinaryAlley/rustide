//! The [`TaskGrouping`] type and the setting that holds it (TASKLIST-038, TASKLIST-070).

use rustide_user_interface::Setting;
use serde::{Deserialize, Serialize};

use crate::task_view::GroupColumn;

/// The columns that the tasks are grouped by, or none (TASKLIST-038, TASKLIST-070).
pub(crate) const GROUPING_SETTING: Setting<TaskGrouping> = Setting {
    name: "task-list.grouping",
    default: TaskGrouping::NONE,
    description: "The columns that the Task List groups its tasks by: any of priority, project, path and file, from the outermost on, joined by -then-, such as project-then-priority, or nothing for no groups.",
};

/// What joins the names of the columns of a grouping.
const JOINT: &str = "-then-";

/// Which groups the tasks stand in: by any of the columns, each inside those of the one before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Option<String>", into = "Option<String>")]
pub(crate) struct TaskGrouping([Option<GroupColumn>; GroupColumn::ALL.len()]);

impl TaskGrouping {
    /// No groups.
    pub(crate) const NONE: Self = Self([None; GroupColumn::ALL.len()]);

    /// Returns the columns, from the outermost to the innermost.
    pub(crate) fn levels(self) -> impl Iterator<Item = GroupColumn> {
        self.0.into_iter().flatten()
    }

    /// Returns whether the tasks are grouped by `column`.
    pub(crate) fn has(self, column: GroupColumn) -> bool {
        self.0.contains(&Some(column))
    }

    /// Returns the grouping without `column` if it has that, and otherwise with it as the innermost one.
    #[must_use]
    pub(crate) fn with_toggled(self, column: GroupColumn) -> Self {
        let added = (!self.has(column)).then_some(column);
        let mut levels = self.levels().filter(|known| *known != column).chain(added);
        Self(Self::NONE.0.map(|_| levels.next()))
    }

    /// Returns what states and the settings call the grouping, or `None` when there are no groups.
    pub(crate) fn name(self) -> Option<String> {
        let names: Vec<&str> = self.levels().map(GroupColumn::name).collect();
        (!names.is_empty()).then(|| names.join(JOINT))
    }
}

impl TryFrom<Option<String>> for TaskGrouping {
    type Error = String;

    fn try_from(name: Option<String>) -> Result<Self, String> {
        let mut grouping = Self::NONE;
        for part in name.iter().flat_map(|joined| joined.split(JOINT)) {
            let column = GroupColumn::from_argument(part)?;
            if grouping.has(column) {
                return Err(format!("The tasks cannot be grouped by the column {part} twice."));
            }
            grouping = grouping.with_toggled(column);
        }
        Ok(grouping)
    }
}

impl From<TaskGrouping> for Option<String> {
    fn from(grouping: TaskGrouping) -> Self {
        grouping.name()
    }
}

#[cfg(test)]
#[path = "../tests/unit/task_grouping.rs"]
mod tests;
