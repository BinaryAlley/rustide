//! The [`TreeView`] type: a virtualized tree that draws only its visible rows (SETREE-005 to SETREE-014, SETREE-031).

use std::{ops::Range, rc::Rc};

use gpui::{
    AnyElement, Context, ElementId, Entity, EventEmitter, FontWeight, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement as _, Pixels, Point, Render, ScrollStrategy, Styled as _, UniformListScrollHandle, Window, div, point, px, uniform_list,
};
use rustide_theme::Theme;

use crate::{ActiveTheme, RowExpansion, TreeRow, icon, to_color};

/// The space left of the chevron slot of a row at depth 0.
const ROW_LEFT: f32 = 2.0;

/// The width of the chevron slot.
const CHEVRON_SLOT: f32 = 16.0;

/// The width of the status glyph slot.
const STATUS_SLOT: f32 = 6.0;

/// The space between the icon and the text.
const ICON_TEXT_GAP: f32 = 6.0;

/// The width of the vertical scroll bar.
const SCROLL_BAR_WIDTH: f32 = 17.0;

/// The width of the scroll bar's thumb.
const THUMB_WIDTH: f32 = 9.0;

/// The shortest the thumb gets.
const MINIMUM_THUMB: f32 = 20.0;

/// What a tree view tells its owner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeViewEvent {
    /// The row at this index was clicked.
    Selected(usize),
    /// The chevron of the row at this index was clicked.
    Toggled(usize),
    /// The row at this index was double-clicked.
    Activated(usize),
    /// The row at `index` was right-clicked at `position` in the window.
    ContextMenuRequested {
        /// The row's index.
        index: usize,
        /// Where the pointer was, in window coordinates.
        position: Point<Pixels>,
    },
}

/// A tree whose rows the owner flattens and hands over; the view draws the visible ones and reports clicks.
#[derive(Debug)]
pub struct TreeView {
    /// The rows, in display order.
    rows: Rc<[TreeRow]>,
    /// The selected row.
    selected: Option<usize>,
    /// The row a context menu is open on.
    context_row: Option<usize>,
    /// The list's scroll position.
    scroll: UniformListScrollHandle,
    /// While the thumb is dragged: the pointer's y position and the scroll offset when the drag started.
    thumb_drag: Option<(Pixels, Pixels)>,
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
        Self { rows: Rc::from(Vec::new()), selected: None, context_row: None, scroll: UniformListScrollHandle::new(), thumb_drag: None }
    }

    /// Shows `rows`, with `selected` selected.
    pub fn set_rows(&mut self, rows: Vec<TreeRow>, selected: Option<usize>, context: &mut Context<'_, Self>) {
        self.rows = Rc::from(rows);
        self.selected = selected.filter(|index| *index < self.rows.len());
        self.context_row = None;
        context.notify();
    }

    /// Selects the row at `index`, or nothing.
    pub fn set_selected(&mut self, selected: Option<usize>, context: &mut Context<'_, Self>) {
        self.selected = selected.filter(|index| *index < self.rows.len());
        context.notify();
    }

    /// Marks the row at `index` as the one a context menu is open on, or no row.
    pub fn set_context_row(&mut self, context_row: Option<usize>, context: &mut Context<'_, Self>) {
        self.context_row = context_row.filter(|index| *index < self.rows.len());
        context.notify();
    }

    /// Scrolls so that the row at `index` is visible.
    pub fn scroll_to_row(&self, index: usize) {
        self.scroll.scroll_to_item(index, ScrollStrategy::Top);
    }

    /// Returns the rows in `range`, drawn.
    fn render_rows(
        entity: &Entity<Self>,
        rows: &Rc<[TreeRow]>,
        highlighted: (Option<usize>, Option<usize>),
        range: Range<usize>,
        theme: &Theme,
        window: &Window,
    ) -> Vec<AnyElement> {
        let (selected, context_row) = highlighted;
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        range
            .filter_map(|index| rows.get(index).map(|row| (index, row)))
            .map(|(index, row)| {
                let depth = f32::from(u16::try_from(row.depth).unwrap_or(u16::MAX));
                let chevron = match row.expansion {
                    RowExpansion::None => None,
                    RowExpansion::Collapsed => Some("chevron-collapsed"),
                    RowExpansion::Expanded => Some("chevron-expanded"),
                };
                let toggle_entity = entity.clone();
                let mut chevron_slot = div().id("chevron").w(px(CHEVRON_SLOT)).h_full().flex().items_center().justify_center().flex_none();
                if let Some(name) = chevron {
                    chevron_slot = chevron_slot.child(icon(name, window)).on_mouse_down(MouseButton::Left, move |_, _, app| {
                        app.stop_propagation();
                        toggle_entity.update(app, |_, context| context.emit(TreeViewEvent::Toggled(index)));
                    });
                }
                let mut text = div().whitespace_nowrap().child(row.text.clone());
                if row.is_bold {
                    text = text.font_weight(FontWeight::BOLD);
                }
                let click_entity = entity.clone();
                let menu_entity = entity.clone();
                let mut element = div()
                    .id(ElementId::Integer(u64::try_from(index).unwrap_or(u64::MAX)))
                    .h(px(metrics.tree_row_height.get()))
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .overflow_hidden()
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .pl(px(ROW_LEFT + depth * metrics.tree_indent.get() - 1.0))
                    .child(chevron_slot)
                    .child(div().w(px(STATUS_SLOT)).flex_none())
                    .child(icon(row.icon, window))
                    .child(div().w(px(ICON_TEXT_GAP)).flex_none())
                    .child(text)
                    .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, app| {
                        let tree_event = if event.click_count >= 2 { TreeViewEvent::Activated(index) } else { TreeViewEvent::Selected(index) };
                        click_entity.update(app, |_, context| context.emit(tree_event));
                    })
                    .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, _, app| {
                        menu_entity.update(app, |_, context| context.emit(TreeViewEvent::ContextMenuRequested { index, position: event.position }));
                    });
                if context_row == Some(index) || (context_row.is_none() && selected == Some(index)) {
                    element = element.bg(to_color(colors.highlight_fill)).border_color(to_color(colors.highlight_border));
                }
                element.into_any_element()
            })
            .collect()
    }

    /// Returns the scroll bar, or `None` when every row fits.
    fn render_scroll_bar(&self, theme: &Theme, context: &Context<'_, Self>) -> Option<AnyElement> {
        let state = self.scroll.0.borrow();
        let handle = &state.base_handle;
        let maximum = f32::from(handle.max_offset().y);
        let viewport = f32::from(handle.bounds().size.height);
        if maximum <= 0.0 || viewport <= 0.0 {
            return None;
        }
        let offset = -f32::from(handle.offset().y);
        let thumb_length = (viewport * viewport / (viewport + maximum)).max(MINIMUM_THUMB).min(viewport);
        let thumb_top = (offset / maximum).clamp(0.0, 1.0) * (viewport - thumb_length);
        let thumb = div()
            .id("thumb")
            .absolute()
            .top(px(thumb_top))
            .left(px((SCROLL_BAR_WIDTH - THUMB_WIDTH) / 2.0))
            .w(px(THUMB_WIDTH))
            .h(px(thumb_length))
            .bg(to_color(theme.colors.scroll_bar_thumb))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(|this, event: &MouseDownEvent, _, context| {
                    context.stop_propagation();
                    this.thumb_drag = Some((event.position.y, this.scroll.0.borrow().base_handle.offset().y));
                }),
            );
        Some(div().absolute().top_0().right_0().w(px(SCROLL_BAR_WIDTH)).h_full().bg(to_color(theme.colors.scroll_bar_track)).child(thumb).into_any_element())
    }

    /// Moves the list while the thumb is dragged.
    fn drag_thumb(&mut self, event: &MouseMoveEvent, context: &mut Context<'_, Self>) {
        let Some((start_y, start_offset)) = self.thumb_drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.thumb_drag = None;
            return;
        }
        let state = self.scroll.0.borrow();
        let handle = &state.base_handle;
        let maximum = f32::from(handle.max_offset().y);
        let viewport = f32::from(handle.bounds().size.height);
        let thumb_length = (viewport * viewport / (viewport + maximum)).max(MINIMUM_THUMB).min(viewport);
        let travel = viewport - thumb_length;
        if travel <= 0.0 {
            return;
        }
        let moved = f32::from(event.position.y - start_y) * maximum / travel;
        let offset = (f32::from(start_offset) - moved).clamp(-maximum, 0.0);
        handle.set_offset(point(handle.offset().x, px(offset)));
        context.notify();
    }
}

impl Render for TreeView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let entity = context.entity();
        let rows = Rc::clone(&self.rows);
        let highlighted = (self.selected, self.context_row);
        let list_theme = theme.clone();
        let scroll_bar = self.render_scroll_bar(&theme, context);
        let list = uniform_list("tree-rows", rows.len(), move |range, window, _| Self::render_rows(&entity, &rows, highlighted, range, &list_theme, window))
            .track_scroll(&self.scroll)
            .size_full();
        let list_area = div().size_full().pr(px(if scroll_bar.is_some() { SCROLL_BAR_WIDTH } else { 0.0 })).child(list);
        div()
            .id("tree-view")
            .relative()
            .size_full()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .child(list_area)
            .children(scroll_bar)
            .on_mouse_move(context.listener(|this, event: &MouseMoveEvent, _, context| this.drag_thumb(event, context)))
            .on_mouse_up(MouseButton::Left, context.listener(|this, _, _, _| this.thumb_drag = None))
    }
}
