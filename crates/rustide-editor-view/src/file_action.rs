//! What can be done with a whole compared file: the [`FileAction`] type and its buttons in the upper line, such as "Stage All" (COMPARE-020).

use gpui::Context;
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::ToolbarButton;

use crate::{ComparisonDocument, comparison_document::ComparisonPlace};

/// Something that a feature does with the whole file of a comparison, such as staging it.
///
/// # The contract
///
/// The feature registers the command, which takes the absolute path of the file as the argument `path`, and hands the action to the comparisons that it is for
/// with [`ComparisonDocument::offer_file_actions`]. In return the comparison shows a button for it in its upper line, which runs the command with the path of
/// the file at the right. While the feature says that the actions are not available, the buttons are there but disabled; it says so anew whenever that changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileAction {
    /// The command.
    pub command: CommandId,
    /// The text of the button, which goes when there is little room (COMPARE-022).
    pub text: &'static str,
    /// The icon.
    pub icon: &'static str,
    /// What the button says when it is pointed at.
    pub tooltip: &'static str,
}

/// What a feature offers for the whole file of a comparison.
#[derive(Debug, Default)]
pub(crate) struct FileActions {
    /// The actions, in the order in which they are shown.
    pub(crate) offered: Vec<FileAction>,
    /// Whether they can run now.
    pub(crate) can_run: bool,
}

impl ComparisonDocument {
    /// Shows `actions` in the upper line from now on. Unless `are_available`, their buttons are disabled.
    pub fn offer_file_actions(&mut self, actions: Vec<FileAction>, are_available: bool, context: &mut Context<'_, Self>) {
        self.file_actions = FileActions { offered: actions, can_run: are_available };
        context.notify();
    }

    /// Returns what the upper line offers for the whole file. Between the lines of a document it names the lines of a change instead (COMPARE-087).
    pub(crate) fn shown_file_actions(&self) -> &[FileAction] {
        if self.place == ComparisonPlace::Tab { &self.file_actions.offered } else { &[] }
    }
}

impl FileAction {
    /// Returns its button for the file at `path`.
    pub(crate) fn button(self, path: &str) -> ToolbarButton {
        let arguments = CommandArguments::default().with("path", path);
        ToolbarButton::new(self.command, self.icon, self.tooltip).with_arguments(arguments).keeping_focus()
    }
}
