//! The [`VariablesView`] type.

use std::collections::HashMap;

use rustide_user_interface::{ListRows as _, ListSelection};

use crate::{
    node_numbers::NodeId,
    variable_column::VariableColumn,
    variable_row::{RowContent, VariableRow, VariableRowKey},
    variable_rows::VariableRows,
};

/// What one window shows: its rows, with those that are open and selected. It belongs to the service, so that commands work without a window.
#[derive(Debug, Default)]
pub(crate) struct VariablesView {
    /// The rows that are open, with how many parts of their members are wanted.
    pub(crate) expanded: HashMap<NodeId, u32>,
    /// The rows.
    pub(crate) rows: VariableRows,
    /// What stands in place of rows, if anything.
    pub(crate) message: Option<String>,
    /// The selected rows.
    pub(crate) selection: ListSelection<VariableRows>,
}

impl VariablesView {
    /// Returns the row that a command calls `text`.
    ///
    /// # Errors
    ///
    /// Returns that there is none.
    pub(crate) fn row_called(&self, text: &str) -> Result<&VariableRow, String> {
        VariableRowKey::from_text(text).and_then(|key| self.rows.row_of(key)).ok_or_else(|| format!("There is no row with the id \"{text}\"."))
    }

    /// Returns the selected variables as text, a line for each in the order of the list, with what they say in `columns` separated by tabs (VARIABLES-067).
    ///
    /// # Errors
    ///
    /// Returns that none is selected.
    pub(crate) fn selected_text(&self, columns: &[VariableColumn]) -> Result<String, String> {
        let mut positions: Vec<usize> = self.selection.keys().filter_map(|key| self.rows.position(key)).collect();
        positions.sort_unstable();
        let line = |row: &VariableRow| columns.iter().map(|column| row.text(*column, self.rows.is_hexadecimal())).collect::<Vec<_>>().join("\t");
        let selected = positions.into_iter().filter_map(|position| self.rows.row(position)).filter(|row| matches!(row.content, RowContent::Variable(_)));
        let lines: Vec<String> = selected.map(line).collect();
        if lines.is_empty() { Err("No variable is selected.".to_owned()) } else { Ok(lines.join("\n")) }
    }
}
