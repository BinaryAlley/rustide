//! The [`ProcessRows`] type: the rows of the window (PROCESSES-003 to PROCESSES-006).

use std::{collections::HashMap, sync::Arc};

use rustide_user_interface::{ColumnSorting, DebugPhase, DebuggedProgram, ListRows, SortValue};
use rustide_workspace::in_one_line;

use crate::process_column::ProcessColumn;

/// What the state says of the mark of the current program.
pub(crate) const CURRENT_MEANING: &str = "current process";

/// A row: a debugged program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProcessRow {
    /// The number of the program's start, which tells the row from every other.
    pub(crate) start_number: u64,
    /// The number of the process, once the debugger has told it.
    pub(crate) process_id: Option<u32>,
    /// The text in the column Name.
    name: String,
    /// The text in the column ID.
    id: String,
    /// The text in the column Path.
    path: String,
    /// Whether the program runs.
    phase: DebugPhase,
    /// Whether it is the current program.
    pub(crate) is_current: bool,
}

impl ProcessRow {
    /// Returns the row of `program`.
    pub(crate) fn of(program: &DebuggedProgram) -> Self {
        Self {
            start_number: program.start_number,
            process_id: program.process_id,
            name: program.process_file_name(),
            id: program.process_id.map_or_default(|process_id| process_id.to_string()),
            path: in_one_line(&program.path),
            phase: program.phase,
            is_current: program.is_current,
        }
    }

    /// Returns whether the mark of the current program stands at the row (PROCESSES-005).
    pub(crate) fn has_mark(&self) -> bool {
        self.is_current && self.phase == DebugPhase::Paused
    }

    /// Returns the text of the row in `column`; for the column of the marks, what the mark means.
    pub(crate) fn text(&self, column: ProcessColumn) -> &str {
        match column {
            ProcessColumn::Mark if self.has_mark() => CURRENT_MEANING,
            ProcessColumn::Mark => "",
            ProcessColumn::Name => &self.name,
            ProcessColumn::Id => &self.id,
            ProcessColumn::Path => &self.path,
            ProcessColumn::State => match self.phase {
                DebugPhase::Stopped => "",
                DebugPhase::Starting => "Starting",
                DebugPhase::Running => "Running",
                DebugPhase::Paused => "Break",
            },
            ProcessColumn::Debugging => ".NET",
            ProcessColumn::Connection => "Default",
        }
    }

    /// Returns what the row is sorted by in `column`. The marked row comes first upwards.
    fn sort_value(&self, column: ProcessColumn) -> SortValue<'_> {
        match column {
            ProcessColumn::Mark => SortValue::Number(u64::from(!self.has_mark())),
            ProcessColumn::Id => SortValue::Number(self.process_id.map_or(u64::MAX, u64::from)),
            ProcessColumn::Name | ProcessColumn::Path | ProcessColumn::State | ProcessColumn::Debugging | ProcessColumn::Connection => {
                SortValue::Text(self.text(column))
            }
        }
    }
}

/// The rows with their places.
#[derive(Debug, Default)]
struct PlacedRows {
    /// The rows, top down.
    rows: Vec<ProcessRow>,
    /// Where the row of each start is.
    positions: HashMap<u64, usize>,
}

/// The rows that are shown at one moment. A row's key is the number of the program's start.
#[derive(Debug, Clone, Default)]
pub(crate) struct ProcessRows(Arc<PlacedRows>);

impl ProcessRows {
    /// Returns `programs`, which come in the order of their start, as `sorting` says (PROCESSES-006).
    pub(crate) fn of(programs: &[ProcessRow], sorting: Option<ColumnSorting>) -> Self {
        let mut sorted: Vec<&ProcessRow> = programs.iter().collect();
        if let Some((column, direction)) = sorting.and_then(|by| Some((ProcessColumn::from_id(by.column)?, by.direction))) {
            direction.sort_by_key(&mut sorted, |row| row.sort_value(column));
        }
        let rows: Vec<ProcessRow> = sorted.into_iter().cloned().collect();
        let positions = rows.iter().enumerate().map(|(position, row)| (row.start_number, position)).collect();
        Self(Arc::new(PlacedRows { rows, positions }))
    }

    /// Returns the row at `position`.
    pub(crate) fn row(&self, position: usize) -> Option<&ProcessRow> {
        self.0.rows.get(position)
    }

    /// Returns the row with `key`.
    pub(crate) fn row_of(&self, key: u64) -> Option<&ProcessRow> {
        self.position(key).and_then(|position| self.row(position))
    }

    /// Returns the key of the row of the process `process_id`.
    pub(crate) fn key_of_process(&self, process_id: u32) -> Option<u64> {
        self.0.rows.iter().find(|row| row.process_id == Some(process_id)).map(|row| row.start_number)
    }
}

impl ListRows for ProcessRows {
    type Key = u64;

    fn row_count(&self) -> usize {
        self.0.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<u64> {
        self.0.rows.get(position).map(|row| row.start_number)
    }

    fn position(&self, key: u64) -> Option<usize> {
        self.0.positions.get(&key).copied()
    }

    fn can_be_selected(&self, key: u64) -> bool {
        self.row_of(key).is_some_and(|row| row.process_id.is_some())
    }
}

#[cfg(test)]
#[path = "../tests/unit/process_rows.rs"]
mod tests;
