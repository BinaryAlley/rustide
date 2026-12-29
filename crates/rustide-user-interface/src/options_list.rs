//! The [`OptionsList`] type.

use gpui::SharedString;
use rustide_commands::CommandId;

/// A list on a page of the options window, with the parts that the page asks for (OPTIONS-046). The feature keeps what is in it and which row is selected, and
/// gives it to the window each time the page is shown; the window draws it and runs the commands. Every command that is run for a row gets its id in the
/// argument `row`. What the commands change waits for OK, in an [`crate::OptionsDraft`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionsList {
    /// What its elements are named after. No other list or box of the page has it.
    pub name: &'static str,
    /// What stands above it.
    pub label: &'static str,
    /// The rows, from top to bottom. Either all of them have a second line or none has.
    pub rows: Vec<OptionsListRow>,
    /// The id of the selected row, if one is selected.
    pub selected: Option<String>,
    /// How many rows can be seen at once.
    pub visible_rows: u16,
    /// The command that selects a row: a click on it, or Up, Down, Home and End.
    pub select: CommandId,
    /// The command that switches the check box of a row: a click on it, or Space. Without it the rows have no check boxes.
    pub switch: Option<CommandId>,
    /// The commands that move the selected row up and down: Ctrl+Up and Ctrl+Down. They are run without arguments.
    pub reorder: Option<(CommandId, CommandId)>,
    /// The buttons at the right above the list.
    pub tools: Vec<OptionsListTool>,
}

/// A row of an [`OptionsList`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionsListRow {
    /// Identifies it in its list. Agents read it.
    pub id: String,
    /// Its text.
    pub text: SharedString,
    /// Its second line, if it has one.
    pub detail: Option<SharedString>,
    /// What agents read in place of both lines. It leaves out what only the user may see.
    pub told: SharedString,
    /// Whether its check box is ticked. It counts only when the list has check boxes.
    pub is_checked: bool,
}

/// A button with an icon above an [`OptionsList`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionsListTool {
    /// The name of its icon.
    pub icon: &'static str,
    /// What it is called, which is not used twice on one page. Agents read it.
    pub label: &'static str,
    /// The command it runs, without arguments. While it cannot run, the button is dimmed.
    pub command: CommandId,
}

impl OptionsList {
    /// Returns the number of the selected row.
    pub(crate) fn selected_index(&self) -> Option<usize> {
        let selected = self.selected.as_ref()?;
        self.rows.iter().position(|row| row.id == *selected)
    }

    /// Returns whether the rows have two lines.
    pub(crate) fn has_details(&self) -> bool {
        self.rows.iter().any(|row| row.detail.is_some())
    }

    /// Returns the row that the key called `key` selects: the one above or below the selected one, or the first or the last one. There is none when the key
    /// says nothing to a list, or when the selection is at that end already.
    pub(crate) fn row_for_key(&self, key: &str) -> Option<&OptionsListRow> {
        let selected = self.selected_index();
        let last = self.rows.len().checked_sub(1)?;
        let wanted = match key {
            "up" => selected.map_or(Some(last), |index| index.checked_sub(1)),
            "down" => Some(selected.map_or(0, |index| index.saturating_add(1))),
            "home" => Some(0),
            "end" => Some(last),
            _ => None,
        };
        self.rows.get(wanted.filter(|index| Some(*index) != selected)?)
    }
}

#[cfg(test)]
#[path = "../tests/unit/options_list.rs"]
mod tests;
