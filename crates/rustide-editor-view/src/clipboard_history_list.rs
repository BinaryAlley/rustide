//! The list of the clipboard history at the caret (MENUBAR-060 to MENUBAR-064): its commands, its popup, and the state `edit.clipboard-history`.

use std::rc::Rc;

use gpui::{App, Context, Entity, Subscription, WeakEntity, Window, point};
use rustide_commands::{
    AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind, PermissionNeed,
};
use rustide_editor::{EditorModel, Selection};
use rustide_text::TextVersion;
use rustide_user_interface::{
    AgentPermissions, ClipboardHistory, CommandDispatcher, CopiedEntry, DocumentVisibility, MenuPopup, MenuPopupEvent, READ_THE_CLIPBOARD, StateRegistry,
    TextSurfaceFocus, single_line,
};
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_commands::{PATH_PARAMETER, PATH_PARAMETERS},
    completion_popup::CompletedWordPlace,
    editor_commands::{EditAction, EditorAction, target_editor},
    focused_commands::is_document_in_use,
    go_to_line::register_for_editor,
    quick_action_menu::MenuOrigin,
};

/// Edit > Show Clipboard History. It has no key context, because its keys go through the list while that has the keyboard.
const SHOW_CLIPBOARD_HISTORY: CommandId = CommandId::new("edit.show-clipboard-history");

/// Closes the list.
const CLOSE_CLIPBOARD_HISTORY: CommandId = CommandId::new("edit.close-clipboard-history");

/// Pastes a text of the history.
const PASTE_FROM_CLIPBOARD_HISTORY: CommandId = CommandId::new("edit.paste-from-clipboard-history");

/// The state that has the history.
const CLIPBOARD_HISTORY_STATE: &str = "edit.clipboard-history";

/// The argument with the number of a text.
const ENTRY: &str = "entry";

/// The inputs of the command that pastes a text.
const ENTRY_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: ENTRY,
        description: "The number of the text in the clipboard history, as the state edit.clipboard-history lists it.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    PATH_PARAMETER,
];

/// What agents need for all of this, because the history can hold secrets (MENUBAR-064).
const READS_HISTORY: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_THE_CLIPBOARD)]);

/// How many characters of a text a row shows (MENUBAR-060).
const LABEL_LENGTH: usize = 60;

/// How many characters of a text the state has (MENUBAR-064).
const STATE_LENGTH: usize = 2_000;

/// The list, while it is open in an editor.
#[derive(Debug)]
pub(crate) struct ClipboardList {
    /// The texts that it lists, the newest first.
    entries: Vec<CopiedEntry>,
    /// The number of the text that was selected last by the command. While there is a popup, that says which one is selected.
    selected: u64,
    /// The text and the caret that it was opened for. It is over once one of them has changed.
    place: (TextVersion, Selection),
    /// The popup that shows it, once it was drawn, and what follows its closing.
    popup: Option<(Entity<MenuPopup>, Subscription)>,
}

impl ClipboardList {
    /// Returns the popup, once there is one.
    pub(crate) fn popup(&self) -> Option<Entity<MenuPopup>> {
        self.popup.as_ref().map(|(popup, _)| popup.clone())
    }

    /// Returns the number of the text that is selected now, also after the arrow keys or the pointer have selected another one.
    fn selected(&self, app: &App) -> u64 {
        let in_popup = self.popup.as_ref().and_then(|(popup, _)| popup.read(app).selected_arguments()?.get(ENTRY)?.parse().ok());
        in_popup.unwrap_or(self.selected)
    }

    /// Returns the number of the text after the one that is selected, or that of the first one after the last (MENUBAR-061).
    fn next(&self, app: &App) -> u64 {
        let current = self.selected(app);
        let mut behind = self.entries.iter().skip_while(|entry| entry.number != current).skip(1);
        behind.next().or_else(|| self.entries.first()).map_or(current, |entry| entry.number)
    }
}

impl EditorView {
    /// Opens the list at the caret, or selects the next text in it when it is open (MENUBAR-060, MENUBAR-061).
    ///
    /// # Errors
    ///
    /// Returns why it does not open: the text cannot be changed, it is not open yet or not on the screen, or nothing was copied in Rustide.
    fn show_clipboard_history(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        if self.visibility() != DocumentVisibility::Shown {
            return Err("The document is not on the screen.".to_owned());
        }
        if let Some(next) = self.open_clipboard_list().map(|list| list.next(context)) {
            self.select_copied_text(next, context);
            return Ok(());
        }
        let place = self.model().map(place_in).ok_or_else(|| format!("{} is not open yet.", self.file_path().display()))?;
        let entries = ClipboardHistory::texts(context);
        let selected = entries.first().ok_or_else(|| "Nothing was copied in Rustide yet.".to_owned())?.number;
        self.close_menus();
        self.close_completion(context);
        self.close_information(context);
        self.close_parameter_info(context);
        self.reveal_caret();
        self.clipboard_list = Some(ClipboardList { entries, selected, place, popup: None });
        context.notify();
        Ok(())
    }

    /// Returns the list while it is open and the text and the caret are those that it was opened for.
    pub(crate) fn open_clipboard_list(&self) -> Option<&ClipboardList> {
        let place = self.model().map(place_in)?;
        self.clipboard_list.as_ref().filter(|list| list.place == place)
    }

    /// Selects the text with the number `number` in the list.
    fn select_copied_text(&mut self, number: u64, context: &mut Context<'_, Self>) {
        let Some(list) = self.clipboard_list.as_mut() else { return };
        list.selected = number;
        if let Some((popup, _)) = &list.popup {
            popup.update(context, |menu, menu_context| select_row_of(menu, number, menu_context));
        }
        context.notify();
    }

    /// Takes the list away. Returns whether it had the keyboard, which the text then has to get back.
    pub(crate) fn forget_clipboard_list(&mut self) -> bool {
        self.clipboard_list.take().is_some_and(|list| list.popup.is_some())
    }

    /// Closes the list and gives the keyboard back to the text.
    fn close_clipboard_list(&mut self, context: &mut Context<'_, Self>) {
        if self.forget_clipboard_list() {
            self.wanted_focus = Some(TextSurfaceFocus::Text);
        }
        context.notify();
    }

    /// Pastes the text of the history that `arguments` name, and closes the list (MENUBAR-062).
    ///
    /// # Errors
    ///
    /// Returns why nothing was pasted. The list then stays as it is.
    fn paste_from_clipboard_history(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.run_action(EditorAction::Edit(EditAction::PasteFromHistory), arguments, context)?;
        if self.clipboard_list.is_some() {
            self.close_clipboard_list(context);
        }
        Ok(())
    }

    /// Opens or closes the popup of the list as the state says.
    pub(crate) fn sync_clipboard_list(&mut self, window: &Window, context: &mut Context<'_, Self>) {
        if self.clipboard_list.is_none() {
            return;
        }
        let Some(list) = self.open_clipboard_list() else {
            self.close_clipboard_list(context);
            return;
        };
        if list.popup.is_some() {
            return;
        }
        let Some(place) = self.place_of_word(list.place.1.head) else { return };
        let view = context.weak_entity();
        // The rows ask whether their command can run, which reads this editor.
        window.defer(context, move |deferred_window, app| Self::create_clipboard_popup(&view, place, deferred_window, app));
    }

    /// Creates the popup of the list of the editor `view` at `place`, unless the list has closed since.
    fn create_clipboard_popup(view: &WeakEntity<Self>, place: CompletedWordPlace, window: &mut Window, app: &mut App) {
        let prepared = view.update(app, |editor, view_context| {
            let list = editor.clipboard_list.as_ref().filter(|list| list.popup.is_none())?;
            let (rows, selected) = (rows_of(&list.entries, editor.path_for_commands().as_deref()), list.selected);
            window.focus(&editor.focus_handle, view_context);
            Some((rows, selected, Self::press_beside_text_menu(view_context)))
        });
        let Ok(Some((rows, selected, press_beside))) = prepared else { return };
        let origin = MenuOrigin { below: point(place.left, place.line_bottom), line_top: place.line_top };
        let popup = Self::create_text_menu(view, (rows, press_beside), origin, window, app);
        popup.update(app, |menu, menu_context| select_row_of(menu, selected, menu_context));
        let kept = view.update(app, |editor, view_context| {
            let closing = view_context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
                MenuPopupEvent::Dismissed => {
                    this.clipboard_list = None;
                    popup_context.notify();
                }
            });
            if let Some(list) = editor.clipboard_list.as_mut() {
                list.popup = Some((popup, closing));
            }
            view_context.notify();
        });
        if kept.is_err() {
            tracing::debug!("an editor closed before its clipboard history opened");
        }
    }
}

/// Returns what a list that opens now is for: the text of `model` and its caret.
fn place_in(model: &EditorModel) -> (TextVersion, Selection) {
    (model.version(), model.selection())
}

/// Selects the row of the text with the number `number` in `menu`.
fn select_row_of(menu: &mut MenuPopup, number: u64, context: &mut Context<'_, MenuPopup>) {
    let wanted = number.to_string();
    if !menu.select_row(|arguments| arguments.get(ENTRY) == Some(wanted.as_str()), context) {
        tracing::debug!(number, "the list of the clipboard history has no such text");
    }
}

/// Returns the rows for `entries`, which paste into the document at `path`, or into the editor that has the keyboard without one.
fn rows_of(entries: &[CopiedEntry], path: Option<&str>) -> Vec<MenuItem> {
    let row_of = |entry: &CopiedEntry| {
        let row = MenuCommandRow::new(PASTE_FROM_CLIPBOARD_HISTORY).with_own_label(label_of(&entry.text)).with_argument(ENTRY, &entry.number.to_string());
        MenuItem::CommandRow(if let Some(path) = path { row.with_argument("path", path) } else { row })
    };
    entries.iter().map(row_of).collect()
}

/// Returns what the row of `text` shows: its beginning in one line, with each stretch of white space as one space (MENUBAR-060).
fn label_of(text: &str) -> String {
    let mut label = String::new();
    let words = text.split_whitespace().enumerate();
    let characters = words.flat_map(|(index, word)| (index > 0).then_some(' ').into_iter().chain(word.chars()));
    for (count, character) in characters.enumerate() {
        if count == LABEL_LENGTH {
            label.truncate(label.trim_end().len());
            label.push('…');
            break;
        }
        label.push(character);
    }
    if label.is_empty() { "(white space)".to_owned() } else { single_line(&label).to_string() }
}

/// Returns the text of the history that `arguments` name.
///
/// # Errors
///
/// Returns that none is named, or that it is not in the history any more.
pub(crate) fn copied_entry(arguments: &CommandArguments, app: &App) -> Result<CopiedEntry, String> {
    let number = arguments.get(ENTRY).ok_or_else(|| format!("The argument {ENTRY} is missing."))?;
    let number = number.parse().map_err(|_| format!("The argument {ENTRY} must be a number, not {number}."))?;
    ClipboardHistory::text(app, number).ok_or_else(|| "That text is no longer in the clipboard history.".to_owned())
}

/// Returns the history and which of its texts is selected in the open list, unless whoever asks may not read what was copied (MENUBAR-064).
fn history_state(app: &App) -> Value {
    if let Err(withheld) = AgentPermissions::check_reading(app, &READ_THE_CLIPBOARD) {
        return json!({ "withheld": withheld });
    }
    let entry_state = |entry: &CopiedEntry| {
        let mut characters = entry.text.chars();
        let text: String = characters.by_ref().take(STATE_LENGTH).collect();
        json!({ "entry": entry.number, "text": text, "isCut": characters.next().is_some(), "byteCount": entry.text.len() })
    };
    let entries: Vec<Value> = ClipboardHistory::texts(app).iter().map(entry_state).collect();
    let editor = target_editor(None, app).ok();
    let selected = editor.and_then(|view| view.read(app).open_clipboard_list().map(|list| list.selected(app)));
    json!({ "entries": entries, "isOpen": selected.is_some(), "selected": selected })
}

/// Registers the commands of the clipboard history and its state.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_clipboard_history(app: &mut App) -> Result<(), CommandError> {
    let show = Command::new(SHOW_CLIPBOARD_HISTORY, "Show Clipboard History")
        .with_parameters(PATH_PARAMETERS)
        .with_icon("paste")
        .with_shortcut("Ctrl+Shift+V")
        .with_agent_access(READS_HISTORY);
    register_for_editor(app, show, |view, _, context| view.show_clipboard_history(context))?;
    CommandDispatcher::set_enablement(app, SHOW_CLIPBOARD_HISTORY, Rc::new(is_document_in_use));
    let paste = Command::new(PASTE_FROM_CLIPBOARD_HISTORY, "Paste from Clipboard History")
        .with_parameters(ENTRY_PARAMETERS)
        .with_icon("paste")
        .with_agent_access(READS_HISTORY);
    register_for_editor(app, paste, EditorView::paste_from_clipboard_history)?;
    let close = Command::new(CLOSE_CLIPBOARD_HISTORY, "Close Clipboard History").with_parameters(PATH_PARAMETERS).with_agent_access(READS_HISTORY);
    register_for_editor(app, close, |view, _, context| {
        if view.open_clipboard_list().is_none() {
            return Err("The clipboard history is not open.".to_owned());
        }
        view.close_clipboard_list(context);
        Ok(())
    })?;
    AgentPermissions::need_for_reading(app, &READ_THE_CLIPBOARD);
    StateRegistry::register(
        app,
        CLIPBOARD_HISTORY_STATE,
        "The texts that were copied or cut in Rustide, the newest first: each with the number that edit.paste-from-clipboard-history takes as its entry, its beginning, whether more of it was cut off, and how many bytes it has; whether the list of them is open in the active document, and the number of the text that is selected there. What was copied can be private: an agent gets this only while the user allows it, and withheld says so.",
        Rc::new(history_state),
    )
    .map_err(|id| CommandError::DuplicateId { id: CommandId::new(id) })
}

#[cfg(test)]
#[path = "../tests/unit/clipboard_history_list.rs"]
mod tests;
