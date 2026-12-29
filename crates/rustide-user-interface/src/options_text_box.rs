//! The [`OptionsTextBox`] type.

use rustide_commands::CommandId;

/// A box for one line of text on a page of the options window, with its label at the left and buttons at its right (OPTIONS-041). The feature keeps what
/// stands in it and gives it to the window each time the page is shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptionsTextBox {
    /// What its elements are named after. No other list or box of the page has it.
    pub name: &'static str,
    /// Its label.
    pub label: &'static str,
    /// What stands in it.
    pub text: String,
    /// What agents read of that, or `None` when they only learn that something they may not read stands in it.
    pub told: Option<String>,
    /// Whether the user can change it now.
    pub is_enabled: bool,
    /// The command that takes over what is typed, with each key, in the argument `text`.
    pub command: CommandId,
    /// The buttons after the box: the text on each, which is not used twice on one page, and its command, run without arguments.
    pub buttons: Vec<(&'static str, CommandId)>,
    /// What is wrong with the input, which stands below the box with a warning (OPTIONS-054).
    pub message: Option<String>,
}
