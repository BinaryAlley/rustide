//! [`TextField`]: a one-line box the user types text into, such as the editor's zoom box.

use std::{
    cell::{Cell, RefCell},
    fmt, mem,
    ops::Range,
    rc::Rc,
};

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Render, ShapedLine,
    SharedString, Styled as _, TextAlign, UTF16Selection, Window, canvas, div, fill, point, size,
};

use crate::{CaretBlink, UndoDirection, text_field_in_use::TextFieldInUse};

/// The key context of a text field: the keys it handles itself reach no shortcut of the views around it.
const KEY_CONTEXT: &str = "TextField";

/// What a step made by typing is called (UNDOREDO-030).
const TYPING: &str = "Typing";

/// What a text field tells its owner.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// The line as last drawn, and where, for placing the caret under the pointer and for the input method.
type DrawnLine = Rc<RefCell<Option<(ShapedLine, Bounds<Pixels>)>>>;

/// A change the user made to the text, kept so that it can be taken back and made again: a step of the field's history
/// (UNDOREDO-012).
struct FieldStep {
    /// What the change is called in the lists of steps (UNDOREDO-030).
    name: &'static str,
    /// Where the change starts, as a byte offset in the text before and after it.
    start: usize,
    /// The text it took away.
    removed: String,
    /// The text it put there instead.
    inserted: String,
    /// Where the selection started before it.
    anchor: usize,
    /// Where the caret was before it.
    head: usize,
}

/// A one-line box the user types text into. Typing goes through the platform's text input, so input methods work;
/// the field handles the caret keys, Backspace, Delete, Ctrl+A, the clipboard keys and the keys of Undo and Redo itself, and
/// reports changes to the text, Enter and Esc to its owner as [`TextFieldEvent`]s. The caret blinks while the field has the focus, and
/// text longer than the field scrolls sideways to keep it in view. Clicking the field when it does not have the focus
/// selects all its text, so typing replaces it.
pub struct TextField {
    /// The field's focus.
    focus_handle: FocusHandle,
    /// The text, which never holds a line break.
    text: String,
    /// Where the selection started, as a byte offset in the text.
    anchor: usize,
    /// Where the caret is, as a byte offset in the text.
    head: usize,
    /// The text an input method is composing, as byte offsets.
    marked: Option<Range<usize>>,
    /// The caret's blinking.
    blink: CaretBlink,
    /// How the caret and the selection are drawn.
    style: TextFieldStyle,
    /// The changes the user made since the owner last set the text, oldest first.
    done: Vec<FieldStep>,
    /// The changes taken back since the last one was made, the one taken back last at the end.
    undone: Vec<FieldStep>,
    /// Whether the field had the focus when it was last drawn.
    was_focused: bool,
    /// The line as last drawn.
    drawn: DrawnLine,
    /// How far the text is scrolled to the left.
    scroll_left: Rc<Cell<Pixels>>,
    /// What held the focus before a click gave it to the field; Enter and Esc give it back.
    previous_focus: Option<FocusHandle>,
    /// Whether Enter and Esc leave the focus in the field.
    is_keeping_focus: bool,
}

impl EventEmitter<TextFieldEvent> for TextField {}

impl fmt::Debug for TextField {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("TextField").field("text", &self.text).field("anchor", &self.anchor).field("head", &self.head).finish_non_exhaustive()
    }
}

impl Focusable for TextField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl TextField {
    /// Creates a field showing `text`, with the caret at its end, drawn in `style`.
    pub fn new(text: &str, style: TextFieldStyle, context: &mut Context<'_, Self>) -> Self {
        let text = one_line(text);
        let end = text.len();
        Self {
            focus_handle: context.focus_handle(),
            text,
            anchor: end,
            head: end,
            marked: None,
            blink: CaretBlink::default(),
            style,
            done: Vec::new(),
            undone: Vec::new(),
            was_focused: false,
            drawn: Rc::default(),
            scroll_left: Rc::default(),
            previous_focus: None,
            is_keeping_focus: false,
        }
    }

    /// Returns the field as one in which the focus stays after Enter and Esc, for a window with several controls that the user goes through with Tab. Its owner
    /// decides where the focus goes then.
    #[must_use]
    pub const fn keeping_focus(mut self) -> Self {
        self.is_keeping_focus = true;
        self
    }

    /// Selects the text in `range`, given as byte offsets, with the caret at its end, so that typing replaces it. What lies outside the text is left out, and
    /// an offset inside a character counts as the start of that character.
    pub fn select_range(&mut self, range: Range<usize>, context: &mut Context<'_, Self>) {
        self.marked = None;
        self.select(self.text.floor_char_boundary(range.start), self.text.floor_char_boundary(range.end), context);
    }

    /// Returns the text.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Returns the selected byte range, in text order; empty when only the caret shows.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.head)..self.anchor.max(self.head)
    }

    /// Returns whether the user has just put something in at the end of the text, where the caret is, so that its owner can complete it. Deleting, taking back
    /// and what an input method still composes are nothing of the kind.
    pub fn was_extended(&self) -> bool {
        let end = self.text.len();
        let is_at_end = self.anchor == end && self.head == end && self.marked.is_none() && self.undone.is_empty();
        is_at_end && self.done.last().is_some_and(|step| !step.inserted.is_empty() && step.start.saturating_add(step.inserted.len()) == end)
    }

    /// Replaces the text with `text`, with the caret at its end, as the owner does to show a new value. The user's earlier
    /// changes can no longer be taken back or made again.
    pub fn set_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.text = one_line(text);
        self.marked = None;
        self.done.clear();
        self.undone.clear();
        self.select(self.text.len(), self.text.len(), context);
    }

    /// Selects all the text.
    pub fn select_all(&mut self, context: &mut Context<'_, Self>) {
        self.select(0, self.text.len(), context);
    }

    /// Types `text` over the selection, as a key press does.
    pub fn type_text(&mut self, text: &str, context: &mut Context<'_, Self>) {
        self.replace(self.selection(), text, TYPING, context);
    }

    /// Copies the selected text to the clipboard, which stays as it is when nothing is selected.
    pub fn copy_selection(&self, app: &App) {
        if let Some(selected) = self.text.get(self.selection()).filter(|selected| !selected.is_empty()) {
            app.write_to_clipboard(ClipboardItem::new_string(selected.to_owned()));
        }
    }

    /// Copies the selected text to the clipboard and deletes it.
    pub fn cut_selection(&mut self, context: &mut Context<'_, Self>) {
        self.copy_selection(context);
        self.replace(self.selection(), "", "Cut", context);
    }

    /// Replaces the selection with the text on the clipboard, if there is any.
    pub fn paste_clipboard(&mut self, context: &mut Context<'_, Self>) {
        if let Some(text) = context.read_from_clipboard().and_then(|item| item.text()) {
            self.replace(self.selection(), &text, "Paste", context);
        }
    }

    /// Deletes the selection, or the character after the caret.
    pub fn delete_forward(&mut self, context: &mut Context<'_, Self>) {
        self.delete_to(next_boundary(&self.text, self.head), context);
    }

    /// Returns the number of the user's changes that can be taken back, or made again.
    pub const fn step_count(&self, direction: UndoDirection) -> usize {
        self.steps(direction).len()
    }

    /// Returns the names of the changes at the positions `range`, the one taken back or made again next at 0; positions past the last one are left out.
    pub fn step_names(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        self.steps(direction).iter().rev().skip(range.start).take(range.len()).map(|step| step.name.into()).collect()
    }

    /// Takes back the user's last `count` changes, or makes the last `count` ones taken back again, as many as there are, and restores the selection that
    /// goes with the text (UNDOREDO-012). The owner is told once.
    pub fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) {
        let (taken, other) = match direction {
            UndoDirection::Undo => (&mut self.done, &mut self.undone),
            UndoDirection::Redo => (&mut self.undone, &mut self.done),
        };
        let mut selection = None;
        for step in taken.drain(taken.len().saturating_sub(count)..).rev() {
            selection = Some(step.take(direction, &mut self.text));
            other.push(step);
        }
        let Some((anchor, head)) = selection else { return };
        self.marked = None;
        self.select(anchor, head, context);
        context.emit(TextFieldEvent::Changed);
    }

    /// Handles a key: the caret keys, Backspace, Delete, Ctrl+A, the clipboard keys, the keys of Undo and Redo (UNDOREDO-009), Enter and Esc. Enter and
    /// Esc give the focus back to what held it before the field was clicked, unless it is one [`Self::keeping_focus`]. Other keys go on to the views around the
    /// field.
    pub fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let modifiers = event.keystroke.modifiers;
        let is_extending = modifiers.shift;
        let is_shortcut = modifiers.secondary(context) && !modifiers.alt && !modifiers.shift;
        if let Some(direction) = undo_direction_of(&event.keystroke, context) {
            self.take_steps(direction, 1, context);
            context.stop_propagation();
            return;
        }
        match event.keystroke.key.as_str() {
            "enter" => {
                self.give_back_focus(window, context);
                context.emit(TextFieldEvent::Submitted(self.text.clone()));
            }
            "escape" => {
                self.give_back_focus(window, context);
                context.emit(TextFieldEvent::Cancelled);
            }
            "backspace" => self.delete_to(previous_boundary(&self.text, self.head), context),
            "delete" => self.delete_forward(context),
            "left" => self.move_caret(self.caret_left(is_extending), is_extending, context),
            "right" => self.move_caret(self.caret_right(is_extending), is_extending, context),
            "home" => self.move_caret(0, is_extending, context),
            "end" => self.move_caret(self.text.len(), is_extending, context),
            "a" if is_shortcut => self.select_all(context),
            "c" if is_shortcut => self.copy_selection(context),
            "x" if is_shortcut => self.cut_selection(context),
            "v" if is_shortcut => self.paste_clipboard(context),
            _ => return,
        }
        context.stop_propagation();
    }

    /// Handles a press of the left button: takes the focus and selects all, or, with the focus already held, places
    /// the caret at the press, extending the selection with Shift. The views around the field see the press too, with its
    /// default prevented, so that none of them takes the focus.
    pub fn pointer_down(&mut self, event: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        window.prevent_default();
        if !self.focus_handle.is_focused(window) {
            self.previous_focus = window.focused(context);
            window.focus(&self.focus_handle, context);
            self.select_all(context);
            return;
        }
        let Some(offset) = self.offset_at(event.position) else { return };
        let anchor = if event.modifiers.shift { self.anchor } else { offset };
        self.select(anchor, offset, context);
    }

    /// Gives the focus back to what held it before the field was clicked.
    fn give_back_focus(&mut self, window: &mut Window, app: &mut App) {
        if let Some(previous) = self.previous_focus.take().filter(|_| !self.is_keeping_focus) {
            window.focus(&previous, app);
        }
    }

    /// Returns where Left takes the caret: the selection's start when collapsing one, else the previous character.
    fn caret_left(&self, is_extending: bool) -> usize {
        if !is_extending && self.anchor != self.head { self.selection().start } else { previous_boundary(&self.text, self.head) }
    }

    /// Returns where Right takes the caret: the selection's end when collapsing one, else the next character.
    fn caret_right(&self, is_extending: bool) -> usize {
        if !is_extending && self.anchor != self.head { self.selection().end } else { next_boundary(&self.text, self.head) }
    }

    /// Moves the caret to `offset`, keeping the anchor when `is_extending`.
    fn move_caret(&mut self, offset: usize, is_extending: bool, context: &mut Context<'_, Self>) {
        let anchor = if is_extending { self.anchor } else { offset };
        self.select(anchor, offset, context);
    }

    /// Returns the changes that can be taken back, or made again, the next one last.
    const fn steps(&self, direction: UndoDirection) -> &Vec<FieldStep> {
        match direction {
            UndoDirection::Undo => &self.done,
            UndoDirection::Redo => &self.undone,
        }
    }

    /// Keeps the replacement of the bytes `replaced` by `inserted`, called `name`, so that it can be taken back; the changes
    /// taken back before it are gone. What an input method composes is one change, however often it is composed anew, and none
    /// when the text ends up as it was.
    fn record_step(&mut self, name: &'static str, replaced: Range<usize>, inserted: &str) {
        self.undone.clear();
        if self.marked.as_ref() == Some(&replaced)
            && let Some(composed) = self.done.last_mut().filter(|step| step.start == replaced.start && step.inserted.len() == replaced.len())
        {
            inserted.clone_into(&mut composed.inserted);
            if composed.inserted == composed.removed {
                self.done.pop();
            }
            return;
        }
        let removed = self.text.get(replaced.clone()).unwrap_or_default().to_owned();
        self.done.push(FieldStep { name, start: replaced.start, removed, inserted: inserted.to_owned(), anchor: self.anchor, head: self.head });
    }

    /// Tells the shell when the field gets or loses the focus, which decides whether the editing commands act on it.
    fn report_focus(&mut self, is_focused: bool, window: &Window, context: &mut Context<'_, Self>) {
        if mem::replace(&mut self.was_focused, is_focused) == is_focused {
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

    /// Deletes the selection, or, when it is empty, the text from the caret to `other`.
    fn delete_to(&mut self, other: usize, context: &mut Context<'_, Self>) {
        let range = if self.anchor == self.head { self.head.min(other)..self.head.max(other) } else { self.selection() };
        self.replace(range, "", "Delete", context);
    }

    /// Replaces the bytes `range` of the text with `text`, leaving the caret after it. When that changes the text it is a step called `name`, and the owner
    /// is told.
    fn replace(&mut self, range: Range<usize>, text: &str, name: &'static str, context: &mut Context<'_, Self>) {
        let typed = one_line(text);
        let start = floor_boundary(&self.text, range.start);
        let end = floor_boundary(&self.text, range.end).max(start);
        if self.text.get(start..end) != Some(typed.as_str()) {
            self.record_step(name, start..end, &typed);
            self.text.replace_range(start..end, &typed);
            context.emit(TextFieldEvent::Changed);
        }
        let caret = start.saturating_add(typed.len());
        self.marked = None;
        self.select(caret, caret, context);
    }

    /// Selects from `anchor` to `head`, shows the caret and redraws.
    fn select(&mut self, anchor: usize, head: usize, context: &mut Context<'_, Self>) {
        self.anchor = floor_boundary(&self.text, anchor);
        self.head = floor_boundary(&self.text, head);
        self.blink.restart(|field: &mut Self| &mut field.blink, context);
        context.notify();
    }

    /// Returns the character boundary nearest to `position`, from the line as last drawn.
    fn offset_at(&self, position: Point<Pixels>) -> Option<usize> {
        let drawn = self.drawn.borrow();
        let (line, bounds) = drawn.as_ref()?;
        Some(floor_boundary(&self.text, line.closest_index_for_x(position.x - bounds.origin.x)))
    }

    /// Returns the UTF-16 position of the byte offset `offset`.
    fn utf16_of(&self, offset: usize) -> usize {
        self.text.get(..floor_boundary(&self.text, offset)).map_or(0, |before| before.encode_utf16().count())
    }

    /// Returns the byte offset of the UTF-16 position `units`, or the text's end past it.
    fn offset_of_utf16(&self, units: usize) -> usize {
        let mut counted = 0;
        for (offset, character) in self.text.char_indices() {
            if counted >= units {
                return offset;
            }
            counted = counted.saturating_add(character.len_utf16());
        }
        self.text.len()
    }
}

impl FieldStep {
    /// Takes the step back in `text`, or makes it again, and returns where the selection then starts and where its caret is.
    fn take(&self, direction: UndoDirection, text: &mut String) -> (usize, usize) {
        let (present, replacement) = match direction {
            UndoDirection::Undo => (&self.inserted, &self.removed),
            UndoDirection::Redo => (&self.removed, &self.inserted),
        };
        text.replace_range(self.start..self.start.saturating_add(present.len()), replacement);
        match direction {
            UndoDirection::Undo => (self.anchor, self.head),
            UndoDirection::Redo => {
                let caret = self.start.saturating_add(replacement.len());
                (caret, caret)
            }
        }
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

/// Returns `text` with its line breaks and tabs turned into spaces, as a one-line field holds it.
fn one_line(text: &str) -> String {
    text.chars().map(|character| if character.is_control() { ' ' } else { character }).collect()
}

/// Returns the character boundary at or before `offset`.
fn floor_boundary(text: &str, offset: usize) -> usize {
    let mut boundary = offset.min(text.len());
    while !text.is_char_boundary(boundary) {
        boundary = boundary.saturating_sub(1);
    }
    boundary
}

/// Returns the start of the character before `offset`.
fn previous_boundary(text: &str, offset: usize) -> usize {
    text.get(..offset).and_then(|before| before.char_indices().next_back()).map_or(0, |(start, _)| start)
}

/// Returns the end of the character after `offset`.
fn next_boundary(text: &str, offset: usize) -> usize {
    text.get(offset..).and_then(|after| after.chars().next()).map_or(text.len(), |character| offset.saturating_add(character.len_utf8()))
}

impl EntityInputHandler for TextField {
    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<String> {
        let start = self.offset_of_utf16(range.start);
        let end = self.offset_of_utf16(range.end).max(start);
        *adjusted = Some(self.utf16_of(start)..self.utf16_of(end));
        self.text.get(start..end).map(ToOwned::to_owned)
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<'_, Self>) -> Option<UTF16Selection> {
        let selection = self.selection();
        Some(UTF16Selection { range: self.utf16_of(selection.start)..self.utf16_of(selection.end), reversed: self.head < self.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<'_, Self>) -> Option<Range<usize>> {
        let marked = self.marked.clone()?;
        Some(self.utf16_of(marked.start)..self.utf16_of(marked.end))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<'_, Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, _: &mut Window, context: &mut Context<'_, Self>) {
        let replaced = range.map(|units| self.offset_of_utf16(units.start)..self.offset_of_utf16(units.end)).or_else(|| self.marked.clone());
        self.replace(replaced.unwrap_or_else(|| self.selection()), text, TYPING, context);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _: &mut Window,
        context: &mut Context<'_, Self>,
    ) {
        let replaced = range.map(|units| self.offset_of_utf16(units.start)..self.offset_of_utf16(units.end)).or_else(|| self.marked.clone());
        let start = replaced.as_ref().map_or_else(|| self.selection().start, |replaced_range| replaced_range.start);
        self.replace(replaced.unwrap_or_else(|| self.selection()), new_text, TYPING, context);
        let end = self.head;
        self.marked = (!new_text.is_empty()).then_some(start..end);
        if let Some(selected) = new_selected_range {
            let base = self.utf16_of(start);
            let anchor = self.offset_of_utf16(base.saturating_add(selected.start)).min(end);
            let head = self.offset_of_utf16(base.saturating_add(selected.end)).min(end);
            self.anchor = anchor;
            self.head = head;
        }
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        element_bounds: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<'_, Self>,
    ) -> Option<Bounds<Pixels>> {
        let drawn = self.drawn.borrow();
        let (line, line_bounds) = drawn.as_ref()?;
        let left = line.x_for_index(self.offset_of_utf16(range_utf16.start));
        let right = line.x_for_index(self.offset_of_utf16(range_utf16.end));
        Some(Bounds::new(point(line_bounds.origin.x + left, element_bounds.origin.y), size(right - left, element_bounds.size.height)))
    }

    fn character_index_for_point(&mut self, position: Point<Pixels>, _: &mut Window, _: &mut Context<'_, Self>) -> Option<usize> {
        let offset = self.offset_at(position)?;
        Some(self.utf16_of(offset))
    }
}

/// What the field's canvas draws.
struct FieldPaint {
    /// The text.
    text: SharedString,
    /// The selected byte range.
    selection: Range<usize>,
    /// The caret's byte offset.
    head: usize,
    /// Whether the caret shows: the field has the focus and the caret is in its shown phase.
    shows_caret: bool,
    /// Whether the field has the focus, so it takes typed text.
    is_focused: bool,
    /// How the caret and the selection are drawn.
    style: TextFieldStyle,
    /// The field's focus handle, for the platform text input.
    focus_handle: FocusHandle,
    /// The field, for the platform text input.
    field: Entity<TextField>,
    /// Where the drawn line is recorded.
    drawn: DrawnLine,
    /// How far the text is scrolled to the left, which drawing adjusts to keep the caret in view.
    scroll_left: Rc<Cell<Pixels>>,
}

impl Render for TextField {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let is_focused = self.focus_handle.is_focused(window);
        self.blink.follow_focus(is_focused, |field: &mut Self| &mut field.blink, context);
        self.report_focus(is_focused, window, context);
        let paint = FieldPaint {
            text: SharedString::from(self.text.clone()),
            selection: self.selection(),
            head: self.head,
            shows_caret: is_focused && self.blink.is_visible(),
            is_focused,
            style: self.style,
            focus_handle: self.focus_handle.clone(),
            field: context.entity(),
            drawn: Rc::clone(&self.drawn),
            scroll_left: Rc::clone(&self.scroll_left),
        };
        div()
            .id("text-field")
            .size_full()
            .track_focus(&self.focus_handle)
            .key_context(KEY_CONTEXT)
            .on_key_down(context.listener(Self::key_down))
            .on_mouse_down(MouseButton::Left, context.listener(Self::pointer_down))
            .child(canvas(|_, _, _| {}, move |bounds, (), paint_window, app| paint_field(&paint, bounds, paint_window, app)).size_full())
    }
}

/// Draws the field's selection, text and caret in `bounds`, and takes typed text while it has the focus.
fn paint_field(paint: &FieldPaint, bounds: Bounds<Pixels>, window: &mut Window, app: &mut App) {
    let text_style = window.text_style();
    let font_size = text_style.font_size.to_pixels(window.rem_size());
    let line_height = text_style.line_height_in_pixels(window.rem_size());
    let line = window.text_system().shape_line(paint.text.clone(), font_size, &[text_style.to_run(paint.text.len())], None);
    let caret_left = line.x_for_index(paint.head);
    paint.scroll_left.set(scroll_to_caret(paint.scroll_left.get(), caret_left, line.width, bounds.size.width - paint.style.caret_width));
    let origin = point(bounds.origin.x - paint.scroll_left.get(), bounds.origin.y + (bounds.size.height - line_height) / 2.0);
    window.with_content_mask(Some(ContentMask { bounds }), |window| {
        if !paint.selection.is_empty() && paint.is_focused {
            let left = line.x_for_index(paint.selection.start);
            let right = line.x_for_index(paint.selection.end);
            window.paint_quad(fill(Bounds::new(point(origin.x + left, origin.y), size(right - left, line_height)), paint.style.selection));
        }
        if let Err(error) = line.paint(origin, line_height, TextAlign::Left, None, window, app) {
            tracing::warn!(%error, "a text field's text could not be painted");
        }
        if paint.shows_caret {
            window.paint_quad(fill(Bounds::new(point(origin.x + caret_left, origin.y), size(paint.style.caret_width, line_height)), paint.style.caret));
        }
    });
    if paint.is_focused {
        window.handle_input(&paint.focus_handle, ElementInputHandler::new(bounds, paint.field.clone()), app);
    }
    *paint.drawn.borrow_mut() = Some((line, Bounds::new(point(origin.x, bounds.origin.y), bounds.size)));
}

/// Returns how far to scroll a text of `text_width` to the left in a field with room for `visible_width`, so that the caret
/// at `caret_left` is in view and no room stays empty while text is hidden at the left: as little away from `scrolled`, how
/// far it is scrolled now, as that takes.
fn scroll_to_caret(scrolled: Pixels, caret_left: Pixels, text_width: Pixels, visible_width: Pixels) -> Pixels {
    let furthest = (text_width - visible_width).max(Pixels::ZERO);
    scrolled.min(caret_left).max(caret_left - visible_width).min(furthest).max(Pixels::ZERO)
}

#[cfg(test)]
#[path = "../tests/unit/text_field.rs"]
mod tests;
