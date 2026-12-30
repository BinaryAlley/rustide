//! The [`ColumnList`] type: a list with columns that builds and draws only its visible rows.

use std::{cell::RefCell, collections::BTreeMap, fmt, mem, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, ClickEvent, Context, CursorStyle, Div, ElementId, Entity, EventEmitter, FocusHandle, Font, FontWeight, Hsla,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render,
    ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement as _, Styled, StyledText, TextOverflow, UniformListScrollHandle, Window, canvas, div,
    point, prelude::FluentBuilder as _, px, relative, uniform_list,
};
use rustide_commands::CommandId;
use rustide_theme::{LogicalPixels, Theme, ThemeColor};
use serde_json::{Map, Value, json};

use crate::{
    ActiveTheme, CheckState, ColumnArrangement, ColumnListPointerEvent, ColumnSorting, ColumnWidth, CommandDispatcher, HeadingTone, ListCell, ListColumn,
    ListRows, ListSelection, RowExpansion, SelectionChange, ShareBar, SortDirection, TextField, TooltipView,
    check_box::{mixed_check_box, outlined_check_box},
    context_menu_key::{is_context_menu_key, place_below_row},
    copy_badge,
    dotted_line::dotted_outline,
    drop_in_background, editor_font, icon,
    list_scroll_bar::ListScrollBar,
    pointer_capture::{DRAG_THRESHOLD, cancellable_pointer_capture, pointer_capture},
    row_drag::{RowDrag, RowLanding, can_be_dragged},
    scroll_source::Scrolled as _,
    side_scroll::SideScroll,
    single_line::CUT_OFF_MARK,
    text_drop_area_at,
    text_measure::text_width_in_editor_font,
    to_color,
    toolbar::DISABLED_ICON_OPACITY,
    triangle::triangle,
};

/// The icon of a filter in a heading.
const FILTER_ICON: &str = "column-filter";

/// How long a line of plain text is at least of which only the part that can be seen is drawn. Shaping a short one costs nothing.
const LONG_LINE: usize = 500;

/// How many letters beside that part are drawn too.
const LETTERS_AROUND: usize = 32;

/// Returns the selection that a list draws.
type SelectionReader<R> = Rc<dyn for<'app> Fn(&'app App) -> &'app ListSelection<R>>;

/// Draws what stands in the row at a position, over its whole width ([`ColumnList::with_cards`]).
pub type CardDrawer<R> = fn(&R, usize, &Window, &App) -> AnyElement;

/// What a [`ColumnList`] shows of its rows.
pub struct ColumnListContent<R: ListRows> {
    /// The columns, left to right.
    pub columns: Vec<ListColumn>,
    /// Returns the cells of the row at a position, one for each column in the same order. It is called in every frame for each row in view.
    pub cells: fn(&R, usize) -> Vec<ListCell>,
    /// Returns the whole text behind the cell in the column with an id, of the row at a position, or `None` when there is none. It is called when the pointer
    /// rests on a cell of a column that has tooltips.
    pub full_text: fn(&R, usize, &'static str) -> Option<SharedString>,
}

/// How a [`ColumnList`] looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColumnListLook {
    /// A table, with a heading over each column.
    #[default]
    Table,
    /// Plain text without headings, in the font of the Output window. Such a list has one column.
    Text,
    /// The rows of a table without headings, for a small box.
    Rows,
}

/// What a list with columns tells its owner. Rows are named by their keys, because they may have moved until the owner hears of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnListEvent<K> {
    /// The user selects the row `key` with the mouse or the keys.
    Selected {
        /// The row.
        key: K,
        /// What becomes of the rows selected before.
        change: SelectionChange,
    },
    /// The user opens the row with this key, with a double-click or Enter, or clicks the arrow that folds it ([`ListCell::in_tree`]).
    Activated(K),
    /// The user clicked the check box in the row with this key ([`ListCell::with_check`]).
    CheckClicked(K),
    /// The user right-clicked at `position` in the window.
    ContextMenuRequested {
        /// The row, or `None` for a heading or a row that cannot be selected.
        key: Option<K>,
        /// Where the pointer was.
        position: Point<Pixels>,
    },
    /// The user clicked the heading of the column with this id ([`ColumnList::with_sortable_headings`]), but not the icon of its filter.
    HeadingClicked(&'static str),
    /// The user clicked the icon of the filter in the heading of the column with this id ([`ColumnList::with_filters`]).
    FilterRequested(&'static str),
    /// The user dragged the line between two headings to another place. [`ColumnList::arrangement`] has the widths now, for the owner to keep.
    WidthsChanged,
    /// The user dragged a heading to another place. [`ColumnList::arrangement`] has the order now, for the owner to keep.
    ColumnMoved,
}

/// What a click on a heading means to the owner of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadingClicks {
    /// Nothing.
    Nothing,
    /// The rows are sorted by the column.
    Sort,
    /// The rows are sorted by the column, and with Shift held by it behind the columns before.
    SortBySeveral,
}

/// What a click on the arrow that folds a row is for the owner of a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FoldClicks {
    /// The same as opening the row.
    Activate,
    /// Something else, because opening the row is for something else.
    TellApart,
}

/// The line behind a heading while the user drags it.
#[derive(Debug, Clone, Copy)]
struct LineDrag {
    /// The column at its left.
    column: &'static str,
    /// How wide that was when the drag began.
    width: f32,
    /// Where the pointer was then.
    start: Pixels,
}

/// A heading on which the user holds the button down (LISTCOL-002).
#[derive(Debug, Clone, Copy)]
struct HeadingDrag {
    /// The column under it.
    column: &'static str,
    /// Where the button was pressed.
    start: Point<Pixels>,
    /// How far the drag is.
    step: HeadingDragStep,
}

/// How far the drag of a heading is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeadingDragStep {
    /// The pointer has hardly moved, so that releasing the button is a click.
    Pressed,
    /// The heading follows the pointer. Without a landing its column would stay where it is.
    Moving(Option<Landing>),
    /// Esc gave the drag up. The button is still down.
    GivenUp,
}

/// Where a dragged column lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Landing {
    /// Before the column with this id.
    Before(&'static str),
    /// Behind all others.
    Last,
}

/// A text box in place of the text of a cell ([`ColumnList::set_text_box`]).
#[derive(Debug)]
struct CellTextBox<K> {
    /// The row.
    key: K,
    /// The identifier of the column.
    column: &'static str,
    /// The box.
    field: Entity<TextField>,
}

/// What is worked out once for a frame about the columns, for the headings and every row (LISTCOL-013).
#[derive(Debug, Clone)]
struct FrameColumns {
    /// The positions of the columns shown, left to right, among all columns of the list.
    shown: Rc<[usize]>,
    /// How much room the widest row needs.
    needed_width: Pixels,
    /// How much room the scroll bar takes at the right.
    right_inset: f32,
}

/// A list with columns: headings, and under them rows of one height, of which only those in view are built and drawn, or a text in place of rows. With any
/// number of rows a frame costs the same.
///
/// It is for every tool window that lists things with several properties. Its contract:
///
/// - The owner keeps the list in an entity, draws it, and gives it other rows whenever they change ([`Self::set_rows`]). What is on the screen then keeps its
///   place, to the pixel, however many rows came or went above it, unless the list is at its very top, where it stays. Whoever scrolls is the user: the list
///   does it only to show the row that the keys reached, and when the owner asks for it ([`Self::scroll_to`]).
/// - The selection belongs to the owner ([`ListSelection`]), so that commands can change it without a window. The list reads it whenever it draws, so the owner
///   notifies the list when it changes. Clicks and keys change nothing themselves: they are [`ColumnListEvent`]s, for which the owner runs its commands
///   (AGENTS.md rule 22).
/// - The owner's focus handle is around the list. The owner passes the keys pressed there on to [`Self::key_down`]: Up, Down, Page Up, Page Down, Home and End,
///   with Shift for a range, and Enter. Selecting all is a command of the owner, with Ctrl+A in its key context.
/// - The user can hide columns, and drag the lines behind the headings and the headings themselves (specs/shell/list-columns.md), once the owner gives the list
///   an arrangement ([`Self::set_arrangement`]), which the owner keeps. Dragging a line changes the width of the column at its left and of no other. When the
///   columns need more room than there is, the list scrolls to the side, and when they need less, the rest stays free.
/// - The headings of some columns can have the icon of a filter ([`Self::with_filters`]), which shows while the pointer is over the heading or the column is
///   filtered ([`Self::set_filtered_columns`]). The owner opens the list of the values below the heading ([`Self::heading_bounds`]), and gives the heading the
///   focus afterwards ([`Self::focus_heading`]), from which a key goes back to the rows.
/// - An owner whose command for a click on a heading is not built yet names it ([`Self::with_heading_command`]), so that the headings are marked.
/// - An owner that sorts its rows gets a click on a heading ([`Self::with_sortable_headings`]), finds out with [`ColumnSorting::after_click`] what it means,
///   and says by which column the rows are sorted then ([`Self::set_sorting`]). One that sorts by several columns ([`Self::with_added_sortings`]) also hears of
///   a click with Shift held, and says by which ([`Self::set_sortings`]).
/// - An owner whose rows are not up to date for a while dims the headings ([`Self::set_heading_tone`]). They work as before.
/// - As text ([`ColumnListLook::Text`]) it scrolls to the side as far as its widest line goes ([`ListRows::widest_row`]).
/// - It can show a tree: the owner gives it the rows that are unfolded, each with its level, and marks the cells of one column as those of a tree
///   ([`ListCell::in_tree`]). The arrow of a row that can be folded activates the row when it is clicked, and the owner folds it or unfolds it and gives the
///   list the rows that are there then. Which keys fold is up to the owner, which sees every key first. An owner whose rows do something else when they are
///   activated hears of a click on the arrow by itself ([`Self::with_fold_clicks`]).
/// - Rows that cannot be selected ([`ListRows::can_be_selected`]) can stand anywhere, such as further lines about the row above them. The keys pass over them.
///   One can be a part of another row ([`ListRows::part_of`]): then it is filled with that row, and a click on it is a click on that row.
/// - A cell can have a check box ([`ListCell::with_check`]). A click on it changes nothing itself either: the owner runs its command
///   ([`ColumnListEvent::CheckClicked`]), and the box shows what the cell says after that.
/// - Its rows can stand in groups inside each other: the owner gives it the rows that are shown, with a cell across all columns for each group
///   ([`ListCell::across_the_columns`]), and says how many levels there are ([`Self::set_group_levels`]), for which the columns make room. The owner collapses
///   and expands a group when its row is activated.
/// - Its groups can also have a strip at the left with their expanders ([`Self::with_groups`]), for one level or several ([`Self::set_group_depth`]). A click
///   on such an expander is a [`ColumnListPointerEvent`] of its own, as is the row that the pointer is on ([`Self::with_hovered_rows`]).
/// - Its rows can be cards ([`Self::with_cards`]): the owner draws what stands in each, over its whole width, and the list does everything else.
/// - The text of one cell can be a text box ([`Self::set_text_box`]), which belongs to the owner, as does the focus in it. It stays as it is whatever happens
///   to the rows, and the owner takes it away once its row is gone.
/// - The user can drag the rows that the owner's rows say can be moved ([`ListRows::can_be_moved`]). A line shows where the row lands, Esc gives the drag up,
///   and the owner moves the row when it hears of the drop ([`ColumnListPointerEvent::RowDropped`]).
/// - What a person sees can be read: [`Self::columns_state`], [`Self::rows_state`] and [`Self::message`] are for the owner's state.
pub struct ColumnList<R: ListRows> {
    /// What the list is called in element ids and debug selectors, such as `error-list`.
    name: &'static str,
    /// The columns and what stands in them.
    content: ColumnListContent<R>,
    /// How it looks.
    look: ColumnListLook,
    /// How the user arranged the columns, or `None` when that is not for the user to do.
    arrangement: Option<ColumnArrangement>,
    /// The ids of the columns that are hidden until the user shows them.
    hidden_at_first: &'static [&'static str],
    /// The narrowest widths of the columns that cannot get as narrow as the others, by their ids.
    own_minimum_widths: BTreeMap<&'static str, LogicalPixels>,
    /// The ids of the columns whose headings have the icon of a filter.
    with_filters: &'static [&'static str],
    /// The ids of those that are filtered.
    filtered: Vec<&'static str>,
    /// The command that the owner runs for a click on a heading, when the names in the headings show whether it is implemented.
    heading_command: Option<CommandId>,
    /// What a click on a heading means to the owner.
    heading_clicks: HeadingClicks,
    /// The columns that the rows are sorted by, the one that decides first at the front.
    sortings: Vec<ColumnSorting>,
    /// The color of the names in the headings.
    heading_tone: HeadingTone,
    /// The id of the column whose heading the pointer is over.
    hovered_heading: Option<&'static str>,
    /// The id of the column whose heading has the focus in place of the rows.
    focused_heading: Option<&'static str>,
    /// The line that the user drags.
    drag: Option<LineDrag>,
    /// The heading that the user drags or has just pressed.
    heading_drag: Option<HeadingDrag>,
    /// Where the headings were drawn last, by the ids of their columns.
    heading_bounds: Rc<RefCell<BTreeMap<&'static str, Bounds<Pixels>>>>,
    /// The rows.
    rows: R,
    /// Reads the selection.
    selection: SelectionReader<R>,
    /// The focus that the look of the selected rows follows.
    focus_handle: FocusHandle,
    /// The text shown while there are no rows.
    message: Option<SharedString>,
    /// The height of its rows, when it is not the one of every list.
    own_row_height: Option<LogicalPixels>,
    /// What draws the rows, when they are cards and not cells beside each other.
    card: Option<CardDrawer<R>>,
    /// The color behind the rows, when it is not the one of a tool window.
    own_background: Option<ThemeColor>,
    /// How many levels of groups the strip at the left has room for, behind which the first heading begins, or `None` when its rows stand in no groups.
    group_depth: Option<usize>,
    /// Whether the owner is told which row the pointer is on.
    tells_hovered_rows: bool,
    /// The row that the pointer is on, as far as the owner was told.
    hovered_row: Option<R::Key>,
    /// Whether the owner is told which cell the user double-clicks.
    tells_opened_cells: bool,
    /// What a click on the arrow that folds a row is.
    fold_clicks: FoldClicks,
    /// The row that the user drags or has just pressed.
    row_drag: Option<RowDrag<R::Key>>,
    /// The text box in place of the text of a cell, while there is one.
    text_box: Option<CellTextBox<R::Key>>,
    /// How many levels of groups stand inside each other, with their names before the columns.
    group_levels: usize,
    /// Whether a context menu of the list is open, which has the focus then.
    is_context_menu_open: bool,
    /// The scroll position.
    scroll: UniformListScrollHandle,
    /// The scroll bar.
    scroll_bar: ListScrollBar,
    /// The scroll position to the side, with its scroll bar.
    side_scroll: SideScroll,
}

impl<R: ListRows> fmt::Debug for ColumnListContent<R> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ColumnListContent").field("columns", &self.columns).finish_non_exhaustive()
    }
}

impl<R: ListRows> EventEmitter<ColumnListEvent<R::Key>> for ColumnList<R> {}

impl<R: ListRows> EventEmitter<ColumnListPointerEvent<R::Key>> for ColumnList<R> {}

impl<R: ListRows> fmt::Debug for ColumnList<R> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ColumnList")
            .field("name", &self.name)
            .field("content", &self.content)
            .field("row_count", &self.rows.row_count())
            .finish_non_exhaustive()
    }
}

impl<R: ListRows> ColumnList<R> {
    /// Creates the list called `name` of `rows`, which shows `content` of them and draws the selection that `selection` returns. The selected rows have the
    /// look of a list with the focus while `focus_handle` has it.
    pub fn new(
        name: &'static str,
        content: ColumnListContent<R>,
        rows: R,
        selection: impl for<'app> Fn(&'app App) -> &'app ListSelection<R> + 'static,
        focus_handle: FocusHandle,
    ) -> Self {
        Self {
            name,
            content,
            look: ColumnListLook::default(),
            arrangement: None,
            hidden_at_first: &[],
            own_minimum_widths: BTreeMap::new(),
            with_filters: &[],
            filtered: Vec::new(),
            heading_command: None,
            heading_clicks: HeadingClicks::Nothing,
            sortings: Vec::new(),
            heading_tone: HeadingTone::default(),
            hovered_heading: None,
            focused_heading: None,
            drag: None,
            heading_drag: None,
            heading_bounds: Rc::default(),
            rows,
            selection: Rc::new(selection),
            focus_handle,
            message: None,
            own_row_height: None,
            card: None,
            own_background: None,
            group_depth: None,
            tells_hovered_rows: false,
            hovered_row: None,
            tells_opened_cells: false,
            fold_clicks: FoldClicks::Activate,
            row_drag: None,
            text_box: None,
            group_levels: 0,
            is_context_menu_open: false,
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            side_scroll: SideScroll::new(),
        }
    }

    /// Returns the list with rows `height` tall instead of those of every list.
    #[must_use]
    pub const fn with_row_height(mut self, height: LogicalPixels) -> Self {
        self.own_row_height = Some(height);
        self
    }

    /// Returns the list as one whose rows are cards that `draw` fills, without headings: such as one with a picture, a name and a sentence below it
    /// (NEWPROJ-012). The row under the pointer has the fill of a selected one, and the selected one a dotted outline while the list has the focus. The cells
    /// are still the text of the rows for the state.
    #[must_use]
    pub const fn with_cards(mut self, draw: CardDrawer<R>) -> Self {
        self.card = Some(draw);
        self.look = ColumnListLook::Rows;
        self
    }

    /// Returns the list with `color` behind its rows, for one in a box that is not a tool window.
    #[must_use]
    pub const fn with_background(mut self, color: ThemeColor) -> Self {
        self.own_background = Some(color);
        self
    }

    /// Makes every row `height` tall from now on, for an owner whose rows need more room or less than before.
    pub fn set_row_height(&mut self, height: LogicalPixels, context: &mut Context<'_, Self>) {
        if self.own_row_height != Some(height) {
            self.own_row_height = Some(height);
            context.notify();
        }
    }

    /// Returns the list as one whose rows stand in groups (GODEF-017): at its left is a strip for the marks of the groups, the expander of a group's row
    /// ([`ListCell::with_expansion`]) and the guide of the rows under it ([`ListCell::under_group`]), and the name of the first column begins behind
    /// that strip, where the texts of the rows under a group begin. The strip is part of the first column, and a line stands directly behind it. That column
    /// stays the first one (LISTCOL-009).
    #[must_use]
    pub const fn with_groups(mut self) -> Self {
        self.group_depth = Some(1);
        self
    }

    /// Returns the list as one that tells its owner which row the pointer is on ([`ColumnListPointerEvent::RowHovered`]).
    #[must_use]
    pub const fn with_hovered_rows(mut self) -> Self {
        self.tells_hovered_rows = true;
        self
    }

    /// Returns the list as one that tells its owner which cell the user double-clicks ([`ColumnListPointerEvent::CellOpened`]), and not only the row.
    #[must_use]
    pub const fn with_opened_cells(mut self) -> Self {
        self.tells_opened_cells = true;
        self
    }

    /// Returns the list as one that tells its owner of a click on the arrow that folds a row ([`ListCell::in_tree`]) as
    /// [`ColumnListPointerEvent::ExpanderClicked`], and not as activating the row.
    #[must_use]
    pub const fn with_fold_clicks(mut self) -> Self {
        self.fold_clicks = FoldClicks::TellApart;
        self
    }

    /// Shows the text box `field` in place of the text of the row `key` in the column with the id `column`, in place of the one before, or takes it away with
    /// `None`. The row is not drawn as a selected one meanwhile. The owner gives the box the focus and takes what is typed.
    pub fn set_text_box(&mut self, shown: Option<(R::Key, &'static str, Entity<TextField>)>, context: &mut Context<'_, Self>) {
        let known = self.text_box.as_ref().map(|text_box| (text_box.key, text_box.field.entity_id()));
        if known != shown.as_ref().map(|(key, _, field)| (*key, field.entity_id())) {
            self.text_box = shown.map(|(key, column, field)| CellTextBox { key, column, field });
            context.notify();
        }
    }

    /// Returns the list with the columns `ids` hidden until the user shows them ([`ColumnArrangement::with_toggled_of_hidden`]).
    #[must_use]
    pub const fn with_hidden_at_first(mut self, ids: &'static [&'static str]) -> Self {
        self.hidden_at_first = ids;
        self
    }

    /// Returns the list with a column `id` that never gets narrower than `width`, in place of what every column can have. That also holds when the columns are
    /// not for the user to arrange: one that has what the others leave then keeps `width`, and the list scrolls to the side (LISTCOL-001).
    #[must_use]
    pub fn with_minimum_width(mut self, id: &'static str, width: LogicalPixels) -> Self {
        self.own_minimum_widths.insert(id, width);
        self
    }

    /// Returns the list with the icon of a filter in the headings of the columns `ids`.
    #[must_use]
    pub const fn with_filters(mut self, ids: &'static [&'static str]) -> Self {
        self.with_filters = ids;
        self
    }

    /// Returns the list with headings that the user clicks to sort the rows.
    #[must_use]
    pub const fn with_sortable_headings(mut self) -> Self {
        self.heading_clicks = HeadingClicks::Sort;
        self
    }

    /// Returns the list with headings that the user clicks, for which the owner runs `command`. While that is not implemented, the names in the headings are
    /// drawn in the red of what is not (NOTDONE-004).
    #[must_use]
    pub const fn with_heading_command(mut self, command: CommandId) -> Self {
        self.heading_command = Some(command);
        self.with_sortable_headings()
    }

    /// Shows with a triangle in the heading which column the rows are sorted by, or that they are not with `None`. The rows stay as their owner gave them.
    pub fn set_sorting(&mut self, sorting: Option<ColumnSorting>, context: &mut Context<'_, Self>) {
        self.set_sortings(sorting.into_iter().collect(), context);
    }

    /// Returns the list with headings that the user can also click with Shift held, to sort by several columns ([`ColumnListPointerEvent::SortingAdded`]).
    #[must_use]
    pub const fn with_added_sortings(mut self) -> Self {
        self.heading_clicks = HeadingClicks::SortBySeveral;
        self
    }

    /// Does what [`Self::set_sorting`] does for rows that are sorted by several columns, the one that decides first at the front.
    pub fn set_sortings(&mut self, sortings: Vec<ColumnSorting>, context: &mut Context<'_, Self>) {
        if self.sortings != sortings {
            self.sortings = sortings;
            context.notify();
        }
    }

    /// Draws the names in the headings in the color of `tone`. Those in the red of what is not implemented keep it ([`Self::with_heading_command`]).
    pub fn set_heading_tone(&mut self, tone: HeadingTone, context: &mut Context<'_, Self>) {
        if self.heading_tone != tone {
            self.heading_tone = tone;
            context.notify();
        }
    }

    /// Returns whether the headings are dimmed ([`Self::set_heading_tone`]), for the owner's state.
    pub fn are_headings_dimmed(&self) -> bool {
        self.heading_tone == HeadingTone::Dimmed
    }

    /// Makes room before the columns and their headings for the names of `levels` levels of groups that stand inside each other (TASKLIST-038), or for none
    /// with 0. The rows of the groups are those with a cell across all columns ([`ListCell::across_the_columns`]).
    pub fn set_group_levels(&mut self, levels: usize, context: &mut Context<'_, Self>) {
        if self.group_levels != levels {
            self.group_levels = levels;
            context.notify();
        }
    }

    /// Makes the strip of a list with groups ([`Self::with_groups`]) wide enough for `depth` levels of them inside each other, or takes it away with 0, for
    /// rows that stand in no groups for now. The cells say the level of their row themselves ([`ListCell::at_level`]).
    pub fn set_group_depth(&mut self, depth: usize, context: &mut Context<'_, Self>) {
        if self.group_depth.is_some_and(|current| current != depth) {
            self.group_depth = Some(depth);
            context.notify();
        }
    }

    /// Says that the columns `ids` are filtered, whose icons can be seen all the time then. One without a filter of its own is marked with the icon too.
    pub fn set_filtered_columns(&mut self, ids: Vec<&'static str>, context: &mut Context<'_, Self>) {
        if self.filtered != ids {
            self.filtered = ids;
            context.notify();
        }
    }

    /// Gives the heading of the column `id` the place of the keyboard in the list, which a dotted outline shows while the list has the focus, or takes it
    /// away. A click on a row and a key that goes to one take it away, too.
    pub fn focus_heading(&mut self, id: Option<&'static str>, context: &mut Context<'_, Self>) {
        if self.focused_heading != id {
            self.focused_heading = id;
            context.notify();
        }
    }

    /// Returns the id of the column whose heading has the place of the keyboard, if one has it.
    pub const fn focused_heading(&self) -> Option<&'static str> {
        self.focused_heading
    }

    /// Returns where the heading of the column `id` was drawn last in the window, the line behind it included, or `None` when it never was.
    pub fn heading_bounds(&self, id: &str) -> Option<Bounds<Pixels>> {
        self.heading_bounds.borrow().get(id).copied()
    }

    /// Returns the rows.
    pub const fn rows(&self) -> &R {
        &self.rows
    }

    /// Shows `rows` instead of the ones before, and `message` while there are none. The rows on the screen keep their place.
    pub fn set_rows(&mut self, rows: R, message: Option<SharedString>, context: &mut Context<'_, Self>) {
        self.keep_place(&rows, self.row_height(context));
        self.row_drag = self.row_drag.take().and_then(|drag| drag.with_rows(&rows));
        self.message = message;
        drop_in_background(mem::replace(&mut self.rows, rows), context);
        context.notify();
    }

    /// Shows `shown` of the rows from now on, as `look` says. The rows stay.
    pub fn set_content(&mut self, shown: ColumnListContent<R>, look: ColumnListLook, context: &mut Context<'_, Self>) {
        self.content = shown;
        self.look = look;
        context.notify();
    }

    /// Arranges the columns as the user wants them, and lets the user drag their headings from now on, and the lines between these unless `arrangement` locks
    /// them. While a line is dragged nothing changes, because the owner does not know its place yet.
    pub fn set_arrangement(&mut self, arrangement: ColumnArrangement, context: &mut Context<'_, Self>) {
        if self.drag.is_none() && self.arrangement.as_ref() != Some(&arrangement) {
            self.arrangement = Some(arrangement);
            context.notify();
        }
    }

    /// Returns how the user arranged the columns, or `None` when the list was never given that.
    pub const fn arrangement(&self) -> Option<&ColumnArrangement> {
        self.arrangement.as_ref()
    }

    /// Says whether the list's context menu `is_open`. While it is, the selected rows are drawn as if the list had the focus, and no text has a tooltip.
    pub fn set_context_menu_open(&mut self, is_open: bool, context: &mut Context<'_, Self>) {
        self.is_context_menu_open = is_open;
        context.notify();
    }

    /// Scrolls just as far as it takes to show the row `key`, if it is there.
    pub fn scroll_to(&self, key: R::Key, context: &mut Context<'_, Self>) {
        if let Some(position) = self.rows.position(key) {
            self.scroll.scroll_to_item(position, ScrollStrategy::Nearest);
            context.notify();
        }
    }

    /// Returns where in the window the context menu opens that a key asks for ([`is_context_menu_key`]): at the left edge, directly below the row `key`, or at
    /// the top of the rows when there is no such row. For a row out of sight it is the place below it once [`Self::show_for_menu`] has scrolled to it.
    pub fn menu_place(&self, key: Option<R::Key>, app: &App) -> Point<Pixels> {
        let position = key.and_then(|row| self.rows.position(row));
        position.map_or_else(|| self.scroll.0.borrow().base_handle.bounds().origin, |index| place_below_row(&self.scroll, index, self.row_height(app)))
    }

    /// Scrolls just as far as it takes to show the row `key`, if it is there, and returns where its context menu opens ([`Self::menu_place`]).
    pub fn show_for_menu(&self, key: Option<R::Key>, app: &App) -> Point<Pixels> {
        if let Some(position) = key.and_then(|row| self.rows.position(row)) {
            self.scroll.scroll_to_item(position, ScrollStrategy::Nearest);
        }
        self.menu_place(key, app)
    }

    /// Scrolls to the first row, for rows that have nothing to do with the ones before. [`Self::set_rows`] alone stays as far down as the list was.
    pub fn scroll_to_top(&self, context: &mut Context<'_, Self>) {
        let mut state = self.scroll.0.borrow_mut();
        state.deferred_scroll_to_item = None;
        let offset = state.base_handle.offset();
        state.base_handle.set_offset(point(offset.x, px(0.0)));
        context.notify();
    }

    /// Does what the pressed key means in the list, and returns whether it means something there. Shift+F10 and the menu key emit
    /// [`ColumnListEvent::ContextMenuRequested`] for the row that was selected last, or for none (CTXMENU-010).
    pub fn key_down(&mut self, event: &KeyDownEvent, context: &mut Context<'_, Self>) -> bool {
        if is_context_menu_key(&event.keystroke) {
            let key = (self.selection)(context).current_selected(&self.rows);
            context.emit(ColumnListEvent::ContextMenuRequested { key, position: self.show_for_menu(key, context) });
            context.notify();
            return true;
        }
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return false;
        }
        let current = (self.selection)(context).current(&self.rows);
        let last = self.rows.row_count().saturating_sub(1);
        let step = |distance: usize, is_down: bool| match current.and_then(|key| self.rows.position(key)) {
            Some(position) if is_down => position.saturating_add(distance).min(last),
            Some(position) => position.saturating_sub(distance),
            None => 0,
        };
        let target = match event.keystroke.key.as_str() {
            "up" => step(1, false),
            "down" => step(1, true),
            "pageup" => step(self.page(context), false),
            "pagedown" => step(self.page(context), true),
            "home" => 0,
            "end" => last,
            "enter" if !modifiers.shift => {
                if let Some(key) = (self.selection)(context).current_selected(&self.rows) {
                    context.emit(ColumnListEvent::Activated(key));
                }
                return true;
            }
            _ => return false,
        };
        let goes_up = matches!(event.keystroke.key.as_str(), "up" | "pageup" | "home");
        if let Some(key) = self.selectable_from(target, goes_up, current) {
            self.focus_heading(None, context);
            self.scroll_to(key, context);
            context.emit(ColumnListEvent::Selected { key, change: if modifiers.shift { SelectionChange::Range } else { SelectionChange::Only } });
        }
        true
    }

    /// Returns the row that a key reaches whose way ends at `target`: that one, or the next one that can be selected on the way of the key, which `goes_up` or
    /// down. Without one there it is the nearest one on the other side, unless that is `current`, from which a key that goes down stays where it is.
    fn selectable_from(&self, target: usize, goes_up: bool, current: Option<R::Key>) -> Option<R::Key> {
        let selectable = |position: usize| self.rows.key_at(position).filter(|key| self.rows.can_be_selected(*key));
        let above = || (0..=target).rev().find_map(selectable);
        let below = || (target..self.rows.row_count()).find_map(selectable);
        if goes_up { above().or_else(below) } else { below().or_else(|| above().filter(|key| current != Some(*key))) }
    }

    /// Returns the columns as state, left to right: the id and the heading of each. Plain text has none.
    pub fn columns_state(&self) -> Value {
        self.columns_in_state().into_iter().map(|column| json!({ "column": column.id, "heading": column.heading })).collect()
    }

    /// Returns the widths of the columns as state, by the ids that [`Self::columns_state`] gives: whole pixels, or `null` for the column that takes what the
    /// others leave (LISTCOL-012). How much that is depends on how the window is drawn, so also on rows that automation may not be given.
    pub fn column_widths_state(&self, app: &App) -> Value {
        let theme = ActiveTheme::of(app);
        let width = |column: &ListColumn| json!(self.width_of(column, &theme).map(|known| usize::from(px(known.round()))));
        let widths = self.columns_in_state().into_iter().map(|column| (column.id.to_owned(), width(column)));
        Value::Object(widths.collect())
    }

    /// Returns the rows on the screen as state, top down: the text of each column by its id, or the meaning of the icon there. They are those of the last
    /// frame, and there are none while the list has never been drawn. The owner knows whether it can be seen.
    pub fn rows_state(&self, app: &App) -> Value {
        self.rows_state_without("", |_, _| None, app)
    }

    /// Returns the rows as [`Self::rows_state`] does, but without what stands in the column `kept` in those rows for which `withheld`, given the rows and a
    /// position, returns why whoever reads the state is not told of it. There the column is null, and the row has the reason as `withheld` (MCPOPTIONS-054).
    pub fn rows_state_without(&self, kept: &str, withheld: impl Fn(&R, usize) -> Option<String>, app: &App) -> Value {
        let row_state = |position: usize| without(self.row_state(&self.rows, position), kept, withheld(&self.rows, position));
        self.rows_on_screen(app).map(row_state).collect()
    }

    /// Returns the rows of `told` that are on the screen as state, as [`Self::rows_state_without`] has them, for an owner that may not tell all of its rows to
    /// whoever reads the state: `told` are those that it may, as they look then.
    pub fn rows_state_of(&self, told: &R, kept: &str, withheld: impl Fn(&R, usize) -> Option<String>, app: &App) -> Value {
        let positions = self.rows_on_screen(app).filter_map(|position| told.position(self.rows.key_at(position)?));
        positions.map(|position| without(self.row_state(told, position), kept, withheld(told, position))).collect()
    }

    /// Returns the row at `position` of `rows` as state: the text of each column that is shown.
    fn row_state(&self, rows: &R, position: usize) -> Map<String, Value> {
        let cells = (self.content.cells)(rows, position);
        let shown = self.shown_positions();
        let fields = self.with_cells(&shown, &cells).map(|(column, cell)| (column.id.to_owned(), json!(cell.shown_text().as_ref())));
        fields.collect()
    }

    /// Returns the positions of the rows on the screen, as [`Self::rows_state`] has them, for an owner that says more about its rows than the text of each
    /// column.
    pub fn rows_on_screen(&self, app: &App) -> Range<usize> {
        self.rows_in_view(self.row_height(app))
    }

    /// Returns the text shown in place of rows.
    pub fn message(&self) -> Option<&SharedString> {
        self.message.as_ref().filter(|_| self.rows.row_count() == 0)
    }

    /// Returns the positions among all columns of those that are not hidden, left to right as the user ordered them.
    fn shown_positions(&self) -> Vec<usize> {
        let columns = &self.content.columns;
        let mut order: Vec<usize> = match &self.arrangement {
            Some(arrangement) => arrangement.order_of(&self.column_ids()),
            None => (0..columns.len()).collect(),
        };
        if self.group_depth.is_some() {
            // A stable sort leaves the others as they are.
            order.sort_by_key(|position| *position != 0);
        }
        order.retain(|position| columns.get(*position).is_some_and(|column| !self.is_hidden(column)));
        order
    }

    /// Returns the ids of all columns in the list's own order.
    fn column_ids(&self) -> Vec<&'static str> {
        self.content.columns.iter().map(|column| column.id).collect()
    }

    /// Returns the columns at the positions `shown`.
    fn columns_at(&self, shown: &[usize]) -> Vec<&ListColumn> {
        shown.iter().filter_map(|position| self.content.columns.get(*position)).collect()
    }

    /// Returns the columns that the state gives, left to right. Plain text has none.
    fn columns_in_state(&self) -> Vec<&ListColumn> {
        match self.look {
            ColumnListLook::Table | ColumnListLook::Rows => self.columns_at(&self.shown_positions()),
            ColumnListLook::Text => Vec::new(),
        }
    }

    /// Returns each column at the positions `shown` with its cell of `cells`, which are those of a row.
    fn with_cells<'list>(&'list self, shown: &'list [usize], cells: &'list [ListCell]) -> impl Iterator<Item = (&'list ListColumn, &'list ListCell)> {
        shown.iter().filter_map(|position| Some((self.content.columns.get(*position)?, cells.get(*position)?)))
    }

    /// Returns whether the user has hidden `column`.
    fn is_hidden(&self, column: &ListColumn) -> bool {
        let is_hidden_at_first = self.hidden_at_first.contains(&column.id);
        let is_hidden = |arrangement: &ColumnArrangement| {
            if is_hidden_at_first { arrangement.is_still_hidden(column.id) } else { arrangement.is_hidden(column.id) }
        };
        self.arrangement.as_ref().map_or(is_hidden_at_first, is_hidden)
    }

    /// Returns how wide `column` is, or `None` when it has what the others leave.
    fn width_of(&self, column: &ListColumn, theme: &Theme) -> Option<f32> {
        let dragged = self.arrangement.as_ref().and_then(|arrangement| arrangement.width_of(column.id));
        match (dragged, column.width) {
            (Some(width), _) => Some(width.max(self.narrowest(column.id, theme))),
            (None, ColumnWidth::Fixed(width)) => Some(width.get()),
            (None, ColumnWidth::Rest) => None,
        }
    }

    /// Returns how narrow the column `id` can get: as narrow as its room when nobody arranges the columns and it has no narrowest width of its own.
    fn narrowest(&self, id: &str, theme: &Theme) -> f32 {
        let of_all = if self.arrangement.is_some() { theme.metrics.column_minimum_width.get() } else { 0.0 };
        self.own_minimum_widths.get(id).map_or(of_all, |width| width.get())
    }

    /// Returns an empty box as wide as `column`.
    fn column_box(&self, column: &ListColumn, theme: &Theme) -> Div {
        let place = div().h_full().flex().items_center();
        match self.width_of(column, theme) {
            Some(width) => place.w(px(width)).flex_none(),
            None => place.flex_1().min_w(px(self.narrowest(column.id, theme))),
        }
    }

    /// Returns how much room everything in a row with the columns at the positions `shown` needs, or 0 for a list that always fits. Text is in the font
    /// `text_font`.
    fn needed_width(&self, shown: &[usize], text_font: Option<&Font>, theme: &Theme, window: &Window) -> Pixels {
        if let Some(font) = text_font {
            let widest = self.rows.widest_row().and_then(|position| (self.content.cells)(&self.rows, position).into_iter().next());
            let widest_text = widest.map(|cell| cell.shown_text().clone()).filter(|text| !text.is_empty());
            let inset = px(theme.metrics.list_cell_inset.get() * 2.0);
            let width_of = |text: SharedString| match letter_width(font, theme, window).filter(|_| has_equal_letters(&text)) {
                Some(width) => width * text.len(),
                None => text_width_in_editor_font(text, font.clone(), theme, window),
            };
            return widest_text.map_or(px(0.0), |text| width_of(text) + inset);
        }
        if self.arrangement.is_none() && self.own_minimum_widths.is_empty() {
            return px(0.0);
        }
        let width_of = |column: &ListColumn| self.width_of(column, theme).unwrap_or_else(|| self.narrowest(column.id, theme));
        let columns: f32 = self.columns_at(shown).into_iter().map(width_of).sum();
        self.room_for_levels(theme) + px(columns)
    }

    /// Returns how far the columns begin behind the left edge, for the names of the groups that stand inside each other.
    fn room_for_levels(&self, theme: &Theme) -> Pixels {
        let after_the_first = |levels: usize| px(theme.metrics.list_nested_columns_left.get()) + px(theme.metrics.list_level_indent.get()) * levels;
        self.group_levels.checked_sub(1).map_or(Pixels::ZERO, after_the_first)
    }

    /// Returns how wide the strip for the marks of the groups is, whose levels stand inside each other.
    fn strip_width(&self, theme: &Theme) -> Pixels {
        let inside_the_first = |levels: usize| px(theme.metrics.list_group_indent.get()) + px(theme.metrics.list_level_indent.get()) * levels;
        self.group_depth.unwrap_or(1).checked_sub(1).map_or(Pixels::ZERO, inside_the_first)
    }

    /// Returns the empty room before the first column for the names of the groups that stand inside each other, if there are any.
    fn render_room_for_levels(&self, theme: &Theme) -> Option<AnyElement> {
        (self.group_levels > 0).then(|| div().flex_none().w(self.room_for_levels(theme)).into_any_element())
    }

    /// Returns the part of a row that holds `cells`, or the headings. It is as wide as they need, at least as wide as the list, and moved as far as the list
    /// is scrolled to the side.
    fn scrolled_to_the_side(&self, needed_width: Pixels, cells: impl IntoIterator<Item = AnyElement>) -> Div {
        div().relative().left(self.side_scroll.offset()).flex_none().min_w_full().w(needed_width).h_full().flex().flex_row().children(cells)
    }

    /// Returns the part of the line behind the column `column` that is in the heading `heading`, its own or the next one: the line and what is beside it.
    fn render_line_handle(column: &'static str, heading: &'static str, context: &Context<'_, Self>) -> Stateful<Div> {
        div().id(ElementId::Name(format!("line-{column}-{heading}").into())).absolute().top_0().h_full().cursor_col_resize().on_mouse_down(
            MouseButton::Left,
            context.listener(move |this, event: &MouseDownEvent, _, drag_context| {
                let width = this.heading_bounds(column).map_or(0.0, |drawn| drawn.size.width.into());
                this.drag = Some(LineDrag { column, width, start: event.position.x });
                drag_context.stop_propagation();
                drag_context.notify();
            }),
        )
    }

    /// Moves the line that the user drags to the pointer, as far as the column at its left keeps its narrowest width. The others keep their widths, also the
    /// one that had what they left.
    fn drag_to(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.stop_dragging(context);
            return;
        }
        let Some(LineDrag { column, width, start }) = self.drag else { return };
        let narrowest = self.narrowest(column, &ActiveTheme::of(context));
        let has_the_rest = |other: &&ListColumn| other.id != column && other.width == ColumnWidth::Rest && !self.is_hidden(other);
        let others: Vec<&'static str> = self.content.columns.iter().filter(has_the_rest).map(|other| other.id).collect();
        let Some(arrangement) = &mut self.arrangement else { return };
        let drawn = self.heading_bounds.borrow();
        for other in others {
            if let Some(present) = drawn.get(other).filter(|_| arrangement.width_of(other).is_none()) {
                arrangement.set_width(other, present.size.width.into());
            }
        }
        drop(drawn);
        arrangement.set_width(column, (width + f32::from(event.position.x - start)).max(narrowest));
        context.notify();
    }

    /// Leaves the line where it is, and tells the owner.
    fn stop_dragging(&mut self, context: &mut Context<'_, Self>) {
        if self.drag.take().is_some() {
            context.emit(ColumnListEvent::WidthsChanged);
            context.notify();
        }
    }

    /// Returns `heading` of the column `id` as one that the user can drag to another place, with the mark where the dragged one lands when that is at one of
    /// its sides. `is_first` and `is_last` say where it stands. Nothing of it is there when the columns are not for the user to arrange.
    fn draggable(
        &self,
        heading: Stateful<Div>,
        id: &'static str,
        (is_first, is_last): (bool, bool),
        theme: &Theme,
        context: &Context<'_, Self>,
    ) -> Stateful<Div> {
        if self.arrangement.is_none() {
            return heading;
        }
        let (name, moving) = (self.name, self.heading_drag.filter(|drag| matches!(drag.step, HeadingDragStep::Moving(_))));
        let landing = match moving.map(|drag| drag.step) {
            Some(HeadingDragStep::Moving(landing)) => landing,
            Some(HeadingDragStep::Pressed | HeadingDragStep::GivenUp) | None => None,
        };
        let mark = || {
            let line = div().debug_selector(move || format!("{name}-landing-mark")).absolute().top_0().h_full();
            line.w(px(theme.metrics.column_landing_mark_width.get())).bg(to_color(theme.colors.accent))
        };
        heading
            .when(moving.is_some_and(|drag| drag.column == id), |dragged| dragged.bg(to_color(theme.colors.highlight_fill)))
            .when(landing == Some(Landing::Before(id)), |right_of_mark| right_of_mark.child(mark().left_0()))
            .when(is_last && landing == Some(Landing::Last), |left_of_mark| left_of_mark.child(mark().right_0()))
            .when(!(self.group_depth.is_some() && is_first), |movable| {
                movable.on_mouse_down(
                    MouseButton::Left,
                    context.listener(move |this, event: &MouseDownEvent, _, drag_context| {
                        this.heading_drag = Some(HeadingDrag { column: id, start: event.position, step: HeadingDragStep::Pressed });
                        drag_context.notify();
                    }),
                )
            })
    }

    /// Returns where the column `column` lands when the button is released with the pointer `left` from the left edge of the window, or `None` when it stays
    /// where it is.
    fn landing(&self, column: &str, left: Pixels) -> Option<Landing> {
        let shown = self.shown_positions();
        let columns = self.columns_at(&shown);
        let own = columns.iter().position(|other| other.id == column)?;
        let drawn = self.heading_bounds.borrow();
        let is_right_of_it = |other: &&ListColumn| drawn.get(other.id).is_some_and(|bounds| left < bounds.center().x);
        let target = columns.iter().position(is_right_of_it).unwrap_or(columns.len()).max(usize::from(self.group_depth.is_some()));
        let stays = target == own || target == own.saturating_add(1);
        (!stays).then(|| columns.get(target).map_or(Landing::Last, |other| Landing::Before(other.id)))
    }

    /// Follows the pointer with the pressed heading, once it has gone far enough for a drag. A button that was released unseen gives the drag up.
    fn drag_heading_to(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) {
        let Some(HeadingDrag { column, start, step }) = self.heading_drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.heading_drag = None;
            context.notify();
            return;
        }
        let way = event.position - start;
        let is_drag = match step {
            HeadingDragStep::Pressed => way.x.abs().max(way.y.abs()) >= px(DRAG_THRESHOLD),
            HeadingDragStep::Moving(_) => true,
            HeadingDragStep::GivenUp => false,
        };
        let next = HeadingDragStep::Moving(self.landing(column, event.position.x));
        if is_drag && next != step {
            self.heading_drag = Some(HeadingDrag { column, start, step: next });
            context.notify();
        }
    }

    /// Moves the column of the dragged heading to where it lands, and tells the owner. Unless the pointer hardly moved, the release is no click on the heading
    /// (LISTCOL-004).
    fn drop_heading(&mut self, event: &MouseUpEvent, context: &mut Context<'_, Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        let Some(HeadingDrag { column, step, .. }) = self.heading_drag.take() else { return };
        context.notify();
        if step == HeadingDragStep::Pressed {
            return;
        }
        context.stop_propagation();
        if let HeadingDragStep::Moving(Some(landing)) = step
            && let Some(arrangement) = self.arrangement.take()
        {
            let before = match landing {
                Landing::Before(other) => Some(other),
                Landing::Last => None,
            };
            self.arrangement = Some(arrangement.with_moved(column, before, &self.column_ids()));
            context.emit(ColumnListEvent::ColumnMoved);
        }
    }

    /// Follows the pointer with the pressed row: to something that takes its text, or to another place in the list, which scrolls near its edges. A button that
    /// was released unseen gives the drag up.
    fn drag_row_to(&mut self, event: &MouseMoveEvent, window: &Window, context: &mut Context<'_, Self>) {
        let Some(key) = self.row_drag.as_ref().map(RowDrag::key) else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.row_drag = None;
            context.notify();
            return;
        }
        if !self.row_drag.as_ref().is_some_and(|drag| drag.has_begun_at(event.position)) {
            return;
        }
        let is_over_area = self.rows.dragged_text(key).is_some() && text_drop_area_at(event.position, Some(self.name), window, context).is_some();
        let row_height = self.row_height(context);
        if !is_over_area && self.rows.can_be_moved(key) {
            self.scroll_near_edges(event.position, row_height, context);
        }
        let Some(drag) = &mut self.row_drag else { return };
        if is_over_area {
            drag.copy_at(event.position);
            context.notify();
            return;
        }
        let handle = self.scroll.0.borrow().base_handle.clone();
        let distance = (event.position.y - handle.bounds().top() - handle.offset().y) / row_height;
        if drag.move_to(event.position, distance, &self.rows) {
            context.notify();
        }
    }

    /// Scrolls a row when `position` is near the upper or the lower edge of the rows or beyond it, no further than there are rows (VARIABLES-132). The text of
    /// an editor does the same (TEXTDRAG-013).
    fn scroll_near_edges(&self, position: Point<Pixels>, row_height: Pixels, context: &mut Context<'_, Self>) {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let (bounds, offset, margin) = (handle.bounds(), handle.offset(), row_height / 2.0);
        let top = if position.y < bounds.top() + margin {
            offset.y + row_height
        } else if position.y > bounds.bottom() - margin {
            offset.y - row_height
        } else {
            return;
        };
        let top = top.max(-handle.max_offset().y).min(px(0.0));
        if top != offset.y {
            handle.set_offset(point(offset.x, top));
            context.notify();
        }
    }

    /// Gives the text of the dragged row to what it was dropped on, or tells the owner where in the list it was dropped, unless it stays where it is.
    fn drop_row(&mut self, event: &MouseUpEvent, window: &Window, context: &mut Context<'_, Self>) {
        if event.button != MouseButton::Left {
            return;
        }
        let Some(drag) = self.row_drag.take() else { return };
        context.notify();
        if let Some(text) = self.rows.dragged_text(drag.key()).filter(|_| drag.has_begun_at(event.position))
            && let Some(area) = text_drop_area_at(event.position, Some(self.name), window, context)
        {
            // What takes it may change this list too.
            context.defer(move |app| area.take(&text, app));
            return;
        }
        if let Some(landing) = drag.landing() {
            let before = match landing {
                RowLanding::Before(other) => Some(other),
                RowLanding::Last => None,
            };
            context.emit(ColumnListPointerEvent::RowDropped { key: drag.key(), before });
        }
    }

    /// Returns the line at the row `key` at `position` that shows where the dragged row lands, when that is at one of its sides.
    fn render_row_landing(&self, (position, key): (usize, R::Key), theme: &Theme) -> Option<Div> {
        let landing = self.row_drag.as_ref()?.landing()?;
        let last = self.rows.row_count().saturating_sub(1);
        // Behind the last one is before the row that stands behind all, or below the last row.
        let is_above = match landing {
            RowLanding::Before(other) => other == key,
            RowLanding::Last => position == last && self.rows.stands_behind_all(last),
        };
        let is_below = landing == RowLanding::Last && position == last && !is_above;
        let name = self.name;
        let mark = || {
            let line = div().debug_selector(move || format!("{name}-row-landing-mark")).absolute().left_0().w_full();
            line.h(px(theme.metrics.column_landing_mark_width.get())).bg(to_color(theme.colors.accent))
        };
        is_above.then(|| mark().top_0()).or_else(|| is_below.then(|| mark().bottom_0()))
    }

    /// Returns what shows at the pointer what becomes of the dragged row: a box with a plus where its text is copied, and nothing where it is moved. A row that
    /// can only be copied is refused elsewhere (VARIABLES-135).
    fn render_row_drag(&self, theme: &Theme, window: &Window) -> Vec<AnyElement> {
        let Some(drag) = self.row_drag.as_ref().filter(|drag| drag.has_begun()) else { return Vec::new() };
        let style = match drag.copying_at() {
            Some(_) => CursorStyle::Arrow,
            None if self.rows.can_be_moved(drag.key()) => return Vec::new(),
            None => CursorStyle::OperationNotAllowed,
        };
        let look = canvas(|_, _, _| (), move |_, (), paint_window, _| paint_window.set_window_cursor_style(style)).absolute().size_0().into_any_element();
        let badge = drag.copying_at().map(|pointer| copy_badge("list-drag-copy-badge", pointer, theme, window));
        [look].into_iter().chain(badge).collect()
    }

    /// Returns the element that follows the pointer while the user drags a line, a row or a heading, if one is dragged.
    fn render_drag(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        if self.drag.is_some() {
            return Some(pointer_capture(
                context.listener(|this, event: &MouseMoveEvent, _, drag_context| this.drag_to(event, drag_context)),
                context.listener(|this, _: &MouseUpEvent, _, drag_context| this.stop_dragging(drag_context)),
            ));
        }
        let list = context.entity();
        if self.row_drag.is_some() {
            return Some(cancellable_pointer_capture(
                context.listener(|this, event: &MouseMoveEvent, window, drag_context| this.drag_row_to(event, window, drag_context)),
                context.listener(|this, event: &MouseUpEvent, window, drag_context| this.drop_row(event, window, drag_context)),
                move |_, app| {
                    list.update(app, |this, drag_context| {
                        this.row_drag = None;
                        drag_context.notify();
                    });
                },
            ));
        }
        self.heading_drag.map(|_| {
            cancellable_pointer_capture(
                context.listener(|this, event: &MouseMoveEvent, _, drag_context| this.drag_heading_to(event, drag_context)),
                context.listener(|this, event: &MouseUpEvent, _, drag_context| this.drop_heading(event, drag_context)),
                move |_, app| {
                    list.update(app, |this, drag_context| {
                        // The button is still down, and releasing it is no click either (LISTCOL-005).
                        if let Some(drag) = &mut this.heading_drag {
                            drag.step = HeadingDragStep::GivenUp;
                        }
                        drag_context.notify();
                    });
                },
            )
        })
    }

    /// Returns how many rows Page Up and Page Down go: as many as fit.
    fn page(&self, app: &App) -> usize {
        usize::from(px(self.scroll.0.borrow().base_handle.bounds().size.height / self.row_height(app))).max(1)
    }

    /// Returns the height of every row.
    fn row_height(&self, app: &App) -> Pixels {
        px(self.own_row_height.unwrap_or_else(|| ActiveTheme::of(app).metrics.list_row_height).get())
    }

    /// Returns the positions of the rows that can be seen, those cut off at the edges included, when each is `row_height` tall.
    fn rows_in_view(&self, row_height: Pixels) -> Range<usize> {
        let handle = self.scroll.0.borrow().base_handle.clone();
        let height = handle.bounds().size.height;
        if height <= px(0.0) {
            return 0..0;
        }
        let top = -handle.offset().y;
        let position_at = |distance: f32| usize::from(px(distance));
        let count = self.rows.row_count();
        position_at((top / row_height).floor()).min(count)..position_at(((top + height) / row_height).ceil()).min(count)
    }

    /// Scrolls so that the rows on the screen stay where they are once `rows` have replaced the present ones. The first of them that is still there decides.
    /// When none is, nothing can keep its place, and the list stays as far down as it is.
    fn keep_place(&self, rows: &R, row_height: Pixels) {
        let moved = |position: usize| self.rows.key_at(position).and_then(|key| rows.position(key));
        let mut in_view = self.rows_in_view(row_height);
        let mut state = self.scroll.0.borrow_mut();
        if let Some(wanted) = &mut state.deferred_scroll_to_item {
            wanted.item_index = moved(wanted.item_index).unwrap_or(wanted.item_index);
        }
        let offset = state.base_handle.offset();
        if offset.y >= px(0.0) {
            return;
        }
        if let Some((before, after)) = in_view.find_map(|position| Some((position, moved(position)?)))
            && before != after
        {
            let moved_up = offset.y + row_height * before - row_height * after;
            state.base_handle.set_offset(point(offset.x, moved_up.min(px(0.0))));
        }
    }

    /// Returns the heading of `column`, with a line behind it. `before` is the column at its left whose width the user can drag there, and `has_focus` says
    /// whether the keyboard is at the heading.
    fn render_heading(&self, column: &ListColumn, before: Option<&ListColumn>, has_focus: bool, theme: &Theme, context: &Context<'_, Self>) -> Stateful<Div> {
        let (colors, metrics, name, id) = (&theme.colors, &theme.metrics, self.name, column.id);
        let is_draggable = self.arrangement.as_ref().is_some_and(|arrangement| !arrangement.are_widths_locked());
        // A heading that does nothing when it is clicked does not light up.
        let is_hovered = self.hovered_heading == Some(id) && (self.heading_clicks != HeadingClicks::Nothing || !self.with_filters.is_empty());
        let is_marked = self.heading_command.is_some_and(|command| !CommandDispatcher::is_implemented(context, command));
        let reach = px(metrics.column_line_reach.get());
        let drawn = Rc::clone(&self.heading_bounds);
        let recorder = canvas(
            move |bounds, _, _| {
                drawn.borrow_mut().insert(id, bounds);
            },
            |_, (), _, _| {},
        );
        self.column_box(column, theme)
            .id(ElementId::Name(format!("heading-{id}").into()))
            .relative()
            .debug_selector(move || format!("{name}-heading-{id}"))
            .px(px(metrics.list_cell_inset.get()))
            .border_r_1()
            .border_color(to_color(colors.column_heading_line))
            .when(is_hovered, |heading| heading.bg(to_color(colors.highlight_fill)))
            .when(is_marked, |heading| heading.text_color(to_color(colors.not_implemented_text)))
            .on_hover(context.listener(move |this, is_inside: &bool, _, hover_context| {
                if *is_inside {
                    this.hovered_heading = Some(id);
                } else if this.hovered_heading == Some(id) {
                    this.hovered_heading = None;
                }
                hover_context.notify();
            }))
            .child(div().debug_selector(move || format!("{name}-heading-{id}-text")).min_w_0().truncate().child(column.heading))
            .children(self.sortings.iter().find(|sorting| sorting.column == id).map(|sorting| self.render_sort_mark(*sorting, theme)))
            .child(div().flex_1())
            .when(self.heading_clicks != HeadingClicks::Nothing, |heading| {
                heading.on_click(context.listener(move |this, event: &ClickEvent, _, click_context| {
                    if this.heading_clicks == HeadingClicks::SortBySeveral && event.modifiers().shift {
                        click_context.emit(ColumnListPointerEvent::SortingAdded(id));
                    } else {
                        click_context.emit(ColumnListEvent::HeadingClicked(id));
                    }
                }))
            })
            // Around the line on the right, which belongs to the heading.
            .child(recorder.absolute().top_0().left_0().right(px(-1.0)).h_full())
            .when(has_focus, |heading| heading.child(dotted_outline(to_color(colors.focus_outline)).top_0().left_0()))
            .children(before.filter(|_| is_draggable).map(|other| Self::render_line_handle(other.id, id, context).left_0().w(reach)))
            .children(is_draggable.then(|| Self::render_line_handle(id, id, context).right(px(-1.0)).w(reach + px(1.0))))
    }

    /// Returns the icon in the heading of the column `id` that opens the list of its values, while it can be seen.
    fn render_filter_icon(&self, id: &'static str, window: &Window, context: &Context<'_, Self>) -> Option<Stateful<Div>> {
        let (name, is_seen) = (self.name, self.hovered_heading == Some(id) || self.filtered.contains(&id));
        let has_list = self.with_filters.contains(&id);
        // A column that something else filters has the icon as a mark only.
        (is_seen && (has_list || self.filtered.contains(&id))).then(|| {
            let mark = div().id("filter").debug_selector(move || format!("{name}-heading-{id}-filter")).flex_none().child(icon(FILTER_ICON, window));
            mark.when(has_list, |opening| {
                opening.on_click(context.listener(move |_, _, _, click_context| {
                    // The heading around it means something else.
                    click_context.stop_propagation();
                    click_context.emit(ColumnListEvent::FilterRequested(id));
                }))
            })
        })
    }

    /// Returns the triangle behind the name of a column that shows how the rows are sorted by it.
    fn render_sort_mark(&self, ColumnSorting { column, direction }: ColumnSorting, theme: &Theme) -> Div {
        let (name, metrics) = (self.name, &theme.metrics);
        let corners = move |bounds: Bounds<Pixels>| {
            let middle = bounds.center().x;
            match direction {
                SortDirection::Up => [point(middle, bounds.top()), bounds.bottom_right(), bounds.bottom_left()],
                SortDirection::Down => [point(middle, bounds.bottom()), bounds.origin, bounds.top_right()],
            }
        };
        div()
            .debug_selector(move || format!("{name}-heading-{column}-sorted-{}", direction.name()))
            .flex_none()
            .ml(px(metrics.list_cell_inset.get()))
            .w(px(metrics.column_sort_mark_width.get()))
            .h(px(metrics.column_sort_mark_height.get()))
            .child(triangle(corners, to_color(self.heading_tone.color(&theme.colors))).size_full())
    }

    /// Returns the headings of the columns in `frame`, with a line below them and one after each.
    fn render_headings(&self, frame: &FrameColumns, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let focused = self.focused_heading.filter(|_| self.focus_handle.is_focused(window));
        let columns = self.columns_at(&frame.shown);
        let headings = columns.iter().enumerate().map(|(index, column)| {
            let before = index.checked_sub(1).and_then(|position| columns.get(position)).copied();
            let heading = self.render_heading(column, before, focused == Some(column.id), theme, context);
            let heading = heading.when(self.group_depth.is_some_and(|depth| depth > 0) && index == 0, |first| {
                let strip = self.strip_width(theme);
                first.pl(strip + px(metrics.list_cell_inset.get())).child(Self::render_group_strip(self.name, theme).w(strip))
            });
            let ends = (index == 0, index.saturating_add(1) == columns.len());
            self.draggable(heading, column.id, ends, theme, context).children(self.render_filter_icon(column.id, window, context)).into_any_element()
        });
        div()
            .h(px(metrics.column_heading_height.get()))
            .flex_none()
            .flex()
            .flex_row()
            .pr(px(frame.right_inset))
            .border_b_1()
            .border_color(to_color(colors.column_heading_line))
            .text_color(to_color(self.heading_tone.color(colors)))
            .on_mouse_down(
                MouseButton::Right,
                context.listener(|_, event: &MouseDownEvent, _, menu_context| {
                    menu_context.emit(ColumnListEvent::ContextMenuRequested { key: None, position: event.position });
                }),
            )
            .child(
                div()
                    .size_full()
                    .overflow_hidden()
                    .flex()
                    .child(self.scrolled_to_the_side(frame.needed_width, self.render_room_for_levels(theme).into_iter().chain(headings))),
            )
    }

    /// Returns the strip for the marks of the groups in the heading of the first column of the list `name`, with a line directly behind it. Its width is up
    /// to the caller.
    fn render_group_strip(name: &'static str, theme: &Theme) -> Div {
        let line = div().debug_selector(move || format!("{name}-heading-strip-line")).absolute().top_0().left(relative(1.0)).h_full().border_l_1();
        div()
            .debug_selector(move || format!("{name}-heading-strip"))
            .absolute()
            .top_0()
            .left_0()
            .h_full()
            .child(line.border_color(to_color(theme.colors.column_heading_line)))
    }

    /// Returns the rows at `range`, drawn with the columns in `frame`.
    fn render_rows(entity: &Entity<Self>, (range, frame): (Range<usize>, &FrameColumns), theme: &Theme, window: &Window, app: &mut App) -> Vec<AnyElement> {
        let letter_width = match entity.read(app).look {
            ColumnListLook::Text => letter_width(&editor_font(&theme.fonts, window, app), theme, window),
            ColumnListLook::Table | ColumnListLook::Rows => None,
        };
        let app = &*app;
        let list = entity.read(app);
        let selection = (list.selection)(app);
        let row_height = list.row_height(app);
        let is_focused = list.is_context_menu_open || list.focus_handle.is_focused(window);
        let unfocused_fill = if list.card.is_some() { theme.colors.card_unfocused_selection_fill } else { theme.colors.unfocused_selection_fill };
        let selected_fill = to_color(if is_focused { theme.colors.highlight_fill } else { unfocused_fill });
        let with_keys = range.filter_map(|position| list.rows.key_at(position).map(|key| (position, key)));
        with_keys
            .map(|(position, key)| {
                let is_selected = selection.contains(list.rows.part_of(key)) && !list.text_box.as_ref().is_some_and(|text_box| text_box.key == key);
                let fill = is_selected.then_some(selected_fill);
                if let Some(draw) = list.card {
                    let outline = (is_selected && is_focused).then(|| dotted_outline(to_color(theme.colors.focus_outline)).top_0().left_0());
                    let hover_fill = to_color(theme.colors.highlight_fill);
                    let row = list.render_row(entity, (position, key)).relative().h(row_height).when_some(fill, Styled::bg);
                    return row.hover(move |style| style.bg(hover_fill)).child(draw(&list.rows, position, window, app)).children(outline).into_any_element();
                }
                let (cells, row_fill) = match list.look {
                    ColumnListLook::Table | ColumnListLook::Rows => {
                        (list.render_cells(entity, (position, key, is_selected), &frame.shown, theme, window), fill)
                    }
                    ColumnListLook::Text => (list.render_line((position, fill), letter_width, theme, window), None),
                };
                let contents = list.scrolled_to_the_side(frame.needed_width, cells);
                let row = list.render_row(entity, (position, key)).relative().h(row_height).when_some(row_fill, Styled::bg).child(contents);
                row.children(list.render_row_landing((position, key), theme)).into_any_element()
            })
            .collect()
    }

    /// Returns the cells of the row `key` at `position` in the columns at the positions `shown`, drawn. `is_selected` says whether the row is selected.
    fn render_cells(
        &self,
        entity: &Entity<Self>,
        (position, key, is_selected): (usize, R::Key, bool),
        shown: &[usize],
        theme: &Theme,
        window: &Window,
    ) -> Vec<AnyElement> {
        let (name, metrics) = (self.name, &theme.metrics);
        let all = (self.content.cells)(&self.rows, position);
        if let Some((column, cell)) = self.content.columns.first().zip(all.first().filter(|cell| cell.is_across_the_columns())) {
            return vec![self.render_across_the_columns(entity, (position, key, is_selected), (column, cell), theme, window)];
        }
        let cells = self.with_cells(shown, &all).map(|(column, cell)| {
            let id = column.id;
            let place = self.column_box(column, theme).overflow_hidden().px(px(metrics.list_cell_inset.get()));
            let place = if self.tells_opened_cells { Self::with_double_click(place, entity, key, id) } else { place };
            let text_box = self.text_box.as_ref().filter(|text_box| text_box.key == key && text_box.column == id);
            let content = match cell.shown_icon() {
                _ if text_box.is_some() => {
                    div().flex_1().min_w_0().children(text_box.map(|open| self.render_text_box(open, position, theme))).into_any_element()
                }
                // Without the insets a narrow column can have less room than the icon, which stays in the middle then.
                Some(icon_name) => div().flex_1().min_w_0().flex().justify_center().child(icon(icon_name, window)).into_any_element(),
                None => self.render_text(entity, (position, key, is_selected), column, cell, theme),
            };
            // The expander of a group stands where the cell begins, and the guide of the rows under it over the whole height of the row.
            let expander = cell.expansion().icon_name().map(|icon_name| Self::render_expander(entity, key, icon_name, theme, window));
            let guide = cell.is_under_group().then(|| {
                let left = px(metrics.list_guide_left.get()) + px(metrics.list_level_indent.get()) * cell.level();
                let width = px(metrics.list_guide_width.get());
                div().absolute().top_0().left(left).w(width).h_full().bg(to_color(theme.colors.list_guide))
            });
            // In a tree the arrow, the icon and the text of a row move in together; elsewhere only the text does.
            let indent = if cell.is_indented_as_a_whole() { px(metrics.list_level_indent.get()) * cell.level() } else { Pixels::ZERO };
            let contents = div().debug_selector(move || format!("{name}-row-{position}-{id}")).flex_1().min_w_0().flex().items_center().pl(indent);
            let dimming = if cell.has_dimmed_icons() { DISABLED_ICON_OPACITY } else { 1.0 };
            let fold_slot = cell.tree_expansion().map(|expansion| self.render_fold_slot(entity, (position, key), expansion, theme, window).opacity(dimming));
            let check = cell.check().map(|state| self.render_check_box(entity, (position, key), state, theme));
            let leading_icon = cell.leading_icon().map(|icon_name| {
                let gap = px(metrics.list_leading_icon_gap.get());
                div().debug_selector(move || format!("{name}-row-{position}-{id}-icon")).flex_none().mr(gap).opacity(dimming).child(icon(icon_name, window))
            });
            let mark = cell.chart_mark().and_then(|color_place| theme.colors.memory_profiler_chart.get(color_place)).map(|color| {
                let mark =
                    div().debug_selector(move || format!("{name}-row-{position}-{id}-mark")).flex_none().size(px(metrics.memory_profiler_mark_size.get()));
                mark.mr(px(metrics.list_leading_icon_gap.get())).bg(to_color(*color))
            });
            let share_bar = cell.share_bar().map(|bar| render_share_bar(bar, theme).debug_selector(move || format!("{name}-row-{position}-{id}-bar")));
            let button = cell.button().map(|icon_name| {
                let drawn = self.render_cell_button(entity, (position, key), id, icon_name, (theme, window));
                let drawn = drawn.opacity(if cell.has_dimmed_button() { DISABLED_ICON_OPACITY } else { 1.0 });
                let explanation = cell.button_explanation().filter(|_| !self.is_context_menu_open);
                drawn.when_some(explanation.cloned(), |explained, words| explained.tooltip(TooltipView::builder(words)))
            });
            let contents = contents
                .children(expander)
                .children(fold_slot)
                .children(check)
                .children(leading_icon)
                .children(mark)
                .child(content)
                .children(share_bar)
                .children(button);
            place.relative().children(guide).child(contents).into_any_element()
        });
        self.render_room_for_levels(theme).into_iter().chain(cells).collect()
    }

    /// Returns `cell` of the row `key` in `column` with what tells the owner of a double click on it, which the row around it does not hear of.
    fn with_double_click(cell: Div, entity: &Entity<Self>, key: R::Key, column: &'static str) -> Div {
        let clicked = entity.clone();
        cell.on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, app| {
            if event.click_count >= 2 && !event.modifiers.modified() {
                app.stop_propagation();
                clicked.update(app, |list, context| {
                    list.focus_heading(None, context);
                    context.emit(ColumnListPointerEvent::CellOpened { key, column });
                });
            }
        })
    }

    /// Returns `text_box` in the row at `position`. The row around it does not hear of the clicks in it.
    fn render_text_box(&self, text_box: &CellTextBox<R::Key>, position: usize, theme: &Theme) -> Div {
        let name = self.name;
        let place = div().debug_selector(move || format!("{name}-row-{position}-text-box")).w_full();
        // The field fills the element it is in, and the cell has no height of its own.
        let height = px(theme.metrics.search_box_caret_height.get());
        let field = place.h(height).line_height(height).child(text_box.field.clone());
        field.on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
    }

    /// Returns the expander `icon_name` in the strip of the groups, before the name of the group with the row `key`. A click on it tells the owner, and the row
    /// around it does not hear of it.
    fn render_expander(entity: &Entity<Self>, key: R::Key, icon_name: &'static str, theme: &Theme, window: &Window) -> Div {
        let (metrics, clicked) = (&theme.metrics, entity.clone());
        let place = div().flex_none().ml(px(metrics.list_expander_left.get() - metrics.list_cell_inset.get()));
        place.child(icon(icon_name, window)).on_mouse_down(MouseButton::Left, move |_, _, app| {
            app.stop_propagation();
            clicked.update(app, |list, context| {
                list.focus_heading(None, context);
                context.emit(ColumnListPointerEvent::ExpanderClicked(key));
            });
        })
    }

    /// Takes note of whether the pointer `is_inside` the row `key`, and tells the owner when it is on another row than before, or on none.
    fn hover_row(&mut self, key: R::Key, is_inside: bool, context: &mut Context<'_, Self>) {
        let hovered = if is_inside { Some(key) } else { self.hovered_row.filter(|other| *other != key) };
        if self.hovered_row != hovered {
            self.hovered_row = hovered;
            context.emit(ColumnListPointerEvent::RowHovered(hovered));
        }
    }

    /// Returns the only cell of the row `key` at `position`, `cell` of `column`, drawn across all columns with its expander before it. `is_selected` says
    /// whether the row is selected.
    fn render_across_the_columns(
        &self,
        entity: &Entity<Self>,
        (position, key, is_selected): (usize, R::Key, bool),
        (column, cell): (&ListColumn, &ListCell),
        theme: &Theme,
        window: &Window,
    ) -> AnyElement {
        let (name, id, metrics) = (self.name, column.id, &theme.metrics);
        let left = px(metrics.list_nested_expander_left.get()) + px(metrics.list_level_indent.get()) * cell.level();
        let expander = cell.expansion().icon_name().map(|icon_name| div().flex_none().child(icon(icon_name, window)));
        let place = div().debug_selector(move || format!("{name}-row-{position}-{id}")).h_full().flex_1().min_w_0().flex().items_center();
        let text = self.render_text(entity, (position, key, is_selected), column, cell, theme);
        place.pl(left).pr(px(metrics.list_cell_inset.get())).children(expander).child(text).into_any_element()
    }

    /// Returns the room of the arrow that folds the row `key` at `position`, with the arrow when the row can be folded. A click on it activates the row, or is
    /// told by itself ([`Self::with_fold_clicks`]), and the row around it does not hear of it.
    fn render_fold_slot(&self, entity: &Entity<Self>, (position, key): (usize, R::Key), expansion: RowExpansion, theme: &Theme, window: &Window) -> Div {
        let (name, clicked, fold_clicks) = (self.name, entity.clone(), self.fold_clicks);
        let slot = div().w(px(theme.metrics.list_fold_slot_width.get())).h_full().flex_none().flex().items_center().justify_center();
        let mark = match expansion {
            RowExpansion::None => return slot,
            RowExpansion::Collapsed => "chevron-collapsed",
            RowExpansion::Expanded => "chevron-expanded",
        };
        slot.child(div().debug_selector(move || format!("{name}-row-{position}-fold")).flex_none().child(icon(mark, window))).on_mouse_down(
            MouseButton::Left,
            move |_, _, app| {
                app.stop_propagation();
                clicked.update(app, |list, context| {
                    list.focus_heading(None, context);
                    match fold_clicks {
                        FoldClicks::Activate => context.emit(ColumnListEvent::Activated(key)),
                        FoldClicks::TellApart => context.emit(ColumnListPointerEvent::ExpanderClicked(key)),
                    }
                });
            },
        )
    }

    /// Returns the button with the icon `icon_name` at the end of the cell of the row `key` at `position` in `column`. A click on it tells the owner, and the
    /// row around it does not hear of it.
    fn render_cell_button(
        &self,
        entity: &Entity<Self>,
        (position, key): (usize, R::Key),
        column: &'static str,
        icon_name: &'static str,
        (theme, window): (&Theme, &Window),
    ) -> Stateful<Div> {
        let (name, clicked) = (self.name, entity.clone());
        let hover_fill = to_color(theme.colors.highlight_fill);
        let place = div()
            .id("button")
            .debug_selector(move || format!("{name}-row-{position}-{column}-button"))
            .flex_none()
            .ml(px(theme.metrics.list_leading_icon_gap.get()));
        place.hover(move |style| style.bg(hover_fill)).child(icon(icon_name, window)).on_mouse_down(MouseButton::Left, move |_, _, app| {
            app.stop_propagation();
            clicked.update(app, |list, context| {
                list.focus_heading(None, context);
                context.emit(ColumnListPointerEvent::ButtonClicked { key, column });
            });
        })
    }

    /// Returns the check box of the row `key` at `position`, which says `state`. A click on it tells the owner, and the row around it does not hear of it.
    fn render_check_box(&self, entity: &Entity<Self>, (position, key): (usize, R::Key), state: CheckState, theme: &Theme) -> Div {
        let (colors, metrics, clicked) = (&theme.colors, &theme.metrics, entity.clone());
        let name = format!("{}-row-{position}-check", self.name);
        let size = (metrics.list_check_box_size, metrics.list_check_box_size);
        let (outline, mark) = (colors.dialog_check_box_outline, colors.dialog_check_box_mark);
        let drawn = match state {
            CheckState::Checked | CheckState::Unchecked => outlined_check_box(state == CheckState::Checked, name.clone(), size, outline, mark),
            CheckState::Mixed => mixed_check_box(name.clone(), size, outline, mark),
        };
        drawn.debug_selector(move || name).mr(px(metrics.list_check_box_gap.get())).on_mouse_down(MouseButton::Left, move |_, _, app| {
            app.stop_propagation();
            clicked.update(app, |list, context| {
                list.focus_heading(None, context);
                context.emit(ColumnListEvent::CheckClicked(key));
            });
        })
    }

    /// Returns the text of the row at `position`, with `fill` behind its letters. Of a long one in letters that are all `letter_width` wide, only the part that
    /// can be seen is there, in a place as wide as the whole, because shaping thousands of letters in each row takes longer than a frame.
    fn render_line(&self, (position, fill): (usize, Option<Hsla>), letter_width: Option<Pixels>, theme: &Theme, window: &Window) -> Vec<AnyElement> {
        let name = self.name;
        let line = |cell: ListCell| {
            let text = div().debug_selector(move || format!("{name}-row-{position}-text")).whitespace_nowrap().when_some(fill, Styled::bg);
            let place = div().h_full().flex_none().flex().items_center().px(px(theme.metrics.list_cell_inset.get()));
            let length = cell.shown_text().len();
            let contents = match letter_width.filter(|_| length >= LONG_LINE && has_equal_letters(cell.shown_text())) {
                Some(width) => {
                    let part = self.letters_in_view(width, length, window);
                    text.w(width * length).child(div().ml(width * part.start).child(styled_text(&cell.part(part), false, theme)))
                }
                None => text.child(styled_text(&cell, false, theme)),
            };
            place.child(contents).into_any_element()
        };
        (self.content.cells)(&self.rows, position).into_iter().take(1).map(line).collect()
    }

    /// Returns which of `length` letters that are each `letter_width` wide can be seen where the list is scrolled to the side, with some around them. The list
    /// counts as wide as the window, because how wide it is now is known only after this.
    fn letters_in_view(&self, letter_width: Pixels, length: usize, window: &Window) -> Range<usize> {
        let index = |distance: Pixels| usize::from(px((distance / letter_width).max(0.0)));
        let left = -self.side_scroll.offset();
        let end = index(left + window.viewport_size().width).saturating_add(LETTERS_AROUND).min(length);
        index(left).saturating_sub(LETTERS_AROUND).min(end)..end
    }

    /// Returns the empty row `key` at `position`, which tells the owner what the mouse does on it. Its height is up to the caller.
    fn render_row(&self, entity: &Entity<Self>, (position, key): (usize, R::Key)) -> Stateful<Div> {
        let (name, clicked, menu, hovered) = (self.name, entity.clone(), entity.clone(), entity.clone());
        let key = self.rows.part_of(key);
        let can_be_selected = self.rows.can_be_selected(key);
        div()
            .id(ElementId::Integer(u64::try_from(position).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("{name}-row-{position}"))
            .w_full()
            .flex()
            .flex_row()
            .overflow_hidden()
            .when(self.tells_hovered_rows, |row| {
                row.on_hover(move |is_inside, _, app| hovered.update(app, |list, context| list.hover_row(key, *is_inside, context)))
            })
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, app| {
                if !can_be_selected {
                    return;
                }
                let change = match (event.modifiers.shift, event.modifiers.secondary(app)) {
                    (true, _) => SelectionChange::Range,
                    (false, true) => SelectionChange::Toggle,
                    (false, false) => SelectionChange::Only,
                };
                let is_opening = event.click_count >= 2 && change == SelectionChange::Only;
                let told = if is_opening { ColumnListEvent::Activated(key) } else { ColumnListEvent::Selected { key, change } };
                clicked.update(app, |list, context| {
                    list.focus_heading(None, context);
                    if change == SelectionChange::Only && can_be_dragged(&list.rows, key) {
                        list.row_drag = Some(RowDrag::new(key, event.position));
                        context.notify();
                    }
                    context.emit(told);
                });
            })
            .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, _, app| {
                let on = can_be_selected.then_some(key);
                menu.update(app, |_, context| context.emit(ColumnListEvent::ContextMenuRequested { key: on, position: event.position }));
            })
    }

    /// Returns the text of `cell` of the row `key` at `position` in `column`, with a fill behind the parts that a search found and its code in the colors of
    /// the editor, cut off where it does not fit, with a tooltip that shows all of it then if the column has one. The tone of the cell can have another color
    /// when the row `is_selected`. A cell with an explanation has that as its tooltip instead. An open context menu is at the pointer, where the tooltip would
    /// cover it, so there is none then. A text at the right of its column is not cut off, and it and a link have a tooltip only when they are explained.
    fn render_text(
        &self,
        entity: &Entity<Self>,
        (position, key, is_selected): (usize, R::Key, bool),
        column: &ListColumn,
        cell: &ListCell,
        theme: &Theme,
    ) -> AnyElement {
        let (name, id, text) = (self.name, column.id, cell.shown_text().clone());
        let styled = styled_text(cell, is_selected, theme);
        let selector = move || format!("{name}-row-{position}-{id}-text");
        if cell.is_link() {
            return self.render_link(entity, (key, id), div().debug_selector(selector).child(styled), cell, theme);
        }
        let explanation = cell.explanation().filter(|_| !self.is_context_menu_open).cloned();
        let layout = styled.layout().clone();
        let shown = div().id(id).flex_1().min_w_0().overflow_hidden().whitespace_nowrap();
        let behind_groups = if cell.is_under_group() { theme.metrics.list_group_indent.get() } else { 0.0 };
        let levels = if cell.is_indented_as_a_whole() { 0 } else { cell.level() };
        let indent = px(behind_groups) + px(theme.metrics.list_level_indent.get()) * levels;
        let shown = shown.ml(indent).when(cell.is_bold(), |text_box| text_box.font_weight(FontWeight::BOLD)).when(cell.is_italic(), Styled::italic);
        let shown = shown.when_some(cell.tone().color(is_selected, &theme.colors), |text_box, color| text_box.text_color(to_color(color)));
        if cell.is_aligned_right() {
            let at_right = shown.flex().justify_end().child(div().debug_selector(selector).flex_none().child(styled));
            return at_right.when_some(explanation, |text_box, words| text_box.tooltip(TooltipView::builder(words))).into_any_element();
        }
        let shown = shown.debug_selector(selector).text_overflow(TextOverflow::Truncate(CUT_OFF_MARK.into()));
        if let Some(words) = explanation {
            return shown.child(styled).tooltip(TooltipView::builder(words)).into_any_element();
        }
        let has_tooltip = column.has_tooltip || cell.is_across_the_columns();
        if text.is_empty() || !has_tooltip || self.is_context_menu_open {
            return shown.child(styled).into_any_element();
        }
        let described = entity.clone();
        let full_text = move |app: &App| {
            let list = described.read(app);
            (list.content.full_text)(&list.rows, list.rows.position(key)?, id)
        };
        shown.child(styled).tooltip(TooltipView::builder_for_cut_text(layout, text, full_text)).into_any_element()
    }

    /// Returns the text `shown` of `cell` in the row and column `place` as a link, which is only as wide as its text. A click on it tells the owner, and the
    /// row around it does not hear of it.
    fn render_link(&self, entity: &Entity<Self>, (key, column): (R::Key, &'static str), shown: Div, cell: &ListCell, theme: &Theme) -> AnyElement {
        let clicked = entity.clone();
        let link = shown
            .flex_none()
            .max_w_full()
            .overflow_hidden()
            .text_overflow(TextOverflow::Truncate(CUT_OFF_MARK.into()))
            .cursor_pointer()
            .hover(Styled::underline)
            .on_mouse_down(MouseButton::Left, move |_, _, app| {
                app.stop_propagation();
                clicked.update(app, |list, context| {
                    list.focus_heading(None, context);
                    context.emit(ColumnListPointerEvent::LinkClicked { key, column });
                });
            });
        let place = div().id(column).flex_1().min_w_0().flex().overflow_hidden().whitespace_nowrap().text_color(to_color(theme.colors.link_text));
        let explanation = cell.explanation().filter(|_| !self.is_context_menu_open).cloned();
        let place = place.when_some(explanation, |text_box, words| text_box.tooltip(TooltipView::builder(words)));
        place.when(cell.is_aligned_right(), Styled::justify_end).child(link).into_any_element()
    }

    /// Returns the text in place of rows, centered at the top, if there is one. In a narrow list it breaks into lines (LISTCOL-014).
    fn render_message(&self, theme: &Theme) -> Option<Div> {
        let (name, message) = (self.name, self.message()?.clone());
        // Without a smallest width of its own the text would stay as wide as on one line, and lose its beginning and its end.
        let text = div().debug_selector(move || format!("{name}-message")).min_w_0().text_center().child(message);
        let (top, side) = (px(theme.metrics.list_message_top.get()), px(theme.metrics.list_cell_inset.get()));
        let line = div().absolute().top(top).left_0().right_0().px(side).flex().justify_center();
        Some(line.text_color(to_color(theme.colors.text_dim)).child(text))
    }
}

impl<R: ListRows> ColumnList<R> {
    /// Returns the rows with the columns in `frame` and with what is drawn over them, and the part that takes the wheel to the side.
    fn render_area(&self, frame: FrameColumns, theme: &Theme, context: &Context<'_, Self>) -> Stateful<Div> {
        let (needed_width, right_inset) = (frame.needed_width, frame.right_inset);
        let (name, entity, list_theme) = (self.name, context.entity(), theme.clone());
        let mut rows = uniform_list(SharedString::from(format!("{name}-row-list")), self.rows.row_count(), move |range, row_window, app| {
            Self::render_rows(&entity, (range, &frame), &list_theme, row_window, app)
        })
        .track_scroll(&self.scroll)
        .size_full();
        // Otherwise a wheel that turns to the side scrolls up and down.
        rows.style().restrict_scroll_to_axis = Some(true);
        let vertical = self.scroll.0.borrow().base_handle.clone();
        let has_scroll_bar = right_inset > 0.0;
        let scroll_bar = has_scroll_bar.then(|| {
            self.scroll_bar.render(
                &vertical.with_rows_of(self.row_height(context)),
                format!("{name}-scroll-bar"),
                |list: &mut Self| &mut list.scroll_bar,
                theme,
                context,
            )
        });

        div()
            .id("area")
            .debug_selector(move || format!("{name}-rows"))
            .relative()
            .flex_1()
            .min_h_0()
            .child(self.side_scroll.track(needed_width, px(right_inset)))
            .child(div().size_full().pr(px(right_inset)).child(rows))
            .child(self.scroll_bar.keep_in_step(&vertical, has_scroll_bar, context))
            .child(self.side_scroll.keep_in_step(context))
            .children(self.render_message(theme))
            .children(scroll_bar)
    }
}

impl<R: ListRows> Render for ColumnList<R> {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let text_font = (self.look == ColumnListLook::Text).then(|| editor_font(&theme.fonts, window, context));
        let shown: Rc<[usize]> = self.shown_positions().into();
        let needed_width = self.needed_width(&shown, text_font.as_ref(), &theme, window);
        let has_scroll_bar = self.scroll_bar.is_needed(&self.scroll.0.borrow().base_handle);
        let right_inset = if has_scroll_bar { ListScrollBar::WIDTH } else { 0.0 };
        self.side_scroll.stay_inside(needed_width);
        let frame = FrameColumns { shown, needed_width, right_inset };
        let headings = match self.look {
            ColumnListLook::Table => Some(self.render_headings(&frame, &theme, window, context)),
            ColumnListLook::Text | ColumnListLook::Rows => None,
        };
        let side_bar = self.side_scroll.render_bar(self.name, px(right_inset), |list: &mut Self| &mut list.side_scroll.bar, &theme, context).map(|bar| {
            let corner = has_scroll_bar.then(|| ListScrollBar::corner(format!("{}-scroll-bar-corner", self.name), &theme));
            div().relative().flex_none().w_full().child(bar).children(corner)
        });
        let dragging = self.render_drag(context);
        let dragged_row = self.render_row_drag(&theme, window);
        let usual_background = if self.card.is_some() { theme.colors.card_list_fill } else { theme.colors.tool_window_background };
        let background = self.own_background.unwrap_or(usual_background);
        div()
            .id(self.name)
            .flex()
            .flex_col()
            .size_full()
            .bg(to_color(background))
            .text_color(to_color(theme.colors.text_primary))
            .children(headings)
            .child(self.render_area(frame, &theme, context).when_some(text_font, |text, font| text.font(font).text_size(px(theme.fonts.editor_size.get()))))
            .children(side_bar)
            .children(dragging)
            .children(dragged_row)
    }
}

/// Returns how wide each letter of `font` is at `theme`'s size for the editor, or `None` when they are not all as wide.
fn letter_width(font: &Font, theme: &Theme, window: &Window) -> Option<Pixels> {
    let [narrow, wide] = ["iiiiiiiiii", "WWWWWWWWWW"].map(|letters| text_width_in_editor_font(letters.into(), font.clone(), theme, window));
    ((narrow - wide).abs() < px(0.001) && narrow > px(0.0)).then(|| narrow / 10.0)
}

/// Returns whether all letters of `text` are as wide as each other in a font whose letters are. A tab or a letter of another script can have another width.
fn has_equal_letters(text: &str) -> bool {
    text.bytes().all(|byte| matches!(byte, b' '..=b'~'))
}

/// Returns `bar` drawn: the share from the left in the color of what is covered and the rest in that of what is not, or all of it gray without a whole
/// (THEMEDARK-262). It gets narrower when its cell has less room.
fn render_share_bar(bar: ShareBar, theme: &Theme) -> Div {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let place = div().flex_initial().min_w_0().ml(px(metrics.list_leading_icon_gap.get()));
    let place = place.w(px(metrics.share_bar_width.get())).h(px(metrics.share_bar_height.get())).flex();
    let Some(fraction) = bar.fraction() else { return place.bg(to_color(colors.coverage_not_included)) };
    place.bg(to_color(colors.coverage_uncovered)).child(div().h_full().w(relative(fraction)).flex_none().bg(to_color(colors.coverage_covered)))
}

/// Returns the text of `cell` with a fill behind the parts that a search found and with its code in the colors of the editor.
fn styled_text(cell: &ListCell, is_selected: bool, theme: &Theme) -> StyledText {
    StyledText::new(cell.shown_text().clone()).with_highlights(cell.highlights_in_row(is_selected, theme))
}

/// Returns the `state` of a row, without what stands in its column `kept` when `withheld` says why that is not told.
fn without(mut state: Map<String, Value>, kept: &str, withheld: Option<String>) -> Value {
    if let Some(words) = withheld {
        if let Some(text) = state.get_mut(kept) {
            *text = Value::Null;
        }
        state.insert("withheld".to_owned(), words.into());
    }
    Value::Object(state)
}
