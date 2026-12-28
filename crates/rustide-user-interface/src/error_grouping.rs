//! The [`ErrorGrouping`] type with the setting that holds it, and the groups that it makes (ERRORLIST-021).

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

use rustide_workspace::{ErrorListSnapshot, ListedEntry};
use serde::{Deserialize, Serialize};

use crate::{ErrorColumn, Setting, error_list_arrangement::severity_index};

/// The column that the entries are grouped by, or none.
pub(crate) const ERROR_GROUPING_SETTING: Setting<ErrorGrouping> = Setting {
    name: "error-list.grouping",
    default: ErrorGrouping(None),
    description: "The column that the Error List groups its entries by: severity, code, project, path, file or source, or nothing for no groups.",
};

/// The column that the entries are grouped by, or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Option<String>", into = "Option<String>")]
pub struct ErrorGrouping(Option<ErrorColumn>);

/// A group of entries (ERRORLIST-021).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorGroup {
    /// What tells its row apart from those of all other groups, now and later.
    pub key: u64,
    /// What commands and the state call it: what its entries have in the column, the whole path for a file, and nothing for those that have nothing there.
    pub identity: String,
    /// What its row calls it.
    pub name: String,
    /// How many entries it has.
    pub count: usize,
    /// Whether they are shown.
    pub is_expanded: bool,
}

impl ErrorGrouping {
    /// The columns that the entries can be grouped by, in the order of the menu.
    pub const COLUMNS: [ErrorColumn; 6] =
        [ErrorColumn::Severity, ErrorColumn::Code, ErrorColumn::Project, ErrorColumn::Path, ErrorColumn::File, ErrorColumn::Source];

    /// Returns the column, if there is one.
    pub const fn column(self) -> Option<ErrorColumn> {
        self.0
    }

    /// Returns no grouping when this is the one by the column `id`, and otherwise that one.
    ///
    /// # Errors
    ///
    /// Returns that there is no such column, or that it makes no groups.
    pub(crate) fn toggled(self, id: &str) -> Result<Self, String> {
        let known = ErrorColumn::from_id(id).filter(|column| Self::COLUMNS.contains(column));
        let column = known.ok_or_else(|| format!("The entries cannot be grouped by the column \"{id}\"."))?;
        Ok(Self((self.0 != Some(column)).then_some(column)))
    }
}

impl TryFrom<Option<String>> for ErrorGrouping {
    type Error = String;

    fn try_from(name: Option<String>) -> Result<Self, String> {
        name.map_or(Ok(Self(None)), |id| Self(None).toggled(&id))
    }
}

impl From<ErrorGrouping> for Option<String> {
    fn from(grouping: ErrorGrouping) -> Self {
        grouping.0.map(|column| column.id().to_owned())
    }
}

impl ErrorGroup {
    /// Returns what the row of the group says: its name and the number of its entries.
    pub fn text(&self) -> String {
        format!("{} ({})", self.name, self.count)
    }

    /// Returns the groups by `column` of the entries at the positions `shown` of `snapshot`, in their order, each with the positions of its entries. Those with
    /// a key in `collapsed` are not expanded. The severities go from errors to messages, the others by their names without regard to capitals, and the entries
    /// that have nothing in the column come last.
    pub(crate) fn of(snapshot: &ErrorListSnapshot, shown: &[usize], column: ErrorColumn, collapsed: &HashSet<u64>) -> Vec<(Self, Vec<usize>)> {
        let mut members: HashMap<Cow<'_, str>, Vec<usize>> = HashMap::new();
        for (position, listed) in shown.iter().filter_map(|position| Some((*position, snapshot.entries().get(*position)?))) {
            members.entry(identity_of(listed, column)).or_default().push(position);
        }
        let with_order = |(identity, of_group): (Cow<'_, str>, Vec<usize>)| {
            let first = snapshot.entries().get(*of_group.first()?)?;
            let name = name_of(first, column);
            let rank = if column == ErrorColumn::Severity { severity_index(first.entry.severity) } else { usize::from(identity.is_empty()) };
            let key = key_of(column, &identity);
            let order = (rank, name.to_lowercase(), identity.to_lowercase(), identity.clone().into_owned());
            let group = Self { key, identity: identity.into_owned(), name, count: of_group.len(), is_expanded: !collapsed.contains(&key) };
            Some((order, group, of_group))
        };
        let mut ordered: Vec<_> = members.into_iter().filter_map(with_order).collect();
        ordered.sort_by(|(one, ..), (other, ..)| one.cmp(other));
        ordered.into_iter().map(|(_, group, of_group)| (group, of_group)).collect()
    }
}

/// Returns what tells the group by `column` whose entries have `identity` there apart from every other one.
fn key_of(column: ErrorColumn, identity: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    column.hash(&mut hasher);
    identity.hash(&mut hasher);
    hasher.finish()
}

/// Returns what `listed` has in common with the other entries of its group by `column`. Two files with the same name are two groups.
fn identity_of(listed: &ListedEntry, column: ErrorColumn) -> Cow<'_, str> {
    if column == ErrorColumn::File { ErrorColumn::Path.text(listed) } else { column.text(listed) }
}

/// Returns what the row of the group by `column` with the entry `listed` calls it.
fn name_of(listed: &ListedEntry, column: ErrorColumn) -> String {
    let text = column.text(listed);
    if !text.is_empty() {
        return text.into_owned();
    }
    let missing = if matches!(column, ErrorColumn::Path | ErrorColumn::File) { "file".to_owned() } else { column.label().to_lowercase() };
    format!("No {missing}")
}
