//! The [`TreeView`] type: a virtualized tree that builds and draws only its visible rows (SETREE-005 to SETREE-014, SETREE-031, GITCHANGES-045 to
//! GITCHANGES-055).

use std::{cell::Cell, collections::BTreeSet, fmt, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, Div, ElementId, Entity, EventEmitter, FocusHandle, Focusable as _, FontWeight, HighlightStyle, InteractiveElement as _,
    IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, Render, ScrollStrategy, SharedString, Stateful,
    StatefulInteractiveElement as _, StrikethroughStyle, Styled as _, StyledText, UniformList, UniformListScrollHandle, Window, canvas, div, point,
    prelude::FluentBuilder as _, px, transparent_black, uniform_list,
};
use rustide_commands::CommandId;
use rustide_theme::{LogicalPixels, Theme, ThemeColor};

use crate::{
    ActiveTheme, CommandDispatcher, RowExpansion, SelectionChange, ToolbarButtonBounds, TooltipView, TreeNameField, TreeRow, TreeRowButton, TreeRowCheck,
    TreeRowMark,
    check_box::{mixed_check_box, outlined_check_box},
    context_menu_key::{is_context_menu_key, show_row_for_menu},
    icon, icon_of_size,
    list_scroll_bar::ListScrollBar,
    side_scroll::SideScroll,
    to_color, to_pixels,
    tree_drag::TreeDragging,
    triangle::triangle,
};

/// The space left of the chevron slot of a row at depth 0.
const ROW_LEFT: f32 = 2.0;

/// The width of the chevron slot.
const CHEVRON_SLOT: f32 = 16.0;

/// The space between the icon and the text.
const ICON_TEXT_GAP: f32 = 6.0;

/// How many rows the parent of a row is looked for at a time when Left is pressed.
const PARENT_SCAN: usize = 64;

/// What a tree view tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeViewEvent {
    /// The row at this index was clicked.
    Selected(usize),
    /// The row at this index is to expand or collapse: its chevron was clicked, or Right was pressed on it while collapsed or Left while expanded.
    Toggled(usize),
    /// The row at this index was double-clicked, or Enter was pressed on it.
    Activated(usize),
    /// The button that stands for `command` on the row at `index` was pressed.
    ButtonPressed {
        /// The row's index.
        index: usize,
        /// The command the button stands for.
        command: CommandId,
    },
    /// The context menu of the row at `index` is to open at `position` in the window: the row was right-clicked there, or Shift+F10 or the menu key was pressed
    /// while it was selected (CTXMENU-010).
    ContextMenuRequested {
        /// The row's index.
        index: usize,
        /// Where the pointer was, or the place directly below the row, in window coordinates.
        position: Point<Pixels>,
    },
    /// The heading of the column `id` of a tree shown with headings was clicked (GITCHANGES-081).
    HeadingClicked(&'static str),
    /// The check box of the row at this index was clicked (QUICKACT-011).
    CheckClicked(usize),
    /// The row at `index` was clicked with Ctrl or Shift in a tree in which several rows can be selected ([`TreeView::with_several_selected`]). The owner
    /// changes the selection, and marks the selected rows ([`TreeRow::mark`]).
    SelectionChanged {
        /// The row's index.
        index: usize,
        /// What the click does with the rows selected before.
        change: SelectionChange,
    },
}

/// A column of a tree that is shown with its rows in columns and the headings above them, as the list view of the Git Changes window is
/// (GITCHANGES-081).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TreeColumn {
    /// The identifier that [`TreeViewEvent::HeadingClicked`] and [`TreeView::set_sorting`] use.
    pub id: &'static str,
    /// The heading shown above the column.
    pub heading: &'static str,
}

/// The two columns of a tree shown as a list with headings (GITCHANGES-081). Rows give the second column through [`TreeRow::second_text`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeColumns {
    /// The first column, which is as wide as `first_width`.
    pub first: TreeColumn,
    /// The second column, which takes what is left.
    pub second: TreeColumn,
    /// The width of the first column.
    pub first_width: LogicalPixels,
}

/// Builds the rows of a tree at a range of indices.
type RowBuilder = Rc<dyn Fn(Range<usize>, &App) -> Vec<TreeRow>>;

/// The byte ranges of a row's text that have a style, each with that style.
type TextHighlights = Vec<(Range<usize>, HighlightStyle)>;

/// The rows of a tree: how many there are, and how to build those that are drawn.
#[derive(Clone)]
struct RowSource {
    /// The number of rows.
    row_count: usize,
    /// Builds the rows at a range of indices.
    build_rows: RowBuilder,
}

impl fmt::Debug for RowSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RowSource").field("row_count", &self.row_count).finish_non_exhaustive()
    }
}

/// The colors a tree draws its rows with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RowColors {
    /// The text of a normal row.
    text: ThemeColor,
    /// The text of a dim row and of a dimmer suffix.
    dim_text: ThemeColor,
    /// The fill of the row under the pointer in a tree that marks it.
    hover_fill: ThemeColor,
}

/// The sizes a tree lays its rows out with.
#[derive(Debug, Clone, Copy)]
struct RowGeometry {
    /// The height of a row.
    row_height: LogicalPixels,
    /// The space each level is indented by.
    indent: LogicalPixels,
}

/// How the rows that stand out are drawn.
#[derive(Debug, Clone)]
struct RowMarks {
    /// The selected row.
    selected: Option<usize>,
    /// The row a context menu is open on.
    context_row: Option<usize>,
    /// Whether the selected row is drawn as that of a tree with the focus.
    is_focused: bool,
    /// The rows that are drawn in the not-implemented red.
    not_implemented: Rc<BTreeSet<usize>>,
    /// Whether the rows have names only.
    has_names_only: bool,
    /// The row the pointer is over.
    hovered_row: Option<usize>,
    /// Whether the row under the pointer is drawn with a fill.
    marks_row_under_pointer: bool,
    /// How far to the right the rows are drawn, zero or less, in a tree that scrolls to the side; `None` in any other.
    side_offset: Option<Pixels>,
    /// Where the rows are drawn in the window.
    viewport_bounds: ToolbarButtonBounds,
    /// The sizes the rows are laid out with.
    geometry: RowGeometry,
    /// The colors the rows are drawn with.
    colors: RowColors,
    /// The columns shown with their headings, when the tree shows rows in a list (GITCHANGES-081).
    columns: Option<TreeColumns>,
    /// The field for the name of a row, while one is edited.
    name_field: Option<TreeNameField>,
    /// Whether the row with that field was drawn.
    is_name_field_in_row: Rc<Cell<bool>>,
    /// The row that something would be dropped on.
    drop_target: Option<usize>,
}

/// Whether the rows of a [`TreeView`] reserve the status glyph slot (SETREE-008, GITCHANGES-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatusSlot {
    /// Every row has the slot for its status glyph, empty for a row without one.
    Shown,
    /// The rows have no status glyph slot.
    Hidden,
}

/// What a [`TreeView`] does with rows that are wider than it is (SETREE-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WideRows {
    /// Their texts end with an ellipsis.
    EndWithEllipsis,
    /// Their texts are cut off at the edge of the tree, which can be scrolled to the side.
    ScrollToTheSide,
}

/// A tree whose rows the owner flattens. The owner either hands all of them over or says how to build those at a range of
/// indices; the view draws the visible ones and reports clicks. With the second way nothing the view does grows with the
/// number of rows.
#[derive(Debug)]
#[expect(clippy::struct_excessive_bools, reason = "each flag is an independent part of the look")]
pub struct TreeView {
    /// The rows, in display order.
    rows: RowSource,
    /// The name that tells the tree, its rows, their parts and its scroll bar apart in debug selectors; `tree` unless [`Self::with_name`] changed it.
    name: SharedString,
    /// The name of the tree's scroll bar in debug selectors, when it is not `{name}-scroll-bar`.
    scroll_bar_name: Option<SharedString>,
    /// The selected row.
    selected: Option<usize>,
    /// The row a context menu is open on.
    context_row: Option<usize>,
    /// The rows that are drawn in the not-implemented red.
    not_implemented: Rc<BTreeSet<usize>>,
    /// Whether the rows have names only.
    has_names_only: bool,
    /// Whether the rows reserve the status glyph slot.
    status_slot: StatusSlot,
    /// The row the pointer is over.
    hovered_row: Option<usize>,
    /// Whether the row under the pointer is drawn with a fill.
    marks_row_under_pointer: bool,
    /// Where the rows were drawn last in the window, for finding the row under the pointer.
    viewport_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// The focus that the selected row's look follows; `None` draws it as if the tree always had the focus.
    focus_handle: Option<FocusHandle>,
    /// The height of the rows, when the tree does not use the theme's tree row height.
    row_height: Option<LogicalPixels>,
    /// The indentation of a level, when the tree does not use the theme's tree indentation.
    row_indent: Option<LogicalPixels>,
    /// The text color of a normal row, when the tree does not use the theme's primary text color.
    text_color: Option<ThemeColor>,
    /// The text color of a dim row and of a dimmer suffix, when the tree does not use the theme's secondary text color.
    dim_text_color: Option<ThemeColor>,
    /// The fill of the row under the pointer, when the tree does not use the theme's highlighted row fill.
    hover_fill: Option<ThemeColor>,
    /// The list's scroll position.
    scroll: UniformListScrollHandle,
    /// The list's scroll bar.
    scroll_bar: ListScrollBar,
    /// What happens to rows that are wider than the tree.
    wide_rows: WideRows,
    /// How far the rows are scrolled to the side, with the scroll bar for it.
    side_scroll: SideScroll,
    /// How wide the widest row in view was when the rows were drawn last, in a tree that scrolls to the side.
    widest_row: Rc<Cell<Pixels>>,
    /// The columns of the list view, when the tree can show its rows with headings (GITCHANGES-081).
    columns: Option<TreeColumns>,
    /// Whether the columns and their headings are shown now.
    are_columns_shown: bool,
    /// Which heading is sorted, and whether its rows go up. `None` shows no arrow.
    sorting: Option<(&'static str, bool)>,
    /// The field for the name of a row, while the owner has one edited (FILEOP-070).
    name_field: Option<TreeNameField>,
    /// Whether clicks with Ctrl and Shift select several rows.
    selects_several: bool,
    /// Whether and how rows are dragged (FILEOP-150).
    pub(crate) dragging: TreeDragging,
}

impl EventEmitter<TreeViewEvent> for TreeView {}

impl Default for TreeView {
    fn default() -> Self {
        Self::new()
    }
}

impl TreeView {
    /// Creates an empty tree view.
    pub fn new() -> Self {
        Self {
            rows: RowSource { row_count: 0, build_rows: Rc::new(|_, _| Vec::new()) },
            name: SharedString::new_static("tree"),
            scroll_bar_name: None,
            selected: None,
            context_row: None,
            not_implemented: Rc::default(),
            has_names_only: false,
            status_slot: StatusSlot::Shown,
            hovered_row: None,
            marks_row_under_pointer: false,
            viewport_bounds: Rc::default(),
            focus_handle: None,
            row_height: None,
            row_indent: None,
            text_color: None,
            dim_text_color: None,
            hover_fill: None,
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            wide_rows: WideRows::EndWithEllipsis,
            side_scroll: SideScroll::new(),
            widest_row: Rc::default(),
            columns: None,
            are_columns_shown: false,
            sorting: None,
            name_field: None,
            selects_several: false,
            dragging: TreeDragging::default(),
        }
    }

    /// Returns the view with the two columns `first` and `second` and their headings above the rows, shown while [`Self::set_columns_shown`] says so
    /// (GITCHANGES-081).
    #[must_use]
    pub const fn with_columns(mut self, columns: TreeColumns) -> Self {
        self.columns = Some(columns);
        self
    }

    /// Shows the columns and their headings, or hides them again.
    pub fn set_columns_shown(&mut self, is_shown: bool, context: &mut Context<'_, Self>) {
        if self.are_columns_shown != is_shown {
            self.are_columns_shown = is_shown;
            context.notify();
        }
    }

    /// Shows which heading the rows are sorted by and its arrow's direction, or `None` for no arrow.
    pub fn set_sorting(&mut self, sorting: Option<(&'static str, bool)>, context: &mut Context<'_, Self>) {
        if self.sorting != sorting {
            self.sorting = sorting;
            context.notify();
        }
    }

    /// Returns the view drawing its selected row in the look of a tree without the focus while `focus_handle` does not have
    /// it (THEMEDARK-122).
    #[must_use]
    pub fn with_focus_handle(mut self, focus_handle: FocusHandle) -> Self {
        self.focus_handle = Some(focus_handle);
        self
    }

    /// Returns the view reporting clicks with Ctrl and Shift as [`TreeViewEvent::SelectionChanged`], for an owner that lets the user select several rows
    /// (FILEOP-140). Other trees take them for ordinary clicks.
    #[must_use]
    pub const fn with_several_selected(mut self) -> Self {
        self.selects_several = true;
        self
    }

    /// Returns the view as the tree of a dialog, whose rows have names and chevrons and no icons, on the dialog's fill (OPTIONS-020). The icons of its rows are
    /// not used.
    #[must_use]
    pub fn with_names_only(mut self) -> Self {
        self.has_names_only = true;
        self
    }

    /// Returns the view without the status glyph slot of its rows, for a tree whose rows never have a status (GITCHANGES-045).
    #[must_use]
    pub fn without_status_slot(mut self) -> Self {
        self.status_slot = StatusSlot::Hidden;
        self
    }

    /// Returns the view that scrolls to the side when a row in view is wider than the tree, with a scroll bar at its bottom called
    /// `{name}-horizontal-scroll-bar` in debug selectors. The texts of its rows are cut off at its edge without an ellipsis, and show whole in a tooltip then
    /// (SETREE-013, SETREE-039, SETREE-040). It is for rows of a chevron, an icon and a text: buttons, letters and second columns would not stay at the right
    /// edge. Without this, texts that do not fit end with an ellipsis.
    #[must_use]
    pub fn with_side_scrolling(mut self) -> Self {
        self.wide_rows = WideRows::ScrollToTheSide;
        self
    }

    /// Returns the view whose scroll bar is called `name` in debug selectors, instead of `{name}-scroll-bar` (AGENTS.md rule 45).
    #[must_use]
    pub fn with_scroll_bar_name(mut self, name: impl Into<SharedString>) -> Self {
        self.scroll_bar_name = Some(name.into());
        self
    }

    /// Returns the view called `name`, which tells the trees, their rows, their parts and their scroll bars apart in debug selectors (AGENTS.md rule 45): the
    /// row 0 of a tree called `some-tree` is `some-tree-row-0`, its chevron `some-tree-row-0-chevron`, its text `some-tree-row-0-text`, its letter
    /// `some-tree-row-0-letter`, the button for the command `git.stage` `some-tree-row-0-stage` and its scroll bar `some-tree-scroll-bar`. Without a name the
    /// tree is called `tree`.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<SharedString>) -> Self {
        self.name = name.into();
        self
    }

    /// Returns the view whose rows are `row_height` high and whose levels are indented by `indent`, as the trees of the Git Changes
    /// window are (GITCHANGES-045). Without this, the rows use the theme's sizes for trees.
    #[must_use]
    pub const fn with_row_geometry(mut self, row_height: LogicalPixels, indent: LogicalPixels) -> Self {
        self.row_height = Some(row_height);
        self.row_indent = Some(indent);
        self
    }

    /// Returns the view whose rows use `text` for their normal text, `dim_text` for dimmed text and `hover_fill` for the row under the
    /// pointer, as the trees of the Git Changes window are colored (THEMEDARK-166, THEMEDARK-167). Without this, the rows use the
    /// theme's usual tree colors.
    #[must_use]
    pub const fn with_row_colors(mut self, text: ThemeColor, dim_text: ThemeColor, hover_fill: ThemeColor) -> Self {
        self.text_color = Some(text);
        self.dim_text_color = Some(dim_text);
        self.hover_fill = Some(hover_fill);
        self
    }

    /// Returns the sizes the rows are laid out with.
    fn row_geometry(&self, theme: &Theme) -> RowGeometry {
        if self.has_names_only {
            RowGeometry { row_height: theme.metrics.options_tree_row_height, indent: theme.metrics.options_tree_indent }
        } else {
            RowGeometry { row_height: self.row_height.unwrap_or(theme.metrics.tree_row_height), indent: self.row_indent.unwrap_or(theme.metrics.tree_indent) }
        }
    }

    /// Returns the colors the rows are drawn with.
    fn row_colors(&self, theme: &Theme) -> RowColors {
        RowColors {
            text: self.text_color.unwrap_or(theme.colors.text_primary),
            dim_text: self.dim_text_color.unwrap_or(theme.colors.text_secondary),
            hover_fill: self.hover_fill.unwrap_or(theme.colors.highlight_fill),
        }
    }

    /// Returns the index of the row that is selected, if one is.
    pub const fn selected_index(&self) -> Option<usize> {
        self.selected
    }

    /// Draws the row under the pointer with the highlight fill across the tree, as the trees of the Git Changes window do (GITCHANGES-052, THEMEDARK-167).
    /// Trees that do not ask for it keep their rows as they are.
    pub fn mark_row_under_pointer(&mut self, context: &mut Context<'_, Self>) {
        self.marks_row_under_pointer = true;
        context.notify();
    }

    /// Shows `rows`, with `selected` selected.
    pub fn set_rows(&mut self, rows: Vec<TreeRow>, selected: Option<usize>, context: &mut Context<'_, Self>) {
        self.set_row_source(rows.len(), move |range, _| rows.get(range).unwrap_or_default().to_vec(), selected, context);
    }

    /// Shows `row_count` rows with `selected` selected. `build_rows` returns the rows at a range of indices, in order; it is
    /// called for the rows in view each time the view is drawn.
    pub fn set_row_source(
        &mut self,
        row_count: usize,
        build_rows: impl Fn(Range<usize>, &App) -> Vec<TreeRow> + 'static,
        selected: Option<usize>,
        context: &mut Context<'_, Self>,
    ) {
        self.rows = RowSource { row_count, build_rows: Rc::new(build_rows) };
        self.selected = selected.filter(|index| *index < row_count);
        self.context_row = None;
        self.not_implemented = Rc::default();
        self.hovered_row = self.hovered_row.filter(|index| *index < row_count);
        self.follow_rows_while_dragging(context);
        context.notify();
    }

    /// Draws the rows at the indices `rows` in the not-implemented red, their chevrons included (OPTIONS-031), and the others as usual. It holds until the next
    /// rows are shown.
    pub fn set_not_implemented_rows(&mut self, rows: BTreeSet<usize>, context: &mut Context<'_, Self>) {
        self.not_implemented = Rc::new(rows);
        context.notify();
    }

    /// Shows `name_field` in the place of the name of its row, or every name again. It holds until this is called again, so an owner that shows other rows
    /// says anew which row has the field (FILEOP-070, FILEOP-084).
    pub fn set_name_field(&mut self, name_field: Option<TreeNameField>, context: &mut Context<'_, Self>) {
        self.name_field = name_field;
        context.notify();
    }

    /// Selects the row at `index`, or nothing.
    pub fn set_selected(&mut self, selected: Option<usize>, context: &mut Context<'_, Self>) {
        self.selected = selected.filter(|index| *index < self.rows.row_count);
        context.notify();
    }

    /// Marks the row at `index` as the one a context menu is open on, or no row.
    pub fn set_context_row(&mut self, context_row: Option<usize>, context: &mut Context<'_, Self>) {
        self.context_row = context_row.filter(|index| *index < self.rows.row_count);
        context.notify();
    }

    /// Does what the key of `event` means in the tree, and returns whether the tree used it. The keys that move the selection emit [`TreeViewEvent::Selected`]
    /// for the row to select and scroll it into view; Enter emits [`TreeViewEvent::Activated`] for the selected row; Right on a collapsed row and Left on an
    /// expanded one emit [`TreeViewEvent::Toggled`]; Right on an expanded row selects its first child, and Left on a row that is not expanded selects its
    /// parent; Shift+F10 and the menu key scroll the selected row into view and emit [`TreeViewEvent::ContextMenuRequested`] for it. The tree changes nothing
    /// itself: its owner changes the selection or what is expanded when it handles the event. Other keys with modifiers, keys the tree does not use, Left,
    /// Right and the keys for the menu without a selected row, and any key while the tree has no rows, are left to the owner.
    pub fn key_down(&mut self, event: &KeyDownEvent, context: &mut Context<'_, Self>) -> bool {
        if is_context_menu_key(&event.keystroke) {
            return self.ask_for_context_menu(context);
        }
        if event.keystroke.modifiers.modified() || self.rows.row_count == 0 {
            return false;
        }
        let last = self.rows.row_count.saturating_sub(1);
        let current = self.selected.filter(|index| *index <= last);
        let page = self.rows_in_view(context);
        let step = |distance: usize, is_down: bool| match current {
            Some(position) if is_down => position.saturating_add(distance).min(last),
            Some(position) => position.saturating_sub(distance),
            None => 0,
        };
        let target = match event.keystroke.key.as_str() {
            "up" => step(1, false),
            "down" => step(1, true),
            "pageup" => step(page, false),
            "pagedown" => step(page, true),
            "home" => 0,
            "end" => last,
            "enter" => {
                if let Some(index) = current {
                    context.emit(TreeViewEvent::Activated(index));
                }
                return true;
            }
            "left" => return self.arrow_key(false, context),
            "right" => return self.arrow_key(true, context),
            _ => return false,
        };
        self.select_key(target, context);
        true
    }

    /// Scrolls just as far as it takes to show the row at `index`.
    pub fn scroll_to_row(&self, index: usize) {
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
    }

    /// Returns how far the rows are scrolled, for [`Self::set_scroll_offset`].
    pub fn scroll_offset(&self) -> Point<Pixels> {
        self.scroll.0.borrow().base_handle.offset()
    }

    /// Scrolls the rows as far as `offset`, which is zero at the top, instead of where they were about to go. Past the last
    /// row it stops there.
    pub fn set_scroll_offset(&self, offset: Point<Pixels>) {
        let mut state = self.scroll.0.borrow_mut();
        state.deferred_scroll_to_item = None;
        state.base_handle.set_offset(offset);
    }

    /// Returns the index of the first row in view, of which a part may be hidden. For [`Self::show_row_at_top`].
    pub fn first_row_in_view(&self, app: &App) -> usize {
        // A little more than nothing, because the offset of a row is not always exact.
        let scrolled = (-self.scroll_offset().y + px(0.5)).max(px(0.));
        usize::from(px(scrolled / self.height_of_rows(app)))
    }

    /// Scrolls so that the row at `index` is the first in view, or as far as the rows go. How far they are scrolled to the side stays.
    pub fn show_row_at_top(&self, index: usize, app: &App) {
        self.set_scroll_offset(point(self.scroll_offset().x, -self.height_of_rows(app) * index));
    }

    /// Scrolls so that the row at `to`, which was at `from` before others came or went above it, stays where it is in view.
    pub fn keep_row_in_place(&self, (from, to): (usize, usize), app: &App) {
        if from != to {
            let offset = self.scroll_offset();
            let height = self.height_of_rows(app);
            self.set_scroll_offset(point(offset.x, offset.y + height * from - height * to));
        }
    }

    /// Returns how many whole rows fit in the tree as it was drawn last, and at least one. Page Up and Page Down go as far in [`Self::key_down`]; an owner that
    /// handles these keys itself can go another way.
    pub fn rows_in_view(&self, app: &App) -> usize {
        let theme = ActiveTheme::of(app);
        let row_height = self.row_geometry(&theme).row_height;
        usize::from(px(self.scroll.0.borrow().base_handle.bounds().size.height / px(row_height.get()))).max(1)
    }

    /// Asks the owner for the context menu of the selected row, directly below it, and returns whether there is one (CTXMENU-010).
    fn ask_for_context_menu(&self, context: &mut Context<'_, Self>) -> bool {
        let Some(index) = self.selected.filter(|index| *index < self.rows.row_count) else { return false };
        let row_height = to_pixels(self.row_geometry(&ActiveTheme::of(context)).row_height);
        context.emit(TreeViewEvent::ContextMenuRequested { index, position: show_row_for_menu(&self.scroll, index, row_height) });
        context.notify();
        true
    }

    /// Returns what the click `event` on the row at `index` means.
    pub(crate) fn event_of_click(&self, index: usize, event: &MouseDownEvent, app: &App) -> TreeViewEvent {
        match (event.modifiers.shift, event.modifiers.secondary(app)) {
            (true, _) if self.selects_several => TreeViewEvent::SelectionChanged { index, change: SelectionChange::Range },
            (false, true) if self.selects_several => TreeViewEvent::SelectionChanged { index, change: SelectionChange::Toggle },
            _ if event.click_count >= 2 => TreeViewEvent::Activated(index),
            _ => TreeViewEvent::Selected(index),
        }
    }

    /// Reports the row at `index` as the one a key selected, and scrolls it into view, without changing the tree's selection.
    fn select_key(&self, index: usize, context: &mut Context<'_, Self>) {
        self.scroll.scroll_to_item(index, ScrollStrategy::Nearest);
        context.emit(TreeViewEvent::Selected(index));
        context.notify();
    }

    /// Does what Left, when `is_right` is false, or Right does from the selected row, and returns whether the tree used the key. The tree changes nothing
    /// itself.
    fn arrow_key(&self, is_right: bool, context: &mut Context<'_, Self>) -> bool {
        let Some(index) = self.selected.filter(|index| *index < self.rows.row_count) else { return false };
        let app: &App = context;
        let rows = (self.rows.build_rows)(index..index.saturating_add(1).min(self.rows.row_count), app);
        let Some((expansion, depth)) = rows.first().map(|row| (row.expansion, row.depth)) else { return true };
        match (expansion, is_right) {
            (RowExpansion::Collapsed, true) | (RowExpansion::Expanded, false) => {
                context.emit(TreeViewEvent::Toggled(index));
            }
            (RowExpansion::Expanded, true) => {
                if let Some(child) = self.child_of(index, depth, app) {
                    self.select_key(child, context);
                }
            }
            (RowExpansion::Collapsed | RowExpansion::None, false) => {
                if let Some(parent) = self.parent_of(index, depth, app) {
                    self.select_key(parent, context);
                }
            }
            (RowExpansion::None, true) => {}
        }
        true
    }

    /// Updates the row under the pointer from `event`, for the tree drawn at the recorded viewport bounds.
    fn pointer_moved(&mut self, event: &MouseMoveEvent, _window: &mut Window, context: &mut Context<'_, Self>) {
        if self.viewport_bounds.get().is_some() {
            self.set_hovered_row(self.row_at(event.position, context), context);
        }
    }

    /// Returns the row that is drawn at `position` in the window, if there is one.
    pub(crate) fn row_at(&self, position: Point<Pixels>, app: &App) -> Option<usize> {
        let bounds = self.viewport_bounds.get().filter(|bounds| bounds.contains(&position))?;
        let row_height = f32::from(self.height_of_rows(app));
        let from_top = f32::from(position.y - bounds.top() - self.scroll_offset().y);
        if from_top < 0.0 || row_height <= 0.0 {
            return None;
        }
        Some(usize::from(px(from_top / row_height))).filter(|index| *index < self.rows.row_count)
    }

    /// Returns where the rows were drawn last in the window.
    pub(crate) fn drawn_bounds(&self) -> Option<Bounds<Pixels>> {
        self.viewport_bounds.get()
    }

    /// Returns the height of a row.
    pub(crate) fn height_of_rows(&self, app: &App) -> Pixels {
        to_pixels(self.row_geometry(&ActiveTheme::of(app)).row_height)
    }

    /// Returns the height of all rows together.
    pub(crate) fn height_of_all_rows(&self, app: &App) -> Pixels {
        self.height_of_rows(app) * self.rows.row_count
    }

    /// Returns whether the row at `index` is one of several that are selected.
    pub(crate) fn is_one_of_several(&self, index: usize, app: &App) -> bool {
        let rows = (self.rows.build_rows)(index..index.saturating_add(1).min(self.rows.row_count), app);
        rows.first().is_some_and(|row| row.mark == Some(TreeRowMark::Selected))
    }

    /// Returns whether the name of the row at `index` is being edited in a field.
    pub(crate) fn is_name_edited_at(&self, index: usize) -> bool {
        self.name_field.as_ref().is_some_and(|name_field| name_field.row == index)
    }

    /// Sets the row under the pointer to `hovered` and draws the tree again when it changed.
    fn set_hovered_row(&mut self, hovered: Option<usize>, context: &mut Context<'_, Self>) {
        if self.hovered_row != hovered {
            self.hovered_row = hovered;
            context.notify();
        }
    }

    /// Returns the row that is the first child of the row at `index` at `depth`, when it is shown.
    fn child_of(&self, index: usize, depth: usize, app: &App) -> Option<usize> {
        let child = index.checked_add(1).filter(|child| *child < self.rows.row_count)?;
        let rows = (self.rows.build_rows)(child..child.saturating_add(1), app);
        rows.first().filter(|row| row.depth > depth).map(|_| child)
    }

    /// Returns the row of the parent of the row at `index` at `depth`: the nearest row above it that is shallower.
    fn parent_of(&self, index: usize, depth: usize, app: &App) -> Option<usize> {
        let mut end = index;
        while end > 0 {
            let start = end.saturating_sub(PARENT_SCAN);
            let rows = (self.rows.build_rows)(start..end, app);
            if let Some(offset) = rows.iter().rposition(|row| row.depth < depth) {
                return Some(start + offset);
            }
            end = start;
        }
        None
    }
}

impl Render for TreeView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let (theme, entity) = (ActiveTheme::of(context), context.entity());
        let is_focused = self.focus_handle.as_ref().is_none_or(|focus_handle| focus_handle.is_focused(window));
        let columns = self.columns.filter(|_| self.are_columns_shown);
        if self.rows.row_count == 0 {
            // No row is drawn that would say so.
            self.widest_row.set(px(0.0));
        }
        let needed_width = self.widest_row.get();
        self.side_scroll.stay_inside(needed_width);
        let marks = self.row_marks(&theme, columns, is_focused);
        let background = if self.has_names_only { theme.colors.dialog_fill } else { theme.colors.tool_window_background };
        let name = self.name.clone();
        let scroll_bar_selector = self.scroll_bar_name.clone().unwrap_or_else(|| format!("{name}-scroll-bar").into());
        let scroll_bar = self
            .scroll_bar
            .is_needed(&self.scroll.0.borrow().base_handle)
            .then(|| self.scroll_bar.render(&self.scroll.0.borrow().base_handle, scroll_bar_selector, |view: &mut Self| &mut view.scroll_bar, &theme, context));
        let right_inset = px(if scroll_bar.is_some() { ListScrollBar::WIDTH } else { 0.0 });

        let list = self.render_list(&marks, &theme, &entity);
        let name_out_of_view =
            self.name_field.as_ref().map(|name_field| name_field.render_out_of_view(Rc::clone(&marks.is_name_field_in_row), &theme, window, context));
        let in_step = self.scroll_bar.keep_in_step(&self.scroll.0.borrow().base_handle, scroll_bar.is_some(), context);
        let to_the_side = self.scrolls_to_the_side().then(|| self.side_scroll.track(needed_width, right_inset));
        let side_in_step =
            self.scrolls_to_the_side().then(|| div().child(self.keep_widest_row_in_step(needed_width, context)).child(self.side_scroll.keep_in_step(context)));
        let list_area = div().size_full().pr(right_inset).child(list);
        let recorded_bounds = Rc::clone(&self.viewport_bounds);
        let row_area = canvas(move |drawn, _, _| recorded_bounds.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().left_0().bottom_0().right(right_inset);
        let headings = self.heading_row(columns, &marks, &name, &theme, &entity);
        let frame = div()
            .relative()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(row_area)
            .children(to_the_side)
            .child(list_area)
            .children(name_out_of_view)
            .child(in_step)
            .children(side_in_step)
            .children(scroll_bar);
        let side_scroll_bar = self.render_side_scroll_bar(right_inset, &theme, context);
        let view = div()
            .id(SharedString::from(format!("{name}-view")))
            .flex()
            .flex_col()
            .size_full()
            .bg(to_color(background))
            .text_color(to_color(marks.colors.text))
            .on_mouse_move(context.listener(Self::pointer_moved))
            .on_hover(context.listener(|view: &mut Self, is_inside: &bool, _, context| {
                if !*is_inside {
                    view.set_hovered_row(None, context);
                }
            }))
            .children(headings)
            .child(frame)
            .children(side_scroll_bar)
            .children(self.render_drag(&theme, window, context));
        self.with_files_from_outside(view, context)
    }
}

impl TreeView {
    /// Returns the scroll bar to the side, if there is anything to scroll to. The vertical one beside it is `right_inset` wide; the square between the two is
    /// there only when both are (SETREE-039).
    fn render_side_scroll_bar(&self, right_inset: Pixels, theme: &Theme, context: &Context<'_, Self>) -> Option<Div> {
        let square = (right_inset > px(0.0)).then(|| {
            let selector = format!("{}-scroll-bar-corner", self.name);
            div().debug_selector(move || selector).absolute().top_0().right_0().h_full().w(right_inset).bg(to_color(theme.colors.scroll_bar_corner))
        });
        let bar = self.side_scroll.render_bar(&self.name, right_inset, |view: &mut Self| &mut view.side_scroll.bar, theme, context)?;
        Some(div().relative().flex_none().w_full().child(bar).children(square))
    }

    /// Returns whether rows that are wider than the tree can be scrolled to the side.
    fn scrolls_to_the_side(&self) -> bool {
        self.wide_rows == WideRows::ScrollToTheSide
    }

    /// Returns the list of the rows in view, which stand out as `marks` say.
    fn render_list(&self, marks: &RowMarks, theme: &Theme, entity: &Entity<Self>) -> UniformList {
        let (build_rows, row_count) = (Rc::clone(&self.rows.build_rows), self.rows.row_count);
        let (name, marks, theme, entity) = (self.name.clone(), marks.clone(), theme.clone(), entity.clone());
        let has_status_slot = self.status_slot == StatusSlot::Shown;
        let list_id = SharedString::from(format!("{name}-rows"));
        let side = self.scrolls_to_the_side().then(|| (Rc::clone(&self.widest_row), self.rows_beside_side_scroll_bar(&theme)));
        let mut list = uniform_list(list_id, row_count, move |range, list_window, app| {
            let beside = side.as_ref().map_or(0, |(_, count)| *count);
            marks.is_name_field_in_row.set(marks.name_field.as_ref().is_some_and(|name_field| range.contains(&name_field.row)));
            let measured = range.start.saturating_sub(beside)..range.end.saturating_add(beside).min(row_count);
            let rows = build_rows(measured.clone(), app);
            let renderer = RowRenderer { entity: &entity, name: &name, marks: &marks, has_status_slot, theme: &theme, window: list_window, app };
            if let Some((widest_row, _)) = &side {
                widest_row.set(rows.iter().map(|row| renderer.needed_width(row)).fold(px(0.0), Pixels::max));
            }
            measured.zip(&rows).filter(|(index, _)| range.contains(index)).map(|(index, row)| renderer.render(index, row)).collect()
        })
        .track_scroll(&self.scroll)
        .size_full();
        // Otherwise a wheel that turns to the side scrolls up and down.
        list.style().restrict_scroll_to_axis = self.scrolls_to_the_side().then_some(true);
        list
    }

    /// Returns how many rows above and below those in view the horizontal scroll bar can cover. Their widths count while it shows, because it would go and come
    /// again and again if the row that needs it were the one that it covers.
    fn rows_beside_side_scroll_bar(&self, theme: &Theme) -> usize {
        if self.side_scroll.is_bar_needed() { usize::from(px((ListScrollBar::WIDTH / self.row_geometry(theme).row_height.get()).ceil())) } else { 0 }
    }

    /// Returns an element without a size that draws the tree again when its widest row in view turns out to need another width than `needed_width`, with which
    /// it is drawn now. It comes after the rows, because which of them are in view is known only once they were laid out.
    fn keep_widest_row_in_step(&self, needed_width: Pixels, context: &Context<'_, Self>) -> impl IntoElement + use<> {
        let (widest_row, view) = (Rc::clone(&self.widest_row), context.weak_entity());
        let check = move |_: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            if widest_row.get() != needed_width {
                app.defer(move |later_app| {
                    if view.update(later_app, |_, view_context| view_context.notify()).is_err() {
                        tracing::debug!("a tree is gone");
                    }
                });
            }
        };
        canvas(check, |_, (), _, _| {}).absolute().size_0()
    }

    /// Returns the heading row when the columns are shown, with an arrow after the heading that is sorted.
    fn heading_row(&self, columns: Option<TreeColumns>, marks: &RowMarks, name: &str, theme: &Theme, entity: &Entity<Self>) -> Option<AnyElement> {
        columns.map(|shown| {
            let has_status_slot = self.status_slot == StatusSlot::Shown;
            HeadingsRenderer { columns: shown, sorting: self.sorting, geometry: self.row_geometry(theme), marks, name, theme, entity, has_status_slot }.render()
        })
    }

    /// Returns how the rows stand out: the selected row, the row under the pointer, and the colors and geometry they are drawn with.
    fn row_marks(&self, theme: &Theme, columns: Option<TreeColumns>, is_focused: bool) -> RowMarks {
        RowMarks {
            selected: self.selected,
            context_row: self.context_row,
            is_focused,
            not_implemented: Rc::clone(&self.not_implemented),
            has_names_only: self.has_names_only,
            hovered_row: self.hovered_row,
            marks_row_under_pointer: self.marks_row_under_pointer,
            side_offset: self.scrolls_to_the_side().then(|| self.side_scroll.offset()),
            viewport_bounds: Rc::clone(&self.viewport_bounds),
            geometry: self.row_geometry(theme),
            colors: self.row_colors(theme),
            columns,
            name_field: self.name_field.clone(),
            is_name_field_in_row: Rc::default(),
            drop_target: self.dragging.target_row(),
        }
    }
}

/// Draws the heading row of a tree's columns.
struct HeadingsRenderer<'headings> {
    /// The columns.
    columns: TreeColumns,
    /// The column that is sorted and whether it is ascending, when one is.
    sorting: Option<(&'static str, bool)>,
    /// The geometry of the rows below the headings.
    geometry: RowGeometry,
    /// The rows' colors.
    marks: &'headings RowMarks,
    /// The tree's name, for debug selectors.
    name: &'headings str,
    /// The theme to draw with.
    theme: &'headings Theme,
    /// The tree, to emit which heading was clicked.
    entity: &'headings Entity<TreeView>,
    /// Whether the rows below the headings reserve the status glyph slot.
    has_status_slot: bool,
}

impl HeadingsRenderer<'_> {
    /// Returns the heading row, with an arrow after the heading that is sorted.
    fn render(self) -> AnyElement {
        let HeadingsRenderer { columns, sorting, geometry, marks, name, theme, entity, has_status_slot } = self;
        let metrics = &theme.metrics;
        let color = to_color(marks.colors.dim_text);
        let cell = |column: TreeColumn, is_first: bool| {
            let id = column.id;
            let label = div().min_w_0().truncate().child(column.heading);
            let arrow = sorting.filter(|(sorted, _)| *sorted == id).map(|(_, is_up)| sort_arrow(is_up, name, id, theme));
            let mut place = div()
                .id(ElementId::Name(format!("{name}-heading-{id}").into()))
                .debug_selector({
                    let name = name.to_owned();
                    move || format!("{name}-heading-{id}")
                })
                .flex()
                .flex_row()
                .items_center()
                .h_full()
                .min_w_0()
                .text_color(color)
                .child(label)
                .children(arrow);
            place = if is_first { place.w(px(columns.first_width.get())).flex_none() } else { place.flex_1() };
            let entity = entity.clone();
            place.on_mouse_down(MouseButton::Left, move |_, _, app| {
                entity.update(app, |_, click_context| click_context.emit(TreeViewEvent::HeadingClicked(id)));
            })
        };
        let indent = geometry.indent.get();
        div()
            .debug_selector({
                let name = name.to_owned();
                move || format!("{name}-headings")
            })
            .flex_none()
            .w_full()
            .h(px(metrics.column_heading_height.get()))
            .flex()
            .flex_row()
            .items_center()
            .border_1()
            .border_color(transparent_black())
            .pl(px(ROW_LEFT + indent - 1.0))
            .child(div().w(px(CHEVRON_SLOT)).flex_none())
            .when(has_status_slot, |headings| headings.child(div().w(to_pixels(metrics.tree_status_slot_width)).flex_none()))
            .child(div().w(px(metrics.icon_size.get())).flex_none())
            .child(div().w(px(ICON_TEXT_GAP)).flex_none())
            .child(cell(columns.first, true))
            .child(cell(columns.second, false))
            .into_any_element()
    }
}

/// Returns the small arrow after the heading `id` of a tree called `name`, pointing up when `is_up` and its rows are in that order.
fn sort_arrow(is_up: bool, name: &str, id: &str, theme: &Theme) -> Div {
    let corners = move |bounds: Bounds<Pixels>| {
        let middle = bounds.center().x;
        if is_up {
            [point(middle, bounds.top()), bounds.bottom_right(), bounds.bottom_left()]
        } else {
            [point(middle, bounds.bottom()), bounds.bottom_right(), point(bounds.left(), bounds.top())]
        }
    };
    let selector = format!("{name}-heading-{id}-sorted-{}", if is_up { "up" } else { "down" });
    div()
        .debug_selector(move || selector)
        .flex_none()
        .ml(px(theme.metrics.list_cell_inset.get()))
        .w(px(theme.metrics.column_sort_mark_width.get()))
        .h(px(theme.metrics.column_sort_mark_height.get()))
        .child(triangle(corners, to_color(theme.colors.column_heading_text)).size_full())
}

/// Draws the rows of a tree that are in view, and attaches what the pointer and clicks do on them.
struct RowRenderer<'render> {
    /// The tree view that owns the rows.
    entity: &'render Entity<TreeView>,
    /// The tree's name, for debug selectors and element ids.
    name: &'render SharedString,
    /// The selected row, the focused tree and the rows that stand out.
    marks: &'render RowMarks,
    /// Whether the rows reserve the status glyph slot.
    has_status_slot: bool,
    /// The theme the rows are drawn with.
    theme: &'render Theme,
    /// The window the rows are drawn in.
    window: &'render Window,
    /// The application, for whether the commands of buttons are implemented.
    app: &'render App,
}

impl RowRenderer<'_> {
    /// Draws the row `row` at `index`.
    fn render(&self, index: usize, row: &TreeRow) -> AnyElement {
        let depth = f32::from(u16::try_from(row.depth).unwrap_or(u16::MAX));
        let metrics = &self.theme.metrics;
        let geometry = self.marks.geometry;
        let (row_height, indent) = (geometry.row_height, geometry.indent);
        let is_implemented = !self.marks.not_implemented.contains(&index);
        let is_hovered = self.marks.hovered_row == Some(index);
        let shows_buttons = is_hovered || (self.marks.is_focused && self.marks.selected == Some(index)) || row.button_reveal == crate::RowButtonReveal::Always;
        let selector_name = self.name.clone();
        let element = div()
            .id(ElementId::Integer(u64::try_from(index).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("{selector_name}-row-{index}"))
            .relative()
            .h(px(row_height.get()))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .overflow_hidden()
            .border_1()
            .border_color(transparent_black())
            .pl(px(ROW_LEFT + depth * indent.get() - 1.0))
            .when(self.is_edited(index) && self.is_highlighted(index, row), |edited| edited.child(self.frame_below_the_field(index)))
            .child(self.chevron_slot(index, row))
            .when(self.marks.has_names_only, |names| names.child(div().w(px(metrics.options_tree_name_gap.get())).flex_none()))
            .when(!self.marks.has_names_only, |with_icon| {
                let with_status = if self.has_status_slot { with_icon.child(self.status_slot(index, row)) } else { with_icon };
                with_status
                    .children(row.check.map(|check| self.check_slot(index, check)))
                    .child(self.icon_slot(row))
                    .child(div().w(px(ICON_TEXT_GAP)).flex_none())
            })
            .child(self.text_area(index, row, is_implemented))
            .children(row.trailing_icon.map(|icon_name| {
                let trailing_selector = self.name.clone();
                div()
                    .debug_selector(move || format!("{trailing_selector}-row-{index}-trailing"))
                    .flex_none()
                    .flex()
                    .items_center()
                    .child(icon(icon_name, self.window))
            }))
            .when(!row.buttons.is_empty(), |with_buttons| with_buttons.child(self.buttons_slot(index, row, shows_buttons)))
            .when(!row.buttons.is_empty() || row.letter.is_some(), |with_right| with_right.child(self.letter_slot(index, row)));
        let element = self.with_clicks(element, index);
        let element = attach_tooltip(element, row);
        self.with_look(element, index, row, is_hovered).into_any_element()
    }

    /// Returns the slot of the row's chevron, with the chevron, its not-implemented wash and its click handler when the row has one.
    fn chevron_slot(&self, index: usize, row: &TreeRow) -> Div {
        let mut slot = div().w(px(CHEVRON_SLOT)).h_full().flex().items_center().justify_center().flex_none();
        // What follows in the row moves with it.
        if let Some(offset) = self.marks.side_offset {
            slot = slot.ml(offset);
        }
        let Some(name) = row.expansion.icon_name() else { return slot };
        let wash = to_color(self.theme.colors.not_implemented_icon_wash);
        let selector_name = self.name.clone();
        let mut glyph = div().relative().debug_selector(move || format!("{selector_name}-row-{index}-chevron")).child(icon(name, self.window));
        if self.marks.not_implemented.contains(&index) {
            glyph = glyph.child(div().absolute().inset_0().bg(wash));
        }
        let toggle_entity = self.entity.clone();
        slot = slot.child(glyph).on_mouse_down(MouseButton::Left, move |_, _, app| {
            app.stop_propagation();
            toggle_entity.update(app, |_, context| context.emit(TreeViewEvent::Toggled(index)));
        });
        slot
    }

    /// Returns the check box of the row at `index`, which shows `check`, with the space after it. A click on either is one on the box and none on the row.
    fn check_slot(&self, index: usize, check: TreeRowCheck) -> Div {
        let (metrics, colors) = (&self.theme.metrics, &self.theme.colors);
        let name = SharedString::from(format!("{}-row-{index}-tick", self.name));
        let size = (metrics.list_check_box_size, metrics.list_check_box_size);
        let (outline, mark) = (colors.dialog_check_box_outline, colors.dialog_check_box_mark);
        let shown = match check {
            TreeRowCheck::Ticked => outlined_check_box(true, name.clone(), size, outline, mark),
            TreeRowCheck::Unticked => outlined_check_box(false, name.clone(), size, outline, mark),
            TreeRowCheck::Partly => mixed_check_box(name.clone(), size, outline, mark),
        };
        let entity = self.entity.clone();
        div()
            .h_full()
            .flex_none()
            .flex()
            .items_center()
            .pr(to_pixels(metrics.list_check_box_gap))
            .child(shown.debug_selector(move || name.to_string()))
            .on_mouse_down(MouseButton::Left, move |_, _, app| {
                app.stop_propagation();
                entity.update(app, |_, context| context.emit(TreeViewEvent::CheckClicked(index)));
            })
    }

    /// Returns the slot of the icon of `row`, with the icon and what lies over it. The slot stays, empty, for a row without an icon.
    fn icon_slot(&self, row: &TreeRow) -> Div {
        let overlay = row.icon_overlay.map(|name| div().absolute().top_0().left_0().child(icon(name, self.window)));
        let slot = div().relative().flex_none().size(to_pixels(self.theme.metrics.icon_size));
        slot.children(row.icon.map(|name| icon(name, self.window))).children(overlay).opacity(self.opacity_of_icons(row))
    }

    /// Returns how opaque the icon and the status glyph of `row` are, from 0 to 1: those of something that was cut are half see-through (THEMEDARK-280).
    fn opacity_of_icons(&self, row: &TreeRow) -> f32 {
        if row.is_cut { f32::from(self.theme.colors.cut_icon_opacity) / f32::from(u8::MAX) } else { 1.0 }
    }

    /// Returns the slot of the row's status glyph, with the glyph and its tooltip when the row has a status. The slot stays, empty, for every other row
    /// (SETREE-008, GITLINK-020, GITLINK-022, GITLINK-023); a row without a status needs neither an element id nor a tooltip.
    fn status_slot(&self, index: usize, row: &TreeRow) -> AnyElement {
        let metrics = &self.theme.metrics;
        let slot = div().w(to_pixels(metrics.tree_status_slot_width)).h_full().flex_none().flex().items_center().justify_center();
        let Some(status) = row.status else {
            let name = self.name.as_ref();
            return slot.debug_selector(move || format!("{name}-row-{index}-status")).into_any_element();
        };
        let id_name = self.name.clone();
        let selector_name = self.name.clone();
        let glyph = div().opacity(self.opacity_of_icons(row)).child(icon_of_size(status.icon(), metrics.tree_status_glyph_size, self.window));
        let bounds = ToolbarButtonBounds::default();
        let bounds_cell = Rc::clone(&bounds);
        let recorder = canvas(move |drawn, _, _| bounds_cell.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().left_0().size_full();
        let tooltip = SharedString::new_static(status.tooltip());
        slot.id(ElementId::NamedInteger(id_name, u64::try_from(index).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("{selector_name}-row-{index}-status"))
            .relative()
            .child(glyph)
            .child(recorder)
            .tooltip(TooltipView::builder_below(move |_| tooltip.clone(), bounds, false))
            .into_any_element()
    }

    /// Returns how wide `row` has to be to show its whole text, in a tree that scrolls to the side.
    fn needed_width(&self, row: &TreeRow) -> Pixels {
        let metrics = &self.theme.metrics;
        let depth = f32::from(u16::try_from(row.depth).unwrap_or(u16::MAX));
        let status = if self.has_status_slot { metrics.tree_status_slot_width.get() } else { 0.0 };
        let check = if row.check.is_some() { metrics.list_check_box_size.get() + metrics.list_check_box_gap.get() } else { 0.0 };
        let before_the_text = ROW_LEFT + depth * self.marks.geometry.indent.get() + CHEVRON_SLOT + status + check + metrics.icon_size.get() + ICON_TEXT_GAP;
        // Measured in the style that the rows are drawn with, so that the scroll bar ends where the text does.
        let mut style = self.window.text_style();
        if row.is_bold {
            style.font_weight = FontWeight::BOLD;
        }
        let font_size = style.font_size.to_pixels(self.window.rem_size());
        let shaped = self.window.text_system().shape_line(row.text.clone(), font_size, &[style.to_run(row.text.len())], None);
        (px(before_the_text + ROW_LEFT) + shaped.width()).ceil()
    }

    /// Returns the text `text` of the row at `index` in a tree that scrolls to the side: as wide as it needs, with a tooltip that shows it when it does not all
    /// fit in the tree (SETREE-013, SETREE-040). The tooltip of the row itself, if it has one, shows instead of that (SETREE-042).
    fn uncut_text(&self, index: usize, text: Div, row: &TreeRow, highlights: TextHighlights) -> Stateful<Div> {
        let element = text
            .id(ElementId::Name(format!("{}-row-{index}-text", self.name).into()))
            .relative()
            .flex_none()
            .whitespace_nowrap()
            .child(StyledText::new(row.text.clone()).with_highlights(highlights));
        if row.tooltip.is_some() {
            return element;
        }
        let bounds = ToolbarButtonBounds::default();
        let bounds_cell = Rc::clone(&bounds);
        let recorder = canvas(move |drawn, _, _| bounds_cell.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().left_0().size_full();
        element.child(recorder).tooltip(TooltipView::builder_over_text_out_of_view(row.text.clone(), bounds, Rc::clone(&self.marks.viewport_bounds)))
    }

    /// Returns the text of the row at `index`, with the space it may take and its not-implemented look when `is_implemented` is false.
    fn text_area(&self, index: usize, row: &TreeRow, is_implemented: bool) -> Div {
        if let Some(name_field) = self.marks.name_field.as_ref().filter(|name_field| name_field.row == index) {
            return name_field.render(self.name, self.theme, self.window, self.app);
        }
        let colors = &self.theme.colors;
        let color = if is_implemented {
            if row.is_dimmed || row.is_struck_through { self.marks.colors.dim_text } else { self.marks.colors.text }
        } else {
            colors.not_implemented_text
        };
        let text_color = to_color(color);
        let thickness = self.theme.metrics.tree_row_strikethrough.get();
        let strike = row.is_struck_through.then(|| StrikethroughStyle { thickness: px(thickness), color: Some(text_color) });
        let highlights = text_highlights(row, self.theme, self.marks.colors, strike);
        let (selector_name, suffix_selector) = (self.name.clone(), self.name.clone());
        let mut text = div()
            .debug_selector(move || format!("{selector_name}-row-{index}-text"))
            .min_w_0()
            .line_height(px(self.theme.metrics.search_match_height.get()))
            .text_color(text_color);
        if self.marks.side_offset.is_some() {
            let text = if row.is_bold { text.font_weight(FontWeight::BOLD) } else { text };
            return div().flex_1().min_w_0().flex().flex_row().items_center().child(self.uncut_text(index, text, row, highlights));
        }
        let suffix_parts = row.dimmed_suffix_start.and_then(|start| {
            let name = row.text.get(..start.get())?;
            let suffix = row.text.get(start.get()..)?;
            Some((start.get(), name, suffix))
        });
        text = match suffix_parts {
            Some((boundary, name, suffix)) => {
                let (name_highlights, suffix_highlights) = split_highlights(&highlights, boundary);
                text.flex()
                    .flex_row()
                    .child(div().min_w_0().truncate().child(StyledText::new(SharedString::from(name.to_owned())).with_highlights(name_highlights)))
                    .child(
                        div()
                            .debug_selector(move || format!("{suffix_selector}-row-{index}-text-suffix"))
                            .min_w_0()
                            .truncate()
                            .child(StyledText::new(SharedString::from(suffix.to_owned())).with_highlights(suffix_highlights)),
                    )
            }
            None => text.truncate().child(StyledText::new(row.text.clone()).with_highlights(highlights)),
        };
        if row.is_bold {
            text = text.font_weight(FontWeight::BOLD);
        }
        let (Some(second_text), Some(columns)) = (&row.second_text, self.marks.columns) else {
            return div().flex_1().min_w_0().flex().flex_row().items_center().child(text);
        };
        let first = div().w(px(columns.first_width.get())).flex_none().min_w_0().overflow_hidden().flex().child(text);
        let second_selector = SharedString::from(self.name);
        let second = div()
            .debug_selector(move || format!("{second_selector}-row-{index}-path"))
            .flex_1()
            .min_w_0()
            .truncate()
            .text_color(to_color(self.marks.colors.dim_text))
            .child(second_text.clone());
        div().flex_1().min_w_0().flex().flex_row().items_center().child(first).child(second)
    }

    /// Returns the slot of the row's buttons, with the buttons in it while `is_shown` is true.
    fn buttons_slot(&self, index: usize, row: &TreeRow, is_shown: bool) -> Div {
        let button_width = self.theme.metrics.tree_row_button_width.get();
        let width = f32::from(u16::try_from(row.buttons.len()).unwrap_or(u16::MAX)) * button_width;
        let slot = div().w(px(width)).h_full().flex_none().flex().flex_row().items_center();
        if is_shown { slot.children(row.buttons.iter().map(|button| self.button(index, button))) } else { slot }
    }

    /// Returns the button `button` of the row at `index`.
    fn button(&self, index: usize, button: &TreeRowButton) -> AnyElement {
        let command = button.command();
        let name = self.name;
        let part = command_selector_part(command);
        let selector_name = self.name.clone();
        let wash = to_color(self.theme.colors.not_implemented_icon_wash);
        let mut glyph = div().relative().flex().items_center().justify_center().child(icon(button.icon(), self.window));
        if !CommandDispatcher::is_implemented(self.app, command) {
            glyph = glyph.child(div().absolute().inset_0().bg(wash));
        }
        let click_entity = self.entity.clone();
        let bounds = ToolbarButtonBounds::default();
        let bounds_cell = Rc::clone(&bounds);
        let tooltip = button.tooltip().clone();
        let recorder = canvas(move |drawn, _, _| bounds_cell.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().left_0().size_full();
        div()
            .id(ElementId::Name(format!("{name}-row-{index}-{part}").into()))
            .debug_selector(move || format!("{selector_name}-row-{index}-{part}"))
            .relative()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .w(px(self.theme.metrics.tree_row_button_width.get()))
            .h(px(self.theme.metrics.icon_size.get()))
            .on_mouse_down(MouseButton::Left, move |_, _, app| {
                app.stop_propagation();
                click_entity.update(app, |_, context| context.emit(TreeViewEvent::ButtonPressed { index, command }));
            })
            .child(glyph)
            .child(recorder)
            .tooltip(TooltipView::builder_below(move |_| tooltip.clone(), bounds, false))
            .into_any_element()
    }

    /// Returns the slot of the row's letter, which stays as wide as the column when the row has none so that the buttons keep their places.
    fn letter_slot(&self, index: usize, row: &TreeRow) -> Div {
        let slot = div().w(px(self.theme.metrics.tree_row_letter_slot.get())).h_full().flex_none().flex().items_center().justify_center();
        if let Some(letter) = &row.letter {
            let selector_name = self.name.clone();
            slot.debug_selector(move || format!("{selector_name}-row-{index}-letter")).child(letter.clone())
        } else {
            slot
        }
    }

    /// Returns `element` with what the mouse buttons do on the row at `index`.
    fn with_clicks(&self, element: Stateful<Div>, index: usize) -> Stateful<Div> {
        let click_entity = self.entity.clone();
        let menu_entity = self.entity.clone();
        element
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, click_app| {
                click_entity.update(click_app, |tree_view, context| tree_view.press_row(index, event, context));
            })
            .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, _, menu_app| {
                menu_entity.update(menu_app, |_, context| context.emit(TreeViewEvent::ContextMenuRequested { index, position: event.position }));
            })
    }

    /// Returns `element` with the look of a selected row or the context row, or of the row under the pointer when the tree marks it. The place of the keys,
    /// when it is not selected, has the frame of a selected row without its fill. The row that something would be dropped on has a fill of its own, whatever
    /// else it is (THEMEDARK-281).
    fn with_look(&self, mut element: Stateful<Div>, index: usize, row: &TreeRow, is_hovered: bool) -> Stateful<Div> {
        let colors = &self.theme.colors;
        if self.marks.drop_target == Some(index) {
            return element.bg(to_color(colors.drop_target_fill));
        }
        if row.mark == Some(TreeRowMark::KeyboardPlace) && self.marks.is_focused {
            element = element.border_color(to_color(colors.highlight_border));
        }
        if self.is_highlighted(index, row) {
            element = element.bg(to_color(colors.highlight_fill));
            if !self.is_edited(index) {
                element = element.border_color(to_color(colors.highlight_border));
            }
        } else if self.marks.context_row.is_none() && self.is_selected(index, row) {
            element = element.bg(to_color(colors.unfocused_selection_fill));
        } else if self.marks.marks_row_under_pointer && is_hovered {
            element = element.bg(to_color(self.marks.colors.hover_fill));
        }
        element
    }

    /// Returns whether the name of the row at `index` is being edited in a field (FILEOP-070).
    fn is_edited(&self, index: usize) -> bool {
        self.marks.name_field.as_ref().is_some_and(|name_field| name_field.row == index)
    }

    /// Returns whether the row `row` at `index` is selected, alone or with others.
    fn is_selected(&self, index: usize, row: &TreeRow) -> bool {
        self.marks.selected == Some(index) || row.mark == Some(TreeRowMark::Selected)
    }

    /// Returns whether the row `row` at `index` has the frame and the fill of the context row, or of a selected row of a tree with the keyboard, which it keeps
    /// while the field with its name has the keyboard. While the menu of several selected rows is open, all of them have it (SECTX-028).
    fn is_highlighted(&self, index: usize, row: &TreeRow) -> bool {
        if self.marks.context_row.is_some() {
            return self.marks.context_row == Some(index) || row.mark == Some(TreeRowMark::Selected);
        }
        let has_keyboard = || {
            let name_field = self.marks.name_field.as_ref().filter(|name_field| name_field.row == index);
            self.marks.is_focused || name_field.is_some_and(|name_field| name_field.field.focus_handle(self.app).is_focused(self.window))
        };
        self.is_selected(index, row) && has_keyboard()
    }

    /// Returns the frame of the row at `index`, whose name is being edited. It is an element of its own, because the border of the row would be drawn over the
    /// field, which covers it (FILEOP-070).
    fn frame_below_the_field(&self, index: usize) -> Div {
        let selector = format!("{}-row-{index}-frame", self.name);
        let edge = px(-1.0);
        let frame = div().debug_selector(move || selector).absolute().top(edge).right(edge).bottom(edge).left(edge);
        frame.border_1().border_color(to_color(self.theme.colors.highlight_border))
    }
}

/// Returns the parts of the row's text that have a style behind, through or in front of them: a fill where a search found the
/// text, a line when `strike` is set, and the dimmer color of a dimmed suffix.
fn text_highlights(row: &TreeRow, theme: &Theme, look: RowColors, strike: Option<StrikethroughStyle>) -> TextHighlights {
    let colors = &theme.colors;
    let end = row.text.len();
    let suffix_start = row.dimmed_suffix_start.map(|start| start.get().min(end));
    let style = |is_match: bool, is_dimmed: bool| HighlightStyle {
        color: is_dimmed.then(|| to_color(look.dim_text)),
        background_color: is_match.then(|| to_color(colors.search_match_fill)),
        strikethrough: strike,
        ..HighlightStyle::default()
    };
    if strike.is_none() && suffix_start.is_none() {
        return row.highlights.iter().map(|range| (range.start.get()..range.end.get(), style(true, false))).collect();
    }
    let mut offsets = vec![0, end];
    for range in &row.highlights {
        offsets.extend([range.start.get().min(end), range.end.get().min(end)]);
    }
    if let Some(start) = suffix_start {
        offsets.push(start);
    }
    offsets.sort_unstable();
    offsets.dedup();
    offsets
        .windows(2)
        .filter_map(|pair| {
            let [start, stop] = pair else { return None };
            let is_match = row.highlights.iter().any(|range| range.start.get() <= *start && *stop <= range.end.get());
            let is_dimmed = suffix_start.is_some_and(|suffix| *start >= suffix);
            (*start < *stop).then(|| (*start..*stop, style(is_match, is_dimmed)))
        })
        .collect()
}

/// Returns the highlights of a row that is laid out as a name up to `boundary` and a suffix after it, each with ranges from the start of its own text.
fn split_highlights(highlights: &[(Range<usize>, HighlightStyle)], boundary: usize) -> (TextHighlights, TextHighlights) {
    let mut name = Vec::new();
    let mut suffix = Vec::new();
    for (range, style) in highlights {
        let name_end = range.end.min(boundary);
        if range.start < name_end {
            name.push((range.start..name_end, *style));
        }
        let suffix_start = range.start.max(boundary);
        if suffix_start < range.end {
            suffix.push((suffix_start.saturating_sub(boundary)..range.end.saturating_sub(boundary), *style));
        }
    }
    (name, suffix)
}

/// Returns the last part of the command identifier `command`, which names its button in debug selectors: `stage` for `git.stage`.
fn command_selector_part(command: CommandId) -> &'static str {
    command.as_str().rsplit_once('.').map_or(command.as_str(), |(_, part)| part)
}

/// Returns `element` with the row's tooltip below it while the pointer rests on it, when the row has one.
fn attach_tooltip(element: Stateful<Div>, row: &TreeRow) -> Stateful<Div> {
    let Some(tooltip) = row.tooltip.clone() else { return element };
    let bounds = ToolbarButtonBounds::default();
    let bounds_cell = Rc::clone(&bounds);
    let recorder = canvas(move |drawn, _, _| bounds_cell.set(Some(drawn)), |_, (), _, _| {}).absolute().top_0().left_0().size_full();
    element.child(recorder).tooltip(TooltipView::builder_below(move |_| tooltip.clone(), bounds, false))
}
