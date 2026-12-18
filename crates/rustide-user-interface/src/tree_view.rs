//! The [`TreeView`] type: a virtualized tree that builds and draws only its visible rows (SETREE-005 to SETREE-014, SETREE-031).

use std::{fmt, ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, EventEmitter, FocusHandle, FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Point, Render, ScrollStrategy, Styled as _, StyledText, UniformListScrollHandle, Window, div, px,
    transparent_black, uniform_list,
};
use rustide_theme::Theme;

use crate::{ActiveTheme, RowExpansion, TreeRow, icon, list_scroll_bar::ListScrollBar, to_color};

/// The space left of the chevron slot of a row at depth 0.
const ROW_LEFT: f32 = 2.0;

/// The width of the chevron slot.
const CHEVRON_SLOT: f32 = 16.0;

/// The width of the status glyph slot.
const STATUS_SLOT: f32 = 6.0;

/// The space between the icon and the text.
const ICON_TEXT_GAP: f32 = 6.0;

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

/// Builds the rows of a tree at a range of indices.
type RowBuilder = Rc<dyn Fn(Range<usize>, &App) -> Vec<TreeRow>>;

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

/// How the rows that stand out are drawn.
#[derive(Debug, Clone, Copy)]
struct RowMarks {
    /// The selected row.
    selected: Option<usize>,
    /// The row a context menu is open on.
    context_row: Option<usize>,
    /// Whether the selected row is drawn as that of a tree with the focus.
    is_focused: bool,
}

/// A tree whose rows the owner flattens. The owner either hands all of them over or says how to build those at a range of
/// indices; the view draws the visible ones and reports clicks. With the second way nothing the view does grows with the
/// number of rows.
#[derive(Debug)]
pub struct TreeView {
    /// The rows, in display order.
    rows: RowSource,
    /// The selected row.
    selected: Option<usize>,
    /// The row a context menu is open on.
    context_row: Option<usize>,
    /// The focus that the selected row's look follows; `None` draws it as if the tree always had the focus.
    focus_handle: Option<FocusHandle>,
    /// The list's scroll position.
    scroll: UniformListScrollHandle,
    /// The list's scroll bar.
    scroll_bar: ListScrollBar,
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
            selected: None,
            context_row: None,
            focus_handle: None,
            scroll: UniformListScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
        }
    }

    /// Returns the view drawing its selected row in the look of a tree without the focus while `focus_handle` does not have
    /// it (THEMEDARK-122).
    #[must_use]
    pub fn with_focus_handle(mut self, focus_handle: FocusHandle) -> Self {
        self.focus_handle = Some(focus_handle);
        self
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

    /// Returns the row `row` at `index`, drawn.
    fn render_row(entity: &Entity<Self>, index: usize, row: &TreeRow, marks: RowMarks, theme: &Theme, window: &Window) -> AnyElement {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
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
        let click_entity = entity.clone();
        let menu_entity = entity.clone();
        let mut element = div()
            .id(ElementId::Integer(u64::try_from(index).unwrap_or(u64::MAX)))
            .debug_selector(move || format!("tree-row-{index}"))
            .h(px(metrics.tree_row_height.get()))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .overflow_hidden()
            .border_1()
            .border_color(transparent_black())
            .pl(px(ROW_LEFT + depth * metrics.tree_indent.get() - 1.0))
            .child(chevron_slot)
            .child(div().w(px(STATUS_SLOT)).flex_none())
            .child(icon(row.icon, window))
            .child(div().w(px(ICON_TEXT_GAP)).flex_none())
            .child(render_text(row, theme))
            .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, app| {
                let tree_event = if event.click_count >= 2 { TreeViewEvent::Activated(index) } else { TreeViewEvent::Selected(index) };
                click_entity.update(app, |_, context| context.emit(tree_event));
            })
            .on_mouse_down(MouseButton::Right, move |event: &MouseDownEvent, _, app| {
                menu_entity.update(app, |_, context| context.emit(TreeViewEvent::ContextMenuRequested { index, position: event.position }));
            });
        if marks.context_row == Some(index) || (marks.context_row.is_none() && marks.selected == Some(index) && marks.is_focused) {
            element = element.bg(to_color(colors.highlight_fill)).border_color(to_color(colors.highlight_border));
        } else if marks.context_row.is_none() && marks.selected == Some(index) {
            element = element.bg(to_color(colors.unfocused_selection_fill));
        }
        element.into_any_element()
    }
}

impl Render for TreeView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let entity = context.entity();
        let build_rows = Rc::clone(&self.rows.build_rows);
        let is_focused = self.focus_handle.as_ref().is_none_or(|focus_handle| focus_handle.is_focused(window));
        let marks = RowMarks { selected: self.selected, context_row: self.context_row, is_focused };
        let list_theme = theme.clone();
        let scroll_bar = ListScrollBar::is_needed(&self.scroll)
            .then(|| self.scroll_bar.render(&self.scroll, "tree-scroll-bar", |view: &mut Self| &mut view.scroll_bar, &theme, context));
        let list = uniform_list("tree-rows", self.rows.row_count, move |range, list_window, app| {
            let rows = build_rows(range.clone(), app);
            range.zip(&rows).map(|(index, row)| Self::render_row(&entity, index, row, marks, &list_theme, list_window)).collect()
        })
        .track_scroll(&self.scroll)
        .size_full();
        let list_area = div().size_full().pr(px(if scroll_bar.is_some() { ListScrollBar::WIDTH } else { 0.0 })).child(list);
        div()
            .id("tree-view")
            .relative()
            .size_full()
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .child(list_area)
            .children(scroll_bar)
    }
}

/// Returns the text of `row`, drawn, with a fill behind the parts that a search found.
fn render_text(row: &TreeRow, theme: &Theme) -> Div {
    let fill = HighlightStyle { background_color: Some(to_color(theme.colors.search_match_fill)), ..HighlightStyle::default() };
    let highlights = row.highlights.iter().map(|range| (range.start.get()..range.end.get(), fill));
    let mut text =
        div().whitespace_nowrap().line_height(px(theme.metrics.search_match_height.get())).child(StyledText::new(row.text.clone()).with_highlights(highlights));
    if row.is_bold {
        text = text.font_weight(FontWeight::BOLD);
    }
    text
}
