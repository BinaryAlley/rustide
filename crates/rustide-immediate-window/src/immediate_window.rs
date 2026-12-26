//! The [`ImmediateWindow`] type and its registration (specs/debugger/immediate.md).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, ElementInputHandler, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Pixels, Point, Render, Styled as _, Subscription, Window, WindowId, canvas, div, point, px,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOrigin, Guarded};
use rustide_editor::{character_length_after, character_length_before, text_columns, word_deletion_length_after, word_step_before};
use rustide_editor_view::CompletedWordPlace;
use rustide_user_interface::{
    ActiveTheme, AgentPermissions, CaretBlink, CommandDispatcher, DefaultPlace, DockingService, GroupPlace, MenuPopup, MenuPopupEvent, OutputReading,
    READ_PROGRAM_OUTPUT, RegistrationError, StatePart, StateRegistry, StatusMessage, TextGeometry, TextKey, ToolWindowEntry, ToolWindowHistory, ToolWindowId,
    TypingReceiver, VisibleRows, is_context_menu_key, menu_rows_state, register_tool_window, text_key, to_count, tool_window,
};
use rustide_workspace::OUTPUT_TAB_SIZE;
use serde_json::{Map, Value, json};

use crate::{
    immediate_service::{DeletedSide, ImmediateService},
    sheet::{Sheet, SheetLine},
    sheet_pointer::PointerDrag,
    window_commands::{
        CANCEL_EVALUATION, CLEAR_LAST_LINE, CLOSE_LIST, COPY, CUT, IMMEDIATE_KEY_CONTEXT, NEXT_INPUT, OPEN_LIST_KEY_CONTEXT, PASTE, PREVIOUS_INPUT,
        RUN_LAST_LINE, SELECT_ALL, context_menu, register_commands,
    },
};

/// The Immediate window's tool window identifier.
pub const IMMEDIATE_WINDOW: ToolWindowId = ToolWindowId::new("immediate");

/// Where its tab stands among those below the documents.
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(170));

/// The rows of the Edit menu that act on the text while the window is in use (MENUBAR-030).
const EDIT_COMMANDS: &[(CommandId, CommandId)] = &[
    (CommandId::new("edit.cut"), CUT),
    (CommandId::new("edit.copy"), COPY),
    (CommandId::new("edit.paste"), PASTE),
    (CommandId::new("edit.select-all"), SELECT_ALL),
];

/// What the step of Backspace and Delete is called (UNDOREDO-030).
const DELETE: &str = "Delete";

/// What the step of Ctrl+Backspace and Ctrl+Delete is called.
const DELETE_WORD: &str = "Delete Word";

/// What the state `debug.immediate` holds, for whoever reads it.
const STATE_DESCRIPTION: &str = "The Immediate window: what was run in the paused program and the answers, as lines with their text, their kind (input, answer, error for the debugger's words when it refused, or message for a sentence of Rustide's own), the number of the input that they belong to and whether that came from an AI agent. Also the number of all lines and of the older ones that are not kept, the text of the last line, which the user types in, whether an answer is awaited, and the context menu. The user also reads completionList, the list of names that is open in the last line, or null; AI agents have no part in that. What the program holds is kept from AI agents without a permission: withheld says so instead and names it.";

/// Adds the Immediate window to `app`: its commands, the state `debug.immediate`, and the tool window in `docking`, which Debug > Windows > Immediate shows.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_immediate_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let service = app.new(ImmediateService::new);
    register_commands(app, &service)?;
    let window = app.new(|context| ImmediateWindow::new(&service, docking, context));
    let shown = window.clone();
    StateRegistry::register_long(app, "debug.immediate", STATE_DESCRIPTION, Rc::new(move |reader_app, part| shown.read(reader_app).state(part, reader_app)))
        .map_err(|id| RegistrationError::DuplicateState { id })?;
    let history = ToolWindowHistory::new(&service, ImmediateService::line_history, ImmediateService::take_line_steps);
    let entry =
        tool_window(ToolWindowEntry::new("Immediate Window", &window, app), PLACE).closed_at_first().with_edit_commands(EDIT_COMMANDS).with_history(history);
    let show_command = Command::new(CommandId::new("view.immediate"), "Immediate")
        .with_icon("immediate-window")
        .with_shortcut("Ctrl+D, I")
        .with_more_shortcuts(&["Ctrl+Alt+I"]);
    register_tool_window(app, docking, IMMEDIATE_WINDOW, entry, show_command)?;
    Ok(())
}

/// The Immediate window. Its text belongs to the [`ImmediateService`], so the window only draws that and turns the mouse and the keys into changes of it.
#[derive(Debug)]
pub(crate) struct ImmediateWindow {
    /// The text and what is run.
    pub(crate) service: Entity<ImmediateService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The focus handle of the window.
    pub(crate) focus_handle: FocusHandle,
    /// Where the rows and columns were drawn last.
    pub(crate) geometry: Option<TextGeometry>,
    /// What the pointer drags.
    pub(crate) drag: Option<PointerDrag>,
    /// The part of a column that the wheel has turned and that is not scrolled yet.
    pub(crate) wheel_columns: f32,
    /// The blinking of the caret.
    pub(crate) caret_blink: CaretBlink,
    /// Gets what is typed.
    typing_receiver: Entity<TypingReceiver>,
    /// Where a context menu was asked for. It is opened at the next render, once a press has given the window the focus.
    pub(crate) pending_context_menu: Option<Point<Pixels>>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Tells when the window loses the keyboard, with the operating system's window that it is for.
    keyboard_loss: Option<(WindowId, Subscription)>,
    /// The subscriptions to the text and the theme.
    _subscriptions: [Subscription; 2],
}

impl ImmediateWindow {
    /// Creates the window that shows the text of `service`.
    fn new(service: &Entity<ImmediateService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe(service, |_, _, observer_context| observer_context.notify()),
            context.observe_global::<ActiveTheme>(|_, observer_context| observer_context.notify()),
        ];
        let typed_into = service.clone();
        let typing_receiver = context.new(|_| TypingReceiver::new(move |text, app| type_text(&typed_into, text, app)));
        Self {
            service: service.clone(),
            docking: docking.clone(),
            focus_handle: context.focus_handle(),
            geometry: None,
            drag: None,
            wheel_columns: 0.0,
            caret_blink: CaretBlink::default(),
            typing_receiver,
            pending_context_menu: None,
            context_menu: None,
            keyboard_loss: None,
            _subscriptions: subscriptions,
        }
    }

    /// Changes where the caret is, what is selected or what is on the screen, and shows the caret at once.
    pub(crate) fn change_reading(&mut self, context: &mut Context<'_, Self>, change: impl FnOnce(&mut OutputReading, &Sheet)) {
        self.service.update(context, |service, service_context| service.change_reading(change, service_context));
        self.caret_blink.restart(|this| &mut this.caret_blink, context);
    }

    /// Handles a key pressed in the window. Enter runs the last line wherever the caret is; Up and Down go through the history in the last line, and move the
    /// caret above it (IMMEDIATE-003, IMMEDIATE-006). Everything else is as in the editor.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        let (keystroke, modifiers) = (&event.keystroke, event.keystroke.modifiers);
        if is_context_menu_key(keystroke) {
            self.pending_context_menu = Some(self.caret_position(context));
            context.notify();
            context.stop_propagation();
            return;
        }
        if modifiers.alt || modifiers.platform || modifiers.function {
            return;
        }
        let service = self.service.read(context);
        let is_in_last_line = service.reading().caret(service.sheet()).line == service.sheet().last_index();
        match (keystroke.key.as_str(), modifiers.control, modifiers.shift) {
            ("enter", false, _) => Self::run_command(RUN_LAST_LINE, context),
            ("escape", false, false) if service.completion.is_awaited() => Self::run_command(CLOSE_LIST, context),
            ("escape", false, false) if service.is_evaluating() => Self::run_command(CANCEL_EVALUATION, context),
            ("escape", false, false) if !service.sheet().last_line().is_empty() => Self::run_command(CLEAR_LAST_LINE, context),
            ("up", false, false) if is_in_last_line => Self::run_command(PREVIOUS_INPUT, context),
            ("down", false, false) if is_in_last_line => Self::run_command(NEXT_INPUT, context),
            ("backspace", true, false) => self.delete(DeletedSide::Before, DELETE_WORD, |before| word_step_before(before.chars().rev()), context),
            ("backspace", false, _) => self.delete(DeletedSide::Before, DELETE, |before| character_length_before(before.chars().rev()), context),
            ("delete", true, false) => self.delete(DeletedSide::After, DELETE_WORD, |after| word_deletion_length_after(after.chars()), context),
            ("delete", false, false) => self.delete(DeletedSide::After, DELETE, |after| character_length_after(after.chars()), context),
            _ => match text_key(keystroke, self.visible_rows(context)) {
                Some(TextKey::Move { movement, extends }) => self.change_reading(context, |reading, sheet| reading.move_caret(movement, extends, sheet)),
                Some(TextKey::Scroll(rows)) => self.change_reading(context, |reading, sheet| reading.scroll_by(f64::from(rows), 0, sheet)),
                Some(TextKey::Open) | None => return,
            },
        }
        context.stop_propagation();
    }

    /// Runs `command` after this update, which menus and agents run too (AGENTS.md rule 22).
    fn run_command(command: CommandId, context: &mut Context<'_, Self>) {
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(command, &CommandArguments::default(), app);
            tracing::debug!(%command, ?outcome, "a key of the Immediate window");
        });
    }

    /// Deletes in the last line, on `side` of the caret as much as `length_of` says, unless text is selected there, as a step called `name`.
    fn delete(&mut self, side: DeletedSide, name: &'static str, length_of: fn(&str) -> usize, context: &mut Context<'_, Self>) {
        self.service.update(context, |service, service_context| service.delete(side, name, length_of, service_context));
        self.caret_blink.restart(|this| &mut this.caret_blink, context);
    }

    /// Returns which rows can be seen whole.
    fn visible_rows(&self, app: &App) -> VisibleRows {
        let service = self.service.read(app);
        let scroll = service.reading().scroll(service.sheet());
        let cut_count = usize::from(scroll.hidden_part > 0.0);
        let rows = self.geometry.map_or(1.0, |geometry| geometry.viewport().rows);
        let count = to_count((rows + scroll.hidden_part).floor()).saturating_sub(cut_count).max(1);
        VisibleRows { first: scroll.line.saturating_add(cut_count), count }
    }

    /// Returns where the context menu opens with a key: below the caret, or in the upper left corner when the caret is not in view.
    fn caret_position(&self, app: &App) -> Point<Pixels> {
        let Some(geometry) = self.geometry else { return Point::default() };
        let service = self.service.read(app);
        let (sheet, reading) = (service.sheet(), service.reading());
        let (caret, scroll) = (reading.caret(sheet), reading.scroll(sheet));
        let left = geometry.caret_in(caret.offset, sheet.text_at(caret.line), scroll).filter(|_| reading.visible_lines(sheet).contains(&caret.line));
        let below = |across: f32| geometry.area.origin + point(px(across), px(geometry.row_top(caret.line, scroll) + geometry.row_height));
        left.map_or(geometry.area.origin, below)
    }

    /// Closes the completion list, or gives up the one that is awaited, whenever the sheet loses the keyboard from now on (IMMEDIATE-034).
    fn follow_keyboard_loss(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let id = window.window_handle().window_id();
        if self.keyboard_loss.as_ref().is_none_or(|(followed, _)| *followed != id) {
            let loss = context.on_blur(&self.focus_handle, window, |this, _, blur_context| {
                this.service.update(blur_context, ImmediateService::close_completion);
            });
            self.keyboard_loss = Some((id, loss));
        }
    }

    /// Returns the open completion list at its word in the last line, or `None` while none is open, the line is not in view, or nothing was drawn yet.
    fn render_completion_list(&self, window: &Window, app: &App) -> Option<AnyElement> {
        let geometry = self.geometry?;
        let service = self.service.read(app);
        let (list, word) = service.open_completion_list()?;
        let (sheet, reading) = (service.sheet(), service.reading());
        let index = sheet.last_index();
        if !reading.visible_lines(sheet).contains(&index) {
            return None;
        }
        let scroll = reading.scroll(sheet);
        let column = text_columns(sheet.last_line().get(..word.start).unwrap_or_default(), OUTPUT_TAB_SIZE);
        let line_top = geometry.area.top() + px(geometry.row_top(index, scroll));
        let place = CompletedWordPlace {
            left: geometry.area.left() + px(geometry.column_left(column, scroll)),
            line_top,
            line_bottom: line_top + px(geometry.row_height),
            area_bottom: geometry.area.bottom(),
            scale: 1.0,
        };
        Some(list.render(place, &ActiveTheme::of(app), window, app))
    }

    /// Opens the context menu at `position` in the window (IMMEDIATE-009).
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let popup = context.new(|popup_context| MenuPopup::new(context_menu(), position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.context_menu = None;
                popup_context.notify();
            }
        });
        self.context_menu = Some((popup, subscription));
    }

    /// Returns what a person sees of the window, with the lines of `part` (IMMEDIATE-021). What the program holds is withheld from an agent that may not read
    /// what a program writes, with every number that tells how much there is (IMMEDIATE-023).
    fn state(&self, part: StatePart, app: &App) -> Value {
        let mut state = Map::new();
        state.insert("isShown".to_owned(), json!(self.docking.read(app).is_shown(IMMEDIATE_WINDOW)));
        if let Err(withheld) = AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT) {
            state.insert("withheld".to_owned(), json!(withheld));
            return Value::Object(state);
        }
        let service = self.service.read(app);
        let sheet = service.sheet();
        state.insert("lines".to_owned(), Value::Array(part.read_items(sheet.lines_from(part.start()).map(line_state))));
        state.insert("lineCount".to_owned(), json!(sheet.last_index()));
        state.insert("firstLine".to_owned(), json!(part.start()));
        state.insert("removedLineCount".to_owned(), json!(sheet.removed_count()));
        state.insert("lastLine".to_owned(), json!(sheet.last_line()));
        state.insert("isEvaluating".to_owned(), json!(service.is_evaluating()));
        // An agent is not even told that there is no list (IMMEDIATE-036).
        if !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            state.insert("completionList".to_owned(), service.completion_state());
        }
        state.insert("contextMenu".to_owned(), menu_rows_state(&context_menu(), app));
        state.insert("isContextMenuOpen".to_owned(), json!(self.context_menu.is_some()));
        Value::Object(state)
    }
}

impl Focusable for ImmediateWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ImmediateWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        self.caret_blink.follow_focus(self.focus_handle.is_focused(window), |this| &mut this.caret_blink, context);
        self.follow_keyboard_loss(window, context);
        let is_list_open = self.service.read(context).completion.is_open();
        let (view, receiver, typed_in) = (context.entity(), self.typing_receiver.clone(), self.focus_handle.clone());
        // What is visible depends on the size of the text area, which is known once the window is laid out.
        let text = canvas(
            move |bounds, text_window, app| {
                let mut drawn = view.update(app, |this, text_context| this.render_text(bounds, text_window, text_context));
                drawn.prepaint_as_root(bounds.origin, bounds.size.into(), text_window, app);
                drawn
            },
            move |bounds, mut drawn, text_window, app| {
                text_window.handle_input(&typed_in, ElementInputHandler::new(bounds, receiver), app);
                drawn.paint(text_window, app);
            },
        );
        div()
            .id("immediate-window")
            .key_context(if is_list_open { OPEN_LIST_KEY_CONTEXT } else { IMMEDIATE_KEY_CONTEXT })
            .track_focus(&self.focus_handle)
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(text.size_full())
            .children(self.render_completion_list(window, context))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Puts `text`, which was typed, into the sheet of `service`. When the sheet cannot have it, the status bar says why.
fn type_text(service: &Entity<ImmediateService>, text: &str, app: &mut App) {
    if let Err(reason) = service.update(app, |typed_into, context| typed_into.type_text(text, context)) {
        StatusMessage::set_guarded(app, Guarded::new(reason, Some(&READ_PROGRAM_OUTPUT)));
    }
}

/// Returns `line` as state.
fn line_state(line: &SheetLine) -> Value {
    json!({"text": line.text, "kind": line.kind.name(), "input": line.input.number, "isFromAgent": line.input.is_from_agent})
}
