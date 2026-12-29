//! The list of the clipboard history at the caret (MENUBAR-060 to MENUBAR-064): its commands, its popup, and the state `edit.clipboard-history`.

use std::rc::Rc;

use gpui::{
    App, Context, Div, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, Subscription, WeakEntity, Window, div, point, px,
};
use rustide_commands::{
    AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind, PermissionNeed,
};
use rustide_editor::{EditorModel, Selection};
use rustide_text::TextVersion;
use rustide_user_interface::{
    ActiveTheme, AgentPermissions, ClipboardHistory, CommandDispatcher, CopiedEntry, DocumentVisibility, MenuPopup, MenuPopupEvent, MenuSide,
    READ_THE_CLIPBOARD, StateRegistry, TextSurfaceFocus, to_color,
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

/// The title of the list (MENUBAR-060).
const TITLE: &str = "Clipboard";

/// How many characters of a text a row shows (MENUBAR-060).
const LABEL_LENGTH: usize = 44;

/// How many lines of the selected text the box beside the list shows (MENUBAR-060).
const MOST_LINES: usize = 28;

/// How many characters of a line that box shows (MENUBAR-060).
const LINE_LENGTH: usize = 90;

/// What stands behind a text that was cut.
const CUT: &str = " ...";

/// How many characters of a text the state has (MENUBAR-064).
const STATE_LENGTH: usize = 2_000;

/// The list, while it is open in an editor.
#[derive(Debug)]
pub(crate) struct ClipboardList {
    /// The texts that it lists, the newest first.
    entries: Vec<CopiedEntry>,
    /// The number of the text that stands beside the popup as a whole.
    shown_whole: Option<u64>,
    /// The text and the caret that it was opened for. It is over once one of them has changed.
    place: (TextVersion, Selection),
    /// The popup that shows it, once it was drawn, and what follows its closing and what is selected in it.
    popup: Option<(Entity<MenuPopup>, [Subscription; 2])>,
}

impl ClipboardList {
    /// Returns the popup, once there is one.
    pub(crate) fn popup(&self) -> Option<Entity<MenuPopup>> {
        self.popup.as_ref().map(|(popup, _)| popup.clone())
    }

    /// Returns the number of the text that is selected now: the newest at first, and another one after the arrow keys or the pointer have selected it.
    fn selected(&self, app: &App) -> Option<u64> {
        let in_popup = self.popup.as_ref().and_then(|(popup, _)| selected_in(popup, app));
        in_popup.or_else(|| self.entries.first().map(|entry| entry.number))
    }
}

impl EditorView {
    /// Opens the list at the caret. One that is open stays as it is (MENUBAR-060, MENUBAR-061). The clipboard is neither read nor changed.
    ///
    /// # Errors
    ///
    /// Returns why it does not open: the text cannot be changed, it is not open yet or not on the screen, or nothing was copied in Rustide.
    fn show_clipboard_history(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        if self.visibility() != DocumentVisibility::Shown {
            return Err("The document is not on the screen.".to_owned());
        }
        if self.open_clipboard_list().is_some() {
            return Ok(());
        }
        let place = self.model().map(place_in).ok_or_else(|| format!("{} is not open yet.", self.file_path().display()))?;
        let entries = ClipboardHistory::texts(context);
        if entries.is_empty() {
            return Err("Nothing was copied in Rustide yet.".to_owned());
        }
        self.close_menus();
        self.close_completion(context);
        self.close_information(context);
        self.close_parameter_info(context);
        self.reveal_caret();
        self.clipboard_list = Some(ClipboardList { entries, shown_whole: None, place, popup: None });
        context.notify();
        Ok(())
    }

    /// Returns the list while it is open and the text and the caret are those that it was opened for.
    pub(crate) fn open_clipboard_list(&self) -> Option<&ClipboardList> {
        let place = self.model().map(place_in)?;
        self.clipboard_list.as_ref().filter(|list| list.place == place)
    }

    /// Puts the whole text that is selected in `popup` beside it, unless it stands there.
    fn show_whole_text(&mut self, popup: &Entity<MenuPopup>, context: &mut Context<'_, Self>) {
        let selected = selected_in(popup, context);
        let Some(list) = self.clipboard_list.as_mut().filter(|list| list.shown_whole != selected) else { return };
        list.shown_whole = selected;
        let side = list.entries.iter().find(|entry| Some(entry.number) == selected).map(|entry| side_of(&entry.text));
        popup.update(context, |menu, menu_context| menu.set_side(side, menu_context));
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

    /// Pastes the text of the history that `arguments` name, puts it on the clipboard and first in the history, and closes the list (MENUBAR-062).
    ///
    /// # Errors
    ///
    /// Returns why nothing was pasted. The list then stays as it is.
    fn paste_from_clipboard_history(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let number = copied_entry(arguments, context)?.number;
        self.run_action(EditorAction::Edit(EditAction::PasteFromHistory), arguments, context)?;
        ClipboardHistory::choose(context, number);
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
            let rows = rows_of(&list.entries, editor.path_for_commands().as_deref());
            window.focus(&editor.focus_handle, view_context);
            Some((rows, Self::press_beside_text_menu(view_context)))
        });
        let Ok(Some((rows, press_beside))) = prepared else { return };
        let origin = MenuOrigin { below: point(place.left, place.line_bottom), line_top: place.line_top };
        let popup = Self::create_text_menu(view, (rows, press_beside), origin, Some(TITLE), window, app);
        let kept = view.update(app, |editor, view_context| {
            let closing = view_context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
                MenuPopupEvent::Dismissed => {
                    this.clipboard_list = None;
                    popup_context.notify();
                }
            });
            let selecting = view_context.observe(&popup, |this, menu, menu_context| this.show_whole_text(&menu, menu_context));
            editor.show_whole_text(&popup, view_context);
            if let Some(list) = editor.clipboard_list.as_mut() {
                list.popup = Some((popup, [closing, selecting]));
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

/// Returns the number of the text whose row is selected in `popup`.
fn selected_in(popup: &Entity<MenuPopup>, app: &App) -> Option<u64> {
    popup.read(app).selected_arguments()?.get(ENTRY)?.parse().ok()
}

/// Returns the rows for `entries`, each with its digit, which paste into the document at `path`, or into the editor that has the keyboard without one.
fn rows_of(entries: &[CopiedEntry], path: Option<&str>) -> Vec<MenuItem> {
    let row_of = |(digit, entry): (char, &CopiedEntry)| {
        let label = format!("{digit}: {}", label_of(&entry.text));
        let row = MenuCommandRow::new(PASTE_FROM_CLIPBOARD_HISTORY).with_own_label(label).with_access_key(digit);
        let row = row.with_argument(ENTRY, &entry.number.to_string());
        MenuItem::CommandRow(if let Some(path) = path { row.with_argument("path", path) } else { row })
    };
    ('1'..='9').zip(entries).map(row_of).collect()
}

/// Returns what the row of `text` shows: its beginning on one line, without its line breaks (MENUBAR-060).
fn label_of(text: &str) -> String {
    let is_line_break = |character: char| matches!(character, '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let label = beginning_of(text.chars().filter(|character| !is_line_break(*character)), LABEL_LENGTH);
    if label.is_empty() { "(white space)".to_owned() } else { label }
}

/// Returns the first `length` of `characters`, with white space as raised dots, and [`CUT`] behind them when there are more.
fn beginning_of(mut characters: impl Iterator<Item = char>, length: usize) -> String {
    let mut beginning: String = characters.by_ref().take(length).map(|character| if character.is_whitespace() { '\u{b7}' } else { character }).collect();
    if characters.next().is_some() {
        beginning.push_str(CUT);
    }
    beginning
}

/// Returns the lines of `text` that the box beside the list shows (MENUBAR-060).
fn whole_lines_of(text: &str) -> Vec<String> {
    let mut lines = text.lines();
    let mut shown: Vec<String> = lines.by_ref().take(MOST_LINES).map(|line| beginning_of(line.chars(), LINE_LENGTH)).collect();
    if lines.next().is_some() {
        shown.push(CUT.trim_start().to_owned());
    }
    shown
}

/// Returns the box beside the list with the whole of `text`.
fn side_of(text: &str) -> MenuSide {
    let lines = whole_lines_of(text);
    MenuSide::new(move |largest, _, _, app| {
        let theme = ActiveTheme::of(app);
        // An empty line is as high as the others.
        let line_box = |line: &String| div().whitespace_nowrap().child(if line.is_empty() { " ".to_owned() } else { line.clone() });
        let whole: Div = div()
            .debug_selector(|| "clipboard-history-text".to_owned())
            .max_w(largest.width)
            .max_h(largest.height)
            .overflow_hidden()
            .flex()
            .flex_col()
            .p(px(theme.metrics.menu_separator_height.get()))
            .bg(to_color(theme.colors.titled_menu_side_fill))
            .text_color(to_color(theme.colors.text_primary))
            .font_family(theme.fonts.user_interface_family)
            .text_size(px(theme.fonts.user_interface_size.get()))
            .children(lines.iter().map(line_box));
        whole.into_any_element()
    })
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
    let selected = editor.and_then(|view| view.read(app).open_clipboard_list()?.selected(app));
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
    // It has no icon, because the rows of the list show their numbers instead.
    let paste = Command::new(PASTE_FROM_CLIPBOARD_HISTORY, "Paste from Clipboard History").with_parameters(ENTRY_PARAMETERS).with_agent_access(READS_HISTORY);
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
