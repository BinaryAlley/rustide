//! The commands that the Output window has with its window only, and its context menu (OUTPUT-002, OUTPUT-031). Those that work on the text without a window
//! are registered with the outputs themselves.

use rustide_commands::{AgentAccess, Command, CommandId, MenuItem, PermissionNeed};
use rustide_user_interface::{COPY_OUTPUT, DISCARD_UNSAVED_WORK, GO_TO_MESSAGE, SELECT_ALL_OUTPUT};

/// View > Output (BUILDBASE-003).
const SHOW_OUTPUT: CommandId = CommandId::new("view.output");
/// Goes to the message before the marked one (OUTPUT-054).
pub(crate) const PREVIOUS_MESSAGE: CommandId = CommandId::new("output.previous-message");
/// Goes to the message after the marked one (OUTPUT-054).
pub(crate) const NEXT_MESSAGE: CommandId = CommandId::new("output.next-message");
/// Empties the chosen output (OUTPUT-032).
pub(crate) const CLEAR: CommandId = CommandId::new("output.clear");
/// Wraps long lines, or stops doing so (OUTPUT-033).
pub(crate) const TOGGLE_WORD_WRAP: CommandId = CommandId::new("output.toggle-word-wrap");

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_OUTPUT, "Output").with_shortcut("Ctrl+W, O").with_more_shortcuts(&["Ctrl+Alt+O"]).with_icon("output")
}

/// Returns the commands of the toolbar and the context menu that do nothing yet. Only Clear All loses something that cannot be brought back (OUTPUT-063).
pub(crate) fn placeholder_commands() -> [Command; 4] {
    [
        Command::new(PREVIOUS_MESSAGE, "Go to Previous Message").with_icon("previous-message"),
        Command::new(NEXT_MESSAGE, "Go to Next Message").with_icon("next-message"),
        Command::new(CLEAR, "Clear All")
            .with_icon("clear-output")
            .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)])),
        Command::new(TOGGLE_WORD_WRAP, "Word Wrap").with_icon("word-wrap"),
    ]
    .map(Command::not_implemented)
}

/// Returns the context menu of the text (OUTPUT-031).
pub(crate) fn context_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::Command(COPY_OUTPUT),
        MenuItem::Command(SELECT_ALL_OUTPUT),
        MenuItem::Separator,
        MenuItem::Command(GO_TO_MESSAGE),
        MenuItem::Command(PREVIOUS_MESSAGE),
        MenuItem::Command(NEXT_MESSAGE),
        MenuItem::Separator,
        MenuItem::Command(CLEAR),
        MenuItem::Command(TOGGLE_WORD_WRAP),
    ]
}
