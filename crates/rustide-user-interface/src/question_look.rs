//! The [`QuestionLook`] and [`QuestionCheckBox`] types.

use gpui::{App, Pixels, Size};
use rustide_commands::CommandId;
use rustide_theme::Theme;
use serde_json::{Value, json};

/// How the dialog of a question looks that is not one of the usual ones (QUESTION-072): it has a size of its own, and its list takes all the room that is left.
#[derive(Debug, Clone, Copy)]
pub struct QuestionLook {
    /// How large the whole dialog is in a theme, its title bar included.
    pub size: fn(&Theme) -> Size<Pixels>,
    /// Whether a button copies the list.
    pub can_copy: bool,
    /// The check box beside the buttons.
    pub check_box: Option<QuestionCheckBox>,
}

/// A check box in the dialog of a question, which stands for a setting of the feature. It counts at once, whichever answer follows.
#[derive(Debug, Clone, Copy)]
pub struct QuestionCheckBox {
    /// What stands beside the box.
    pub label: &'static str,
    /// The command that a click runs, which changes the setting to the opposite.
    pub command: CommandId,
    /// Whether the box is checked, as the setting is now.
    pub is_checked: fn(&App) -> bool,
}

impl QuestionCheckBox {
    /// Returns the box as state.
    pub(crate) fn state(&self, app: &App) -> Value {
        json!({ "label": self.label, "command": self.command.as_str(), "isChecked": (self.is_checked)(app) })
    }
}
