//! Dragging selected text with the mouse (specs/editor/text-drag.md): the [`TextDrag`] that the editor of a document has while the button is down
//! on selected text, and what it draws. The drop itself runs a command, as every action of the mouse does (AGENTS.md rule 22).

use std::{iter, path::PathBuf, rc::Rc};

use gpui::{
    AnyElement, App, Context, CursorStyle, Div, Entity, InteractiveElement as _, IntoElement as _, Modifiers, ModifiersChangedEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled as _, WeakEntity, Window, canvas, div, px,
};
use rustide_commands::CommandArguments;
use rustide_editor::{EditorModel, Selection, Selections, TextTransfer};
use rustide_text::{ByteOffset, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{
    ACTIVATE_DOCUMENT, CommandDispatcher, DRAG_THRESHOLD, DocumentVisibility, TextDropArea, cancellable_pointer_capture, copy_badge, document_tab_at,
    text_drop_area_at, to_color,
};
use serde_json::{Value, json};

use crate::{
    EditorView,
    editor_commands::document_editor,
    editor_frame::{is_selected_at, shown_cell},
    editor_geometry::{EditorGeometry, to_float},
    editor_view::report,
    followed_settings::EditorSwitch,
    split_editor::{EditorSplit, SplitPane, arguments_for},
    text_drop::MOVE_SELECTION,
};

/// Selected text on which the left button is down, from the press to the release. The editor of the document has it, also for text of the peek view in it. It
/// never holds the text, which may be a whole large file (TEXTDRAG-015).
#[derive(Debug, Clone)]
pub(crate) struct TextDrag {
    /// Whose text it is.
    source: DragSource,
    /// The editor that the text is from, when it is that of another document (TEXTDRAG-034).
    origin: Option<WeakEntity<EditorView>>,
    /// Where the button was pressed in the window.
    pressed_at: Point<Pixels>,
    /// What the press comes to when the pointer does not move.
    click: SelectionClick,
    /// What the editor that the text is from was like at the press. The drag is over when that changes.
    basis: DragBasis,
    /// Where the text is, once the pointer has moved far enough to take it along.
    moving: Option<MovingText>,
}

/// What a drag relies on: the places that it knows are of these texts, in these panes (TEXTDRAG-014).
#[derive(Debug, Clone, PartialEq, Eq)]
struct DragBasis {
    /// The version of the text of the document.
    document: Option<TextVersion>,
    /// The version of the text of the peek view, when the text is from there.
    peek_view: Option<TextVersion>,
    /// What is selected in the text that is dragged from. Copies of selections share them, so that this costs the same for many.
    selections: Option<Selections>,
    /// The pane with the focus of a split editor.
    focused_pane: Option<SplitPane>,
}

/// Whose text is dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DragSource {
    /// The document's own.
    Document,
    /// That of the peek view in the document, which is read-only.
    PeekView,
    /// That of another document, over whose tab the text came here (TEXTDRAG-034).
    OtherDocument,
}

impl DragSource {
    /// Returns what the state calls the source.
    const fn name(self) -> &'static str {
        match self {
            Self::Document => "document",
            Self::PeekView => "peekView",
            Self::OtherDocument => "otherDocument",
        }
    }

    /// Returns what becomes of the text when it is dropped while `modifiers` are held (TEXTDRAG-011). Out of the peek view it is always copied (TEXTDRAG-031).
    const fn transfer_with(self, modifiers: Modifiers) -> TextTransfer {
        match self {
            Self::Document | Self::OtherDocument if !modifiers.control => TextTransfer::Move,
            Self::Document | Self::OtherDocument | Self::PeekView => TextTransfer::Copy,
        }
    }
}

/// What a press on selected text does when it is released without having moved (TEXTDRAG-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SelectionClick {
    /// It puts the caret there.
    PlacesCaret,
    /// It goes to the definition of the name there.
    GoesToDefinition,
}

/// Text that the pointer takes along.
#[derive(Debug, Clone, Copy, PartialEq)]
struct MovingText {
    /// Where the pointer is in the window.
    pointer: Point<Pixels>,
    /// The pane that the pointer was over last, which scrolls when the pointer goes beyond its edges.
    pane: Option<SplitPane>,
    /// The place in the text under the pointer.
    under_pointer: Option<DropPlace>,
    /// The same when the text can be dropped there, and `None` otherwise.
    place: Option<DropPlace>,
    /// What becomes of the text.
    transfer: TextTransfer,
    /// The name of what takes the text where the pointer is, outside of the editor (TEXTDRAG-033).
    drop_area: Option<&'static str>,
}

/// A place that text can be dropped at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DropPlace {
    /// The pane of a split editor, or `None` while the editor is one pane.
    pane: Option<SplitPane>,
    /// The offset in the text.
    offset: ByteOffset,
}

/// The pane that the pointer is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PaneUnderPointer {
    /// Which one of a split editor, or `None` while the editor is one pane.
    pane: Option<SplitPane>,
}

/// What the end of a drag comes to. It is done once nothing of the editor is being changed.
enum DragEnd {
    /// The press was a click in the text of the editor, at a place in the window.
    Click(Entity<EditorView>, Point<Pixels>, SelectionClick),
    /// The text is dropped by the command with these arguments.
    Drop(CommandArguments),
    /// This text is dropped on what takes it, and the editor keeps it (TEXTDRAG-033).
    Take(Rc<TextDropArea>, String),
    /// The drag goes on in another document (TEXTDRAG-034).
    Carry(Box<CarriedDrag>),
}

/// A drag that goes on in another document, whose tab the pointer has come to (TEXTDRAG-034).
struct CarriedDrag {
    /// The drag as it was in the document that it leaves.
    drag: TextDrag,
    /// The editor that it leaves.
    from: Entity<EditorView>,
    /// The path of the document that it goes on in.
    to: PathBuf,
}

impl EditorView {
    /// Takes the press `event` in the text when it is one on a selected character that may become a drag, and returns whether it did (TEXTDRAG-001,
    /// TEXTDRAG-003).
    pub(crate) fn press_selected_text(&mut self, event: &MouseDownEvent, context: &mut Context<'_, Self>) -> bool {
        let is_plain = event.click_count == 1 && !event.modifiers.shift && !event.modifiers.alt;
        if !is_plain || !self.followed_settings.is_on(EditorSwitch::DragAndDropTextEditing) || !self.is_on_selected_text(event.position) {
            return false;
        }
        let goes_to_definition = Self::is_go_to_definition_click(event.modifiers, context) && self.language_document().is_some();
        let click = if goes_to_definition { SelectionClick::GoesToDefinition } else { SelectionClick::PlacesCaret };
        let pressed_at = event.position;
        if let Some(host) = self.embedding.host() {
            let own_model = self.model();
            host.update(context, |view, host_context| {
                let basis = view.drag_basis(own_model);
                view.text_drag = Some(TextDrag { source: DragSource::PeekView, origin: None, pressed_at, click, basis, moving: None });
                host_context.notify();
            });
        } else {
            let basis = self.drag_basis(None);
            self.text_drag = Some(TextDrag { source: DragSource::Document, origin: None, pressed_at, click, basis, moving: None });
            context.notify();
        }
        true
    }

    /// Returns whether a selected character is drawn at `position` in the window.
    fn is_on_selected_text(&self, position: Point<Pixels>) -> bool {
        let (Some(model), Some(geometry), Some(bounds)) = (self.model(), self.geometry, self.text_bounds.get()) else { return false };
        let (local_x, local_y) = (f32::from(position.x - bounds.origin.x), f32::from(position.y - bounds.origin.y));
        let display = model.outlining().display_map();
        let row = geometry.place_at(display, local_y, self.scroll_top).row;
        let row_top = geometry.y_of_shown_row(display, row, self.scroll_top);
        // The empty room below the last row counts as that row for a click, but nothing is drawn there.
        let is_in_row = local_y >= row_top && local_y < row_top + geometry.line_height;
        is_in_row && is_selected_at(model, (display.line_of_row(row), geometry.column_under(local_x, self.scroll_left)))
    }

    /// Returns what a drag relies on right now. `peek_view` has the text of the peek view when the text is from there.
    fn drag_basis(&self, peek_view: Option<&EditorModel>) -> DragBasis {
        DragBasis {
            document: self.model().map(EditorModel::version),
            peek_view: peek_view.map(EditorModel::version),
            selections: peek_view.or_else(|| self.model()).map(|source| source.selections().clone()),
            focused_pane: self.split().map(EditorSplit::focused),
        }
    }

    /// Returns the drag while what it relies on is as it was at the press: the texts, what is selected, the panes, the keyboard, the setting, and the document
    /// on the screen (TEXTDRAG-014, TEXTDRAG-043).
    fn current_text_drag(&self, app: &App) -> Option<&TextDrag> {
        let drag = self.text_drag.as_ref()?;
        let basis = match drag.source {
            DragSource::Document => self.drag_basis(None),
            DragSource::PeekView if self.has_keyboard_inside() => self.drag_basis(self.embedded()?.editor.read(app).model()),
            DragSource::PeekView => return None,
            DragSource::OtherDocument => drag.origin.as_ref()?.upgrade()?.read(app).drag_basis(None),
        };
        let is_wanted = self.visibility() == DocumentVisibility::Shown && self.followed_settings.is_on(EditorSwitch::DragAndDropTextEditing);
        (is_wanted && drag.basis == basis).then_some(drag)
    }

    /// Takes the drag out of the editor, which is drawn anew then, and returns it unless it is over already.
    fn take_text_drag(&mut self, context: &mut Context<'_, Self>) -> Option<TextDrag> {
        let current = self.current_text_drag(context).cloned();
        if self.text_drag.take().is_some() {
            context.notify();
        }
        current
    }

    /// Ends the drag without doing anything (TEXTDRAG-014).
    fn give_up_text_drag(&mut self, context: &mut Context<'_, Self>) {
        self.text_drag = None;
        context.notify();
    }

    /// Follows the pointer with the button down: takes the text along once the pointer has moved far enough, scrolls near the edges, and finds the place
    /// under the pointer (TEXTDRAG-001, TEXTDRAG-012, TEXTDRAG-013), or what takes the text there (TEXTDRAG-033). Over the tab of another document the drag
    /// leaves this one (TEXTDRAG-034).
    fn move_text_drag(&mut self, event: &MouseMoveEvent, window: &Window, context: &mut Context<'_, Self>) -> Option<DragEnd> {
        let mut drag = self.take_text_drag(context)?;
        if event.pressed_button != Some(MouseButton::Left) {
            // The button was let go where the window did not hear of it.
            return drag.moving.is_none().then(|| self.click_of(&drag, context))?;
        }
        if drag.moving.is_some() || is_far(drag.pressed_at, event.position) {
            let last_pane = drag.moving.map_or_else(|| self.held_pane(), |moving| moving.pane);
            if let Some(area) = text_drop_area_at(event.position, None, window, context) {
                let (transfer, drop_area) = (TextTransfer::Copy, Some(area.name()));
                drag.moving = Some(MovingText { pointer: event.position, pane: last_pane, under_pointer: None, place: None, transfer, drop_area });
                self.text_drag = Some(drag);
                return None;
            }
            if let Some(to) = self.other_document_at(event.position, drag.source, context) {
                let transfer = drag.source.transfer_with(event.modifiers);
                drag.moving = Some(MovingText { pointer: event.position, pane: None, under_pointer: None, place: None, transfer, drop_area: None });
                return Some(DragEnd::Carry(Box::new(CarriedDrag { drag, from: context.entity(), to })));
            }
            let pane = self.pane_at(event.position).map_or(last_pane, |under| under.pane);
            self.in_pane(pane, |view| view.scroll_near_edges(event.position));
            let under_pointer = self.place_under(event.position);
            let transfer = drag.source.transfer_with(event.modifiers);
            let place = under_pointer.filter(|place| self.can_drop(*place, drag.source, transfer));
            drag.moving = Some(MovingText { pointer: event.position, pane, under_pointer, place, transfer, drop_area: None });
        }
        self.text_drag = Some(drag);
        None
    }

    /// Returns the path of the document whose tab is at `position` in the window, when text of `source` can go on into it: any but this one (TEXTDRAG-034).
    fn other_document_at(&self, position: Point<Pixels>, source: DragSource, app: &App) -> Option<PathBuf> {
        if source == DragSource::PeekView {
            return None;
        }
        document_tab_at(position, app).filter(|path| path != self.file_path())
    }

    /// Goes on with `drag`, which comes from the editor `from` of another document (TEXTDRAG-034). Text that comes back to its own document is its own again.
    fn take_carried_drag(&mut self, mut drag: TextDrag, from: &Entity<Self>, context: &mut Context<'_, Self>) {
        let origin = drag.origin.take().unwrap_or_else(|| from.downgrade());
        if origin == context.weak_entity() {
            drag.source = DragSource::Document;
        } else {
            drag.source = DragSource::OtherDocument;
            drag.origin = Some(origin);
        }
        self.text_drag = Some(drag);
        context.notify();
    }

    /// Ends the drag with the release `event`: returns the click that it was, or the command that drops the text, or `None` where nothing can be dropped
    /// (TEXTDRAG-002, TEXTDRAG-011, TEXTDRAG-014, TEXTDRAG-033).
    fn release_text_drag(&mut self, event: &MouseUpEvent, window: &Window, context: &mut Context<'_, Self>) -> Option<DragEnd> {
        let drag = self.take_text_drag(context)?;
        if drag.moving.is_none() && !is_far(drag.pressed_at, event.position) {
            return self.click_of(&drag, context);
        }
        if let Some(area) = text_drop_area_at(event.position, None, window, context) {
            return Some(DragEnd::Take(area, self.dragged_text(&drag, context)?));
        }
        let transfer = drag.source.transfer_with(event.modifiers);
        let place = self.place_under(event.position).filter(|place| self.can_drop(*place, drag.source, transfer))?;
        let arguments = match drag.source {
            DragSource::Document => arguments_for(self),
            // Without a path the text is taken from what has the keyboard, which is the peek view.
            DragSource::PeekView => CommandArguments::default().with("toPath", self.file_path().to_string_lossy()),
            DragSource::OtherDocument => arguments_for(drag.origin?.upgrade()?.read(context)).with("toPath", self.file_path().to_string_lossy()),
        };
        let copy = if transfer == TextTransfer::Copy { "true" } else { "false" };
        let arguments = arguments.with("offset", place.offset.get().to_string()).with("copy", copy);
        Some(DragEnd::Drop(match place.pane {
            Some(pane) => arguments.with("pane", pane.name()),
            None => arguments,
        }))
    }

    /// Returns the text that `drag` takes along, as Copy takes it.
    fn dragged_text(&self, drag: &TextDrag, app: &App) -> Option<String> {
        let origin = drag.origin.as_ref().and_then(WeakEntity::upgrade);
        let model = match drag.source {
            DragSource::Document => self.model(),
            DragSource::PeekView => self.embedded()?.editor.read(app).model(),
            DragSource::OtherDocument => origin.as_ref()?.read(app).model(),
        };
        model.map(|dragged_from| dragged_from.copy().text)
    }

    /// Returns the click that a press which did not move comes to.
    fn click_of(&self, drag: &TextDrag, context: &Context<'_, Self>) -> Option<DragEnd> {
        let editor = match drag.source {
            DragSource::Document => context.entity(),
            DragSource::PeekView => self.embedded()?.editor.clone(),
            // The pointer has moved to get here, so this was no click.
            DragSource::OtherDocument => return None,
        };
        Some(DragEnd::Click(editor, drag.pressed_at, drag.click))
    }

    /// Clicks selected text at `position` in the window, now that the button is let go there (TEXTDRAG-002).
    fn click_selected_text(&mut self, position: Point<Pixels>, click: SelectionClick, context: &mut Context<'_, Self>) {
        let result = match click {
            SelectionClick::GoesToDefinition => self.click_to_definition(position, context),
            SelectionClick::PlacesCaret => {
                self.click_count = self.click_count.saturating_add(1);
                self.offset_at(position).map_or(Ok(()), |offset| self.set_selection(Selection::caret(offset), context))
            }
        };
        if let Err(message) = result {
            report(context, message);
        }
    }

    /// Takes a change of the keys that are held: Ctrl copies (TEXTDRAG-011).
    fn change_drag_modifiers(&mut self, event: &ModifiersChangedEvent, _: &mut Window, context: &mut Context<'_, Self>) {
        let Some(mut drag) = self.take_text_drag(context) else { return };
        // What is outside of the editor always gets a copy.
        if let Some(moving) = drag.moving.as_mut().filter(|moving| moving.drop_area.is_none()) {
            moving.transfer = drag.source.transfer_with(event.modifiers);
            moving.place = moving.under_pointer.filter(|place| self.can_drop(*place, drag.source, moving.transfer));
        }
        self.text_drag = Some(drag);
    }

    /// Returns whether text of `source` can be dropped at `place`: anywhere but in the selection that it is (TEXTDRAG-022).
    fn can_drop(&self, place: DropPlace, source: DragSource, transfer: TextTransfer) -> bool {
        match source {
            DragSource::Document => self.model().is_some_and(|model| !model.is_in_selection(place.offset, transfer)),
            DragSource::PeekView | DragSource::OtherDocument => true,
        }
    }

    /// Does `work` with the editor's own fields about `pane`, as drawing the panes does.
    fn in_pane<Output>(&mut self, pane: Option<SplitPane>, work: impl FnOnce(&mut Self) -> Output) -> Output {
        let is_other = pane != self.held_pane();
        if is_other {
            self.exchange_panes();
        }
        let result = work(self);
        if is_other {
            self.exchange_panes();
        }
        result
    }

    /// Returns the pane whose text area or margins `position` in the window is in.
    fn pane_at(&mut self, position: Point<Pixels>) -> Option<PaneUnderPointer> {
        let held = self.held_pane();
        let other = held.map(|pane| PaneUnderPointer { pane: Some(pane.other()) });
        let mut panes = iter::once(PaneUnderPointer { pane: held }).chain(other);
        panes.find(|under| self.in_pane(under.pane, |view| view.text_bounds.get().is_some_and(|bounds| bounds.contains(&position))))
    }

    /// Returns the place in the text under `position` in the window, or `None` where there is no text of the document.
    fn place_under(&mut self, position: Point<Pixels>) -> Option<DropPlace> {
        let pane = self.pane_at(position)?.pane;
        self.in_pane(pane, |view| view.offset_to_drop_at(position)).map(|offset| DropPlace { pane, offset })
    }

    /// Returns the offset where text goes that is dropped at `position` in the text area: where a click would put the caret, or the beginning of the row in
    /// the margins (TEXTDRAG-012). Over a sticky line that is in the line, whatever it covers (TEXTDRAG-016). `None` in the room of the peek view
    /// (TEXTDRAG-031).
    fn offset_to_drop_at(&self, position: Point<Pixels>) -> Option<ByteOffset> {
        if let Some(offset) = self.offset_in_sticky_line(position) {
            return Some(offset);
        }
        let (geometry, bounds) = (self.geometry?, self.text_bounds.get()?);
        if self.is_in_embedded_room(position) {
            return None;
        }
        if f32::from(position.x - bounds.origin.x) >= geometry.text_left {
            return self.offset_at(position);
        }
        self.model()?.snapshot().line_start(self.line_at(position)?)
    }

    /// Returns whether `position` in the window is in the room of the editor embedded in this one.
    fn is_in_embedded_room(&self, position: Point<Pixels>) -> bool {
        let (Some(geometry), Some(bounds)) = (self.geometry, self.text_bounds.get()) else { return false };
        let local_y = f32::from(position.y - bounds.origin.y);
        self.drawn_room(&geometry).is_some_and(|room| local_y >= room.top && local_y < room.top + room.height)
    }

    /// Scrolls a row when `position` is near the upper or the lower edge of the text area or beyond it, and a column when it is near the left or the right
    /// edge of the text, to the right no further than the widest line reaches (TEXTDRAG-013).
    fn scroll_near_edges(&mut self, position: Point<Pixels>) {
        let (Some(geometry), Some(bounds)) = (self.geometry, self.text_bounds.get()) else { return };
        let is_over_text_area = bounds.contains(&position);
        if is_over_text_area && self.is_in_embedded_room(position) {
            return;
        }
        let margin = px(geometry.line_height / 2.0);
        let top = if position.y < bounds.top() + margin {
            self.scroll_top - 1.0
        } else if position.y > bounds.bottom() - margin {
            self.scroll_top + 1.0
        } else {
            self.scroll_top
        };
        let column = px(geometry.character_width);
        let left = if is_over_text_area && position.x < bounds.left() + px(geometry.text_left) + column {
            self.scroll_left - 1.0
        } else if is_over_text_area && position.x > bounds.right() - column {
            // One column more than the widest line has, for the caret at its end.
            let columns = self.model().map_or(0, EditorModel::widest_columns).saturating_add(1);
            let furthest = to_float(columns.saturating_sub(self.shown_columns().unwrap_or(columns)));
            (self.scroll_left + 1.0).min(furthest.max(self.scroll_left))
        } else {
            self.scroll_left
        };
        if top.to_bits() != self.scroll_top.to_bits() || left.to_bits() != self.scroll_left.to_bits() {
            self.scroll_to(top, left);
        }
    }

    /// Returns `root`, what the whole editor is drawn in, listening to the keys that are pressed and let go during a drag, wherever in it the focus is.
    pub(crate) fn with_drag_keys(&self, root: Div, context: &Context<'_, Self>) -> Div {
        if self.text_drag.is_some() { root.on_modifiers_changed(context.listener(Self::change_drag_modifiers)) } else { root }
    }

    /// Returns what follows the pointer anywhere in the window from the press to the release, with the pointer's look and the box beside it that says that the
    /// text is copied (TEXTDRAG-011). A drag that is over is forgotten.
    pub(crate) fn render_text_drag(&mut self, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Vec<AnyElement> {
        if self.text_drag.is_some() && self.current_text_drag(context).is_none() {
            self.text_drag = None;
        }
        let Some(drag) = &self.text_drag else { return Vec::new() };
        let (moved, released, given_up) = (context.entity(), context.entity(), context.entity());
        let mut parts = vec![cancellable_pointer_capture(
            move |event, moved_window, app| {
                let end = moved.update(app, |view, move_context| view.move_text_drag(event, moved_window, move_context));
                finish_drag(end, app);
            },
            move |event, released_window, app| {
                if event.button == MouseButton::Left {
                    let end = released.update(app, |view, release_context| view.release_text_drag(event, released_window, release_context));
                    finish_drag(end, app);
                }
            },
            move |_, app| given_up.update(app, Self::give_up_text_drag),
        )];
        if let Some(moving) = drag.moving {
            let can_be_dropped = moving.place.is_some() || moving.drop_area.is_some();
            let style = if can_be_dropped { CursorStyle::Arrow } else { CursorStyle::OperationNotAllowed };
            let look = canvas(|_, _, _| (), move |_, (), paint_window, _| paint_window.set_window_cursor_style(style));
            parts.push(look.absolute().size_0().into_any_element());
            if can_be_dropped && moving.transfer == TextTransfer::Copy {
                parts.push(copy_badge("editor-drag-copy-badge", moving.pointer, theme, window));
            }
        }
        parts
    }

    /// Returns the caret that shows where the text would go, when that is in view of the pane that is being drawn (TEXTDRAG-010, TEXTDRAG-016).
    pub(crate) fn render_drop_caret(&self, geometry: &EditorGeometry, theme: &Theme) -> Option<AnyElement> {
        let place = self.text_drag.as_ref()?.moving?.place.filter(|place| place.pane == self.held_pane())?;
        let model = self.model()?;
        let display = model.outlining().display_map();
        let (line, column) = shown_cell(model, place.offset);
        let left = geometry.x_of_column(to_float(column), self.scroll_left);
        let row = display.row_of_line(line);
        let (top, height) = self.seen_part_of_row(row, geometry.y_of_shown_row(display, row, self.scroll_top), geometry.line_height)?;
        (left >= geometry.text_left).then(|| {
            div()
                .debug_selector(|| "editor-drop-caret".to_owned())
                .absolute()
                .left(px(left))
                .top(px(top))
                .w(px(theme.metrics.editor_caret_width.get()))
                .h(px(height))
                .bg(to_color(theme.colors.caret))
                .into_any_element()
        })
    }

    /// Returns `state`, what automation shows of the document, with the drag added (TEXTDRAG-044).
    pub(crate) fn with_text_drag(&self, mut state: Value, app: &App) -> Value {
        if let Some(fields) = state.as_object_mut() {
            let dragged = self.current_text_drag(app).and_then(|drag| Some((drag.source, drag.moving?)));
            let value = dragged.map_or(Value::Null, |(source, moving)| {
                let place = moving.place.map(|place| json!({ "pane": place.pane.map(SplitPane::name), "offset": place.offset.get() }));
                let mut told = json!({ "source": source.name(), "isCopy": moving.transfer == TextTransfer::Copy, "place": place });
                if let (Some(area), Some(told_fields)) = (moving.drop_area, told.as_object_mut()) {
                    told_fields.insert("dropArea".to_owned(), area.into());
                }
                told
            });
            fields.insert("textDrag".to_owned(), value);
        }
        state
    }
}

/// Returns whether a pointer that was pressed at `pressed_at` and is at `position` has moved far enough to drag.
fn is_far(pressed_at: Point<Pixels>, position: Point<Pixels>) -> bool {
    f32::from(position.x - pressed_at.x).hypot(f32::from(position.y - pressed_at.y)) >= DRAG_THRESHOLD
}

/// Does what the end of a drag comes to, if this was one.
fn finish_drag(end: Option<DragEnd>, app: &mut App) {
    match end {
        Some(DragEnd::Click(editor, position, click)) => editor.update(app, |view, context| view.click_selected_text(position, click, context)),
        Some(DragEnd::Drop(arguments)) => {
            let outcome = CommandDispatcher::run(MOVE_SELECTION, &arguments, app);
            tracing::debug!(?outcome, "dragged text was dropped");
        }
        Some(DragEnd::Take(area, text)) => area.take(&text, app),
        Some(DragEnd::Carry(carried)) => carry_drag(*carried, app),
        None => {}
    }
}

/// Brings the document to the front whose tab `carried` has come to, and goes on with the drag there (TEXTDRAG-034). A document without a text ends it.
fn carry_drag(carried: CarriedDrag, app: &mut App) {
    let CarriedDrag { drag, from, to } = carried;
    let path = to.to_string_lossy();
    let outcome = CommandDispatcher::run(ACTIVATE_DOCUMENT, &CommandArguments::default().with("path", &*path), app);
    tracing::debug!(?outcome, "text was dragged over the tab of a document");
    match document_editor(Some(&path), app) {
        Ok(editor) => editor.update(app, |view, context| view.take_carried_drag(drag, &from, context)),
        Err(message) => tracing::debug!(message, "the document cannot take dragged text"),
    }
}
