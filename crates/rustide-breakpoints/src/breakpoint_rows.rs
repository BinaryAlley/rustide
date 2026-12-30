//! The [`BreakpointRows`] type: the rows of the Breakpoints window (BREAKPOINT-040, BREAKPOINT-060, BREAKPOINT-063, BREAKPOINT-064, BREAKPOINT-066).

use std::{
    cmp::Reverse,
    collections::{BTreeSet, HashMap, HashSet},
    path::Path,
    sync::Arc,
};

use rustide_user_interface::{BreakpointId, CheckState, ColumnSorting, ListRows, ListedBreakpoint, SortDirection, SortValue};
use rustide_workspace::{BreakpointExpression, ExpressionKind, HitComparison, HitCondition};

use crate::{breakpoint_column::BreakpointColumn, breakpoint_target::file_name};

/// What tells a row apart from every other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BreakpointRowKey {
    /// The row of a breakpoint.
    Breakpoint(BreakpointId),
    /// The row of the group with this number in [`GroupNumbers`].
    Group(u32),
}

/// What a row stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BreakpointRow {
    /// A breakpoint.
    Breakpoint {
        /// The breakpoint.
        listed: Box<ListedBreakpoint>,
        /// The icon that its dot has in the margin.
        icon: &'static str,
        /// How often the program has paused there, during a session.
        hits: Option<u64>,
    },
    /// A group.
    Group {
        /// Its name.
        name: String,
        /// Whether all of its breakpoints are on, or some, or none.
        check: CheckState,
        /// Whether its breakpoints are shown.
        is_open: bool,
    },
}

/// A breakpoint that can be shown, as its owner knows it.
#[derive(Debug, Clone)]
pub(crate) struct ShownBreakpoint<'service> {
    /// The breakpoint.
    pub(crate) listed: &'service ListedBreakpoint,
    /// The icon that its dot has in the margin.
    pub(crate) icon: &'static str,
    /// How often the program has paused there, during a session.
    pub(crate) hits: Option<u64>,
}

/// Which rows are shown, and in which order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RowView {
    /// The text that is searched for.
    pub(crate) search: String,
    /// What the breakpoints are sorted by, or `None` for the order in which they were set.
    pub(crate) sorting: Option<ColumnSorting>,
    /// The groups that are closed, by number.
    pub(crate) closed: HashSet<u32>,
    /// The columns that are shown, in which the text is searched for.
    pub(crate) columns: Vec<BreakpointColumn>,
}

/// The number of each group that there ever was, by its name. A group that comes back gets the number it had.
#[derive(Debug, Default)]
pub(crate) struct GroupNumbers(HashMap<String, u32>);

/// The rows with their keys and their places.
#[derive(Debug, Default)]
struct PlacedRows {
    /// The rows, top down, each with whether it stands below a group.
    rows: Vec<(BreakpointRowKey, BreakpointRow, bool)>,
    /// Where each row is.
    positions: HashMap<BreakpointRowKey, usize>,
    /// The breakpoints that the search leaves, those in closed groups too, each with whether it is on.
    found: Vec<(BreakpointId, bool)>,
}

/// The rows that are shown at one moment.
#[derive(Debug, Clone, Default)]
pub(crate) struct BreakpointRows(Arc<PlacedRows>);

impl Default for RowView {
    fn default() -> Self {
        let sorting = ColumnSorting { column: BreakpointColumn::Name.id(), direction: SortDirection::Up };
        Self { search: String::new(), sorting: Some(sorting), closed: HashSet::new(), columns: Vec::new() }
    }
}

impl GroupNumbers {
    /// Gives each of the groups `names` a number that has none yet.
    pub(crate) fn number<'name>(&mut self, names: impl Iterator<Item = &'name str>) {
        for name in names {
            if !self.0.contains_key(name) {
                let next = u32::try_from(self.0.len()).unwrap_or(u32::MAX);
                self.0.insert(name.to_owned(), next);
            }
        }
    }

    /// Returns the names of the groups with the numbers `numbers`.
    pub(crate) fn names(&self, numbers: &HashSet<u32>) -> BTreeSet<String> {
        self.0.iter().filter(|(_, number)| numbers.contains(number)).map(|(name, _)| name.clone()).collect()
    }

    /// Returns the number of the group `name`, if it has one.
    pub(crate) fn of(&self, name: &str) -> Option<u32> {
        self.0.get(name).copied()
    }
}

impl BreakpointRow {
    /// Returns what the row says in `column`.
    pub(crate) fn text(&self, column: BreakpointColumn) -> String {
        match self {
            Self::Breakpoint { listed, hits, .. } => text_of(listed, *hits, column),
            Self::Group { name, .. } => {
                if column == BreakpointColumn::Name {
                    name.clone()
                } else {
                    String::new()
                }
            }
        }
    }

    /// Returns what the check box of the row says.
    pub(crate) const fn check(&self) -> CheckState {
        match self {
            Self::Breakpoint { listed, .. } if listed.breakpoint.is_enabled => CheckState::Checked,
            Self::Breakpoint { .. } => CheckState::Unchecked,
            Self::Group { check, .. } => *check,
        }
    }
}

impl BreakpointRows {
    /// Returns the rows of `breakpoints`, which stand by path and place, and of the groups `groups`, as `view` shows them. `numbers` has the numbers of the
    /// groups.
    pub(crate) fn of(breakpoints: Vec<ShownBreakpoint<'_>>, groups: &[&str], view: &RowView, numbers: &GroupNumbers) -> Self {
        let searched = view.search.to_lowercase();
        let has_text = |shown: &ShownBreakpoint<'_>| {
            searched.is_empty() || view.columns.iter().any(|column| text_of(shown.listed, shown.hits, *column).to_lowercase().contains(&searched))
        };
        let mut counts: HashMap<&str, (usize, usize)> = HashMap::new();
        for shown in &breakpoints {
            if let Some(name) = &shown.listed.breakpoint.group {
                let (enabled, total) = counts.entry(name).or_default();
                *total = total.saturating_add(1);
                *enabled = enabled.saturating_add(usize::from(shown.listed.breakpoint.is_enabled));
            }
        }
        let mut found: Vec<ShownBreakpoint<'_>> = breakpoints.into_iter().filter(has_text).collect();
        sort(&mut found, view.sorting);
        let mut rows = PlacedRows { found: found.iter().map(|shown| (shown.listed.id, shown.listed.breakpoint.is_enabled)).collect(), ..PlacedRows::default() };
        let mut members: HashMap<&str, Vec<ShownBreakpoint<'_>>> = HashMap::new();
        let mut single = Vec::new();
        for shown in found {
            match shown.listed.breakpoint.group.as_deref() {
                Some(name) => members.entry(name).or_default().push(shown),
                None => single.push(shown),
            }
        }
        let is_shown = |name: &&str| searched.is_empty() || members.contains_key(*name) || name.to_lowercase().contains(&searched);
        let shown_groups: Vec<&str> = groups.iter().copied().filter(is_shown).collect();
        for entry in top_level(single, &shown_groups, view.sorting) {
            match entry {
                TopEntry::Breakpoint(shown) => rows.push_breakpoint(&shown, false),
                TopEntry::Group(name) => {
                    let Some(number) = numbers.of(name) else { continue };
                    let is_open = !searched.is_empty() || !view.closed.contains(&number);
                    let (enabled, total) = counts.get(name).copied().unwrap_or_default();
                    let row = BreakpointRow::Group { name: name.to_owned(), check: CheckState::of(enabled, total), is_open };
                    rows.rows.push((BreakpointRowKey::Group(number), row, false));
                    for shown in members.remove(name).filter(|_| is_open).into_iter().flatten() {
                        rows.push_breakpoint(&shown, true);
                    }
                }
            }
        }
        rows.positions = rows.rows.iter().enumerate().map(|(position, (key, ..))| (*key, position)).collect();
        Self(Arc::new(rows))
    }

    /// Returns the row at `position`, and whether it stands below a group.
    pub(crate) fn row(&self, position: usize) -> Option<(&BreakpointRow, bool)> {
        self.0.rows.get(position).map(|(_, row, is_member)| (row, *is_member))
    }

    /// Returns the row `key`, when it is shown.
    pub(crate) fn row_of(&self, key: BreakpointRowKey) -> Option<&BreakpointRow> {
        self.row(self.position(key)?).map(|(row, _)| row)
    }

    /// Returns the breakpoints that the search leaves, in order, those in closed groups too, each with whether it is on.
    pub(crate) fn found(&self) -> &[(BreakpointId, bool)] {
        &self.0.found
    }

    /// Returns whether these are the very rows that `other` has, and not only equal ones.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl ListRows for BreakpointRows {
    type Key = BreakpointRowKey;

    fn row_count(&self) -> usize {
        self.0.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<BreakpointRowKey> {
        self.0.rows.get(position).map(|(key, ..)| *key)
    }

    fn position(&self, key: BreakpointRowKey) -> Option<usize> {
        self.0.positions.get(&key).copied()
    }
}

impl PlacedRows {
    /// Adds the row of `shown` at the end, below a group when it `is_member` of one.
    fn push_breakpoint(&mut self, shown: &ShownBreakpoint<'_>, is_member: bool) {
        let row = BreakpointRow::Breakpoint { listed: Box::new(shown.listed.clone()), icon: shown.icon, hits: shown.hits };
        self.rows.push((BreakpointRowKey::Breakpoint(shown.listed.id), row, is_member));
    }
}

/// What stands in no group.
#[derive(Debug)]
enum TopEntry<'service> {
    /// A breakpoint.
    Breakpoint(ShownBreakpoint<'service>),
    /// A group with this name.
    Group(&'service str),
}

/// Returns the breakpoints `single`, which are in order, and `groups`, which stand by name: together by name when `sorting` is by name, and the groups behind
/// the others otherwise (BREAKPOINT-066).
fn top_level<'service>(single: Vec<ShownBreakpoint<'service>>, groups: &[&'service str], sorting: Option<ColumnSorting>) -> Vec<TopEntry<'service>> {
    let mut entries: Vec<TopEntry<'service>> = single.into_iter().map(TopEntry::Breakpoint).collect();
    entries.extend(groups.iter().map(|name| TopEntry::Group(name)));
    if let Some(ColumnSorting { direction, .. }) = sorting.filter(|sorting| sorting.column == BreakpointColumn::Name.id()) {
        // The breakpoints keep their order, since equal names do.
        entries.sort_by_cached_key(|entry| match entry {
            TopEntry::Breakpoint(shown) => DirectedText::of(&file_name(&shown.listed.breakpoint.path), direction),
            TopEntry::Group(name) => DirectedText::of(name, direction),
        });
    }
    entries
}

/// A text that is compared without regard to capitals, in one of the two directions.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
enum DirectedText {
    /// The beginning of the alphabet comes first.
    Up(String),
    /// The end of it does.
    Down(Reverse<String>),
}

impl DirectedText {
    /// Returns `text` in `direction`.
    fn of(text: &str, direction: SortDirection) -> Self {
        match direction {
            SortDirection::Up => Self::Up(text.to_lowercase()),
            SortDirection::Down => Self::Down(Reverse(text.to_lowercase())),
        }
    }
}

/// Sorts `breakpoints`, which stand by path and place, as `sorting` says (BREAKPOINT-063).
fn sort(breakpoints: &mut [ShownBreakpoint<'_>], sorting: Option<ColumnSorting>) {
    let Some(ColumnSorting { column, direction }) = sorting else {
        breakpoints.sort_by_key(|shown| shown.listed.id);
        return;
    };
    // There are few files and many breakpoints: each file gets a number in the order of the names, and those are compared.
    let mut names: Vec<(String, &Path)> = Vec::new();
    for shown in &*breakpoints {
        let path = shown.listed.breakpoint.path.as_path();
        if names.last().is_none_or(|(_, last)| *last != path) {
            names.push((file_name(path).to_lowercase(), path));
        }
    }
    names.sort_unstable();
    let ranks: HashMap<&Path, u64> = (0..).zip(names).map(|(rank, (_, path))| (path, rank)).collect();
    let rank = |shown: &ShownBreakpoint<'_>| ranks.get(shown.listed.breakpoint.path.as_path()).copied().unwrap_or_default();
    breakpoints.sort_by_key(rank);
    if column == BreakpointColumn::Name.id() {
        if direction == SortDirection::Down {
            breakpoints.reverse();
        }
    } else if column == BreakpointColumn::HitCount.id() {
        direction.sort_by_key(breakpoints, |shown| SortValue::Number(shown.hits.unwrap_or_default()));
    } else {
        let texts: HashMap<BreakpointId, String> = breakpoints.iter().map(|shown| (shown.listed.id, sorted_text(shown, column))).collect();
        direction.sort_by_key(breakpoints, |shown| SortValue::Text(texts.get(&shown.listed.id).map_or("", String::as_str)));
    }
}

/// Returns the text of `shown` in the column with the id `column`.
fn sorted_text(shown: &ShownBreakpoint<'_>, column: &str) -> String {
    BreakpointColumn::from_argument(column).map_or_default(|column| text_of(shown.listed, shown.hits, column))
}

/// Returns what the row of `listed`, at which the program has paused `hits` times in a session, says in `column`.
fn text_of(listed: &ListedBreakpoint, hits: Option<u64>, column: BreakpointColumn) -> String {
    let breakpoint = &listed.breakpoint;
    match column {
        BreakpointColumn::Name => format!("{}, line {} character {}", file_name(&breakpoint.path), breakpoint.line(), breakpoint.column()),
        BreakpointColumn::Labels => breakpoint.labels.join(", "),
        BreakpointColumn::Condition => breakpoint.settings.expression.as_ref().map_or_default(expression_text),
        BreakpointColumn::HitCount => {
            let condition = breakpoint.settings.hit_condition.map_or_else(|| "break always".to_owned(), hit_condition_text);
            hits.map_or_else(|| condition.clone(), |count| format!("{condition} (currently {count})"))
        }
        BreakpointColumn::File => breakpoint.path.to_string_lossy().into_owned(),
    }
}

/// Returns when `expression` lets the program pause, in words.
fn expression_text(expression: &BreakpointExpression) -> String {
    let text = expression.text();
    match expression.kind() {
        ExpressionKind::IsTrue => format!("when '{text}' is true"),
        ExpressionKind::HasChanged => format!("when '{text}' has changed"),
    }
}

/// Returns at which hits `condition` lets the program pause, in words.
fn hit_condition_text(condition: HitCondition) -> String {
    let count = condition.count();
    match condition.comparison() {
        HitComparison::Equal => format!("break at hit {count}"),
        HitComparison::MultipleOf => format!("break at every multiple of {count} hits"),
        HitComparison::AtLeast => format!("break from hit {count} on"),
    }
}
