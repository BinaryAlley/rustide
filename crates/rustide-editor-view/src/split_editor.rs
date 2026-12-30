//! The split of an editor in two panes, one above the other or side by side (specs/editor/split-editor.md): the [`EditorSplit`] that an [`EditorView`] has
//! while it is split, the commands, and what automation shows of the panes.

use std::{borrow::Cow, cell::Cell, mem, rc::Rc};

use gpui::{App, Bounds, Context, Entity, MouseButton, MouseDownEvent, Pixels, Point, Subscription, Window, px};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_editor::{Selection, Selections, ZoomLevel};
use rustide_text::{LineIndex, TextSnapshot};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, GroupPlace, MenuGroup, PressBeside, TextField, TextSurfaceFocus, ToolWindowInUse, register_menu_group,
    register_menu_group_rows,
};
use serde_json::{Value, json};

use crate::{
    EditorView,
    change_tracking::ScrollBarMarks,
    completion_commands::PATH_PARAMETER,
    diagnostic_marks::DiagnosticMarks,
    editor_changes::{TopLine, line_now},
    editor_commands::document_editor,
    editor_geometry::{EditorGeometry, RowSize, to_float},
    editor_navigation::NavigationReport,
    editor_view::{PlaceToShow, rows_of_page, selections_state, whole_rows_in},
    go_to_line::register_for_document_editor,
    horizontal_scroll_bar::DrawnScrollBar,
    kept_view::KeptView,
    scrolled_rows::{ScrolledView, TopRow},
    selection_count::CountedSelections,
    split_direction::SplitDirection,
    sticky_lines::StickyLine,
    sticky_scroll::{DrawnCaret, lines_state},
};

/// Window > Split, and the split button of the navigation bar (SPLIT-004).
pub(crate) const SPLIT_EDITOR: CommandId = CommandId::new("window.split-editor");

/// Opens the active document in a second tab, which does nothing yet (DOCK-037).
const NEW_WINDOW: CommandId = CommandId::new("window.new-window");

/// Window > Remove Split (SPLIT-018).
pub(crate) const REMOVE_SPLIT: CommandId = CommandId::new("window.remove-split");

/// Moves the divider, as dragging it does (SPLIT-016).
pub(crate) const MOVE_SPLIT: CommandId = CommandId::new("window.move-split");

/// Goes to the other pane (SPLIT-014).
const NEXT_SPLIT_PANE: CommandId = CommandId::new("window.next-split-pane");

/// Goes to the other pane too, which with two panes is the previous one as well (SPLIT-014).
const PREVIOUS_SPLIT_PANE: CommandId = CommandId::new("window.previous-split-pane");

/// The rows of the Window menu that split an editor and take the split away.
const SPLIT_MENU_GROUP: &str = "editor.split";

/// The first pane's share of a split in half: side by side always, and with an upper and a lower pane while the editor was not drawn yet (SPLIT-004,
/// SPLIT-028).
const HALF: f32 = 0.5;

/// The input of [`SPLIT_EDITOR`].
const SPLIT_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "share",
        description: "The part of the upper or the left pane of the height or the width that both panes have together: a number above 0 and below 1. When left out, both sides are equal halves of the editor, for an upper and a lower pane with its navigation bar included.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "direction",
        description: "stacked for an upper and a lower pane, which it is when left out, or side-by-side for a left and a right one.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`MOVE_SPLIT`].
const MOVE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "share",
        description: "The part of the upper or the left pane of the height or the width that both panes have together: a number above 0 and below 1.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The input of [`REMOVE_SPLIT`].
const REMOVE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "keep",
        description: "The pane that stays: upper or lower, or left or right in an editor that is split side by side. The pane with the focus when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// What an editor has while it is split in two panes (SPLIT-005). The editor's own fields are about one pane: the one with the focus, except for the moment in
/// which the other one is drawn or scrolled. What the other pane has of its own is kept here.
pub(crate) struct EditorSplit {
    /// The pane with the focus.
    focused: SplitPane,
    /// Whether the editor's own fields are about the other pane right now.
    is_exchanged: bool,
    /// The upper pane's part of the height, or the left pane's part of the width, that both panes have together.
    first_share: f32,
    /// The pane that the editor's own fields are not about.
    kept: KeptPane,
    /// The pane that shows the editor embedded in this one, while there is one (PEEK-020).
    embedded_in: SplitPane,
    /// The panes that were scrolled to the right only because they got narrower (SPLIT-031).
    squeezed: Vec<SqueezedPane>,
    /// The room that both panes and the divider have, as it was drawn last; set while painting.
    pub(crate) area: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl EditorSplit {
    /// Returns the pane with the focus.
    pub(crate) const fn focused(&self) -> SplitPane {
        self.focused
    }

    /// Returns how the panes lie beside each other.
    pub(crate) const fn direction(&self) -> SplitDirection {
        self.focused.direction()
    }

    /// Returns the upper pane's part of the height, or the left pane's part of the width, that both panes have together.
    pub(crate) const fn first_share(&self) -> f32 {
        self.first_share
    }

    /// Returns the pane that is called `name`.
    ///
    /// # Errors
    ///
    /// Returns what the panes of this split are called when it has none of that name (SPLIT-035).
    pub(crate) fn pane_named(&self, name: &str) -> Result<SplitPane, String> {
        let panes = self.direction().panes();
        let [first, second] = panes.map(SplitPane::name);
        SplitPane::named(name).filter(|pane| panes.contains(pane)).ok_or_else(|| format!("The pane is {first} or {second}, not {name}."))
    }

    /// Returns the share that `pane` has of the room of both panes when the first one has `first_share`.
    fn share_of(&self, pane: SplitPane, first_share: f32) -> f32 {
        let [first, _] = self.direction().panes();
        if pane == first { first_share } else { 1.0 - first_share }
    }

    /// Returns the pane that the editor's own fields are about right now.
    const fn held(&self) -> SplitPane {
        if self.is_exchanged { self.focused.other() } else { self.focused }
    }
}

/// One of the two panes of a split editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum SplitPane {
    /// The pane above the divider.
    Upper,
    /// The pane below the divider.
    Lower,
    /// The pane left of the divider.
    Left,
    /// The pane right of the divider.
    Right,
}

impl SplitPane {
    /// Returns the other pane.
    pub(crate) const fn other(self) -> Self {
        match self {
            Self::Upper => Self::Lower,
            Self::Lower => Self::Upper,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// Returns how this pane and the other one lie beside each other.
    pub(crate) const fn direction(self) -> SplitDirection {
        match self {
            Self::Upper | Self::Lower => SplitDirection::Stacked,
            Self::Left | Self::Right => SplitDirection::SideBySide,
        }
    }

    /// Returns what commands and the state call the pane.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Upper => "upper",
            Self::Lower => "lower",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// Returns the pane that is called `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        [Self::Upper, Self::Lower, Self::Left, Self::Right].into_iter().find(|pane| pane.name() == name)
    }
}

/// A pane that was scrolled to the right so that the column of its caret stays in view while the pane got narrower (SPLIT-031).
#[derive(Debug, Clone, Copy, PartialEq)]
struct SqueezedPane {
    /// The pane.
    pane: SplitPane,
    /// How many columns it was scrolled to the right before.
    scrolled_before: f32,
    /// How many columns it was scrolled to since. When it is at another place now, it was scrolled in another way meanwhile.
    scrolled_to: f32,
}

/// What a pane of a split editor has of its own, kept while the editor's own fields are about the other pane.
struct KeptPane {
    /// The carets and their selections, and the zoom of the pane, which is its own (SPLIT-022).
    view: KeptView,
    /// How far the pane is scrolled down, in heights of a row.
    scroll_top: f32,
    /// The row that this brought to the top.
    top_row: TopRow,
    /// How many columns the pane is scrolled right.
    scroll_left: f32,
    /// The place to show as soon as everything it takes for that was drawn.
    waiting_place: Option<PlaceToShow>,
    /// Where the text area was drawn last.
    text_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The geometry of the last frame.
    geometry: Option<EditorGeometry>,
    /// What the last frame was made with for the horizontal scroll bar.
    horizontal_scroll_bar: DrawnScrollBar,
    /// What the last frame showed of the caret beside the sticky lines.
    drawn_caret: DrawnCaret,
    /// How much is selected in the pane, as it was counted last (SELCOUNT-005).
    counted_selections: CountedSelections,
    /// The change marks in the vertical scroll bar as they were worked out last.
    scroll_bar_change_marks: ScrollBarMarks,
    /// The marks of errors, warnings and messages there, likewise.
    diagnostic_marks: DiagnosticMarks,
    /// The zoom box of the pane's bottom bar and the subscription to what it reports.
    zoom_field: (Entity<TextField>, Subscription),
    /// How high a hint is at the zoom of the pane, in heights of a row, as it was drawn last.
    hint_height: f32,
    /// Wheel movement with Ctrl over the pane not yet making a whole notch of zoom.
    wheel_zoom_notches: f32,
    /// The line at the top of the pane, which tells where the pane is when lines above it come or go (SPLIT-012); `None` while the text is not open.
    top_line: Option<TopLine>,
}

impl EditorView {
    /// Returns the split, while the editor is split.
    pub(crate) const fn split(&self) -> Option<&EditorSplit> {
        self.split.as_ref()
    }

    /// Returns whether the editor's own fields are about the pane with the focus: always, except while the other pane is drawn or scrolled.
    pub(crate) fn holds_focused_pane(&self) -> bool {
        self.split.as_ref().is_none_or(|split| !split.is_exchanged)
    }

    /// Makes the editor's own fields those of the other pane and keeps the ones it had, so that everything that draws, scrolls, zooms and edits a pane does
    /// so for the other one. Each pane stays at its lines and its carets stay at their text, whatever the other one changed meanwhile (SPLIT-012), and each
    /// has its own zoom, which is the model's while the editor's own fields are about that pane (SPLIT-022). So are the rows, of which only the pane of what is
    /// embedded has the room (PEEK-021). An editor that is not split stays as it is.
    pub(crate) fn exchange_panes(&mut self) {
        let Some(mut split) = self.split.take() else { return };
        let top_line = self.top_line();
        let kept = &mut split.kept;
        mem::swap(&mut self.scroll_top, &mut kept.scroll_top);
        mem::swap(&mut self.top_row, &mut kept.top_row);
        mem::swap(&mut self.scroll_left, &mut kept.scroll_left);
        mem::swap(&mut self.waiting_place, &mut kept.waiting_place);
        mem::swap(&mut self.text_bounds, &mut kept.text_bounds);
        mem::swap(&mut self.geometry, &mut kept.geometry);
        mem::swap(&mut self.zoom_field, &mut kept.zoom_field);
        mem::swap(&mut self.hint_height, &mut kept.hint_height);
        mem::swap(&mut self.wheel_zoom_notches, &mut kept.wheel_zoom_notches);
        self.horizontal_scroll_bar.exchange_drawn(&mut kept.horizontal_scroll_bar);
        mem::swap(&mut self.drawn_caret, &mut kept.drawn_caret);
        self.change_tracking.exchange_scroll_bar_marks(&mut kept.scroll_bar_change_marks);
        mem::swap(&mut self.diagnostics.marks, &mut kept.diagnostic_marks);
        mem::swap(&mut self.counted_selections, &mut kept.counted_selections);
        self.marks.exchange_scroll_bars();
        if let Ok(model) = self.model_mut() {
            kept.view.exchange_with(model);
        }
        let top_line = mem::replace(&mut kept.top_line, top_line);
        split.is_exchanged = !split.is_exchanged;
        self.split = Some(split);
        self.follow_room_of_pane();
        self.keep_top_line(top_line);
    }

    /// Gives `pane` the focus, so that typing and every command act on it (SPLIT-013). What was open at the other pane's caret closes, and what is typed next
    /// is a step of its own to undo.
    pub(crate) fn focus_pane(&mut self, pane: SplitPane, context: &mut Context<'_, Self>) {
        if !self.split.as_ref().is_some_and(|split| split.focused != pane) {
            return;
        }
        self.close_completion(context);
        self.close_information(context);
        self.close_parameter_info(context);
        self.close_menus();
        self.drag = None;
        self.marked = None;
        self.exchange_panes();
        if let Some(split) = &mut self.split {
            split.focused = pane;
            split.is_exchanged = false;
        }
        // An editor embedded in the other pane cannot keep the keyboard (PEEK-022).
        if self.embedded_pane() != Some(pane) {
            self.leave_embedded();
        }
        if let Ok(model) = self.model_mut() {
            model.end_typing_run();
        }
        self.follow_highlights(context);
        self.follow_navigation(NavigationReport::Edits, context);
        self.restart_caret_blink(context);
        context.notify();
    }

    /// Closes the menus and lists that belong to the pane with the focus: a level chosen from the list of its zoom box, or a row of its context menu, must
    /// not act on the pane that has the focus next (SPLIT-015, SPLIT-022). The one that was open had the keyboard, which the text gets back.
    pub(crate) fn close_menus(&mut self) {
        self.pending_context_menu = None;
        let was_open = [
            self.zoom_menu.take().is_some(),
            self.context_menu.take().is_some(),
            self.inheritance.close_menu(),
            self.quick_actions.close_menu(),
            self.forget_clipboard_list(),
        ];
        if was_open.contains(&true) {
            self.wanted_focus = Some(TextSurfaceFocus::Text);
        }
    }

    /// Returns what this editor does with a press beside its context menu or its list of the inheritance margin.
    pub(crate) fn press_beside_menus(context: &Context<'_, Self>) -> PressBeside {
        let editor = context.weak_entity();
        PressBeside::new(move |event, window, app| {
            if editor.update(app, |view, view_context| view.press_in_other_pane(event, window, view_context)).is_err() {
                tracing::debug!("the editor closed before the press beside its menu");
            }
        })
    }

    /// Does with a press that closed a menu of the pane with the focus what it does without the menu, when it is in the other pane: that pane gets the focus,
    /// and in its text the press goes on as every press there (SPLIT-015). A press in the same pane has only closed the menu (EDCTX-005).
    fn press_in_other_pane(&mut self, event: &MouseDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some((other, is_in_text)) = self.other_pane_at(event.position, context) else { return };
        self.focus_pane(other, context);
        // The press puts the keyboard where it belongs, which may be a menu that it opens.
        self.wanted_focus = None;
        match event.button {
            MouseButton::Left if is_in_text => self.pointer_down(event, window, context),
            MouseButton::Right if is_in_text => self.pointer_down_secondary(event, window, context),
            MouseButton::Left | MouseButton::Right | MouseButton::Middle | MouseButton::Navigate(_) => {}
        }
    }

    /// Returns the pane without the focus when `position` in the window is in it, and whether it is in its text or beside that, in its vertical scroll bar.
    fn other_pane_at(&self, position: Point<Pixels>, app: &App) -> Option<(SplitPane, bool)> {
        let splitter = ActiveTheme::of(app).metrics.splitter_width.get();
        let split = self.split.as_ref()?;
        let (text, area) = (split.kept.text_bounds.get()?, split.area.get()?);
        let direction = split.direction();
        let ((start, length), along) = (direction.extent(area), direction.along(position));
        let divider = start + px((f32::from(length) - splitter) * split.first_share);
        let other = split.focused.other();
        let [first, _] = direction.panes();
        let is_on_its_side = if other == first { along < divider } else { along >= divider + px(splitter) };
        (area.contains(&position) && is_on_its_side).then(|| (other, position.y < text.bottom()))
    }

    /// Returns the pane that the editor's own fields are about right now, or `None` while the editor is one pane.
    pub(crate) fn held_pane(&self) -> Option<SplitPane> {
        self.split.as_ref().map(EditorSplit::held)
    }

    /// Returns what the pane shows that the editor's own fields are not about, at its lines as they are now (SPLIT-012). `None` while the editor is one
    /// pane or its text is not open.
    pub(crate) fn other_view(&self) -> Option<ScrolledView<'_>> {
        let (split, model) = (self.split.as_ref()?, self.model()?);
        let kept = &split.kept;
        let shown = model.outlining().display_map();
        // Only one of the panes has the room of what is embedded, so their rows differ then (PEEK-021).
        let display = match model.row_gap() {
            Some((line, rows)) => Cow::Owned(shown.clone().with_gap(line, if split.embedded_in == split.held() { 0 } else { rows })),
            None => Cow::Borrowed(shown),
        };
        let scroll_top = kept.top_line.and_then(|(version, start, offset_from_top)| {
            let row = display.row_of_line(line_now(model, version, start)?);
            Some((display.offset_of_row(row, kept.hint_height) - offset_from_top).max(0.0))
        });
        Some(ScrolledView {
            display,
            scroll_top: scroll_top.unwrap_or(kept.scroll_top),
            hint_height: kept.hint_height,
            page_rows: rows_of_page(kept.geometry, kept.text_bounds.get()),
            whole_rows: whole_rows_in(kept.geometry, kept.text_bounds.get()),
        })
    }

    /// Returns the pane that shows the editor embedded in this one, or `None` while the editor is one pane (PEEK-020).
    pub(crate) fn embedded_pane(&self) -> Option<SplitPane> {
        self.split.as_ref().map(|split| split.embedded_in)
    }

    /// Makes the pane with the focus the one that shows the editor embedded in this one (PEEK-020).
    pub(crate) fn show_embedded_in_focused_pane(&mut self) {
        if let Some(split) = &mut self.split {
            split.embedded_in = split.focused;
        }
        self.follow_room_of_pane();
    }

    /// Lets the rows have the room of what is embedded while the editor's own fields are about the pane that shows it, or the editor is one pane, and leaves it
    /// out while they are about the other one (PEEK-021).
    fn follow_room_of_pane(&mut self) {
        let is_shown = self.held_pane() == self.embedded_pane();
        if let Ok(model) = self.model_mut() {
            if is_shown {
                model.show_row_gap();
            } else {
                model.hide_row_gap();
            }
        }
    }

    /// Returns the size of the rows in the pane that shows the editor embedded in this one, in which the rows of its room are counted (PEEK-004, SPLIT-022,
    /// LINESPACE-002): with the zoom of that pane, or of the editor while it is one pane. It is `None` while its text is not open.
    pub(crate) fn row_size_of_embedded_pane(&self) -> Option<RowSize> {
        let model = self.model()?;
        let zoom = self.split.as_ref().filter(|split| split.embedded_in != split.held()).map_or_else(|| model.zoom(), |split| split.kept.view.zoom);
        Some(RowSize::new(zoom, model.settings().line_spacing))
    }

    /// Returns where the text area of the pane was drawn last that shows the editor embedded in this one: that of the editor while it is one pane.
    pub(crate) fn text_bounds_of_embedded_pane(&self) -> Option<Bounds<Pixels>> {
        let kept = self.split.as_ref().filter(|split| split.embedded_in != split.held()).map(|split| &split.kept.text_bounds);
        kept.unwrap_or(&self.text_bounds).get()
    }

    /// Lets the pane of a split editor that is kept aside find its lines now, as it does with every drawing, so that its state is right before the next one.
    pub(crate) fn settle_other_pane(&mut self) {
        self.exchange_panes();
        self.exchange_panes();
    }

    /// Returns `state`, what automation shows of the document, with the split added (SPLIT-021).
    pub(crate) fn with_split(&self, mut state: Value) -> Value {
        if let Some(fields) = state.as_object_mut() {
            fields.insert("split".to_owned(), self.split_state());
        }
        state
    }

    /// Returns the split as state: `null` while the editor is one pane.
    fn split_state(&self) -> Value {
        let (Some(split), Some(model)) = (&self.split, self.model()) else { return Value::Null };
        let snapshot = model.snapshot();
        let display = model.outlining().display_map();
        let held = split.held();
        let own = PaneState {
            selections: model.selections().clone(),
            first_line: display.line_of_row(self.first_uncovered_row()),
            sticky_lines: self.sticky_lines(),
            scroll_left: self.scroll_left,
            zoom: model.zoom(),
        };
        let kept_view = self.other_view();
        let kept_lines = kept_view.as_ref().map_or_else(Vec::new, |view| self.sticky_lines_of(view, model));
        let below_lines = kept_view.filter(|_| !kept_lines.is_empty()).map(|view| view.first_row_below(&kept_lines));
        let kept_top = split.kept.top_line.and_then(|(version, start, _)| line_now(model, version, start)).unwrap_or_default();
        let kept = PaneState {
            selections: model.selections_of(&split.kept.view.carets),
            first_line: display.line_of_row(below_lines.unwrap_or_else(|| display.row_of_line(kept_top))),
            sticky_lines: kept_lines,
            scroll_left: split.kept.scroll_left,
            zoom: split.kept.view.zoom,
        };
        let direction = split.direction();
        let [first, second] = direction.panes();
        let (of_first, of_second) = if held == first { (own, kept) } else { (kept, own) };
        let pane = |pane: SplitPane, of_pane: &PaneState| of_pane.to_json(pane, pane == split.focused, &snapshot);
        json!({
            "direction": direction.name(),
            (direction.share_field()): share_number(split.first_share),
            "focusedPane": split.focused.name(),
            "panes": [pane(first, &of_first), pane(second, &of_second)],
        })
    }

    /// Splits the editor in the direction called `direction`, or in an upper and a lower pane when it is left out: the new pane, which is the upper or the
    /// right one, is at the lines that the editor shows with its caret at the start of the topmost one, and the editor as it is becomes the other one, with the
    /// focus (SPLIT-005, SPLIT-029). The new pane starts at the zoom of the editor, which that one keeps (SPLIT-023). The upper or the left pane gets `share`
    /// of the height or the width; without it both get half of the editor (SPLIT-004, SPLIT-028).
    fn split_in_two(&mut self, share: Option<&str>, direction: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.compared_side().is_some() {
            return Err("A comparison cannot be split.".to_owned());
        }
        let direction = direction.map_or(Ok(SplitDirection::Stacked), parse_direction)?;
        let share = share.map_or_else(|| Ok(self.share_of_half(direction, context)), parse_share)?;
        let model = self.model_mut()?;
        let (version, zoom) = (model.version(), model.zoom());
        if self.split.is_some() {
            return Err(format!("{} is split already.", self.file_path().display()));
        }
        let kept = KeptPane {
            view: KeptView::at_start(version, zoom),
            scroll_top: self.scroll_top,
            top_row: self.top_row,
            scroll_left: 0.0,
            waiting_place: None,
            text_bounds: Rc::new(Cell::new(None)),
            geometry: self.geometry,
            horizontal_scroll_bar: DrawnScrollBar::default(),
            drawn_caret: DrawnCaret::default(),
            counted_selections: CountedSelections::default(),
            scroll_bar_change_marks: ScrollBarMarks::default(),
            diagnostic_marks: DiagnosticMarks::default(),
            zoom_field: Self::new_zoom_field(context),
            hint_height: self.hint_height,
            wheel_zoom_notches: 0.0,
            top_line: self.top_line(),
        };
        let text_size = self.text_bounds.get().map(|bounds| f32::from(direction.extent(bounds).1));
        let area = Rc::new(Cell::new(self.panes_area(context)));
        // What is embedded in the editor stays with the editor as it was (PEEK-024).
        let editor_pane = direction.new_pane().other();
        let split = EditorSplit { focused: editor_pane, is_exchanged: false, first_share: share, kept, embedded_in: editor_pane, squeezed: Vec::new(), area };
        let editor_share = split.share_of(editor_pane, share);
        self.split = Some(split);
        self.exchange_panes();
        self.put_caret_on_top_line();
        self.exchange_panes();
        if let (Some(before), Some(after)) = (text_size, self.text_size_at(editor_share, context)) {
            match direction {
                SplitDirection::Stacked => self.keep_caret_in_lower_view(before, after),
                SplitDirection::SideBySide => self.keep_caret_in_view_of_width(before, after),
            }
        }
        context.notify();
        Ok(())
    }

    /// Returns the first pane's share of a split in half: side by side both panes are as wide (SPLIT-028), and a lower pane gets half of the height of the
    /// editor with its navigation bar (SPLIT-004), which can leave the upper one next to nothing.
    fn share_of_half(&self, direction: SplitDirection, app: &App) -> f32 {
        let metrics = &ActiveTheme::of(app).metrics;
        let Some(area) = self.panes_area(app).filter(|_| direction == SplitDirection::Stacked) else { return HALF };
        let (height, bar) = (f32::from(area.size.height), if self.navigation_bar_is_visible(app) { metrics.navigation_bar_height.get() } else { 0.0 });
        let room = height - metrics.splitter_width.get();
        share_of_part(room - f32::midpoint(height, bar), room).unwrap_or(HALF)
    }

    /// Puts the one caret of the pane that the editor's own fields are about at the start of the first line of it that is not covered (SPLIT-005, STICKY-020).
    fn put_caret_on_top_line(&mut self) {
        let row = self.first_uncovered_row();
        if let Ok(model) = self.model_mut() {
            let start = model.snapshot().line_start(model.outlining().display_map().line_of_row(row)).unwrap_or_default();
            model.set_selection(Selection::caret(start));
        }
    }

    /// Returns how high the text of the pane that the editor's own fields are about is when that pane gets `share` of the room of both, without its bottom
    /// bar and the row of its horizontal scroll bar, or side by side how wide it is, without its vertical scroll bar. `None` before the panes were drawn.
    fn text_size_at(&self, share: f32, app: &App) -> Option<f32> {
        let metrics = &ActiveTheme::of(app).metrics;
        let split = self.split.as_ref()?;
        let (_, length) = split.direction().extent(split.area.get()?);
        let bars = match split.direction() {
            SplitDirection::Stacked => self.scroll_bar_row_height() + metrics.editor_bottom_bar_height.get(),
            SplitDirection::SideBySide => metrics.editor_scroll_bar_width.get(),
        };
        Some(((f32::from(length) - metrics.splitter_width.get()) * share - bars).max(0.0))
    }

    /// Scrolls the pane that the editor's own fields are about, whose text gets `after` wide and was `before`, so that the column of its caret stays its last
    /// one where it would go out of view, and back again as far as it was scrolled for that when it gets wider (SPLIT-031).
    fn keep_caret_in_view_of_width(&mut self, before: f32, after: f32) {
        let (Some(model), Some(geometry), Some(pane)) = (self.model(), self.geometry, self.held_pane()) else { return };
        let (column, scrolled) = (to_float(model.visual_column(model.selection().head)), self.scroll_left);
        let was_in_view = column + 1.0 > scrolled && column < scrolled + to_float(geometry.columns_in(before));
        let Some(split) = &mut self.split else { return };
        let known = split.squeezed.iter().position(|squeezed| squeezed.pane == pane).map(|index| split.squeezed.swap_remove(index));
        let known = known.filter(|squeezed| squeezed.scrolled_to.to_bits() == scrolled.to_bits());
        if known.is_none() && (after >= before || !was_in_view) {
            return;
        }
        let scrolled_before = known.map_or(scrolled, |squeezed| squeezed.scrolled_before);
        let scrolled_to = (column + 1.0 - to_float(geometry.columns_in(after))).min(column).max(scrolled_before);
        if scrolled_to > scrolled_before {
            split.squeezed.push(SqueezedPane { pane, scrolled_before, scrolled_to });
        }
        if scrolled_to.to_bits() != scrolled.to_bits() {
            self.scroll_to(self.scroll_top, scrolled_to);
        }
    }

    /// Scrolls the pane that the editor's own fields are about, whose text gets `after` high and was `before`, so that the line of its caret stays its last one
    /// where it would go out of view (SPLIT-005, SPLIT-016). A caret that was out of view already stays there, and so does a pane that gets no lower.
    fn keep_caret_in_lower_view(&mut self, before: f32, after: f32) {
        let (Some(model), Some(geometry)) = (self.model(), self.geometry) else { return };
        let row = self.offset_of_row(model.outlining().display_map().row_of_line(model.caret_line()));
        let was_in_view = row + 1.0 > self.scroll_top && row < self.scroll_top + before / geometry.line_height;
        let top = (row + 1.0 - after / geometry.line_height).min(row);
        if after < before && was_in_view && top > self.scroll_top {
            self.scroll_to(top, self.scroll_left);
        }
    }

    /// Makes the editor one pane again: the pane called `keep` stays, or the one with the focus, and what the other one had of its own is forgotten
    /// (SPLIT-018). The pane that stays keeps its zoom (SPLIT-024), and the room of an embedded editor gets the rows that it takes at that zoom.
    fn remove_split(&mut self, keep: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let split = self.split.as_ref().ok_or_else(|| self.not_split())?;
        let keep = keep.map_or(Ok(split.focused), |name| split.pane_named(name))?;
        let (direction, share) = (split.direction(), split.share_of(keep, split.first_share));
        self.focus_pane(keep, context);
        if direction == SplitDirection::SideBySide
            && let (Some(before), Some(after)) = (self.text_size_at(share, context), self.text_size_at(1.0, context))
        {
            self.keep_caret_in_view_of_width(before, after);
        }
        let gets_room = self.embedded_part().is_some() && self.embedded_pane() != Some(keep);
        let top_line = self.top_line();
        self.split = None;
        self.split_drag = None;
        if gets_room {
            // What is embedded comes to this pane, whose first line stays where it is (PEEK-024).
            self.follow_room_of_pane();
            self.keep_top_line(top_line);
        }
        self.fit_embedded(&ActiveTheme::of(context).metrics);
        context.notify();
        Ok(())
    }

    /// Moves the divider so that the upper or the left pane gets `share` of the height or the width. The pane that gets lower or narrower keeps its caret in
    /// view (SPLIT-016, SPLIT-031).
    fn move_split(&mut self, share: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let share = parse_share(share.ok_or_else(|| "The argument share is missing.".to_owned())?)?;
        let not_split = self.not_split();
        let split = self.split.as_mut().ok_or(not_split)?;
        let before = mem::replace(&mut split.first_share, share);
        let direction = split.direction();
        // Each pane in its turn, after which the editor's own fields are about the same one as before.
        for _ in direction.panes() {
            self.follow_size_of_pane(direction, before, share, context);
            self.exchange_panes();
        }
        context.notify();
        Ok(())
    }

    /// Keeps the caret of the pane in view that the editor's own fields are about, after the first pane's share went from `before` to `after`.
    fn follow_size_of_pane(&mut self, direction: SplitDirection, before: f32, after: f32, app: &App) {
        let Some(split) = &self.split else { return };
        let (share_before, share_after) = (split.share_of(split.held(), before), split.share_of(split.held(), after));
        let (Some(size_before), Some(size_after)) = (self.text_size_at(share_before, app), self.text_size_at(share_after, app)) else { return };
        match direction {
            SplitDirection::Stacked => self.keep_caret_in_lower_view(size_before, size_after),
            SplitDirection::SideBySide => self.keep_caret_in_view_of_width(size_before, size_after),
        }
    }

    /// Gives the other pane the focus, and its text the keyboard focus (SPLIT-014).
    fn go_to_other_pane(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let other = self.split.as_ref().map(|split| split.focused.other()).ok_or_else(|| self.not_split())?;
        self.focus_pane(other, context);
        self.wanted_focus = Some(TextSurfaceFocus::Text);
        Ok(())
    }

    /// Returns what a command says that needs a split editor while this one is one pane.
    fn not_split(&self) -> String {
        format!("{} is not split.", self.file_path().display())
    }
}

/// What the state shows of one pane.
struct PaneState {
    /// The carets and their selections, in the text as it is now.
    selections: Selections,
    /// The first line of the pane that its sticky lines do not cover.
    first_line: LineIndex,
    /// The sticky lines of the pane (STICKY-012).
    sticky_lines: Vec<StickyLine>,
    /// How many columns the pane is scrolled right.
    scroll_left: f32,
    /// The zoom of the pane (SPLIT-025).
    zoom: ZoomLevel,
}

impl PaneState {
    /// Returns the state of `pane`, which shows the text of `snapshot` and has the focus or not, as `is_focused` says.
    fn to_json(&self, pane: SplitPane, is_focused: bool, snapshot: &TextSnapshot) -> Value {
        let head = self.selections.primary().head;
        let line = snapshot.line_of(head);
        let line_start = snapshot.line_start(line).unwrap_or_default();
        let characters = snapshot.text_in(line_start..head).map_or(0, |before| before.chars().count());
        let character = characters.saturating_add(self.selections.primary_virtual_space().head);
        json!({
            "pane": pane.name(),
            "isFocused": is_focused,
            "firstVisibleLine": self.first_line.get().saturating_add(1),
            "stickyLines": lines_state(&self.sticky_lines, snapshot),
            "scrollLeft": f64::from(self.scroll_left),
            "zoomPercent": self.zoom.get(),
            "caret": { "line": line.get().saturating_add(1), "character": character.saturating_add(1) },
            "selections": selections_state(&self.selections),
            "primarySelection": self.selections.primary_index(),
        })
    }
}

/// Registers the commands of the split editor and their rows of the Window menu (SPLIT-004, SPLIT-018, SPLIT-020).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or the group of menu rows is already registered.
pub(crate) fn register_split_editor(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::set_enablement(
        app,
        SPLIT_EDITOR,
        Rc::new(|enabled_app| active_editor_is(enabled_app, |view| view.model().is_some() && view.split.is_none())),
    );
    CommandDispatcher::set_visibility(app, SPLIT_EDITOR, Rc::new(|shown_app| !active_editor_is(shown_app, |view| view.split.is_some())));
    for id in [REMOVE_SPLIT, MOVE_SPLIT, NEXT_SPLIT_PANE, PREVIOUS_SPLIT_PANE] {
        CommandDispatcher::set_enablement(app, id, Rc::new(|enabled_app| active_editor_is(enabled_app, |view| view.split.is_some())));
    }
    CommandDispatcher::set_visibility(app, REMOVE_SPLIT, Rc::new(|shown_app| active_editor_is(shown_app, |view| view.split.is_some())));
    let split = Command::new(SPLIT_EDITOR, "Split").with_icon("split-editor").with_parameters(SPLIT_PARAMETERS);
    register_for_document_editor(app, split, |view, arguments, context| view.split_in_two(arguments.get("share"), arguments.get("direction"), context))?;
    let remove = Command::new(REMOVE_SPLIT, "Remove Split").with_parameters(REMOVE_PARAMETERS);
    register_for_document_editor(app, remove, |view, arguments, context| view.remove_split(arguments.get("keep"), context))?;
    let move_split = Command::new(MOVE_SPLIT, "Move Split").with_parameters(MOVE_PARAMETERS);
    register_for_document_editor(app, move_split, |view, arguments, context| view.move_split(arguments.get("share"), context))?;
    for (id, label) in [(NEXT_SPLIT_PANE, "Next Split Pane"), (PREVIOUS_SPLIT_PANE, "Previous Split Pane")] {
        register_for_document_editor(app, Command::new(id, label).with_parameters(&[PATH_PARAMETER]), |view, _, context| view.go_to_other_pane(context))?;
    }
    CommandDispatcher::register_placeholder(app, Command::new(NEW_WINDOW, "New Window"))?;
    let duplicate = |_| CommandError::DuplicateId { id: CommandId::new(SPLIT_MENU_GROUP) };
    let group = MenuGroup { id: SPLIT_MENU_GROUP, menu: &["Window"], place: GroupPlace::new(100), items: Vec::new() };
    register_menu_group(app, group).map_err(duplicate)?;
    register_menu_group_rows(app, SPLIT_MENU_GROUP, Rc::new(menu_rows)).map_err(duplicate)
}

/// Returns the first rows of the Window menu (DOCK-037). While the user works in a tool window, none of them can be chosen.
fn menu_rows(app: &App) -> Vec<MenuItem> {
    let is_in_document = ToolWindowInUse::current(app).is_none();
    let row = |id| MenuCommandRow::new(id).available_when(is_in_document);
    let side_by_side =
        row(SPLIT_EDITOR).with_argument("direction", SplitDirection::SideBySide.name()).with_label("Split Side by Side").with_icon("split-editor-side-by-side");
    [row(NEW_WINDOW), row(SPLIT_EDITOR), side_by_side, row(REMOVE_SPLIT)].map(MenuItem::CommandRow).to_vec()
}

/// Returns whether the active document is a text editor of which `check` holds. The split belongs to the document, also while the keyboard is in an editor
/// embedded in it (PEEK-025).
fn active_editor_is(app: &App, check: fn(&EditorView) -> bool) -> bool {
    document_editor(None, app).is_ok_and(|editor| check(editor.read(app)))
}

/// Returns the direction that `text` names.
fn parse_direction(text: &str) -> Result<SplitDirection, String> {
    SplitDirection::named(text).ok_or_else(|| format!("The direction is stacked or side-by-side, not \"{text}\"."))
}

/// Returns the share that `text` is: a number above 0 and below 1.
pub(crate) fn parse_share(text: &str) -> Result<f32, String> {
    let share = text.trim().parse::<f32>().ok().filter(|share| *share > 0.0 && *share < 1.0);
    share.ok_or_else(|| format!("The share of the upper or the left pane is a number above 0 and below 1, such as 0.5, not \"{text}\"."))
}

/// Returns the share that an upper or left pane of the height or width `part` has of `room`, that of both panes, as the commands take it: above 0 and below 1.
/// `None` when there is no room at all.
pub(crate) fn share_of_part(part: f32, room: f32) -> Option<f32> {
    (room > 0.0).then(|| (part / room).clamp(f32::EPSILON, 1.0 - f32::EPSILON))
}

/// Returns `share` as the state shows it: the number as it is written, without the digits that only come from how it is stored.
pub(crate) fn share_number(share: f32) -> f64 {
    share.to_string().parse().unwrap_or_else(|_| f64::from(share))
}

/// Returns the arguments of a command that acts on the editor `view`, whether it is the active one or not.
pub(crate) fn arguments_for(view: &EditorView) -> CommandArguments {
    CommandArguments::default().with("path", view.file_path().to_string_lossy())
}

#[cfg(test)]
#[path = "../tests/unit/split_editor.rs"]
mod tests;
