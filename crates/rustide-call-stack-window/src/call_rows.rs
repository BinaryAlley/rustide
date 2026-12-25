//! The [`CallRows`] type: the rows of the window (DEBUGRUN-053, DEBUGRUN-056).

use std::{collections::HashMap, sync::Arc};

use rustide_user_interface::ListRows;

use crate::{call_mark::CallMark, call_stack::CallStack};

/// What a row stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum RowPlace {
    /// The frame at this index.
    Frame(usize),
    /// The frames of external code from the one at this index on.
    External(usize),
    /// The frames that are not listed.
    NotListed,
}

/// What tells a row from every other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct CallRowKey {
    /// The number of the pause.
    pause: u64,
    /// What the row stands for.
    pub(crate) place: RowPlace,
}

impl CallRowKey {
    /// Returns the number of the pause.
    pub(crate) const fn pause(self) -> u64 {
        self.pause
    }

    /// Returns the index of the frame that commands name the row by, its first one; `None` for the row of those that are not listed.
    pub(crate) const fn frame_index(self) -> Option<usize> {
        match self.place {
            RowPlace::Frame(index) | RowPlace::External(index) => Some(index),
            RowPlace::NotListed => None,
        }
    }
}

/// A row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CallRow {
    /// Its key.
    pub(crate) key: CallRowKey,
    /// The mark at its left.
    pub(crate) mark: Option<CallMark>,
    /// The text in the column Name.
    pub(crate) name: String,
    /// The text in the column Language.
    pub(crate) language: &'static str,
    /// Whether it is gray: a frame of external code, or the row of those that are not listed.
    pub(crate) is_faded: bool,
}

/// The rows with their places.
#[derive(Debug, Default)]
struct PlacedRows {
    /// The rows, top down.
    rows: Vec<CallRow>,
    /// Where each row is.
    positions: HashMap<CallRowKey, usize>,
}

/// The rows that are shown at one moment.
#[derive(Debug, Clone, Default)]
pub(crate) struct CallRows(Arc<PlacedRows>);

impl CallRows {
    /// Returns the rows of `stack`, with a row for each frame of external code when `shows_external_code`, and otherwise one for each run of them.
    pub(crate) fn of(stack: &CallStack, shows_external_code: bool) -> Self {
        let Some(pause) = stack.pause else { return Self::default() };
        let mut rows: Vec<CallRow> = Vec::new();
        for (index, call) in stack.calls.iter().enumerate() {
            let is_external = call.source.is_none();
            if !is_external || shows_external_code {
                let key = CallRowKey { pause, place: RowPlace::Frame(index) };
                rows.push(CallRow { key, mark: call.mark(index), name: call.name.clone(), language: call.language, is_faded: is_external });
            } else if !matches!(rows.last().map(|row| row.key.place), Some(RowPlace::External(_))) {
                let key = CallRowKey { pause, place: RowPlace::External(index) };
                rows.push(CallRow { key, mark: None, name: "[External Code]".to_owned(), language: "", is_faded: false });
            }
        }
        if stack.not_listed_count > 0 {
            let name = match stack.not_listed_count {
                1 => "1 more frame is not listed.".to_owned(),
                count => format!("{count} more frames are not listed."),
            };
            rows.push(CallRow { key: CallRowKey { pause, place: RowPlace::NotListed }, mark: None, name, language: "", is_faded: true });
        }
        let positions = rows.iter().enumerate().map(|(position, row)| (row.key, position)).collect();
        Self(Arc::new(PlacedRows { rows, positions }))
    }

    /// Returns the row at `position`.
    pub(crate) fn row(&self, position: usize) -> Option<&CallRow> {
        self.0.rows.get(position)
    }

    /// Returns the key of the row that shows the frame at `index`.
    pub(crate) fn key_of_frame(&self, index: usize) -> Option<CallRowKey> {
        let end = self.0.rows.partition_point(|row| row.key.frame_index().is_some_and(|first| first <= index));
        self.0.rows.get(end.checked_sub(1)?).map(|row| row.key)
    }
}

impl ListRows for CallRows {
    type Key = CallRowKey;

    fn row_count(&self) -> usize {
        self.0.rows.len()
    }

    fn key_at(&self, position: usize) -> Option<CallRowKey> {
        self.0.rows.get(position).map(|row| row.key)
    }

    fn position(&self, key: CallRowKey) -> Option<usize> {
        self.0.positions.get(&key).copied()
    }

    fn can_be_selected(&self, key: CallRowKey) -> bool {
        key.frame_index().is_some()
    }
}

#[cfg(test)]
#[path = "../tests/unit/call_rows.rs"]
mod tests;
