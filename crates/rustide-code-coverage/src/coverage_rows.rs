//! The [`CoverageRows`] type: the rows of the table of classes (COVERAGE-053, COVERAGE-054, COVERAGE-058).

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    mem,
    sync::Arc,
};

use rustide_platform::PathMap;
use rustide_user_interface::{ListRows, RowExpansion, contains_ignoring_capitals};

use crate::{
    class_names::{cut_namespace, full_name, shown_names},
    coverage_columns::sort_value,
    coverage_results::{AssemblyCoverage, ClassCoverage, CoverageNumbers, CoverageResults},
    table_choices::{CoverageGrouping, GroupName, TableChoices},
};

/// What the group with everything is called.
const ALL: &str = "All";

/// What the group of the classes outside of every namespace is called.
const NO_NAMESPACE: &str = "(no namespace)";

/// What is known of the source files now, and what one who asks may not know of them.
#[derive(Debug, Clone, Default)]
pub(crate) struct FileMarks {
    /// The files that are other ones now than were tested.
    pub(crate) changed: PathMap<()>,
    /// The numbers of the files whose text is closed to the one who asks. A class in one of them is left out as if it were not there (COVERAGE-120).
    pub(crate) closed: HashSet<u32>,
}

impl FileMarks {
    /// Returns whether `class` may be told of.
    pub(crate) fn may_tell(&self, class: &ClassCoverage) -> bool {
        self.closed.is_empty() || !class.files.iter().any(|file| self.closed.contains(file))
    }
}

/// A row of the table: a group or a class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CoverageRow {
    /// What tells it apart, also from those of other runs.
    pub(crate) key: u64,
    /// How far in it stands.
    pub(crate) level: usize,
    /// What it is called.
    pub(crate) name: String,
    /// Its numbers. Those of a group are of its classes in the table, also while it is folded.
    pub(crate) numbers: CoverageNumbers,
    /// Whether it is folded, for a group.
    pub(crate) expansion: RowExpansion,
    /// The group, or the one that the class is in.
    pub(crate) group: GroupName,
    /// The class as the results have it, or `None` for a group.
    pub(crate) class: Option<String>,
    /// Whether a file of the class has changed since the run (COVERAGE-041).
    pub(crate) is_file_changed: bool,
}

/// The rows of the table at one moment. Clones share them.
#[derive(Debug, Clone, Default)]
pub(crate) struct CoverageRows(Arc<MadeRows>);

/// The rows and what is known of them.
#[derive(Debug, Default)]
struct MadeRows {
    /// The rows, from the top down.
    rows: Vec<CoverageRow>,
    /// Where each row is.
    positions: HashMap<u64, usize>,
    /// The text that was filtered by, in small letters.
    filter: String,
    /// How many classes are left out for what they cover.
    hidden_count: usize,
}

/// A class with its assembly, on its way into a group.
type ClassPlace<'results> = (&'results AssemblyCoverage, &'results ClassCoverage);

/// A group on its way into the table.
struct Group<'results> {
    /// Its name.
    name: GroupName,
    /// What the table shows for it.
    shown: String,
    /// Its numbers.
    numbers: CoverageNumbers,
    /// Its classes.
    classes: Vec<ClassPlace<'results>>,
}

impl CoverageRows {
    /// Returns the rows for `results` as `choices` say, with what `files` says of the source files. This goes through all classes, so it belongs on a
    /// background thread.
    pub(crate) fn new(results: &CoverageResults, choices: &TableChoices, files: &FileMarks) -> Self {
        let mut made = MadeRows { filter: choices.filter.to_lowercase(), ..MadeRows::default() };
        let mut groups: BTreeMap<&str, Vec<ClassPlace<'_>>> = BTreeMap::new();
        for assembly in results.assemblies() {
            for class in assembly.classes.iter().filter(|class| files.may_tell(class)) {
                if !contains_ignoring_capitals(&full_name(&class.name), &made.filter) {
                    continue;
                }
                if choices.hidden.hide(class.numbers) {
                    made.hidden_count = made.hidden_count.saturating_add(1);
                    continue;
                }
                let group = if choices.grouping == CoverageGrouping::All { "" } else { assembly.name.as_str() };
                groups.entry(group).or_default().push((assembly, class));
            }
        }
        // What nobody may tell of does not change what is folded.
        let told_assemblies = results.assemblies().iter().filter(|assembly| assembly.classes.iter().any(|class| files.may_tell(class)));
        let is_folded_at_first = choices.grouping != CoverageGrouping::All && told_assemblies.take(2).count() > 1;
        let groups = groups.into_iter().map(|(assembly, classes)| {
            let name = GroupName { assembly: assembly.to_owned(), namespace: None };
            let shown = if choices.grouping == CoverageGrouping::All { ALL } else { assembly };
            Group { name, shown: shown.to_owned(), numbers: group_numbers(&classes, results), classes }
        });
        let mut builder = RowBuilder { results, choices, files, rows: Vec::new() };
        for group in builder.sorted(groups.collect()) {
            if builder.add_group(&group, 0, is_folded_at_first) {
                builder.add_members(group);
            }
        }
        made.rows = builder.rows;
        made.positions = made.rows.iter().enumerate().map(|(position, row)| (row.key, position)).collect();
        Self(Arc::new(made))
    }

    /// Returns the row at `position`.
    pub(crate) fn row(&self, position: usize) -> Option<&CoverageRow> {
        self.0.rows.get(position)
    }

    /// Returns the row with the key `key`.
    pub(crate) fn row_of(&self, key: u64) -> Option<&CoverageRow> {
        self.row(*self.0.positions.get(&key)?)
    }

    /// Returns the text that the rows were filtered by, in small letters.
    pub(crate) fn filter(&self) -> &str {
        &self.0.filter
    }

    /// Returns how many classes are left out for what they cover (COVERAGE-058).
    pub(crate) fn hidden_count(&self) -> usize {
        self.0.hidden_count
    }
}

impl ListRows for CoverageRows {
    type Key = u64;

    fn row_count(&self) -> usize {
        self.0.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<u64> {
        self.row(position).map(|row| row.key)
    }

    fn position(&self, key: u64) -> Option<usize> {
        self.0.positions.get(&key).copied()
    }
}

/// Returns the key of the row of the group `name`, or of the class `class` in its assembly. It is made of the names alone, so it is the same in every run.
pub(crate) fn row_key(name: &GroupName, class: Option<&str>) -> u64 {
    let mut hasher = DefaultHasher::new();
    match class {
        Some(class) => (1_u8, &name.assembly, class).hash(&mut hasher),
        None => (0_u8, name).hash(&mut hasher),
    }
    hasher.finish()
}

/// Makes the rows, group by group.
struct RowBuilder<'rows> {
    /// The results.
    results: &'rows CoverageResults,
    /// What is shown.
    choices: &'rows TableChoices,
    /// What is known of the files.
    files: &'rows FileMarks,
    /// The rows so far.
    rows: Vec<CoverageRow>,
}

impl<'rows> RowBuilder<'rows> {
    /// Returns `groups` in the order of the table.
    fn sorted(&self, groups: Vec<Group<'rows>>) -> Vec<Group<'rows>> {
        let mut order: Vec<usize> = (0..groups.len()).collect();
        let column = self.choices.sorting.column;
        self.choices.sorting.direction.sort_by_key(&mut order, |place| {
            let known = groups.get(*place).map_or_else(|| ("", CoverageNumbers::default()), |group| (group.shown.as_str(), group.numbers));
            sort_value(column, known.0, known.1)
        });
        let mut waiting: Vec<Option<Group<'rows>>> = groups.into_iter().map(Some).collect();
        order.into_iter().filter_map(|place| waiting.get_mut(place)?.take()).collect()
    }

    /// Adds the row of `group` at `level`, and returns whether what is in it follows. `is_folded_at_first` says whether it is folded before anybody touches it.
    fn add_group(&mut self, group: &Group<'rows>, level: usize, is_folded_at_first: bool) -> bool {
        let is_folded = self.choices.folding.is_folded(&group.name, is_folded_at_first);
        self.rows.push(CoverageRow {
            key: row_key(&group.name, None),
            level,
            name: group.shown.clone(),
            numbers: group.numbers,
            expansion: if is_folded { RowExpansion::Collapsed } else { RowExpansion::Expanded },
            group: group.name.clone(),
            class: None,
            is_file_changed: false,
        });
        !is_folded
    }

    /// Adds what is in `group`, the group of an assembly or that with everything: its classes, or the groups of their namespaces.
    fn add_members(&mut self, group: Group<'rows>) {
        let CoverageGrouping::Namespace(level) = self.choices.grouping else {
            return self.add_classes(&group.name, &group.classes, 1);
        };
        let mut namespaces: BTreeMap<&str, Vec<ClassPlace<'rows>>> = BTreeMap::new();
        for (assembly, class) in group.classes {
            namespaces.entry(cut_namespace(class.namespace(), level)).or_default().push((assembly, class));
        }
        let groups = namespaces.into_iter().map(|(namespace, classes)| Group {
            name: GroupName { namespace: Some(namespace.to_owned()), ..group.name.clone() },
            shown: if namespace.is_empty() { NO_NAMESPACE.to_owned() } else { namespace.to_owned() },
            numbers: group_numbers(&classes, self.results),
            classes,
        });
        for inner in self.sorted(groups.collect()) {
            if self.add_group(&inner, 1, false) {
                self.add_classes(&inner.name, &inner.classes, 2);
            }
        }
    }

    /// Adds the rows of `classes`, those of the group `name`, at `level`.
    fn add_classes(&mut self, name: &GroupName, classes: &[ClassPlace<'rows>], level: usize) {
        let written: Vec<(&str, &str)> = classes.iter().map(|(_, class)| (class.name.as_str(), class.namespace())).collect();
        let shown = shown_names(&written, self.choices.names, name.namespace.as_deref());
        let mut named: Vec<(String, &ClassPlace<'rows>)> = shown.into_iter().zip(classes).collect();
        let column = self.choices.sorting.column;
        let mut order: Vec<usize> = (0..named.len()).collect();
        self.choices.sorting.direction.sort_by_key(&mut order, |place| {
            let known = named.get(*place).map_or_else(|| ("", CoverageNumbers::default()), |(name_shown, (_, class))| (name_shown.as_str(), class.numbers));
            sort_value(column, known.0, known.1)
        });
        for place in order {
            let Some((class_name, (assembly, class))) = named.get_mut(place) else { continue };
            let group = GroupName { assembly: assembly.name.clone(), namespace: name.namespace.clone() };
            let changed = &self.files.changed;
            let is_file_changed =
                !changed.is_empty() && class.files.iter().any(|file| self.results.file(*file).is_some_and(|known| changed.contains(&known.path)));
            self.rows.push(CoverageRow {
                key: row_key(&group, Some(&class.name)),
                level,
                name: mem::take(class_name),
                numbers: class.numbers,
                expansion: RowExpansion::None,
                group,
                class: Some(class.name.clone()),
                is_file_changed,
            });
        }
    }
}

/// Returns the numbers of `classes` together. The lines of a file count once, however many of the classes are written in it.
fn group_numbers(classes: &[ClassPlace<'_>], results: &CoverageResults) -> CoverageNumbers {
    let mut numbers = CoverageNumbers::default();
    let mut files: HashSet<u32> = HashSet::new();
    for (_, class) in classes {
        numbers.add(class.numbers);
        files.extend(class.files.iter().copied());
    }
    let line_counts = files.into_iter().filter_map(|file| results.file(file)?.line_count);
    numbers.total_lines = line_counts.map(u64::from).fold(0, u64::saturating_add);
    numbers
}

#[cfg(test)]
#[path = "../tests/unit/coverage_rows.rs"]
mod tests;
