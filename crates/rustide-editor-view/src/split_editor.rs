//! The split of an editor in two panes, one above the other (specs/editor/split-editor.md): the [`EditorSplit`] that an [`EditorView`] has while it is
//! split, the commands, and what automation shows of the panes.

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
    editor_geometry::{EditorGeometry, RowSize},
    editor_navigation::NavigationReport,
    editor_view::{PlaceToShow, rows_of_page, selections_state, whole_rows_in},
    go_to_line::register_for_document_editor,
    horizontal_scroll_bar::DrawnScrollBar,
    kept_view::KeptView,
    scrolled_rows::{ScrolledView, TopRow},
    selection_count::CountedSelections,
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

/// The upper pane's share of a split in half while the editor was not drawn yet (SPLIT-004).
const HALF: f32 = 0.5;

/// The input of [`SPLIT_EDITOR`].
const SPLIT_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "share",
        description: "The upper pane's part of the height that both panes have together: a number above 0 and below 1. When left out, the lower pane gets half of the editor, its navigation bar included.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`MOVE_SPLIT`].
const MOVE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "share",
        description: "The upper pane's part of the height that both panes have together: a number above 0 and below 1.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The input of [`REMOVE_SPLIT`].
const REMOVE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "keep",
        description: "The pane that stays: upper or lower. The pane with the focus when left out.",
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
    /// The upper pane's part of the height that both panes have together.
    upper_share: f32,
    /// The pane that the editor's own fields are not about.
    kept: KeptPane,
    /// The pane that shows the editor embedded in this one, while there is one (PEEK-020).
    embedded_in: SplitPane,
    /// The top and the height of the room that both panes and the divider have, as it was drawn last; set while painting.
    pub(crate) area: Rc<Cell<Option<(Pixels, Pixels)>>>,
}

impl EditorSplit {
    /// Returns the pane with the focus.
    pub(crate) const fn focused(&self) -> SplitPane {
        self.focused
    }

    /// Returns the upper pane's part of the height that both panes have together.
    pub(crate) const fn upper_share(&self) -> f32 {
        self.upper_share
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
}

impl SplitPane {
    /// Returns the other pane.
    pub(crate) const fn other(self) -> Self {
        match self {
            Self::Upper => Self::Lower,
            Self::Lower => Self::Upper,
        }
    }

    /// Returns what commands and the state call the pane.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Upper => "upper",
            Self::Lower => "lower",
        }
    }

    /// Returns the pane that is called `name`.
    pub(crate) fn named(name: &str) -> Option<Self> {
        [Self::Upper, Self::Lower].into_iter().find(|pane| pane.name() == name)
    }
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
        let metrics = &ActiveTheme::of(app).metrics;
        let split = self.split.as_ref()?;
        let (text, (top, height)) = (split.kept.text_bounds.get()?, split.area.get()?);
        let splitter = metrics.splitter_width.get();
        let divider = top + px((f32::from(height) - splitter) * split.upper_share);
        let other = split.focused.other();
        let (pane_top, pane_bottom) = match other {
            SplitPane::Upper => (top, divider),
            SplitPane::Lower => (divider + px(splitter), top + height),
        };
        let right = text.right() + px(metrics.editor_scroll_bar_width.get());
        let is_inside = position.x >= text.left() && position.x < right && position.y >= pane_top && position.y < pane_bottom;
        is_inside.then(|| (other, position.y < text.bottom()))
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
        let (upper, lower) = if held == SplitPane::Upper { (own, kept) } else { (kept, own) };
        let pane = |pane: SplitPane, of_pane: &PaneState| of_pane.to_json(pane, pane == split.focused, &snapshot);
        json!({
            "upperShare": share_number(split.upper_share),
            "focusedPane": split.focused.name(),
            "panes": [pane(SplitPane::Upper, &upper), pane(SplitPane::Lower, &lower)],
        })
    }

    /// Splits the editor: the new pane is the upper one, at the lines that the editor shows with its caret at the start of the topmost one, and the editor
    /// as it is becomes the lower one, with the focus (SPLIT-005). The new pane starts at the zoom of the editor, which the lower pane keeps (SPLIT-023).
    /// The upper pane gets `share` of the height, or what the lower one leaves of it when that has half of the editor (SPLIT-004).
    fn split_in_two(&mut self, share: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        if self.compared_side().is_some() {
            return Err("A comparison cannot be split.".to_owned());
        }
        let share = share.map_or_else(|| Ok(self.share_of_half(context)), parse_share)?;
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
        let text_height = self.text_bounds.get().map(|bounds| f32::from(bounds.size.height));
        let area = Rc::new(Cell::new(self.panes_area(context)));
        // What is embedded in the editor stays with the editor as it was, which is the lower pane (PEEK-024).
        self.split = Some(EditorSplit { focused: SplitPane::Lower, is_exchanged: false, upper_share: share, kept, embedded_in: SplitPane::Lower, area });
        self.exchange_panes();
        self.put_caret_on_top_line();
        self.exchange_panes();
        if let (Some(before), Some(after)) = (text_height, self.text_height_at(1.0 - share, context)) {
            self.keep_caret_in_lower_view(before, after);
        }
        context.notify();
        Ok(())
    }

    /// Returns the upper pane's share when the lower one gets half of the height of the editor with its navigation bar (SPLIT-004): next to nothing where
    /// that leaves the upper pane no room.
    fn share_of_half(&self, app: &App) -> f32 {
        let metrics = &ActiveTheme::of(app).metrics;
        let Some((_, height)) = self.panes_area(app) else { return HALF };
        let bar = if self.navigation_bar_is_visible(app) { metrics.navigation_bar_height.get() } else { 0.0 };
        let room = f32::from(height) - metrics.splitter_width.get();
        share_of_part(room - f32::midpoint(f32::from(height), bar), room).unwrap_or(HALF)
    }

    /// Puts the one caret of the pane that the editor's own fields are about at the start of the first line of it that is not covered (SPLIT-005, STICKY-020).
    fn put_caret_on_top_line(&mut self) {
        let row = self.first_uncovered_row();
        if let Ok(model) = self.model_mut() {
            let start = model.snapshot().line_start(model.outlining().display_map().line_of_row(row)).unwrap_or_default();
            model.set_selection(Selection::caret(start));
        }
    }

    /// Returns how high the text of the pane that the editor's own fields are about is when that pane gets `share` of the room of both: without its bottom
    /// bar and the row of its horizontal scroll bar. `None` before the panes were drawn.
    fn text_height_at(&self, share: f32, app: &App) -> Option<f32> {
        let metrics = &ActiveTheme::of(app).metrics;
        let (_, height) = self.split.as_ref()?.area.get()?;
        let room = f32::from(height) - metrics.splitter_width.get();
        Some((room * share - self.scroll_bar_row_height() - metrics.editor_bottom_bar_height.get()).max(0.0))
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
        let focused = self.split.as_ref().map(EditorSplit::focused).ok_or_else(|| self.not_split())?;
        let keep = match keep {
            Some(name) => SplitPane::named(name).ok_or_else(|| format!("The pane that stays is upper or lower, not {name}."))?,
            None => focused,
        };
        self.focus_pane(keep, context);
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

    /// Moves the divider so that the upper pane gets `share` of the height. The pane that gets lower keeps the line of its caret in view (SPLIT-016).
    fn move_split(&mut self, share: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let share = parse_share(share.ok_or_else(|| "The argument share is missing.".to_owned())?)?;
        let not_split = self.not_split();
        let split = self.split.as_mut().ok_or(not_split)?;
        let before = mem::replace(&mut split.upper_share, share);
        let is_upper_squeezed = share < before;
        let squeezed = if is_upper_squeezed { SplitPane::Upper } else { SplitPane::Lower };
        let (share_before, share_after) = if is_upper_squeezed { (before, share) } else { (1.0 - before, 1.0 - share) };
        let is_other_squeezed = split.held() != squeezed;
        if is_other_squeezed {
            self.exchange_panes();
        }
        if let (Some(height_before), Some(height_after)) = (self.text_height_at(share_before, context), self.text_height_at(share_after, context)) {
            self.keep_caret_in_lower_view(height_before, height_after);
        }
        if is_other_squeezed {
            self.exchange_panes();
        }
        context.notify();
        Ok(())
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
    register_for_document_editor(app, split, |view, arguments, context| view.split_in_two(arguments.get("share"), context))?;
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
    let row = |id| MenuItem::CommandRow(MenuCommandRow::new(id).available_when(is_in_document));
    vec![row(NEW_WINDOW), row(SPLIT_EDITOR), row(REMOVE_SPLIT)]
}

/// Returns whether the active document is a text editor of which `check` holds. The split belongs to the document, also while the keyboard is in an editor
/// embedded in it (PEEK-025).
fn active_editor_is(app: &App, check: fn(&EditorView) -> bool) -> bool {
    document_editor(None, app).is_ok_and(|editor| check(editor.read(app)))
}

/// Returns the share that `text` is: a number above 0 and below 1.
pub(crate) fn parse_share(text: &str) -> Result<f32, String> {
    let share = text.trim().parse::<f32>().ok().filter(|share| *share > 0.0 && *share < 1.0);
    share.ok_or_else(|| format!("The share of the upper pane is a number above 0 and below 1, such as 0.5, not \"{text}\"."))
}

/// Returns the share that an upper pane `upper_height` high has of `room`, the height of both panes, as the commands take it: above 0 and below 1. `None`
/// when there is no room at all.
pub(crate) fn share_of_part(upper_height: f32, room: f32) -> Option<f32> {
    (room > 0.0).then(|| (upper_height / room).clamp(f32::EPSILON, 1.0 - f32::EPSILON))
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
