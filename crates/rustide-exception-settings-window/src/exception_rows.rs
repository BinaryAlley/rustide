//! The [`ExceptionRows`] type: the rows of the window (DEBUGRUN-064).

use std::{
    collections::{BTreeSet, HashMap},
    sync::Arc,
};

use rustide_user_interface::{CheckState, ListRows};

use crate::{
    exception_group::ExceptionGroup,
    exception_target::ExceptionTarget,
    listed_group::{ExceptionFlags, ListedGroup},
    type_name::TypeName,
};

/// What tells a row apart from every other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ExceptionRowKey {
    /// The row of the group with this id.
    Group(&'static str),
    /// The row of the types that are not in the list of the group with this id.
    Others(&'static str),
    /// The row of the type with this number in [`TypeNumbers`].
    Type(u32),
}

/// A row, with what it stands for and what the user chose for that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExceptionRow {
    /// What it stands for.
    pub(crate) target: ExceptionTarget,
    /// What its check box says.
    pub(crate) check: CheckState,
    /// Whether the program goes on at all of these when only other code than the user's handles them (DEBUGRUN-067).
    pub(crate) continues: bool,
    /// Whether the rows of the group are shown, when it is the row of one.
    pub(crate) is_expanded: Option<bool>,
}

/// Which rows are shown.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct RowFilter {
    /// The text that the names of the types have, whatever its capitals.
    pub(crate) search: String,
    /// Whether only what is checked is shown.
    pub(crate) shows_only_enabled: bool,
    /// The ids of the groups that are expanded.
    pub(crate) expanded: BTreeSet<&'static str>,
}

/// The number of each type that was ever in the list, by its group and its name. A type that comes back gets the number it had.
#[derive(Debug, Default)]
pub(crate) struct TypeNumbers(HashMap<(&'static str, TypeName), u32>);

/// The rows with their keys and their places.
#[derive(Debug, Default)]
struct PlacedRows {
    /// The rows, top down.
    rows: Vec<(ExceptionRowKey, ExceptionRow)>,
    /// Where each row is.
    positions: HashMap<ExceptionRowKey, usize>,
}

/// The rows that are shown at one moment.
#[derive(Debug, Clone, Default)]
pub(crate) struct ExceptionRows(Arc<PlacedRows>);

impl TypeNumbers {
    /// Returns the number of the type `name` of `group`.
    fn number(&mut self, group: &'static ExceptionGroup, name: &TypeName) -> u32 {
        let next = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
        *self.0.entry((group.id, name.clone())).or_insert(next)
    }
}

impl ExceptionRow {
    /// Returns the row of `target`, which is not a group, with `flags`.
    const fn single(target: ExceptionTarget, flags: ExceptionFlags) -> Self {
        let check = if flags.breaks { CheckState::Checked } else { CheckState::Unchecked };
        Self { target, check, continues: flags.continues, is_expanded: None }
    }

    /// Returns what the row says in its first column.
    pub(crate) fn text(&self) -> &str {
        match &self.target {
            ExceptionTarget::Group(group) => group.name,
            ExceptionTarget::Others(_) => "<All types that are not in this list>",
            ExceptionTarget::Type(_, name) => name.as_str(),
        }
    }
}

impl ExceptionRows {
    /// Returns the rows of `groups` that `filter` shows. `numbers` gives the types their numbers.
    pub(crate) fn of(groups: &[ListedGroup], filter: &RowFilter, numbers: &mut TypeNumbers) -> Self {
        let searched = filter.search.to_lowercase();
        let is_shown = |flags: ExceptionFlags| flags.breaks || !filter.shows_only_enabled;
        let mut rows = Vec::new();
        for listed in groups {
            let group = listed.group;
            let others = (searched.is_empty() && is_shown(listed.others))
                .then(|| (ExceptionRowKey::Others(group.id), ExceptionRow::single(ExceptionTarget::Others(group), listed.others)));
            let has_text = |name: &TypeName| searched.is_empty() || name.as_str().to_lowercase().contains(&searched);
            let mut types = listed.types.iter().filter(|listed_type| is_shown(listed_type.flags) && has_text(&listed_type.name)).peekable();
            if others.is_none() && types.peek().is_none() {
                continue;
            }
            let is_expanded = filter.expanded.contains(group.id);
            let group_row = ExceptionRow {
                target: ExceptionTarget::Group(group),
                check: listed.state_of(|flags| flags.breaks),
                continues: listed.state_of(|flags| flags.continues) == CheckState::Checked,
                is_expanded: Some(is_expanded),
            };
            rows.push((ExceptionRowKey::Group(group.id), group_row));
            if is_expanded {
                rows.extend(others);
                rows.extend(types.map(|listed_type| {
                    let target = ExceptionTarget::Type(group, listed_type.name.clone());
                    (ExceptionRowKey::Type(numbers.number(group, &listed_type.name)), ExceptionRow::single(target, listed_type.flags))
                }));
            }
        }
        let positions = rows.iter().enumerate().map(|(position, (key, _))| (*key, position)).collect();
        Self(Arc::new(PlacedRows { rows, positions }))
    }

    /// Returns the row at `position`.
    pub(crate) fn row(&self, position: usize) -> Option<&ExceptionRow> {
        self.0.rows.get(position).map(|(_, row)| row)
    }

    /// Returns the row `key`, when it is shown.
    pub(crate) fn row_of(&self, key: ExceptionRowKey) -> Option<&ExceptionRow> {
        self.row(self.position(key)?)
    }

    /// Returns the key of the row that stands for `target`, when it is shown.
    pub(crate) fn key_of(&self, target: &ExceptionTarget) -> Option<ExceptionRowKey> {
        self.0.rows.iter().find(|(_, row)| row.target == *target).map(|(key, _)| *key)
    }
}

impl ListRows for ExceptionRows {
    type Key = ExceptionRowKey;

    fn row_count(&self) -> usize {
        self.0.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<ExceptionRowKey> {
        self.0.rows.get(position).map(|(key, _)| *key)
    }

    fn position(&self, key: ExceptionRowKey) -> Option<usize> {
        self.0.positions.get(&key).copied()
    }
}

#[cfg(test)]
#[path = "../tests/unit/exception_rows.rs"]
mod tests;
