//! The [`VariablesView`] type.

use std::collections::HashMap;

use rustide_user_interface::ListSelection;
use rustide_workspace::characters_in_one_line;

use crate::{
    node_numbers::NodeId,
    row_box::RowBox,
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
    /// The open text box.
    pub(crate) text_box: Option<RowBox>,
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

    /// Returns the selected variables as text, a line for each in the order of the list, with what they say in `columns` separated by tabs. A line break, a tab
    /// or another control character inside of what they say is a space there. One column of a single variable is given as it is (VARIABLES-067).
    ///
    /// # Errors
    ///
    /// Returns that none is selected.
    pub(crate) fn selected_text(&self, columns: &[VariableColumn]) -> Result<String, String> {
        let positions = self.selection.positions(&self.rows);
        let is_variable = |row: &&VariableRow| matches!(row.content, RowContent::Variable(_));
        let selected: Vec<&VariableRow> = positions.into_iter().filter_map(|position| self.rows.row(position)).filter(is_variable).collect();
        let is_hexadecimal = self.rows.is_hexadecimal();
        match (selected.as_slice(), columns) {
            ([], _) => Err("No variable is selected.".to_owned()),
            ([row], [column]) => Ok(row.text(*column, is_hexadecimal).into_owned()),
            (_, _) => {
                let cell = |row: &VariableRow, column: &VariableColumn| characters_in_one_line(&row.text(*column, is_hexadecimal)).collect::<String>();
                let line = |row: &&VariableRow| columns.iter().map(|column| cell(row, column)).collect::<Vec<String>>().join("\t");
                Ok(selected.iter().map(line).collect::<Vec<String>>().join("\n"))
            }
        }
    }
}
