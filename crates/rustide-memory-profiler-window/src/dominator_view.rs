//! The [`DominatorView`] type.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, Hsla, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _,
    PathBuilder, Pixels, Point, Render, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, canvas, div, point, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{
    ActiveTheme, ToolbarButton, ToolbarItem, ViewSplit, ViewSplitBorder, ViewSplitLayout, ViewSplitStyle, command_tooltip, to_color, to_pixels,
    tool_window_toolbar,
};

use crate::{
    command_link::command_link,
    dominator_chart::{ChartForm, ChartPart, ChartShape, ChartSpot},
    dominator_rows::DominatorRows,
    memory_analysis::MemoryAnalysis,
    profiler_commands::{SELECT_ROW, run_later},
    shown_table::ShownTable,
    size_label::sizes_label,
    table_kind::TableKind,
    table_rows::RowKey,
    table_view::TableView,
    view_commands::{LEAVE_MIDDLE, MOVE_VIEW_SPLITTER, OPEN_DOMINATORS, SET_MIDDLE, SHOW_BARS, SHOW_RINGS, SHOW_SIMILAR_RETENTION},
};

/// What stands above the tree when most of the memory is below no single row (MEMPROF-073).
const HELD_TOGETHER: &str = "More than half of this memory is held only by several objects together, so that no row stands for what holds it.";

/// How the chart and the tree beside it divide the width, or the height in a narrow document (MEMPROF-070).
const CHART_SPLIT: ViewSplitStyle = view_split_style("memory-profiler-chart-splitter");

/// The dominators: the chart at the left and the tree at the right, or below it (MEMPROF-070). What they show belongs to the [`MemoryAnalysis`].
pub(crate) struct DominatorView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// The tree, which the document has for all its tables.
    table: Entity<TableView>,
    /// The border between both.
    split: ViewSplit,
    /// Where the chart was drawn.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// The row that the pointer is over, or the middle.
    hovered: Option<u32>,
    /// The subscription that draws it again when the analysis changes.
    _observation: Subscription,
}

/// Returns the style of a border inside of a view that tests call `selector`. The parts stand below each other in a narrow document (MEMPROF-154).
pub(crate) const fn view_split_style(selector: &'static str) -> ViewSplitStyle {
    ViewSplitStyle {
        selector,
        command: MOVE_VIEW_SPLITTER,
        layout: ViewSplitLayout::SideBySideFrom(|metrics| metrics.memory_profiler_side_by_side_width),
        border: |theme| ViewSplitBorder { thickness: theme.metrics.test_explorer_details_border, color: theme.colors.pane_border, upper_line: None },
    }
}

impl DominatorView {
    /// Creates the view of the dominators that `analysis` shows, with the tree in `table`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, table: &Entity<TableView>, context: &mut Context<'_, Self>) -> Self {
        let share = analysis.read(context).view_share(TableKind::Dominators);
        let observation = context.observe(analysis, |this, observed, observer_context| {
            this.split.set_share(observed.read(observer_context).view_share(TableKind::Dominators));
            this.hovered = None;
            observer_context.notify();
        });
        let split = ViewSplit::new(CHART_SPLIT, share);
        Self { analysis: analysis.clone(), table: table.clone(), split, bounds: Rc::default(), hovered: None, _observation: observation }
    }

    /// Returns the row that the chart shows at `position` in the window, and whether it is the one in the middle.
    fn row_at(&self, position: Point<Pixels>, app: &App) -> Option<(u32, bool)> {
        let (analysis, bounds) = (self.analysis.read(app), self.bounds.get());
        let (rows, place) = (analysis.dominators()?, position - bounds.origin);
        let shape = chart_shape(bounds, analysis.chart_form(), &ActiveTheme::of(app));
        match rows.chart().spot_at(&shape, (f32::from(place.x), f32::from(place.y)))? {
            ChartSpot::Middle => Some((rows.middle(), true)),
            ChartSpot::Part(number) => Some((rows.chart().parts().get(number)?.row?, false)),
        }
    }

    /// Returns whether anything is below the row `row`, so that it can be the middle.
    fn has_rows_below(&self, row: u32, app: &App) -> bool {
        self.analysis.read(app).dominators().is_some_and(|rows| rows.has_rows_below(row))
    }

    /// Selects the part under the pointer, makes it the middle with a double-click, or goes back from the middle (MEMPROF-072).
    fn mouse_down(&mut self, event: &MouseDownEvent, _window: &mut Window, context: &mut Context<'_, Self>) {
        let Some((row, is_middle)) = self.row_at(event.position, context) else { return };
        let arguments = CommandArguments::default();
        match (is_middle, event.click_count) {
            (true, 1) => run_later(LEAVE_MIDDLE, arguments, context),
            (false, 1) => run_later(SELECT_ROW, arguments.with("row", RowKey::Node(row).text()), context),
            (false, 2) => run_later(
                if self.has_rows_below(row, context) { SET_MIDDLE } else { OPEN_DOMINATORS },
                arguments.with("row", RowKey::Node(row).text()),
                context,
            ),
            _ => {}
        }
    }

    /// Says below the chart what the pointer is over.
    fn mouse_move(&mut self, event: &MouseMoveEvent, _window: &mut Window, context: &mut Context<'_, Self>) {
        let hovered = self.row_at(event.position, context).map(|(row, _)| row);
        if self.hovered != hovered {
            self.hovered = hovered;
            context.notify();
        }
    }

    /// Returns the chart of `rows` with its buttons above it and the line about the selected row, or the one under the pointer, below it.
    fn render_chart(&self, rows: &DominatorRows, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let analysis = self.analysis.read(context);
        let form = analysis.chart_form();
        let button = |command, text: &'static str| ToolbarButton::without_icon(command, text, command_tooltip(command, context));
        let buttons = [
            button(SHOW_RINGS, "Rings").checked(form == ChartForm::Rings),
            button(SHOW_BARS, "Bars").checked(form == ChartForm::Bars),
            button(LEAVE_MIDDLE, "One Level Back"),
        ];
        let selected = analysis.table().and_then(ShownTable::selected).and_then(|key| if let RowKey::Node(number) = key { Some(number) } else { None });
        let told = self.hovered.or(selected).unwrap_or_else(|| rows.middle());
        let line = sizes_label("memory-profiler-chart-line", |write| rows.description(told, write));
        let line = line.flex_none().truncate().p(to_pixels(theme.metrics.list_cell_inset));
        let middle = sizes_label("memory-profiler-chart-middle", |write| {
            let size = write(rows.total(rows.middle()).bytes);
            if form == ChartForm::Rings { size } else { format!("{}: {size}", rows.text(rows.middle())) }
        });
        let level_count = rows.chart().level_count();
        let shape = chart_shape(self.bounds.get(), form, theme);
        let (left, top, width, height) = shape.middle_box(level_count);
        let label = div().absolute().left(px(left)).top(px(top)).w(px(width)).h(px(height)).flex().items_center().justify_center();
        let label = label.child(middle.min_w_0().text_center().truncate());
        let drawing = div()
            .id("memory-profiler-chart")
            .debug_selector(|| "memory-profiler-chart".to_owned())
            .relative()
            .flex_1()
            .min_h_0()
            .on_mouse_down(MouseButton::Left, context.listener(Self::mouse_down))
            .on_mouse_move(context.listener(Self::mouse_move))
            .on_hover(context.listener(|this, is_over: &bool, _, hover_context| {
                if !is_over && this.hovered.take().is_some() {
                    hover_context.notify();
                }
            }))
            .child(render_parts((rows.chart().parts(), level_count), selected, (form, Rc::clone(&self.bounds), context.weak_entity()), theme))
            .child(label);
        let page = div().size_full().flex().flex_col().child(tool_window_toolbar(buttons.map(ToolbarItem::Button).into(), context));
        page.child(div().flex_1().min_h_0().flex().flex_col().p(to_pixels(theme.metrics.list_cell_inset)).child(drawing)).child(line).into_any_element()
    }

    /// Returns the tree, with the line about what several objects hold together above it (MEMPROF-073).
    fn render_tree(&self, theme: &Theme, app: &App) -> Div {
        let together = self.analysis.read(app).is_mostly_held_together().then(|| {
            let link = command_link(SHOW_SIMILAR_RETENTION, "together", "Similar Retention", CommandArguments::default(), theme, app);
            let text = div().debug_selector(|| "memory-profiler-held-together".to_owned()).flex_none().flex().flex_col();
            text.p(to_pixels(theme.metrics.list_cell_inset)).child(HELD_TOGETHER).child(div().flex().child(link))
        });
        div().size_full().flex().flex_col().children(together).child(div().flex_1().min_h_0().child(self.table.clone()))
    }
}

/// Returns the shape of the chart in `form` that fills `bounds`.
pub(crate) fn chart_shape(bounds: Bounds<Pixels>, form: ChartForm, theme: &Theme) -> ChartShape {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    ChartShape { form, width, height, bar_height: theme.metrics.memory_profiler_box_height.get() }
}

/// Returns the color of `part`: that of its place, or gray for what is too small.
fn part_color(part: &ChartPart, theme: &Theme) -> ThemeColor {
    let colors = &theme.colors;
    part.color.and_then(|place| colors.memory_profiler_chart.get(place).copied()).unwrap_or(colors.memory_profiler_chart_rest)
}

/// Returns the drawing of `parts` of a chart with `level_count` levels in the form of `drawn`, with a line around the row `selected`. Where it was drawn goes
/// into the cell of `drawn`.
pub(crate) fn render_parts<V: 'static>(
    (parts, level_count): (&[ChartPart], usize),
    selected: Option<u32>,
    drawn: (ChartForm, Rc<Cell<Bounds<Pixels>>>, WeakEntity<V>),
    theme: &Theme,
) -> impl IntoElement + use<V> {
    let (form, bounds_cell, view) = drawn;
    let is_selected = move |part: &ChartPart| part.row.is_some() && part.row == selected;
    let parts: Vec<(ChartPart, ThemeColor, bool)> = parts.iter().map(|part| (*part, part_color(part, theme), is_selected(part))).collect();
    let (gap_color, line_color) = (to_color(theme.colors.tool_window_background), to_color(theme.colors.text_primary));
    let gap = px(theme.metrics.memory_profiler_ring_gap.get() / 2.0);
    let line = px(theme.metrics.memory_profiler_ring_gap.get());
    let shape_theme = theme.clone();
    let drawing = canvas(
        move |bounds, _, app| {
            if bounds_cell.replace(bounds) != bounds {
                // The text in the middle stands where the chart was before, so that it is drawn once more.
                app.defer(move |later_app| {
                    if view.update(later_app, |_, view_context| view_context.notify()).is_err() {
                        tracing::debug!("the chart that was drawn is gone");
                    }
                });
            }
        },
        move |bounds, (), window, _| {
            let shape = chart_shape(bounds, form, &shape_theme);
            let corners_of = |part: &ChartPart| -> Vec<Point<Pixels>> {
                let corners = shape.corners(Some(part), level_count);
                corners.into_iter().map(|(x, y)| point(bounds.left() + px(x), bounds.top() + px(y))).collect()
            };
            let mut paint = |mut builder: PathBuilder, corners: &[Point<Pixels>], color: Hsla| {
                builder.add_polygon(corners, true);
                if let Ok(path) = builder.build() {
                    window.paint_path(path, color);
                }
            };
            for (part, color, _) in &parts {
                let corners = corners_of(part);
                paint(PathBuilder::fill(), &corners, to_color(*color));
                paint(PathBuilder::stroke(gap), &corners, gap_color);
            }
            for (part, ..) in parts.iter().filter(|(.., is_marked)| *is_marked) {
                paint(PathBuilder::stroke(line), &corners_of(part), line_color);
            }
        },
    );
    drawing.absolute().size_full()
}

impl Render for DominatorView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let chart = self.analysis.read(context).dominators().map(|rows| self.render_chart(rows, &theme, context));
        let parts = (chart.unwrap_or_else(|| div().into_any_element()), self.render_tree(&theme, context).into_any_element());
        div().size_full().flex().flex_col().child(self.split.render(parts, |this: &mut Self| &mut this.split, &theme, context))
    }
}
