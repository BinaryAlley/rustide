//! The commands of the Immediate window and its context menu (IMMEDIATE-009, IMMEDIATE-020). All of them work without a window.

use std::rc::Rc;

use gpui::{App, ClipboardItem, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, Guarded, MenuItem, ParameterKind, PermissionNeed};
use rustide_editor::CompletionOpening;
use rustide_editor_view::{CompletedInput as _, register_completion_host};
use rustide_language::CompletionTrigger;
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, CommandHandler, DISCARD_UNSAVED_WORK, OutputReading, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, StartingCommandHandler,
    copy_to_clipboard,
};

use crate::immediate_service::{CLEAR_LABEL, ImmediateService, NEXT_LABEL, PASTE_LABEL, PREVIOUS_LABEL, SET_LABEL};

/// Runs a text in the paused program.
const EVALUATE: CommandId = CommandId::new("debug.evaluate-immediate");
/// Gives up the evaluation whose answer is awaited.
pub(crate) const CANCEL_EVALUATION: CommandId = CommandId::new("immediate.cancel-evaluation");
/// Puts a text in the place of the last line.
const SET_LAST_LINE: CommandId = CommandId::new("immediate.set-last-line");
/// Enter.
pub(crate) const RUN_LAST_LINE: CommandId = CommandId::new("immediate.run-last-line");
/// Up.
pub(crate) const PREVIOUS_INPUT: CommandId = CommandId::new("immediate.previous-input");
/// Down.
pub(crate) const NEXT_INPUT: CommandId = CommandId::new("immediate.next-input");
/// Esc.
pub(crate) const CLEAR_LAST_LINE: CommandId = CommandId::new("immediate.clear-last-line");
/// Finishes the word at the caret, or opens the list.
const COMPLETE_WORD: CommandId = CommandId::new("immediate.complete-word");
/// Opens the list of every name.
const LIST_MEMBERS: CommandId = CommandId::new("immediate.list-members");
/// Closes the open completion list: the command of the editor's list.
pub(crate) const CLOSE_LIST: CommandId = CommandId::new("completion.close");
/// Context menu: Cut.
pub(crate) const CUT: CommandId = CommandId::new("immediate.cut");
/// Context menu: Copy.
pub(crate) const COPY: CommandId = CommandId::new("immediate.copy");
/// Context menu: Paste.
pub(crate) const PASTE: CommandId = CommandId::new("immediate.paste");
/// Selects the whole sheet.
pub(crate) const SELECT_ALL: CommandId = CommandId::new("immediate.select-all");
/// Context menu: Clear All.
const CLEAR: CommandId = CommandId::new("immediate.clear");

/// The key context of the window, where the shortcuts for its text work.
pub(crate) const IMMEDIATE_KEY_CONTEXT: &str = "ImmediateWindow";

/// The key contexts of the window while its completion list is open: its own with [`rustide_editor_view::HOSTED_LIST_KEY_CONTEXT`].
pub(crate) const OPEN_LIST_KEY_CONTEXT: &str = "ImmediateWindow HostedCompletionList";

/// What an agent needs for a command that acts on what the sheet holds.
const READS_PROGRAM: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]);

/// Why the last line and the history are no agent's (IMMEDIATE-020).
const LINE_IS_THE_USERS: AgentAccess =
    AgentAccess::UserOnly { reason: "Only the user can work in the last line of the Immediate window. An agent runs a text with debug.evaluate-immediate." };

/// The input of [`EVALUATE`].
const EVALUATED_TEXT: &[CommandParameter] = &[CommandParameter {
    name: "text",
    description: "What to run in the paused program: an expression, or several, one in each line, which run one after the other.",
    kind: ParameterKind::Text,
    is_required: true,
}];

/// The input of [`SET_LAST_LINE`].
const LINE_TEXT: &[CommandParameter] =
    &[CommandParameter { name: "text", description: "The new text of the last line, without a line break.", kind: ParameterKind::Text, is_required: true }];

/// Registers the commands but the one that shows the window. They act on `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_commands(app: &mut App, service: &Entity<ImmediateService>) -> Result<(), CommandError> {
    register_evaluation_commands(app, service)?;
    register_line_commands(app, service)?;
    register_completion_commands(app, service)?;
    register_text_commands(app, service)
}

/// Returns a handler that does `work` on `service`. What it refuses tells something of the sheet, so the reason is kept from an agent that may not read.
fn acting(
    service: &Entity<ImmediateService>,
    work: impl Fn(&mut ImmediateService, &CommandArguments, &mut Context<'_, ImmediateService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| {
        let outcome = acted_on.update(handler_app, |this, context| work(this, arguments, context));
        outcome.map_err(|reason| guarded_reason(reason, handler_app))
    })
}

/// Returns `reason` for whoever runs the command in force. The status bar keeps it from an agent without Read Program Output (IMMEDIATE-023).
fn guarded_reason(reason: String, app: &mut App) -> String {
    CommandDispatcher::reason_for(app, Guarded::new(reason, Some(&READ_PROGRAM_OUTPUT)))
}

/// Registers the commands that run a text and give that up.
fn register_evaluation_commands(app: &mut App, service: &Entity<ImmediateService>) -> Result<(), CommandError> {
    let evaluating = service.clone();
    let evaluate: StartingCommandHandler = Rc::new(move |arguments, handler_app| {
        let text = arguments.get("text").unwrap_or_default();
        let outcome = evaluating.update(handler_app, |this, context| this.evaluate(text, context));
        outcome.map_err(|reason| guarded_reason(reason, handler_app))
    });
    let evaluate_command = Command::new(EVALUATE, "Evaluate in Immediate Window")
        .with_parameters(EVALUATED_TEXT)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]))
        .with_result_note(
            "The operation is the number of the first input. The state debug.immediate has the answer: the lines whose input is this number, and for each further line of the text the next number. It is complete once isEvaluating is false.",
        );
    CommandDispatcher::register_starting(app, evaluate_command, evaluate)?;
    let cancel = acting(service, |this, _, context| {
        this.cancel(context);
        Ok(())
    });
    let cancel_command =
        Command::new(CANCEL_EVALUATION, "Give Up Evaluation").with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
    CommandDispatcher::register(app, cancel_command, Some(cancel))
}

/// Changes the last line in a way that always works.
type LineChange = fn(&mut ImmediateService, &mut Context<'_, ImmediateService>);

/// Registers the commands of the last line, which are for the user only.
fn register_line_commands(app: &mut App, service: &Entity<ImmediateService>) -> Result<(), CommandError> {
    let of_line = |id: CommandId, label: &'static str| Command::new(id, label).with_agent_access(LINE_IS_THE_USERS);
    let set = acting(service, |this, arguments, context| this.set_last_line(arguments.get("text").unwrap_or_default(), context));
    CommandDispatcher::register(app, of_line(SET_LAST_LINE, SET_LABEL).with_parameters(LINE_TEXT), Some(set))?;
    let run = acting(service, |this, _, context| this.run_last_line(context));
    CommandDispatcher::register(app, of_line(RUN_LAST_LINE, "Run Last Line of Immediate Window"), Some(run))?;
    let changes: [(CommandId, &'static str, LineChange); 3] = [
        (PREVIOUS_INPUT, PREVIOUS_LABEL, ImmediateService::show_previous_input),
        (NEXT_INPUT, NEXT_LABEL, ImmediateService::show_next_input),
        (CLEAR_LAST_LINE, CLEAR_LABEL, ImmediateService::clear_last_line),
    ];
    for (id, label, change) in changes {
        let handler = acting(service, move |this, _, context| {
            change(this, context);
            Ok(())
        });
        CommandDispatcher::register(app, of_line(id, label), Some(handler))?;
    }
    Ok(())
}

/// Registers the commands that ask for a completion list in the last line, which are for the user only, and has the commands of the open list work there
/// (IMMEDIATE-036).
fn register_completion_commands(app: &mut App, service: &Entity<ImmediateService>) -> Result<(), CommandError> {
    let commands = [
        (COMPLETE_WORD, "Complete Word in Immediate Window", "Ctrl+Space", CompletionOpening::CompleteWord),
        (LIST_MEMBERS, "List Members in Immediate Window", "Ctrl+J", CompletionOpening::ListMembers),
    ];
    for (id, label, shortcut, opening) in commands {
        let command = Command::new(id, label).with_shortcut(shortcut).with_shortcut_context(IMMEDIATE_KEY_CONTEXT).with_agent_access(LINE_IS_THE_USERS);
        let handler = acting(service, move |this, _, context| this.ask_for_completion(CompletionTrigger::Invoked, opening, context));
        CommandDispatcher::register(app, command, Some(handler))?;
    }
    let hosting = service.clone();
    let host = move |action, arguments: &CommandArguments, host_app: &mut App| {
        let outcome = hosting.update(host_app, |this, context| this.run_completion_action(action, arguments, context))?;
        Some(outcome.map_err(|reason| guarded_reason(reason, host_app)))
    };
    register_completion_host(app, Rc::new(host));
    Ok(())
}

/// Registers the commands of the context menu, and Select All.
fn register_text_commands(app: &mut App, service: &Entity<ImmediateService>) -> Result<(), CommandError> {
    let with_key = |id: CommandId, label: &'static str, shortcut: &'static str| {
        Command::new(id, label).with_shortcut(shortcut).with_shortcut_context(IMMEDIATE_KEY_CONTEXT)
    };
    let cut = acting(service, |this, _, context| {
        let text = this.cut(context).ok_or_else(|| "No text of the last line is selected.".to_owned())?;
        copy_to_clipboard(ClipboardItem::new_string(text), context);
        Ok(())
    });
    CommandDispatcher::register(app, with_key(CUT, "Cut", "Ctrl+X").with_icon("cut").with_agent_access(LINE_IS_THE_USERS), Some(cut))?;
    enable_while(app, CUT, service, |this| this.selection_in_last_line().is_some());
    let copy = acting(service, |this, _, context| {
        let text = this.selected_text().ok_or_else(|| "No text is selected.".to_owned())?;
        copy_to_clipboard(ClipboardItem::new_string(text), context);
        Ok(())
    });
    CommandDispatcher::register(app, with_key(COPY, "Copy", "Ctrl+C").with_icon("copy").with_agent_access(READS_PROGRAM), Some(copy))?;
    enable_while(app, COPY, service, ImmediateService::has_selection);
    let paste = acting(service, |this, _, context| {
        let text = context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        this.paste(&text, context)
    });
    CommandDispatcher::register(app, with_key(PASTE, PASTE_LABEL, "Ctrl+V").with_icon("paste").with_agent_access(LINE_IS_THE_USERS), Some(paste))?;
    let select_all = acting(service, |this, _, context| {
        this.change_reading(OutputReading::select_all, context);
        Ok(())
    });
    CommandDispatcher::register(app, with_key(SELECT_ALL, "Select All", "Ctrl+A").with_agent_access(READS_PROGRAM), Some(select_all))?;
    let clear = acting(service, |this, _, context| {
        this.clear(context);
        Ok(())
    });
    let clear_command = Command::new(CLEAR, "Clear All")
        .with_icon("clear-output")
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DISCARD_UNSAVED_WORK)]));
    CommandDispatcher::register(app, clear_command, Some(clear))
}

/// Enables the command `id` while `is_enabled` holds for `service`. For an agent that may not read the sheet it always counts as enabled, since the difference
/// would tell something of it (IMMEDIATE-023).
fn enable_while(app: &mut App, id: CommandId, service: &Entity<ImmediateService>, is_enabled: fn(&ImmediateService) -> bool) {
    let asked = service.clone();
    let enablement =
        move |enabled_app: &App| AgentPermissions::check_reading(enabled_app, &READ_PROGRAM_OUTPUT).is_err() || is_enabled(asked.read(enabled_app));
    CommandDispatcher::set_enablement(app, id, Rc::new(enablement));
}

/// Returns the context menu of the text (IMMEDIATE-009).
pub(crate) fn context_menu() -> Vec<MenuItem> {
    vec![MenuItem::Command(CUT), MenuItem::Command(COPY), MenuItem::Command(PASTE), MenuItem::Separator, MenuItem::Command(CLEAR)]
}
