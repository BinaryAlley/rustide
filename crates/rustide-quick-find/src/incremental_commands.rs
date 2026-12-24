//! The commands and keys of incremental search, and what else the user does that ends one (QUICKFIND-032, QUICKFIND-037).

use std::rc::Rc;

use gpui::{App, Entity, Keystroke, KeystrokeEvent, Subscription, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandError, CommandId};
use rustide_user_interface::{ACTIVATE_DOCUMENT, CommandDispatcher, CommandHandler, GO_TO_ACTIVE_DOCUMENT, SharedSearch};

use crate::{
    document_search::DocumentSearch,
    file_operation::FocusPlace,
    find_commands::{SET_CHOICE, enable_with_a_text},
    incremental_search::{INCREMENTAL_KEY_CONTEXT, IncrementalEnd},
    quick_find::QuickFind,
    search_step::StepDirection,
    wider_search::{STOP_IN_FILES, stop_outdated_steps},
};

/// Edit > Advanced > Incremental Search: begins a search forwards, or goes on forwards in the one that runs.
const INCREMENTAL_SEARCH: CommandId = CommandId::new("edit.incremental-search");
/// The same backwards.
const REVERSE_INCREMENTAL_SEARCH: CommandId = CommandId::new("edit.reverse-incremental-search");

/// The commands with which the search goes on: its own, the one that the controls of its box run, the one that Quick Find itself runs for what is over, and
/// those that only lead back to the text. When the document that becomes active is another one, that ends the search.
const GOES_ON_WITH: [CommandId; 6] = [INCREMENTAL_SEARCH, REVERSE_INCREMENTAL_SEARCH, SET_CHOICE, STOP_IN_FILES, GO_TO_ACTIVE_DOCUMENT, ACTIVATE_DOCUMENT];

/// Why no agent runs the commands.
const TYPING_IS_THE_USERS: &str = "It makes the user's next letters a search. Find Next takes a text of its own.";

/// Registers the commands, and ends a search before any other command of the user runs.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_incremental_commands(app: &mut App, quick_find: &Entity<QuickFind>) -> Result<(), CommandError> {
    let commands = [
        (Command::new(INCREMENTAL_SEARCH, "Incremental Search").with_shortcut("Ctrl+I"), StepDirection::Next),
        (Command::new(REVERSE_INCREMENTAL_SEARCH, "Reverse Incremental Search").with_shortcut("Ctrl+Shift+I"), StepDirection::Previous),
    ];
    for (command, direction) in commands {
        let (id, searched) = (command.id, quick_find.clone());
        let search: CommandHandler = Rc::new(move |_, handler_app| search_incrementally(&searched, direction, handler_app));
        CommandDispatcher::register(app, command.with_agent_access(AgentAccess::UserOnly { reason: TYPING_IS_THE_USERS }), Some(search))?;
        enable_with_a_text(app, id, quick_find);
    }
    let ended = quick_find.clone();
    let listener = move |id, listener_app: &mut App| {
        if !GOES_ON_WITH.contains(&id) {
            end_running_search(&ended, IncrementalEnd::Other, listener_app);
        }
    };
    CommandDispatcher::listen_to_user_commands(app, Rc::new(listener));
    Ok(())
}

/// Goes on in `direction` with the search that runs in the text in use, or begins one there. While the user types in the box nothing happens.
fn search_incrementally(quick_find: &Entity<QuickFind>, direction: StepDirection, app: &mut App) -> Result<(), String> {
    let search = QuickFind::search_text_in_use(quick_find, app)?;
    let known = search.read(app);
    if known.incremental.is_some() {
        search.update(app, |this, context| this.go_on_incrementally(direction, context));
        return Ok(());
    }
    if matches!(known.focus_place(app), FocusPlace::SearchText | FocusPlace::NewText) {
        return Ok(());
    }
    let in_box = known.box_query().map(|query| query.clone().map(|known_query| known_query.text));
    end_running_search(quick_find, IncrementalEnd::Other, app);
    if let Some(text) = in_box {
        // The box closes, as by its command.
        SharedSearch::keep_text(app, text);
    }
    search.update(app, |this, context| this.begin_incremental(direction, context));
    stop_outdated_steps(quick_find, app);
    Ok(())
}

/// Ends the search that runs, if one does, as `end` says.
pub(crate) fn end_running_search(quick_find: &Entity<QuickFind>, end: IncrementalEnd, app: &mut App) {
    if let Some(search) = quick_find.read(app).incremental_search(app) {
        search.update(app, |this, context| this.end_incremental(end, context));
    }
}

/// Handles the keys of the search that runs in `searched` before they mean anything else, as long as the result is kept. They are no shortcuts: what they do
/// is nothing without such a search, so it is no command either.
pub(crate) fn handle_keys(app: &mut App, searched: WeakEntity<QuickFind>) -> Subscription {
    app.intercept_keystrokes(move |event: &KeystrokeEvent, _, key_app| {
        if event.context_stack.iter().any(|context| context.contains(INCREMENTAL_KEY_CONTEXT))
            && let Some(quick_find) = searched.upgrade()
            && handle_key(&quick_find, &event.keystroke, key_app)
        {
            key_app.stop_propagation();
        }
    })
}

/// Does what `keystroke` means to the search that runs, and returns whether that is all it does. An arrow key then also moves the caret, or with Shift extends
/// the selection, as always.
fn handle_key(quick_find: &Entity<QuickFind>, keystroke: &Keystroke, app: &mut App) -> bool {
    let modifiers = keystroke.modifiers;
    let is_plain = !modifiers.modified();
    let only_moves = !(modifiers.shift || modifiers.alt || modifiers.platform);
    let end = match keystroke.key.as_str() {
        "enter" if is_plain => IncrementalEnd::Accepted,
        "escape" if is_plain => IncrementalEnd::Cancelled,
        "left" | "right" | "up" | "down" if only_moves => IncrementalEnd::CaretMoved,
        "backspace" if is_plain || (modifiers.shift && modifiers.number_of_modifiers() == 1) => {
            if let Some(search) = quick_find.read(app).incremental_search(app) {
                search.update(app, DocumentSearch::take_letter_back);
            }
            return true;
        }
        _ => return false,
    };
    end_running_search(quick_find, end, app);
    end != IncrementalEnd::CaretMoved
}
