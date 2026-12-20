//! The [`ColumnFilters`] type: which values of the columns are not shown (FINDFILES-086, FINDFILES-089).

use std::{
    collections::{HashMap, HashSet},
    mem,
    path::Path,
    sync::Arc,
};

use rustide_commands::CommandArguments;
use rustide_user_interface::FilterValue;

use crate::{
    group_tree::GroupValue,
    places_to_look_in::key_of,
    result_columns::{COLUMNS, EXTENSION, FILE, PATH},
    result_rows::ResultRows,
    searched_file::FoundFile,
};

/// A column that has a filter. All results of a file have the same value there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FilteredColumn {
    /// The file, by its whole path.
    File,
    /// The folder of the file.
    Path,
    /// What the name of the file ends in, whatever its capitals.
    Extension,
}

/// The values that the user unchecked. A value that comes later is shown, because only these are hidden. A clone shares them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ColumnFilters {
    /// Those of [`FilteredColumn::File`].
    files: HiddenValues,
    /// Those of [`FilteredColumn::Path`].
    folders: HiddenValues,
    /// Those of [`FilteredColumn::Extension`].
    extensions: HiddenValues,
}

/// The hidden values of a column. Hiding or showing one costs the same after very many were hidden together, because these are never copied for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct HiddenValues {
    /// Those that were hidden together with all others that there were.
    together: Arc<HashSet<GroupValue>>,
    /// Those of them that were shown again since.
    shown_again: Arc<HashSet<GroupValue>>,
    /// Those that were hidden one by one, and are in neither of the others.
    single: Arc<HashSet<GroupValue>>,
}

impl HiddenValues {
    /// Returns whether no value is hidden.
    fn is_empty(&self) -> bool {
        self.single.is_empty() && self.together.len() == self.shown_again.len()
    }

    /// Returns whether `value` is hidden.
    fn contains(&self, value: &GroupValue) -> bool {
        self.single.contains(value) || (self.together.contains(value) && !self.shown_again.contains(value))
    }

    /// Hides `value`.
    fn hide(&mut self, value: GroupValue) {
        if self.together.contains(&value) {
            Arc::make_mut(&mut self.shown_again).remove(&value);
        } else {
            Arc::make_mut(&mut self.single).insert(value);
        }
    }

    /// Shows `value`.
    fn show(&mut self, value: GroupValue) {
        Arc::make_mut(&mut self.single).remove(&value);
        if self.together.contains(&value) {
            Arc::make_mut(&mut self.shown_again).insert(value);
        }
    }

    /// Hides `values`, which are all that there are, and leaves those hidden that are.
    fn hide_all(&mut self, values: impl Iterator<Item = GroupValue>) {
        let mut all: HashSet<GroupValue> = values.collect();
        all.extend(self.single.iter().chain(self.together.difference(&self.shown_again)).cloned());
        *self = Self { together: Arc::new(all), ..Self::default() };
    }
}

impl FilteredColumn {
    /// All of them, from left to right.
    const ALL: [Self; 3] = [Self::File, Self::Path, Self::Extension];
    /// The ids of these columns, from left to right.
    pub(crate) const IDS: [&'static str; 3] = [FILE, PATH, EXTENSION];

    /// Returns the column that the argument `column` of a command names.
    ///
    /// # Errors
    ///
    /// Returns that the argument is missing, that there is no such column, or that it has no filter.
    pub(crate) fn from_arguments(arguments: &CommandArguments) -> Result<Self, String> {
        let name = arguments.get("column").ok_or_else(|| "The argument column is missing.".to_owned())?;
        let is_known = COLUMNS.iter().any(|(id, _)| *id == name);
        Self::ALL
            .into_iter()
            .find(|column| column.id() == name)
            .ok_or_else(|| if is_known { format!("The column \"{name}\" has no filter.") } else { format!("There is no column called \"{name}\".") })
    }

    /// Returns the id of the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::File => FILE,
            Self::Path => PATH,
            Self::Extension => EXTENSION,
        }
    }

    /// Returns the value of the results of `file`.
    fn value_of(self, file: &FoundFile) -> GroupValue {
        match self {
            Self::File => GroupValue::WholeFile(file.key.clone()),
            Self::Path => GroupValue::WholeFolder(file.key.folder()),
            Self::Extension => GroupValue::Extension(file.extension().to_lowercase()),
        }
    }

    /// Returns the value that a command calls `name`, whether any result has it or not.
    fn value_named(self, name: &str) -> GroupValue {
        match self {
            Self::File => GroupValue::WholeFile(key_of(Path::new(name))),
            Self::Path => GroupValue::WholeFolder(key_of(Path::new(name))),
            Self::Extension => GroupValue::Extension(name.to_lowercase()),
        }
    }

    /// Returns the text of the value of the results of `file`, as the list of the values has it and as commands take it.
    fn text_of(self, file: &FoundFile) -> String {
        match self {
            Self::File => file.path.display().to_string(),
            Self::Path => file.folder(),
            Self::Extension => file.extension(),
        }
    }
}

impl ColumnFilters {
    /// Returns whether any value of any column is hidden.
    pub(crate) fn is_active(&self) -> bool {
        self.filtered_columns().next().is_some()
    }

    /// Returns the columns of which something is hidden, from left to right.
    pub(crate) fn filtered_columns(&self) -> impl Iterator<Item = FilteredColumn> {
        FilteredColumn::ALL.into_iter().filter(|column| self.is_filtered(*column))
    }

    /// Returns whether any value of `column` is hidden.
    pub(crate) fn is_filtered(&self, column: FilteredColumn) -> bool {
        !self.hidden(column).is_empty()
    }

    /// Returns whether the results of `file` are hidden.
    pub(crate) fn hide(&self, file: &FoundFile) -> bool {
        self.filtered_columns().any(|column| self.hidden(column).contains(&column.value_of(file)))
    }

    /// Shows or hides those of the results `rows` whose `column` has the value `name`. Returns whether that changed anything.
    ///
    /// # Errors
    ///
    /// Returns that no result has the value.
    pub(crate) fn set_shown(&mut self, column: FilteredColumn, name: &str, is_shown: bool, rows: &ResultRows) -> Result<bool, String> {
        let value = column.value_named(name);
        let is_there = match &value {
            GroupValue::WholeFile(key) => !rows.find_files(key).is_empty(),
            GroupValue::WholeFolder(key) => rows.has_files_in(key),
            GroupValue::Extension(small_letters) => rows.has_extension(small_letters),
            GroupValue::Folder(_) | GroupValue::File(_) => false,
        };
        if !is_there {
            return Err(format!("No result has the value \"{name}\" in the column \"{}\".", column.id()));
        }
        let hidden = self.hidden_mut(column);
        let is_changed = hidden.contains(&value) == is_shown;
        match (is_changed, is_shown) {
            (false, _) => {}
            (true, true) => hidden.show(value),
            (true, false) => hidden.hide(value),
        }
        Ok(is_changed)
    }

    /// Shows all results again as far as `column` hides them. Returns whether it did.
    pub(crate) fn show_all(&mut self, column: FilteredColumn) -> bool {
        !mem::take(self.hidden_mut(column)).is_empty()
    }

    /// Hides all values that the results `rows` have in `column`. It goes through all files, so call it off the user interface thread for many.
    pub(crate) fn hide_all(&mut self, column: FilteredColumn, rows: &ResultRows) {
        let values = |file| column.value_of(file);
        let hidden = self.hidden_mut(column);
        match column {
            FilteredColumn::Path => hidden.hide_all(rows.first_files_of_folders().map(values)),
            FilteredColumn::File | FilteredColumn::Extension => hidden.hide_all(rows.found_files().map(values)),
        }
    }

    /// Returns the values that the results `rows` have in `column`, shown or not, in the order of the alphabet without regard to capitals, with an empty one
    /// first, each with the number of its results. It goes through all files, so call it off the user interface thread for many.
    pub(crate) fn values(&self, column: FilteredColumn, rows: &ResultRows) -> Vec<FilterValue> {
        let mut values: Vec<FilterValue> = Vec::new();
        let mut known: HashMap<GroupValue, usize> = HashMap::new();
        for file in rows.found_files() {
            let value = column.value_of(file);
            let is_shown = !self.hidden(column).contains(&value);
            let index = *known.entry(value).or_insert_with(|| {
                values.push(FilterValue { text: column.text_of(file).into(), count: 0, is_shown });
                values.len().saturating_sub(1)
            });
            if let Some(listed) = values.get_mut(index) {
                listed.count = listed.count.saturating_add(file.lines.results.len());
            }
        }
        values.sort_by_cached_key(|value| (value.text.to_lowercase(), value.text.clone()));
        values
    }

    /// Returns the hidden values of `column`.
    const fn hidden(&self, column: FilteredColumn) -> &HiddenValues {
        match column {
            FilteredColumn::File => &self.files,
            FilteredColumn::Path => &self.folders,
            FilteredColumn::Extension => &self.extensions,
        }
    }

    /// Returns the hidden values of `column` to change them.
    const fn hidden_mut(&mut self, column: FilteredColumn) -> &mut HiddenValues {
        match column {
            FilteredColumn::File => &mut self.files,
            FilteredColumn::Path => &mut self.folders,
            FilteredColumn::Extension => &mut self.extensions,
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/column_filters.rs"]
mod tests;
