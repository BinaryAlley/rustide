//! The [`ColumnList`] type: a list with columns that builds and draws only its visible rows.

use std::{cell::RefCell, collections::BTreeMap, fmt, mem, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, EventEmitter, FocusHandle, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point, Render, ScrollStrategy, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, StyledText, TextOverflow, UniformListScrollHandle, Window, canvas, div, point, prelude::FluentBuilder as _,
    px, uniform_list,
};
use rustide_theme::{LogicalPixels, Theme};
use serde_json::{Map, Value, json};

use crate::{
    ActiveTheme, ColumnArrangement, ColumnWidth, ListCell, ListColumn, ListRows, ListSelection, SelectionChange, TooltipView, drop_in_background, editor_font,
    icon, list_scroll_bar::ListScrollBar, pointer_capture::pointer_capture, single_line::CUT_OFF_MARK, to_color,
};

/// Returns the selection that a list draws.
type SelectionReader<R> = Rc<dyn for<'app> Fn(&'app App) -> &'app ListSelection<R>>;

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
    /// The user opens the row with this key, with a double-click or Enter.
    Activated(K),
    /// The user right-clicked at `position` in the window.
    ContextMenuRequested {
        /// The row, or `None` for a heading.
        key: Option<K>,
        /// Where the pointer was.
        position: Point<Pixels>,
    },
    /// The user dragged the line between two headings to another place. [`ColumnList::arrangement`] has the widths now, for the owner to keep.
    WidthsChanged,
}

/// The line between two headings while the user drags it.
#[derive(Debug, Clone, Copy)]
struct LineDrag {
    /// The columns on both sides of it, each with its width when the drag began.
    columns: [(&'static str, f32); 2],
    /// Where the pointer was then.
    start: Pixels,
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
/// - The user can hide columns and drag the lines between the headings once the owner gives the list an arrangement ([`Self::set_arrangement`]), which the
///   owner keeps. Dragging a line changes the widths of the two columns beside it, so that nothing else moves.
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
    /// The line that the user drags.
    drag: Option<LineDrag>,
    /// How wide the headings were drawn last, by the ids of their columns.
    heading_widths: Rc<RefCell<BTreeMap<&'static str, f32>>>,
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
    /// Whether a context menu of the list is open, which has the focus then.
    is_context_menu_open: bool,
    /// The scroll position.
    scroll: UniformListScrollHandle,
    /// The scroll bar.
    scroll_bar: ListScrollBar,
}

impl<R: ListRows> fmt::Debug for ColumnListContent<R> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ColumnListContent").field("columns", &self.columns).finish_non_exhaustive()
    }
}

impl<R: ListRows> EventEmitter<ColumnListEvent<R::Key>> for ColumnList<R> {}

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
            drag: None,
            heading_widths: Rc::default(),
            rows,
            selection: Rc::new(selection),
            focus_handle,
            message: None,
            own_row_height: None,
            is_context_menu_open: false,
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
        }
    }

    /// Returns the list with rows `height` tall instead of those of every list.
    #[must_use]
    pub const fn with_row_height(mut self, height: LogicalPixels) -> Self {
        self.own_row_height = Some(height);
        self
    }

    /// Returns the rows.
    pub const fn rows(&self) -> &R {
        &self.rows
    }

    /// Shows `rows` instead of the ones before, and `message` while there are none. The rows on the screen keep their place.
    pub fn set_rows(&mut self, rows: R, message: Option<SharedString>, context: &mut Context<'_, Self>) {
        self.keep_place(&rows, self.row_height(context));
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

    /// Arranges the columns as the user wants them, and lets the user drag the lines between their headings from now on, unless `arrangement` locks them.
    /// While a line is dragged nothing changes, because the owner does not know its place yet.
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

    /// Scrolls to the first row, for rows that have nothing to do with the ones before. [`Self::set_rows`] alone stays as far down as the list was.
    pub fn scroll_to_top(&self, context: &mut Context<'_, Self>) {
        let mut state = self.scroll.0.borrow_mut();
        state.deferred_scroll_to_item = None;
        let offset = state.base_handle.offset();
        state.base_handle.set_offset(point(offset.x, px(0.0)));
        context.notify();
    }

    /// Does what the pressed key means in the list, and returns whether it means something there.
    pub fn key_down(&self, event: &KeyDownEvent, context: &mut Context<'_, Self>) -> bool {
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
        if let Some(key) = self.rows.key_at(target) {
            self.scroll_to(key, context);
            context.emit(ColumnListEvent::Selected { key, change: if modifiers.shift { SelectionChange::Range } else { SelectionChange::Only } });
        }
        true
    }

    /// Returns the columns as state, left to right: the id and the heading of each. Plain text has none.
    pub fn columns_state(&self) -> Value {
        self.shown_columns().filter(|_| self.look == ColumnListLook::Table).map(|column| json!({ "column": column.id, "heading": column.heading })).collect()
    }

    /// Returns the rows on the screen as state, top down: the text of each column by its id, or the meaning of the icon there. They are those of the last
    /// frame, and there are none while the list has never been drawn. The owner knows whether it can be seen.
    pub fn rows_state(&self, app: &App) -> Value {
        let row_state = |position: usize| -> Value {
            let cells = (self.content.cells)(&self.rows, position);
            let fields = self.with_cells(cells).map(|(column, cell)| (column.id.to_owned(), json!(cell.shown_text().as_ref())));
            Value::Object(fields.collect::<Map<String, Value>>())
        };
        self.rows_on_screen(app).map(row_state).collect()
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

    /// Returns the columns that are not hidden, left to right.
    fn shown_columns(&self) -> impl Iterator<Item = &ListColumn> {
        self.content.columns.iter().filter(|column| !self.is_hidden(column))
    }

    /// Returns each column that is not hidden with its cell of `cells`, which are those of a row.
    fn with_cells(&self, cells: Vec<ListCell>) -> impl Iterator<Item = (&ListColumn, ListCell)> {
        self.content.columns.iter().zip(cells).filter(|(column, _)| !self.is_hidden(column))
    }

    /// Returns whether the user has hidden `column`.
    fn is_hidden(&self, column: &ListColumn) -> bool {
        self.arrangement.as_ref().is_some_and(|arrangement| arrangement.is_hidden(column.id))
    }

    /// Returns an empty box as wide as `column`. Columns that the user can drag get narrower before one of them has no room left in a narrow window.
    fn column_box(&self, column: &ListColumn, theme: &Theme) -> Div {
        let place = div().h_full().flex().items_center();
        let narrowest = px(theme.metrics.column_minimum_width.get());
        match (column.width, &self.arrangement) {
            (ColumnWidth::Fixed(width), None) => place.w(px(width.get())).flex_none(),
            (ColumnWidth::Fixed(width), Some(arrangement)) => {
                place.w(px(arrangement.width_of(column.id).unwrap_or_else(|| width.get()))).flex_shrink(1.0).min_w(narrowest)
            }
            (ColumnWidth::Rest, None) => place.flex_1().min_w_0(),
            (ColumnWidth::Rest, Some(_)) => place.flex_1().min_w(narrowest),
        }
    }

    /// Returns the part of the line between the columns `left` and `right` that is in the heading of one of them: the line and what is beside it.
    fn render_line_handle(left: &'static str, right: &'static str, context: &Context<'_, Self>) -> Stateful<Div> {
        div().id(ElementId::Name(format!("line-{left}-{right}").into())).absolute().top_0().h_full().cursor_col_resize().on_mouse_down(
            MouseButton::Left,
            context.listener(move |this, event: &MouseDownEvent, _, drag_context| {
                let widths = this.heading_widths.borrow();
                let columns = [left, right].map(|id| (id, widths.get(id).copied().unwrap_or_default()));
                drop(widths);
                this.drag = Some(LineDrag { columns, start: event.position.x });
                drag_context.stop_propagation();
                drag_context.notify();
            }),
        )
    }

    /// Moves the line that the user drags to the pointer, as far as the columns beside it keep their narrowest width.
    fn drag_to(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.stop_dragging(context);
            return;
        }
        let narrowest = ActiveTheme::of(context).metrics.column_minimum_width.get();
        let (Some(LineDrag { columns: [(left, left_width), (right, right_width)], start }), Some(arrangement)) = (self.drag, &mut self.arrangement) else {
            return;
        };
        let distance = f32::from(event.position.x - start).min((right_width - narrowest).max(0.0)).max((narrowest - left_width).min(0.0));
        let is_fixed = |id: &str| self.content.columns.iter().any(|column| column.id == id && matches!(column.width, ColumnWidth::Fixed(_)));
        for (id, width) in [(left, left_width + distance), (right, right_width - distance)] {
            if is_fixed(id) {
                arrangement.set_width(id, width);
            }
        }
        context.notify();
    }

    /// Leaves the line where it is, and tells the owner.
    fn stop_dragging(&mut self, context: &mut Context<'_, Self>) {
        if self.drag.take().is_some() {
            context.emit(ColumnListEvent::WidthsChanged);
            context.notify();
        }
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

    /// Returns the headings, with a line below them and one after each.
    fn render_headings(&self, right_inset: f32, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let line = to_color(colors.column_heading_line);
        let columns: Vec<&ListColumn> = self.shown_columns().collect();
        let is_draggable = self.arrangement.as_ref().is_some_and(|arrangement| !arrangement.are_widths_locked());
        let reach = px(metrics.column_line_reach.get());
        let headings = columns.iter().enumerate().map(|(index, column)| {
            let (name, id) = (self.name, column.id);
            let before = index.checked_sub(1).and_then(|position| columns.get(position)).filter(|_| is_draggable);
            let behind = columns.get(index.saturating_add(1)).filter(|_| is_draggable);
            let drawn = Rc::clone(&self.heading_widths);
            let recorder = canvas(
                move |bounds, _, _| {
                    drawn.borrow_mut().insert(id, bounds.size.width.into());
                },
                |_, (), _, _| {},
            );
            self.column_box(column, theme)
                .relative()
                .debug_selector(move || format!("{name}-heading-{id}"))
                .px(px(metrics.list_cell_inset.get()))
                .border_r_1()
                .border_color(line)
                .child(div().truncate().child(column.heading))
                // Around the line on the right, which belongs to the heading.
                .child(recorder.absolute().top_0().left_0().right(px(-1.0)).h_full())
                .children(before.map(|other| Self::render_line_handle(other.id, id, context).left_0().w(reach)))
                .children(behind.map(|other| Self::render_line_handle(id, other.id, context).right(px(-1.0)).w(reach + px(1.0))))
        });
        div()
            .h(px(metrics.column_heading_height.get()))
            .flex_none()
            .flex()
            .flex_row()
            .pr(px(right_inset))
            .border_b_1()
            .border_color(line)
            .text_color(to_color(colors.column_heading_text))
            .on_mouse_down(
                MouseButton::Right,
                context.listener(|_, event: &MouseDownEvent, _, menu_context| {
                    menu_context.emit(ColumnListEvent::ContextMenuRequested { key: None, position: event.position });
                }),
            )
            .children(headings)
    }

    /// Returns the rows at `range`, drawn.
    fn render_rows(entity: &Entity<Self>, range: Range<usize>, theme: &Theme, window: &Window, app: &App) -> Vec<AnyElement> {
        let list = entity.read(app);
        let selection = (list.selection)(app);
        let row_height = list.row_height(app);
        let is_focused = list.is_context_menu_open || list.focus_handle.is_focused(window);
        let selected_fill = to_color(if is_focused { theme.colors.highlight_fill } else { theme.colors.unfocused_selection_fill });
        let with_keys = range.filter_map(|position| list.rows.key_at(position).map(|key| (position, key)));
        with_keys
            .map(|(position, key)| {
                let is_selected = selection.contains(key);
                list.render_row(entity, (position, key), theme, window).h(row_height).when(is_selected, |row| row.bg(selected_fill)).into_any_element()
            })
            .collect()
    }

    /// Returns the row `key` at `position`, drawn as one that is not selected. Its height is up to the caller.
    fn render_row(&self, entity: &Entity<Self>, (position, key): (usize, R::Key), theme: &Theme, window: &Window) -> Stateful<Div> {
        let (name, clicked, menu) = (self.name, entity.clone(), entity.clone());
        let cells = self.with_cells((self.content.cells)(&self.rows, position)).map(|(column, cell)| {
            let id = column.id;
            let place = self.column_box(column, theme).overflow_hidden().px(px(theme.metrics.list_cell_inset.get()));
            let shown = match cell.shown_icon() {
                Some(icon_name) => div().flex_1().flex().justify_center().child(icon(icon_name, window)).into_any_element(),
                None => self.render_text(entity, key, column, &cell, theme),
            };
            place.child(div().debug_selector(move || format!("{name}-row-{position}-{id}")).flex_1().min_w_0().flex().items_center().child(shown))
        });
        div()
            .id(ElementId::Integer(u64::try_from(position).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("{name}-row-{position}"))
            .w_full()
            .flex()
            .flex_row()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, app| {
                let change = match (event.modifiers.shift, event.modifiers.secondary(app)) {
                    (true, _) => SelectionChange::Range,
                    (false, true) => SelectionChange::Toggle,
                    (false, false) => SelectionChange::Only,
                };
                let is_opening = event.click_count >= 2 && change == SelectionChange::Only;
                let told = if is_opening { ColumnListEvent::Activated(key) } else { ColumnListEvent::Selected { key, change } };
                clicked.update(app, |_, context| context.emit(told));
            })
            .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, _, app| {
                menu.update(app, |_, context| context.emit(ColumnListEvent::ContextMenuRequested { key: Some(key), position: event.position }));
            })
            .children(cells)
    }

    /// Returns the text of `cell` of the row `key` in `column`, with a fill behind the parts that a search found, cut off where it does not fit, with a tooltip
    /// that shows all of it then if the column has one. An open context menu is at the pointer, where the tooltip would cover it, so there is none then.
    fn render_text(&self, entity: &Entity<Self>, key: R::Key, column: &ListColumn, cell: &ListCell, theme: &Theme) -> AnyElement {
        let (id, text) = (column.id, cell.shown_text().clone());
        let fill = HighlightStyle { background_color: Some(to_color(theme.colors.search_match_fill)), ..HighlightStyle::default() };
        let styled = StyledText::new(text.clone()).with_highlights(cell.matches().iter().map(|range| (range.clone(), fill)));
        let layout = styled.layout().clone();
        let shown = div().id(id).flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_overflow(TextOverflow::Truncate(CUT_OFF_MARK.into()));
        let indent = px(theme.metrics.list_level_indent.get()) * cell.level();
        let shown = shown.ml(indent).when(cell.is_bold(), |text_box| text_box.font_weight(FontWeight::BOLD));
        if text.is_empty() || !column.has_tooltip || self.is_context_menu_open {
            return shown.child(styled).into_any_element();
        }
        let described = entity.clone();
        let full_text = move |app: &App| {
            let list = described.read(app);
            (list.content.full_text)(&list.rows, list.rows.position(key)?, id)
        };
        shown.child(styled).tooltip(TooltipView::builder_for_cut_text(layout, text, full_text)).into_any_element()
    }

    /// Returns the text in place of rows, centered at the top, if there is one.
    fn render_message(&self, theme: &Theme) -> Option<Div> {
        let (name, message) = (self.name, self.message()?.clone());
        let text = div().debug_selector(move || format!("{name}-message")).child(message);
        let top = px(theme.metrics.list_message_top.get());
        Some(div().absolute().top(top).left_0().right_0().flex().justify_center().text_color(to_color(theme.colors.text_dim)).child(text))
    }
}

impl<R: ListRows> Render for ColumnList<R> {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let name = self.name;
        let entity = context.entity();
        let list_theme = theme.clone();
        let scroll_bar = ListScrollBar::is_needed(&self.scroll.0.borrow().base_handle).then(|| {
            self.scroll_bar.render(&self.scroll.0.borrow().base_handle, format!("{name}-scroll-bar"), |list: &mut Self| &mut list.scroll_bar, &theme, context)
        });
        let right_inset = if scroll_bar.is_some() { ListScrollBar::WIDTH } else { 0.0 };
        let rows = uniform_list(SharedString::from(format!("{name}-row-list")), self.rows.row_count(), move |range, row_window, app| {
            Self::render_rows(&entity, range, &list_theme, row_window, app)
        })
        .track_scroll(&self.scroll)
        .size_full();
        let headings = match self.look {
            ColumnListLook::Table => Some(self.render_headings(right_inset, &theme, context)),
            ColumnListLook::Text => None,
        };
        let dragging = self.drag.map(|_| {
            pointer_capture(
                context.listener(|this, event: &MouseMoveEvent, _, drag_context| this.drag_to(event, drag_context)),
                context.listener(|this, _: &MouseUpEvent, _, drag_context| this.stop_dragging(drag_context)),
            )
        });
        let text_font = (self.look == ColumnListLook::Text).then(|| editor_font(&theme.fonts, window, context));
        let area = div()
            .debug_selector(move || format!("{name}-rows"))
            .relative()
            .flex_1()
            .min_h_0()
            .when_some(text_font, |text, font| text.font(font).text_size(px(theme.fonts.editor_size.get())))
            .child(div().size_full().pr(px(right_inset)).child(rows))
            .children(self.render_message(&theme))
            .children(scroll_bar);
        div()
            .id(name)
            .flex()
            .flex_col()
            .size_full()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .children(headings)
            .child(area)
            .children(dragging)
    }
}
