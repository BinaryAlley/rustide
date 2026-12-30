//! [`TextField`]: a box the user types text into, with one line, such as the editor's zoom box, or with several (specs/shell/text-field.md).

use std::{fmt, mem, ops::Range, rc::Rc};

use gpui::{
    App, Bounds, ClipboardItem, Context, ElementInputHandler, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Hsla, InteractiveElement as _,
    IntoElement, KeyDownEvent, Keystroke, ParentElement as _, Pixels, Point, Render, SharedString, Size, Styled as _, UTF16Selection, Window, canvas, div,
    point, size,
};
use rustide_commands::{CommandOrigin, Guarded, ReadingNeeds};
use rustide_editor::{Movement, character_length_after, character_length_before, word_deletion_length_after, word_deletion_length_before};
use rustide_text::LineEnding;

use crate::{
    AgentPermissions, CaretBlink, CommandDispatcher, HistoryStep, TakenStep, TextHistory, UndoDirection, agent_refusal,
    clipboard_history::copy_to_clipboard,
    text_field_area::FieldScrolling,
    text_field_caret::{CaretPlace, DrawnText},
    text_field_in_use::TextFieldInUse,
    text_rows::TextRows,
    text_wrapping::TextWrapping,
    to_count, to_float,
    utf16_offsets::{offset_of_utf16, utf16_length},
    withheld_texts::WithheldTexts,
};

/// The key context of a text field: the keys it handles itself reach no shortcut of the views around it.
const KEY_CONTEXT: &str = "TextField";

/// What a step made by typing is called (UNDOREDO-030).
const TYPING: &str = "Typing";

/// What the step of Ctrl+Backspace and Ctrl+Delete is called.
const DELETE_WORD: &str = "Delete Word";

/// What the step of Enter is called in a field with several lines.
const NEW_LINE: &str = "New Line";

/// What a text field tells its owner. The form for debugging leaves the text out, because the field can hold one that is kept from AI agents (DEBUGRUN-082).
#[derive(Clone, PartialEq, Eq)]
pub enum TextFieldEvent {
    /// The user changed the text. A text the owner sets itself is not reported.
    Changed,
    /// Enter was pressed: the owner applies the text.
    Submitted(String),
    /// Esc was pressed: the owner puts its value back.
    Cancelled,
}

/// How a text field draws its caret and selection. The text takes the font and color of the element around the
/// field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextFieldStyle {
    /// The caret's color.
    pub caret: Hsla,
    /// The caret's width.
    pub caret_width: Pixels,
    /// The selection's fill.
    pub selection: Hsla,
}

/// How many lines a text field takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FieldLines {
    /// One, in which line breaks are spaces (TEXTFIELD-010).
    One,
    /// As many as the user types, wrapped at the width of the field (TEXTFIELD-020).
    Several,
}

/// Where the focus goes when Enter or Esc is pressed in a field with one line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusAfterKey {
    /// Back to what held it before the field was clicked.
    GiveBack,
    /// The field keeps it, so that its owner decides where it goes.
    Keep,
}

/// How the text of a field was changed last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LastChange {
    /// With Backspace or Delete.
    Deleting,
    /// In another way, or not at all.
    Other,
}

/// Whose commands act on a field while it is the text field in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CommandReach {
    /// Those of everybody who may run them.
    Everybody,
    /// Those of the user only, as in a window that agents must not reach into.
    UserOnly,
    /// Those of everybody, but one that changes the text is refused to an agent, for this reason.
    ChangedByUserOnly(&'static str),
}

/// Takes a text that was typed, before it is in the field.
type TypedTextTaker = Rc<dyn Fn(&str, &mut App)>;

/// A box the user types text into. Typing goes through the platform's text input, so input methods work; the field handles the keys that move the caret,
/// Backspace, Delete, Ctrl+A, the clipboard keys and the keys of Undo and Redo itself, as the document editor does, and reports changes to the text to its
/// owner as [`TextFieldEvent`]s. The caret blinks while the field has the focus, and the text scrolls to keep it in view.
///
/// A field created with [`Self::new`] has one line. It reports Enter and Esc, and leaves Up and Down to the views around it. Clicking it when it does not have
/// the focus selects all its text, so typing replaces it. One created with [`Self::with_several_lines`] starts a new line with Enter, wraps long lines, has a
/// scroll bar while the text is higher than the field, and leaves Esc, Tab and Ctrl+Enter to the views around it.
pub struct TextField {
    /// The field's focus.
    pub(crate) focus_handle: FocusHandle,
    /// How many lines the field takes.
    pub(crate) lines: FieldLines,
    /// Whether the user can select and change the text.
    pub(crate) is_enabled: bool,
    /// The text. Its line breaks, which only a field with several lines has, are line feeds.
    pub(crate) text: String,
    /// The rows the text is shown in.
    pub(crate) rows: TextRows,
    /// Where the lines wrap, once a field with several lines was drawn.
    pub(crate) wrapping: Option<TextWrapping>,
    /// How a field with several lines was drawn when it was last decided whether it needs the scroll bar, until the text changes.
    pub(crate) fitted: Option<(DrawnText, Size<Pixels>)>,
    /// Where the selection started, as a byte offset in the text.
    pub(crate) anchor: usize,
    /// Where the caret is.
    pub(crate) head: CaretPlace,
    /// How far from the left side of the text the caret goes when it moves up and down, while it does.
    pub(crate) goal_left: Option<Pixels>,
    /// The text an input method is composing, as byte offsets.
    marked: Option<Range<usize>>,
    /// The caret's blinking.
    pub(crate) blink: CaretBlink,
    /// How the caret and the selection are drawn.
    pub(crate) style: TextFieldStyle,
    /// The changes the user made since the owner last set the text.
    history: TextHistory,
    /// Whether the field had the focus when it was last drawn.
    was_focused: bool,
    /// How the text was drawn last.
    pub(crate) drawn: Option<DrawnText>,
    /// How the text is scrolled.
    pub(crate) scrolling: FieldScrolling,
    /// Whether the pointer selects text.
    pub(crate) is_dragging: bool,
    /// What held the focus before a click gave it to the field; Enter and Esc give it back in a field with one line, unless it is one [`Self::keeping_focus`].
    pub(crate) previous_focus: Option<FocusHandle>,
    /// Whether Enter and Esc leave the focus in the field.
    focus_after_key: FocusAfterKey,
    /// Whose commands act on the field while it is the text field in use.
    command_reach: CommandReach,
    /// Takes what is typed in place of the field.
    typed_text_taker: Option<TypedTextTaker>,
    /// How the text was changed last.
    last_change: LastChange,
    /// What an agent needs to read the text.
    reading_needs: ReadingNeeds,
    /// What an agent needs to read every text that a step can bring back.
    needs_of_steps: ReadingNeeds,
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl fmt::Debug for TextFieldEvent {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Changed => "Changed",
            Self::Submitted(_) => "Submitted(..)",
            Self::Cancelled => "Cancelled",
        })
    }
}

impl fmt::Debug for TextField {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = formatter.debug_struct("TextField");
        if self.reading_needs.is_empty() {
            shown.field("text", &self.text);
        }
        shown.field("anchor", &self.anchor).field("head", &self.head).finish_non_exhaustive()
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextField {
    /// Creates a field with one line showing `text`, with the caret at its end, drawn in `style`.
    pub fn new(text: &str, style: TextFieldStyle, context: &mut Context<'_, Self>) -> Self {
        Self::with_lines(FieldLines::One, text, style, context)
    }

    /// Creates a field with several lines showing `text`, with the caret at its end, drawn in `style`. It fills the element it is in.
    pub fn with_several_lines(text: &str, style: TextFieldStyle, context: &mut Context<'_, Self>) -> Self {
        Self::with_lines(FieldLines::Several, text, style, context)
    }

    /// Creates a field that takes `lines` and shows `text`, with the caret at its end, drawn in `style`.
    fn with_lines(lines: FieldLines, text: &str, style: TextFieldStyle, context: &Context<'_, Self>) -> Self {
        let text = text_for(lines, text);
        let end = text.len();
        Self {
            focus_handle: context.focus_handle(),
            lines,
            is_enabled: true,
            rows: unwrapped_rows(lines, &text),
            wrapping: None,
            fitted: None,
            text,
            anchor: end,
            head: CaretPlace::before(end),
            goal_left: None,
            marked: None,
            blink: CaretBlink::default(),
            style,
            history: TextHistory::default(),
            was_focused: false,
            drawn: None,
            scrolling: FieldScrolling::to_caret(),
            is_dragging: false,
            previous_focus: None,
            focus_after_key: FocusAfterKey::GiveBack,
            command_reach: CommandReach::Everybody,
            typed_text_taker: None,
            last_change: LastChange::Other,
            reading_needs: ReadingNeeds::default(),
            needs_of_steps: ReadingNeeds::default(),
        }
    }

    /// Returns the field as one in which the focus stays after Enter and Esc, for a window with several controls that the user goes through with Tab. Its owner
    /// decides where the focus goes then.
    #[must_use]
    pub const fn keeping_focus(mut self) -> Self {
        self.focus_after_key = FocusAfterKey::Keep;
        self
    }

    /// Returns the field as one for the user only, for a window that agents must not reach into, such as the options window (OPTIONS-082). A command that an
    /// agent runs and that acts on the text field in use then acts as if the user did not work in this field ([`crate::EditTarget`]). The user's keys and
    /// commands act on it as on any other field.
    #[must_use]
    pub const fn for_user_only(mut self) -> Self {
        self.command_reach = CommandReach::UserOnly;
        self
    }

    /// Returns the field as one whose text only the user changes, for a field that stands for a choice of the user. A command that an agent runs and that would
    /// change the text is refused, and the agent is told `reason`, a sentence that says nothing of the text. Reading, selecting and copying go by
    /// [`Self::set_reading_needs`]. The user's keys and commands act on it as on any other field.
    #[must_use]
    pub const fn changed_by_user_only(mut self, reason: &'static str) -> Self {
        self.command_reach = CommandReach::ChangedByUserOnly(reason);
        self
    }

    /// Returns the field as one that gives each text a person types to `take`, in place of putting it in, so that its owner can do something before. The owner
    /// puts it in with [`Self::type_text`]. This happens after the current update. What an input method composes goes into the field itself.
    #[must_use]
    pub fn typing_through(mut self, take: impl Fn(&str, &mut App) + 'static) -> Self {
        self.typed_text_taker = Some(Rc::new(take));
        self
    }

    /// Returns whether the field is for the user only ([`Self::for_user_only`]).
    pub const fn is_for_user_only(&self) -> bool {
        matches!(self.command_reach, CommandReach::UserOnly)
    }

    /// Makes `needs` what an agent needs to read the text that the field has now. An owner that shows or takes over a text which is kept from agents, such as
    /// one out of a sensitive output, says so each time the text changes (DEBUGRUN-082). While a permission of these is off, no command that an agent runs
    /// takes the text out of the field or changes it, and none takes back or repeats a step while one of them can bring such a text back. The user's keys and
    /// commands act on it as on any other field.
    pub fn set_reading_needs(&mut self, needs: &ReadingNeeds) {
        self.needs_of_steps = if self.history.is_empty() { needs.clone() } else { mem::take(&mut self.needs_of_steps).and(needs) };
        self.reading_needs.clone_from(needs);
    }

    /// Checks whether whoever asks right now may take the text out of the field ([`Self::set_reading_needs`]).
    ///
    /// # Errors
    ///
    /// Returns what an agent gets in place of it. It names a permission that is off.
    pub fn check_reading(&self, app: &App) -> Result<(), String> {
        AgentPermissions::check_needs(app, &self.reading_needs)
    }

    /// Checks whether whoever asks right now may take steps back or make them again ([`Self::set_reading_needs`]).
    ///
    /// # Errors
    ///
    /// Returns what an agent is told. It names a permission that is off.
    pub(crate) fn check_steps(&self, app: &App) -> Result<(), String> {
        AgentPermissions::check_needs(app, &self.needs_of_steps)
    }

    /// Checks whether whoever asks right now may change the text at all, whatever it is and whether or not the field is enabled.
    ///
    /// # Errors
    ///
    /// Returns what an agent is told: that it may not read the text ([`Self::check_reading`]), or else why only the user changes it
    /// ([`Self::changed_by_user_only`]).
    pub(crate) fn check_changing(&self, app: &App) -> Result<(), String> {
        self.check_reading(app)?;
        match (self.command_reach, CommandDispatcher::origin(app)) {
            (CommandReach::ChangedByUserOnly(reason), CommandOrigin::Agent(_)) => Err(agent_refusal(reason)),
            (CommandReach::Everybody | CommandReach::UserOnly | CommandReach::ChangedByUserOnly(_), _) => Ok(()),
        }
    }

    /// Selects the text in `range`, given as byte offsets, with the caret at its end, so that typing replaces it. What lies outside the text is left out, and
    /// an offset inside a character counts as the start of that character.
    pub fn select_range(&mut self, range: Range<usize>, context: &mut Context<'_, Self>) {
        self.marked = None;
        self.select(range.start, CaretPlace::before(range.end), context);
    }

    /// Returns whether the user can select and change the text. A view that Tab moves through leaves out a field that they cannot.
    pub const fn is_enabled(&self) -> bool {
        self.is_enabled
    }

    /// Lets the user select and change the text, or, when `is_enabled` is not set, only read it: nothing is selected any more then.
    pub fn set_enabled(&mut self, is_enabled: bool, context: &mut Context<'_, Self>) {
        self.is_enabled = is_enabled;
        if !is_enabled {
            self.marked = None;
            self.is_dragging = false;
            self.select(self.head.offset, self.head, context);
        }
        context.notify();
    }

    /// Returns the text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the selected byte range, in text order; empty when only the caret shows.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head.offset)..self.anchor.max(self.head.offset)
    }

    /// Returns whether the user has just put something in at the end of the text, where the caret is, so that its owner can complete it. Deleting, taking back
    /// and what an input method still composes are nothing of the kind.
    pub fn was_extended(&self) -> bool {
        let end = self.text.len();
        let is_at_end = self.anchor == end && self.head == CaretPlace::before(end) && self.marked.is_none();
        let last_step = self.history.steps(UndoDirection::Undo).last().filter(|_| self.history.steps(UndoDirection::Redo).is_empty());
        is_at_end && last_step.is_some_and(|step| !step.inserted.is_empty() && step.start.saturating_add(step.inserted.len()) == end)
    }

    /// Returns whether the last change of the text was made with Backspace or Delete, so that its owner can complete what is left. Cutting and taking back are
    /// nothing of the kind.
    pub const fn was_shortened(&self) -> bool {
        matches!(self.last_change, LastChange::Deleting)
    }

    /// Replaces the text with `text`, with the caret at its end, as the owner does to show a new value. The user's earlier
    /// changes can no longer be taken back or made again.
    pub fn set_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        let text = text_for(self.lines, text);
        self.splice(0..self.text.len(), &text, context);
        self.marked = None;
        self.history.clear();
        self.select(text.len(), CaretPlace::before(text.len()), context);
    }

    /// Replaces the text with `text`, with the caret at its end, as a command does while the field goes on showing the same thing: the change is one step
    /// called `name`, which can be taken back, and is reported like one the user makes. A command that a disabled field must stop asks [`Self::is_enabled`]
    /// first.
    pub fn replace_text(&mut self, text: &str, name: &'static str, context: &mut Context<'_, Self>) {
        self.replace_range(0..self.text.len(), text, name, context);
    }

    /// Replaces the bytes `range` of the text with `text`, with the caret behind it, as [`Self::replace_text`] does with all of it.
    pub fn replace_range(&mut self, range: Range<usize>, text: &str, name: &'static str, context: &mut Context<'_, Self>) {
        self.marked = None;
        self.replace(range, text, name, context);
    }

    /// Selects all the text.
    pub fn select_all(&mut self, context: &mut Context<'_, Self>) {
        if self.is_enabled {
            self.select(0, CaretPlace::before(self.text.len()), context);
        }
    }

    /// Types `text` over the selection, as a key press does.
    pub fn type_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.change(self.selection(), text, TYPING, context);
    }

    /// Copies the selected text to the clipboard, with the line breaks of the operating system. The clipboard stays as it is when nothing is selected.
    ///
    /// # Errors
    ///
    /// Returns what an agent is told that may not read the text ([`Self::check_reading`]). Nothing was copied then.
    pub fn copy_selection(&self, app: &App) -> Result<(), String> {
        self.check_reading(app)?;
        if let Some(selected) = self.text.get(self.selection()).filter(|selected| !selected.is_empty()) {
            let item = ClipboardItem::new_string(LineEnding::of_system().apply_to(selected));
            if self.is_for_user_only() || !self.reading_needs.is_empty() {
                // A secret is never recorded (MENUBAR-059).
                app.write_to_clipboard(item);
            } else {
                copy_to_clipboard(item, app);
            }
        }
        Ok(())
    }

    /// Copies the selected text to the clipboard and deletes it.
    ///
    /// # Errors
    ///
    /// Returns what an agent is told that may not read or not change the text. The text and the clipboard stay as they are then.
    pub fn cut_selection(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_changing(context)?;
        self.copy_selection(context)?;
        self.change(self.selection(), "", "Cut", context);
        Ok(())
    }

    /// Replaces the selection with the text on the clipboard, if there is any.
    pub fn paste_clipboard(&mut self, context: &mut Context<'_, Self>) {
        if let Some(text) = context.read_from_clipboard().and_then(|item| item.text()) {
            self.change(self.selection(), &text, "Paste", context);
        }
    }

    /// Does `change`, which changes the text, as a command: whoever runs a command on the field in use changes it through this, so that nothing is done without
    /// a word (AGENTS.md rule 30).
    ///
    /// # Errors
    ///
    /// Returns what an agent is told that may not read or not change the text, whatever the text is, or that the field is disabled. Nothing has changed then.
    pub fn change_by_command(&mut self, change: impl FnOnce(&mut Self, &mut Context<'_, Self>), context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_changing(context)?;
        if !self.is_enabled {
            return Err("The text field cannot be changed now.".to_owned());
        }
        change(self, context);
        Ok(())
    }

    /// Returns whether [`Self::delete_forward`] has something to delete.
    pub fn can_delete_forward(&self) -> bool {
        self.is_enabled && !(self.selection().is_empty() && self.text_after_caret().is_empty())
    }

    /// Deletes the selection, or the character after the caret.
    pub fn delete_forward(&mut self, context: &mut Context<'_, Self>) {
        self.delete_after(character_length_after(self.text_after_caret().chars()), "Delete", context);
    }

    /// Returns the number of the user's changes that can be taken back, or made again. A disabled field has none until it is enabled again.
    pub const fn step_count(&self, direction: UndoDirection) -> usize {
        if self.is_enabled { self.history.steps(direction).len() } else { 0 }
    }

    /// Returns the names of the changes at the positions `range`, the one taken back or made again next at 0; positions past the last one are left out.
    pub fn step_names(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        if self.is_enabled { self.history.names(direction, range) } else { Vec::new() }
    }

    /// Returns a number that differs each time the user's changes do, also when there are as many of them as before ([`TextHistory::version`]).
    pub(crate) const fn step_version(&self) -> u64 {
        self.history.version()
    }

    /// Takes back the user's last `count` changes, or makes the last `count` ones taken back again, as many as there are, and restores the selection that
    /// goes with the text (UNDOREDO-012). The owner is told once.
    pub fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) {
        let available = count.min(self.step_count(direction));
        let mut selection = None;
        let mut history = mem::take(&mut self.history);
        for _ in 0..available {
            let Some(TakenStep { replaced, inserted, anchor, head }) = history.take(direction) else { break };
            self.splice(replaced, inserted, context);
            selection = Some((anchor, head));
        }
        self.history = history;
        let Some((anchor, head)) = selection else { return };
        self.marked = None;
        self.select(anchor, CaretPlace::before(head), context);
        context.emit(TextFieldEvent::Changed);
    }

    /// Handles a key: the caret keys, Backspace, Delete, Ctrl+A, the clipboard keys, the keys of Undo and Redo (UNDOREDO-009) and Enter, and Esc in a field
    /// with one line. There, Enter and Esc give the focus back to what held it before the field was clicked, unless it is one [`Self::keeping_focus`]. Other
    /// keys go on to the views around the field, and so do all keys while it is disabled.
    pub fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.is_enabled {
            return;
        }
        let modifiers = event.keystroke.modifiers;
        let is_control = modifiers.secondary(context);
        let is_shortcut = is_control && !modifiers.alt && !modifiers.shift;
        if let Some(direction) = undo_direction_of(&event.keystroke, context) {
            self.take_steps(direction, 1, context);
        } else if let Some(movement) = self.movement_of(&event.keystroke, context) {
            self.move_caret(movement, modifiers.shift, window, context);
        } else {
            match (event.keystroke.key.as_str(), self.lines) {
                ("enter", FieldLines::One) => {
                    self.give_back_focus(window, context);
                    context.emit(TextFieldEvent::Submitted(self.text.clone()));
                }
                ("enter", FieldLines::Several) if !is_control && !modifiers.alt => self.change(self.selection(), "\n", NEW_LINE, context),
                ("escape", FieldLines::One) => {
                    self.give_back_focus(window, context);
                    context.emit(TextFieldEvent::Cancelled);
                }
                ("backspace", _) if is_control => self.delete_before(word_deletion_length_before(self.text_before_caret().chars().rev()), DELETE_WORD, context),
                ("backspace", _) => self.delete_before(character_length_before(self.text_before_caret().chars().rev()), "Delete", context),
                ("delete", _) if is_control => self.delete_after(word_deletion_length_after(self.text_after_caret().chars()), DELETE_WORD, context),
                ("delete", _) => self.delete_forward(context),
                ("a", _) if is_shortcut => self.select_all(context),
                ("c", _) if is_shortcut => note_refusal(self.copy_selection(context)),
                ("x", _) if is_shortcut => note_refusal(self.cut_selection(context)),
                ("v", _) if is_shortcut => self.paste_clipboard(context),
                _ => return,
            }
        }
        context.stop_propagation();
    }

    /// Gives the focus back to what held it before the field was clicked.
    fn give_back_focus(&mut self, window: &mut Window, app: &mut App) {
        if let Some(previous) = self.previous_focus.take().filter(|_| self.focus_after_key == FocusAfterKey::GiveBack) {
            window.focus(&previous, app);
        }
    }

    /// Returns where `keystroke` moves the caret, or `None` when it does something else. Up and Down, by a row or by a page, are for fields with several lines.
    fn movement_of(&self, keystroke: &Keystroke, app: &App) -> Option<Movement> {
        let rows_in_view = || self.drawn.as_ref().map_or(1, |drawn| to_count(self.scrolling.handle.bounds().size.height / drawn.line_height).max(1));
        let movement = match (keystroke.key.as_str(), keystroke.modifiers.secondary(app), self.lines) {
            ("left", false, _) => Movement::Left,
            ("left", true, _) => Movement::WordLeft,
            ("right", false, _) => Movement::Right,
            ("right", true, _) => Movement::WordRight,
            ("home", false, _) => Movement::LineStart,
            ("home", true, _) => Movement::DocumentStart,
            ("end", false, _) => Movement::LineEnd,
            ("end", true, _) => Movement::DocumentEnd,
            ("up", false, FieldLines::Several) => Movement::Up,
            ("down", false, FieldLines::Several) => Movement::Down,
            ("pageup", false, FieldLines::Several) => Movement::PageUp(rows_in_view()),
            ("pagedown", false, FieldLines::Several) => Movement::PageDown(rows_in_view()),
            _ => return None,
        };
        Some(movement)
    }

    /// Moves the caret as `movement` says, selecting what it passes when `is_extending`. Otherwise Left and Right go to that side of what is selected.
    fn move_caret(&mut self, movement: Movement, is_extending: bool, window: &Window, context: &mut Context<'_, Self>) {
        let selection = self.selection();
        let sides = [(Movement::Left, selection.start), (Movement::Right, selection.end)];
        let side = sides.into_iter().find(|(towards, _)| *towards == movement && !is_extending && !selection.is_empty());
        let (place, goal_left) = side.map_or_else(|| self.target_of(movement, window), |(_, offset)| (CaretPlace::before(offset), None));
        self.select(if is_extending { self.anchor } else { place.offset }, place, context);
        self.goal_left = goal_left;
    }

    /// Returns the text before the caret.
    fn text_before_caret(&self) -> &str {
        self.text.get(..self.head.offset).unwrap_or_default()
    }

    /// Returns the text after the caret.
    fn text_after_caret(&self) -> &str {
        self.text.get(self.head.offset..).unwrap_or_default()
    }

    /// Keeps the replacement of the bytes `replaced` by `inserted`, called `name`, so that it can be taken back; the changes
    /// taken back before it are gone. Characters typed one after the other are one change (UNDOREDO-012), and what an input method composes is one, however
    /// often it is composed anew, and none when the text ends up as it was.
    fn record_step(&mut self, name: &'static str, replaced: Range<usize>, inserted: &str) {
        if self.marked.as_ref() == Some(&replaced) && self.history.compose(&replaced, inserted) {
            return;
        }
        let removed = self.text.get(replaced.clone()).unwrap_or_default().to_owned();
        let (anchor, head) = (self.anchor, self.head.offset);
        let step = HistoryStep { name, start: replaced.start, removed, inserted: inserted.to_owned(), anchor, head };
        if name == TYPING {
            self.history.record_typing(step);
        } else {
            self.history.record(step);
        }
    }

    /// Tells the shell when the field gets or loses the focus, which decides whether the editing commands act on it. A field that is not drawn does not notice
    /// that it is no longer in use, so one that has the focus also tells it when the shell knows of no field.
    fn report_focus(&mut self, is_focused: bool, window: &Window, context: &mut Context<'_, Self>) {
        let is_unchanged = mem::replace(&mut self.was_focused, is_focused) == is_focused;
        if is_unchanged && !(is_focused && TextFieldInUse::is_awaited_in(window, context)) {
            return;
        }
        let field = context.weak_entity();
        window.defer(context, move |focus_window, app| {
            if is_focused {
                TextFieldInUse::enter(app, field);
            } else {
                TextFieldInUse::follow_focus(focus_window, app);
            }
        });
    }

    /// Deletes the selection, or, when it is empty, the `length` bytes before the caret, as a step called `name`.
    fn delete_before(&mut self, length: usize, name: &'static str, context: &mut Context<'_, Self>) {
        let selection = self.selection();
        let start = if selection.is_empty() { selection.start.saturating_sub(length) } else { selection.start };
        self.change(start..selection.end, "", name, context);
        self.last_change = LastChange::Deleting;
    }

    /// Deletes the selection, or, when it is empty, the `length` bytes after the caret, as a step called `name`.
    fn delete_after(&mut self, length: usize, name: &'static str, context: &mut Context<'_, Self>) {
        let selection = self.selection();
        let end = if selection.is_empty() { selection.end.saturating_add(length) } else { selection.end };
        self.change(selection.start..end, "", name, context);
        self.last_change = LastChange::Deleting;
    }

    /// Makes a change of the user, as [`Self::replace`] does, unless the field is disabled.
    fn change(&mut self, range: Range<usize>, text: &str, name: &'static str, context: &mut Context<'_, Self>) {
        if self.is_enabled {
            self.replace(range, text, name, context);
        }
    }

    /// Replaces the bytes `range` of the text with `text`, leaving the caret after it. When that changes the text it is a step called `name`, and the owner
    /// is told. Every change but the owner's own and a step goes through here, so an agent that may not read or not change the text changes nothing, whatever
    /// it ran.
    fn replace(&mut self, range: Range<usize>, text: &str, name: &'static str, context: &mut Context<'_, Self>) {
        if let Err(reason) = self.check_changing(context) {
            tracing::warn!(reason, "a change of a text field was refused to an AI agent");
            return;
        }
        let typed = text_for(self.lines, text);
        let start = self.text.floor_char_boundary(range.start);
        let end = self.text.floor_char_boundary(range.end).max(start);
        if self.text.get(start..end) != Some(typed.as_str()) {
            let before = self.text_before_agent(context);
            self.record_step(name, start..end, &typed);
            self.splice(start..end, &typed, context);
            if let Some(changed) = before {
                context.default_global::<WithheldTexts>().take_change(&changed, &self.text);
            }
            context.emit(TextFieldEvent::Changed);
        }
        let caret = start.saturating_add(typed.len());
        self.marked = None;
        self.place_caret(caret, CaretPlace::before(caret), context);
    }

    /// Returns the text when it is kept from agents and one that may read it changes it now. What it makes of the text has to be known, because a person can
    /// bring it back once the permission is off. The owner of a search box takes note only of what a person types ([`crate::SharedSearch::take_typed_text`]).
    fn text_before_agent(&self, app: &App) -> Option<Guarded<String>> {
        let is_of_agent = !self.reading_needs.is_empty() && matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_));
        is_of_agent.then(|| Guarded::new(self.text.clone(), &self.reading_needs))
    }

    /// Puts `inserted` in place of the bytes `range`, which are whole characters, and works out the rows that this changes.
    fn splice(&mut self, range: Range<usize>, inserted: &str, app: &App) {
        self.text.replace_range(range.clone(), inserted);
        self.last_change = LastChange::Other;
        self.fitted = None;
        match &self.wrapping {
            Some(wrapping) => self.rows.follow_change(&self.text, range.start, (range.len(), inserted.len()), wrapping.row_length(app)),
            None => self.rows = unwrapped_rows(self.lines, &self.text),
        }
    }

    /// Selects from `anchor` to `head`, shows the caret and redraws. What is typed from now on is a step of its own.
    pub(crate) fn select(&mut self, anchor: usize, head: CaretPlace, context: &mut Context<'_, Self>) {
        self.history.end_typing();
        self.place_caret(anchor, head, context);
    }

    /// Selects from `anchor` to `head`, as [`Self::select`] does, but leaves the caret where typing can go on.
    fn place_caret(&mut self, anchor: usize, head: CaretPlace, context: &mut Context<'_, Self>) {
        self.anchor = self.text.floor_char_boundary(anchor);
        self.head = CaretPlace { offset: self.text.floor_char_boundary(head.offset), ..head };
        self.goal_left = None;
        self.scrolling.follows_caret = true;
        self.blink.restart(|field: &mut Self| &mut field.blink, context);
        context.notify();
    }

    /// Returns the UTF-16 position of the byte offset `offset`.
    fn utf16_of(&self, offset: usize) -> usize {
        self.text.get(..self.text.floor_char_boundary(offset)).map_or(0, utf16_length)
    }
}

/// Returns whether `keystroke` is a shortcut of Undo or Redo, and which (UNDOREDO-009).
fn undo_direction_of(keystroke: &Keystroke, app: &App) -> Option<UndoDirection> {
    let modifiers = keystroke.modifiers;
    let is_control = modifiers.secondary(app) && !modifiers.alt;
    match keystroke.key.as_str() {
        "z" if is_control && !modifiers.shift => Some(UndoDirection::Undo),
        "z" if is_control => Some(UndoDirection::Redo),
        "y" if is_control && !modifiers.shift => Some(UndoDirection::Redo),
        "backspace" if modifiers.alt && !modifiers.secondary(app) => Some(if modifiers.shift { UndoDirection::Redo } else { UndoDirection::Undo }),
        _ => None,
    }
}

/// Notes that a key of the field did nothing, if `outcome` says so. Keys are pressed by people, who are never refused.
fn note_refusal(outcome: Result<(), String>) {
    if let Err(reason) = outcome {
        tracing::warn!(reason, "a key of a text field was refused");
    }
}

/// Returns `text` as a field that takes `lines` holds it: with line feeds as its line breaks, or spaces in their place in a field with one line, and with
/// spaces for other control characters except tabs.
fn text_for(lines: FieldLines, text: &str) -> String {
    let shown = |character: char| match (character, lines) {
        ('\t', _) | ('\n', FieldLines::Several) => character,
        (control, _) if control.is_control() => ' ',
        (other, _) => other,
    };
    match lines {
        FieldLines::One => text.chars().map(shown).collect(),
        FieldLines::Several => LineEnding::LineFeed.apply_to(text).chars().map(shown).collect(),
    }
}

/// Returns how far to scroll a text of the length `text_length` back from its start in a field with room for `visible_length`, so that the caret, `caret_start`
/// from the start, is in view and no room stays empty while text is hidden before it: as little away from `scrolled`, how far it is scrolled now, as that
/// takes. The size of the caret itself is in neither length.
pub(crate) fn scroll_to_caret(scrolled: Pixels, caret_start: Pixels, text_length: Pixels, visible_length: Pixels) -> Pixels {
    let furthest = (text_length - visible_length).max(Pixels::ZERO);
    scrolled.min(caret_start).max(caret_start - visible_length).min(furthest).max(Pixels::ZERO)
}

/// Returns the rows of `text` in a field that takes `lines` and was not drawn yet: one for each line.
fn unwrapped_rows(lines: FieldLines, text: &str) -> TextRows {
    match lines {
        FieldLines::One => TextRows::single(),
        FieldLines::Several => TextRows::of(text, str::len),
    }
}

impl EntityInputHandler for TextField {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<String> {
        let start = offset_of_utf16(&self.text, range.start);
        let end = offset_of_utf16(&self.text, range.end).max(start);
        *adjusted = Some(self.utf16_of(start)..self.utf16_of(end));
        self.text.get(start..end).map(ToOwned::to_owned)
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<'_, Self>) -> Option<UTF16Selection> {
        let selection = self.selection();
        Some(UTF16Selection { range: self.utf16_of(selection.start)..self.utf16_of(selection.end), reversed: self.head.offset < self.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<Range<usize>> {
        let marked = self.marked.clone()?;
        Some(self.utf16_of(marked.start)..self.utf16_of(marked.end))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<'_, Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, context: &mut Context<'_, Self>) {
        let is_plain_typing = range.is_none() && self.marked.is_none() && self.is_enabled && !text.is_empty();
        if let Some(take) = self.typed_text_taker.clone().filter(|_| is_plain_typing) {
            let typed = text.to_owned();
            context.defer(move |app| take(&typed, app));
            return;
        }
        let replaced = range.map(|units| offset_of_utf16(&self.text, units.start)..offset_of_utf16(&self.text, units.end)).or_else(|| self.marked.clone());
        self.change(replaced.unwrap_or_else(|| self.selection()), text, TYPING, context);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _: &mut Window,
        context: &mut Context<'_, Self>,
    ) {
        if !self.is_enabled {
            return;
        }
        let replaced = range.map(|units| offset_of_utf16(&self.text, units.start)..offset_of_utf16(&self.text, units.end)).or_else(|| self.marked.clone());
        let start = replaced.as_ref().map_or_else(|| self.selection().start, |replaced_range| replaced_range.start);
        // What is composed is a step of its own: it joins nothing, and nothing joins it.
        self.history.end_typing();
        self.replace(replaced.unwrap_or_else(|| self.selection()), new_text, TYPING, context);
        self.history.end_typing();
        let end = self.head.offset;
        self.marked = (!new_text.is_empty()).then_some(start..end);
        if let Some(selected) = new_selected_range {
            let base = self.utf16_of(start);
            self.anchor = offset_of_utf16(&self.text, base.saturating_add(selected.start)).min(end);
            self.head = CaretPlace::before(offset_of_utf16(&self.text, base.saturating_add(selected.end)).min(end));
        }
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        window: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<Bounds<Pixels>> {
        let line_height = self.drawn.as_ref()?.line_height;
        let start = offset_of_utf16(&self.text, range_utf16.start);
        let row = if start == self.head.offset { self.caret_row() } else { self.rows.row_of(start) };
        // Text that goes on in the next row counts to the end of this one.
        let end = offset_of_utf16(&self.text, range_utf16.end).min(self.rows.range(row, &self.text).end).max(start);
        let (left, right) = (self.left_of(row, start, window)?, self.left_of(row, end, window)?);
        let top = self.first_row_top(line_height, element_bounds.size.height) + line_height * to_float(row);
        let origin = element_bounds.origin + self.scrolling.handle.offset() + point(left, top);
        Some(Bounds::new(origin, size(right - left, line_height)))
    }

    fn character_index_for_point(&mut self, position: Point<Pixels>, window: &mut Window, _: &mut Context<'_, Self>) -> Option<usize> {
        Some(self.utf16_of(self.place_at(position, window)?.offset))
    }
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let is_focused = self.focus_handle.is_focused(window);
        self.blink.follow_focus(is_focused, |field: &mut Self| &mut field.blink, context);
        self.report_focus(is_focused, window, context);
        let (field, typed_field, focus_handle) = (context.entity(), context.entity(), self.focus_handle.clone());
        let takes_text = is_focused && self.is_enabled;
        // Where the lines wrap and what is visible depend on the size of the field, which is known once the window is laid out.
        let text = canvas(
            move |bounds, text_window, app| {
                let mut area = field.update(app, |shown, text_context| shown.render_area(bounds, text_window, text_context));
                area.prepaint_as_root(bounds.origin, bounds.size.into(), text_window, app);
                area
            },
            move |bounds, mut area, text_window, app| {
                area.paint(text_window, app);
                if takes_text {
                    text_window.handle_input(&focus_handle, ElementInputHandler::new(bounds, typed_field), app);
                }
            },
        );
        div()
            .id("text-field")
            .size_full()
            .track_focus(&self.focus_handle)
            .key_context(KEY_CONTEXT)
            .on_key_down(context.listener(Self::key_down))
            .on_any_mouse_down(context.listener(Self::keep_focus_while_disabled))
            .child(text.size_full())
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_field.rs"]
mod tests;
