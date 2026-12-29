//! The completion list's commands (specs/editor/completion-list.md): one table, each row a command with its shortcut
//! and the action it runs on the target editor's list.

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_language::CompletionItemKind;
use rustide_user_interface::{CommandDispatcher, CommandHandler};

use crate::{
    completion_hosts::{HOSTED_LIST_KEY_CONTEXT, run_on_host},
    editor_commands::{KEY_CONTEXT, target_editor},
};

/// The key context of the commands that work while the completion list is open: the editor's, with the list's.
pub(crate) const LIST_KEY_CONTEXT: &str = "Editor && CompletionList";

/// The key context an editor holds while its completion list is open.
pub(crate) const OPEN_LIST_KEY_CONTEXT: &str = "Editor CompletionList";

/// What a completion command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionAction {
    /// Opens the list for the word at the caret, or completes the word when one item matches it (COMPLETION-010).
    CompleteWord,
    /// Opens the list of every item, the word's best match selected (COMPLETION-011).
    ListMembers,
    /// Switches the application between completion mode and suggestion mode (COMPLETION-080).
    ToggleMode,
    /// Selects the next item (COMPLETION-060).
    SelectNext,
    /// Selects the previous item.
    SelectPrevious,
    /// Selects the item a page down (COMPLETION-061).
    SelectNextPage,
    /// Selects the item a page up.
    SelectPreviousPage,
    /// Commits the selected item (COMPLETION-066).
    Commit,
    /// Commits a fully selected item, or closes the list and breaks the line (COMPLETION-067).
    CommitOrNewLine,
    /// Closes the list (COMPLETION-069).
    Close,
    /// Selects the shown item the argument `index` names, as clicking it does (COMPLETION-063).
    SelectItem,
    /// Commits the shown item the argument `index` names, as double-clicking it does.
    CommitItem,
    /// Scrolls the list by the argument `rows`, as the wheel does (COMPLETION-064).
    Scroll,
    /// Shows or hides the items of namespaces that are not imported (COMPLETION-162).
    ToggleExpander,
    /// Turns the filter of one kind on or off (COMPLETION-161).
    Filter(CompletionItemKind),
}

/// The input every completion command takes: which document, the active one by default.
pub(crate) const PATH_PARAMETER: CommandParameter = CommandParameter {
    name: "path",
    description: "The path of an open text document, as the state shell.documents lists it; the active document when left out.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// The input of the commands that take only the document, the box about a symbol's too.
pub(crate) const PATH_PARAMETERS: &[CommandParameter] = &[PATH_PARAMETER];

/// The input of the commands that name a shown item.
const INDEX_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "index",
        description: "The 0-based position of the item among those the list shows, as the state completionList lists them.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The input of `completion.scroll`.
const ROWS_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "rows",
        description: "How many rows to scroll: down when positive, up when negative. One notch of the wheel is three rows.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// Every completion command: identifier, label, shortcut text, key context and action.
const COMPLETION_COMMANDS: [(&str, &str, &str, &str, CompletionAction); 30] = [
    ("edit.complete-word", "Complete Word", "Ctrl+Space", KEY_CONTEXT, CompletionAction::CompleteWord),
    ("edit.list-members", "List Members", "Ctrl+J", KEY_CONTEXT, CompletionAction::ListMembers),
    ("edit.toggle-completion-mode", "Toggle Completion Mode", "Ctrl+Alt+Space", KEY_CONTEXT, CompletionAction::ToggleMode),
    ("completion.select-next", "Next Item", "Down Arrow", LIST_KEY_CONTEXT, CompletionAction::SelectNext),
    ("completion.select-previous", "Previous Item", "Up Arrow", LIST_KEY_CONTEXT, CompletionAction::SelectPrevious),
    ("completion.select-next-page", "Next Page of Items", "Page Down", LIST_KEY_CONTEXT, CompletionAction::SelectNextPage),
    ("completion.select-previous-page", "Previous Page of Items", "Page Up", LIST_KEY_CONTEXT, CompletionAction::SelectPreviousPage),
    ("completion.commit", "Commit Item", "Tab", LIST_KEY_CONTEXT, CompletionAction::Commit),
    ("completion.commit-or-new-line", "Commit Item or New Line", "Enter", LIST_KEY_CONTEXT, CompletionAction::CommitOrNewLine),
    ("completion.close", "Close Completion List", "Esc", LIST_KEY_CONTEXT, CompletionAction::Close),
    ("completion.toggle-expander", "Toggle Unimported Items", "Alt+A", LIST_KEY_CONTEXT, CompletionAction::ToggleExpander),
    ("completion.filter-namespaces", "Filter Namespaces", "Alt+N", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Namespace)),
    ("completion.filter-classes", "Filter Classes", "Alt+C", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Class)),
    ("completion.filter-structures", "Filter Structures", "Alt+S", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Structure)),
    ("completion.filter-interfaces", "Filter Interfaces", "Alt+I", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Interface)),
    ("completion.filter-enums", "Filter Enums", "Alt+E", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Enum)),
    ("completion.filter-delegates", "Filter Delegates", "Alt+D", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Delegate)),
    ("completion.filter-constants", "Filter Constants", "Alt+O", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Constant)),
    ("completion.filter-fields", "Filter Fields", "Alt+F", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Field)),
    ("completion.filter-events", "Filter Events", "Alt+V", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Event)),
    ("completion.filter-properties", "Filter Properties", "Alt+P", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Property)),
    ("completion.filter-methods", "Filter Methods", "Alt+M", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Method)),
    (
        "completion.filter-extension-methods",
        "Filter Extension Methods",
        "Alt+X",
        LIST_KEY_CONTEXT,
        CompletionAction::Filter(CompletionItemKind::ExtensionMethod),
    ),
    (
        "completion.filter-locals-and-parameters",
        "Filter Locals and Parameters",
        "Alt+L",
        LIST_KEY_CONTEXT,
        CompletionAction::Filter(CompletionItemKind::LocalOrParameter),
    ),
    ("completion.filter-keywords", "Filter Keywords", "Alt+K", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Keyword)),
    ("completion.filter-snippets", "Filter Snippets", "Alt+T", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::Snippet)),
    ("completion.filter-enum-members", "Filter Enum Members", "Alt+B", LIST_KEY_CONTEXT, CompletionAction::Filter(CompletionItemKind::EnumMember)),
    ("completion.select-item", "Select Item", "", LIST_KEY_CONTEXT, CompletionAction::SelectItem),
    ("completion.commit-item", "Commit Item at Index", "", LIST_KEY_CONTEXT, CompletionAction::CommitItem),
    ("completion.scroll", "Scroll Completion List", "", LIST_KEY_CONTEXT, CompletionAction::Scroll),
];

/// Returns the command that runs each completion action, with its action.
pub(crate) fn completion_commands() -> Vec<(Command, CompletionAction)> {
    COMPLETION_COMMANDS
        .iter()
        .map(|(id, label, shortcut, context, action)| {
            let parameters = match action {
                CompletionAction::SelectItem | CompletionAction::CommitItem => INDEX_PARAMETERS,
                CompletionAction::Scroll => ROWS_PARAMETERS,
                CompletionAction::CompleteWord
                | CompletionAction::ListMembers
                | CompletionAction::ToggleMode
                | CompletionAction::SelectNext
                | CompletionAction::SelectPrevious
                | CompletionAction::SelectNextPage
                | CompletionAction::SelectPreviousPage
                | CompletionAction::Commit
                | CompletionAction::CommitOrNewLine
                | CompletionAction::Close
                | CompletionAction::ToggleExpander
                | CompletionAction::Filter(_) => PATH_PARAMETERS,
            };
            let mut command = Command::new(CommandId::new(id), label).with_parameters(parameters).with_shortcut_context(context);
            if !shortcut.is_empty() {
                command = command.with_shortcut(shortcut);
            }
            if *context == LIST_KEY_CONTEXT {
                command = command.with_further_context(HOSTED_LIST_KEY_CONTEXT);
            }
            (command, *action)
        })
        .collect()
}

/// Returns whether `command` is one that works on an open completion list, for a view that decides which shortcuts it lets through.
pub fn is_command_of_list(command: CommandId) -> bool {
    COMPLETION_COMMANDS.iter().any(|(id, _, _, context, _)| *context == LIST_KEY_CONTEXT && *id == command.as_str())
}

/// Registers every completion command with its handler. Those of an open list go to a view outside the editor that has one open
/// ([`crate::register_completion_host`]). Those that work without an open list are enabled while the text editor shows the active document
/// (MENUBAR-030).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_completion_commands(app: &mut App) -> Result<(), CommandError> {
    for (command, action) in completion_commands() {
        if command.shortcut_context == Some(KEY_CONTEXT) {
            CommandDispatcher::set_enablement(app, command.id, Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok()));
        }
        CommandDispatcher::register(app, command, Some(handler_for(action)))?;
    }
    Ok(())
}

/// Returns the handler that runs `action` on the list that a view outside the editor has open, or else on the target editor.
fn handler_for(action: CompletionAction) -> CommandHandler {
    Rc::new(move |arguments, app| {
        if let Some(outcome) = run_on_host(action, arguments, app) {
            return outcome;
        }
        let editor = target_editor(arguments.get("path"), app)?;
        editor.update(app, |view, context| view.run_completion_action(action, arguments, context))
    })
}

#[cfg(test)]
#[path = "../tests/unit/completion_commands.rs"]
mod tests;
