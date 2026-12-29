//! The [`VariableRows`] type: the rows of a window with variables (VARIABLES-004).

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use rustide_debug_adapter::DebuggedVariable;
use rustide_user_interface::ListRows;
use rustide_workspace::characters_in_one_line;

use crate::{
    member_list::PART,
    node_numbers::NodeId,
    pause_variables::PauseVariables,
    variable_row::{ADD_ITEM, RowContent, VariableRow, VariableRowKey},
    watch::Watch,
};

/// The rows with their places.
#[derive(Debug, Default)]
struct PlacedRows {
    /// The rows, top down.
    rows: Vec<VariableRow>,
    /// Where each row is.
    positions: HashMap<VariableRowKey, usize>,
    /// Whether whole numbers are shown in hexadecimal.
    is_hexadecimal: bool,
}

/// The rows that are shown at one moment.
#[derive(Debug, Clone, Default)]
pub(crate) struct VariableRows(Arc<PlacedRows>);

/// What the rows are made of.
#[derive(Debug, Clone, Copy)]
pub(crate) struct RowSource<'source> {
    /// The variables that are shown.
    pub(crate) shown: &'source PauseVariables,
    /// Those that were shown before, whose members stay until the new ones are there.
    pub(crate) previous: &'source PauseVariables,
    /// Those of the newest call of the pause before, with which the shown ones are compared; `None` when nothing counts as changed (VARIABLES-063).
    pub(crate) compared: Option<&'source PauseVariables>,
    /// Whether the program is still in the pause that the shown ones are of.
    pub(crate) is_paused: bool,
    /// The rows that are open, with how many parts of their members are wanted.
    pub(crate) expanded: &'source HashMap<NodeId, u32>,
    /// The expressions that were set in the present call. Their rows count as changed (VARIABLES-091).
    pub(crate) set_expressions: &'source HashSet<String>,
    /// The names of the variables of the frame that are listed; all of them for `None`.
    pub(crate) names: Option<&'source HashSet<String>>,
    /// Whether whole numbers are shown in hexadecimal.
    pub(crate) is_hexadecimal: bool,
}

/// What the rows of a window with watches are made of.
pub(crate) struct WatchRows<'source> {
    /// The watches, top down.
    pub(crate) watches: &'source [Watch],
    /// Tells whether the row of a watch says that it is being evaluated.
    pub(crate) is_evaluating: &'source dyn Fn(&Watch) -> bool,
    /// Whether the program is still in the pause that the current values are of.
    pub(crate) is_paused: bool,
    /// Whether the list cannot be changed, so that there is no empty row (VARIABLES-089).
    pub(crate) is_locked: bool,
    /// The rows that are open, with how many parts of their members are wanted.
    pub(crate) expanded: &'source HashMap<NodeId, u32>,
    /// The expressions that were set in the present call.
    pub(crate) set_expressions: &'source HashSet<String>,
    /// Whether whole numbers are shown in hexadecimal.
    pub(crate) is_hexadecimal: bool,
}

/// The rows while they are put together.
struct RowBuilder<'source> {
    /// What they are made of.
    source: RowSource<'source>,
    /// The rows so far.
    rows: Vec<VariableRow>,
    /// The open values of which members have to be fetched.
    missing: Vec<NodeId>,
}

impl RowBuilder<'_> {
    /// Adds the rows of the members of `owner` in `variables`, or of the variables of the frame, and of what is open below them. With `is_old` they are those
    /// of the pause before.
    fn add_list(&mut self, variables: &PauseVariables, owner: Option<NodeId>, level: usize, is_old: bool) {
        let Some(list) = variables.list(owner) else { return };
        for id in &list.ids {
            let Some(variable) = variables.node(*id) else { continue };
            if owner.is_none() && self.source.names.is_some_and(|names| !names.contains(&variable.name)) {
                continue;
            }
            self.add_variable(variables, (*id, variable), owner.is_some(), (level, is_old));
        }
    }

    /// Adds the row of `shown`, which is the variable or member `id` of `variables`, at the level `level`, and what is open below it.
    fn add_variable(&mut self, variables: &PauseVariables, (id, shown): (NodeId, &Arc<DebuggedVariable>), is_member: bool, (level, is_old): (usize, bool)) {
        let parts = self.source.expanded.get(&id).copied();
        let before = self.source.compared.filter(|_| !is_old).and_then(|compared| compared.node(id));
        let was_set = !is_old && self.source.set_expressions.contains(&shown.evaluate_name);
        self.rows.push(VariableRow {
            key: VariableRowKey::Variable(id),
            level,
            content: RowContent::Variable(Arc::clone(shown)),
            is_member,
            is_changed: before.is_some_and(|known| known.value != shown.value) || was_set,
            is_dimmed: is_old || !self.source.is_paused,
            is_expanded: shown.members.map(|_| parts.is_some()),
            watch: None,
        });
        if let Some(wanted) = parts.filter(|_| shown.members.is_some()) {
            self.add_members(variables, id, wanted, (level.saturating_add(1), is_old));
        }
    }

    /// Adds what stands below the open value `id` of `variables`, of whose members `parts` parts are wanted, at the level `level`.
    fn add_members(&mut self, variables: &PauseVariables, id: NodeId, parts: u32, (level, is_old): (usize, bool)) {
        let list = variables.list(Some(id));
        if self.source.is_paused && !is_old && list.is_none_or(|known| known.needs_more(parts)) {
            self.missing.push(id);
        }
        let has_answer = list.is_some_and(|known| known.is_listed || known.failure.is_some());
        if !has_answer && !is_old {
            let previous = self.source.previous;
            if previous.list(Some(id)).is_some_and(|known| known.is_listed) {
                self.add_list(previous, Some(id), level, true);
            } else if self.source.is_paused {
                self.rows.push(VariableRow::sentence(VariableRowKey::Note(id), level, "Loading...".to_owned()));
            }
            return;
        }
        self.add_list(variables, Some(id), level, is_old);
        let Some(known) = list else { return };
        if let Some(reason) = &known.failure {
            self.rows.push(VariableRow::sentence(VariableRowKey::Note(id), level, reason.clone()));
        } else if known.has_more {
            let total = variables.node(id).and_then(|node| node.named_count).map_or_default(|count| format!(" of {count}"));
            let sentence = format!("{}{total} members are shown. Open this row for the next {PART}.", known.fetched());
            self.rows.push(VariableRow { is_dimmed: is_old || !self.source.is_paused, ..VariableRow::sentence(VariableRowKey::More(id), level, sentence) });
        }
    }
}

impl VariableRows {
    /// Returns the rows of `source`, and the open values among them of which members have to be fetched.
    pub(crate) fn of(source: RowSource<'_>) -> (Self, Vec<NodeId>) {
        let mut builder = RowBuilder { source, rows: Vec::new(), missing: Vec::new() };
        builder.add_list(source.shown, None, 0, false);
        if let Some(cut) = source.shown.list(None).filter(|list| list.has_more) {
            let sentence = format!("There are more variables than the {} that Rustide lists for one call.", cut.fetched());
            builder.rows.push(VariableRow { is_dimmed: !source.is_paused, ..VariableRow::sentence(VariableRowKey::FrameNote, 0, sentence) });
        }
        (Self::placed(builder.rows, source.is_hexadecimal), builder.missing)
    }

    /// Returns the row of the variable or member `id` of `source` with what is open below it, and the open values among them of which members have to be
    /// fetched. The row is called `label`, which is how the text names it (VARIABLES-104).
    pub(crate) fn of_value(source: RowSource<'_>, id: NodeId, label: &str) -> (Self, Vec<NodeId>) {
        let mut builder = RowBuilder { source, rows: Vec::new(), missing: Vec::new() };
        if let Some(variable) = source.shown.node(id) {
            let is_member = source.shown.list(None).is_none_or(|frame| !frame.ids.contains(&id));
            let called_so = Arc::new(DebuggedVariable { name: label.to_owned(), ..(**variable).clone() });
            builder.add_variable(source.shown, (id, &called_so), is_member, (0, false));
        }
        (Self::placed(builder.rows, source.is_hexadecimal), builder.missing)
    }

    /// Returns the rows of the watches in `source` with what is open below them, and the open values among them of which members have to be fetched, each
    /// behind the watch that it belongs to (VARIABLES-086, VARIABLES-128).
    pub(crate) fn of_watches(source: &WatchRows<'_>) -> (Self, Vec<(NodeId, NodeId)>) {
        let (mut rows, mut missing) = (Vec::with_capacity(source.watches.len()), Vec::new());
        for watch in source.watches {
            let is_evaluating = (source.is_evaluating)(watch);
            let of_watch = RowSource {
                shown: &watch.shown,
                previous: watch.previous(),
                compared: watch.compared(),
                is_paused: source.is_paused,
                expanded: source.expanded,
                set_expressions: source.set_expressions,
                names: None,
                is_hexadecimal: source.is_hexadecimal,
            };
            let root = rows.len();
            let mut builder = RowBuilder { source: of_watch, rows, missing: Vec::new() };
            let variable = if is_evaluating { watch.evaluating() } else { Arc::clone(watch.variable()) };
            builder.add_variable(watch.variables(), (watch.id, &variable), false, (0, is_evaluating || !watch.is_current()));
            rows = builder.rows;
            missing.extend(builder.missing.into_iter().map(|id| (watch.id, id)));
            if let Some(row) = rows.get_mut(root) {
                row.watch = Some(watch.mark(source.is_paused, is_evaluating));
            }
        }
        if !source.is_locked {
            rows.push(VariableRow::sentence(VariableRowKey::Empty, 0, ADD_ITEM.to_owned()));
        }
        (Self::placed(rows, source.is_hexadecimal), missing)
    }

    /// Returns the row at the first level that the row `key` is, or is inside of.
    pub(crate) fn root_of(&self, key: VariableRowKey) -> Option<&VariableRow> {
        self.0.rows.get(..=self.position(key)?)?.iter().rev().find(|row| row.level == 0)
    }

    /// Returns whether `other` are these rows, and not only rows that look the same.
    pub(crate) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Returns the same rows, all of them dimmed.
    pub(crate) fn dimmed(&self) -> Self {
        if self.0.rows.iter().all(|row| row.is_dimmed) {
            return self.clone();
        }
        let rows = self.0.rows.iter().map(|row| VariableRow { is_dimmed: true, ..row.clone() });
        Self::placed(rows.collect(), self.0.is_hexadecimal)
    }

    /// Returns whether the last row is the empty one, in which another watch is typed.
    pub(crate) fn has_empty_row(&self) -> bool {
        self.0.rows.last().is_some_and(|row| row.key == VariableRowKey::Empty)
    }

    /// Returns how many rows there are beside the empty one.
    pub(crate) fn filled_count(&self) -> usize {
        self.row_count().saturating_sub(usize::from(self.has_empty_row()))
    }

    /// Returns the same rows without the empty one.
    pub(crate) fn without_empty_row(&self) -> Self {
        if !self.has_empty_row() {
            return self.clone();
        }
        Self::placed(self.0.rows.iter().take(self.filled_count()).cloned().collect(), self.0.is_hexadecimal)
    }

    /// Returns `rows` with their places.
    fn placed(rows: Vec<VariableRow>, is_hexadecimal: bool) -> Self {
        let positions = rows.iter().enumerate().map(|(position, row)| (row.key, position)).collect();
        Self(Arc::new(PlacedRows { rows, positions, is_hexadecimal }))
    }

    /// Returns whether whole numbers are shown in hexadecimal.
    pub(crate) fn is_hexadecimal(&self) -> bool {
        self.0.is_hexadecimal
    }

    /// Returns the row at `position`.
    pub(crate) fn row(&self, position: usize) -> Option<&VariableRow> {
        self.0.rows.get(position)
    }

    /// Returns the row `key`, when it is shown.
    pub(crate) fn row_of(&self, key: VariableRowKey) -> Option<&VariableRow> {
        self.row(self.position(key)?)
    }

    /// Returns the row that the row `key` is inside of.
    pub(crate) fn parent_of(&self, key: VariableRowKey) -> Option<&VariableRow> {
        let position = self.position(key)?;
        let level = self.row(position)?.level;
        self.0.rows.get(..position)?.iter().rev().find(|row| row.level < level)
    }
}

impl ListRows for VariableRows {
    type Key = VariableRowKey;

    fn row_count(&self) -> usize {
        self.0.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<VariableRowKey> {
        self.0.rows.get(position).map(|row| row.key)
    }

    fn position(&self, key: VariableRowKey) -> Option<usize> {
        self.0.positions.get(&key).copied()
    }

    fn can_be_moved(&self, key: VariableRowKey) -> bool {
        self.has_empty_row() && self.row_of(key).is_some_and(|row| row.watch.is_some())
    }

    fn dragged_text(&self, key: VariableRowKey) -> Option<String> {
        self.row_of(key).and_then(VariableRow::expression).map(|expression| characters_in_one_line(expression).collect())
    }

    fn stands_behind_all(&self, position: usize) -> bool {
        self.key_at(position) == Some(VariableRowKey::Empty)
    }
}
