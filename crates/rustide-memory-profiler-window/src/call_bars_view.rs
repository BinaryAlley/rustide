//! The [`CallBarsView`] type.

use std::{cell::Cell, ops::Range, rc::Rc};

use gpui::{
    AnyElement, Bounds, Context, Div, Entity, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels,
    Point, Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, ScrollArea, to_color, to_pixels};

use crate::{
    allocation_cells::estimate_text,
    allocation_commands::{SELECT_ALLOCATION_ROW, SET_ALLOCATION_MIDDLE},
    allocation_table::AllocationTable,
    call_bars::CallBars,
    dominator_chart::{ChartForm, ChartPart, ChartShape, ChartSpot},
    dominator_view::{chart_shape, render_parts},
    memory_analysis::MemoryAnalysis,
    profiler_commands::run_later,
    size_label::sizes_label,
};

/// How wide a bar has to be for its name, in heights of a bar.
const LEAST_NAMED_WIDTH: f32 = 2.0;

/// What the uppermost bar is called while it stands for everything.
const EVERYTHING: &str = "Everything";

/// The calls as bars below each other (MEMPROF-092). What they show belongs to the [`MemoryAnalysis`], and a click runs a command.
pub(crate) struct CallBarsView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// Where the bars were drawn last, above and below what is in view too.
    bounds: Rc<Cell<Bounds<Pixels>>>,
    /// How far they are scrolled.
    scroll: ScrollHandle,
    /// The row whose bar is below the pointer.
    hovered: Option<u32>,
    /// The subscription that draws it again when the analysis changes.
    _observation: Subscription,
}

impl CallBarsView {
    /// Creates the view of the bars of `analysis`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let observation = context.observe(analysis, |_, _, observer_context| observer_context.notify());
        Self { analysis: analysis.clone(), bounds: Rc::default(), scroll: ScrollHandle::new(), hovered: None, _observation: observation }
    }

    /// Returns what stands at `position` in the window.
    fn spot_at(&self, position: Point<Pixels>, context: &Context<'_, Self>) -> Option<ChartSpot> {
        let bars = self.analysis.read(context).allocations()?.bars()?;
        let place = position - self.bounds.get().origin;
        let shape = chart_shape(self.bounds.get(), ChartForm::Bars, &ActiveTheme::of(context));
        bars.chart.spot_at(&shape, (f32::from(place.x), f32::from(place.y)))
    }

    /// Returns the row whose bar is at `position` in the window.
    fn row_at(&self, position: Point<Pixels>, context: &Context<'_, Self>) -> Option<u32> {
        let ChartSpot::Part(place) = self.spot_at(position, context)? else { return None };
        self.analysis.read(context).allocations()?.bars()?.chart.parts().get(place)?.row
    }

    /// Selects a bar with a click, gives it the whole width with a double-click, and goes back to everything with a click on the uppermost one.
    fn mouse_down(&mut self, event: &MouseDownEvent, _window: &mut Window, context: &mut Context<'_, Self>) {
        let of_row = |row: u32| CommandArguments::default().with("number", row.to_string());
        match (self.spot_at(event.position, context), self.row_at(event.position, context), event.click_count) {
            (Some(ChartSpot::Middle), _, 1) => run_later(SET_ALLOCATION_MIDDLE, CommandArguments::default(), context),
            (Some(ChartSpot::Part(_)), Some(row), 1) => run_later(SELECT_ALLOCATION_ROW, of_row(row), context),
            (Some(ChartSpot::Part(_)), Some(row), 2) => run_later(SET_ALLOCATION_MIDDLE, of_row(row), context),
            _ => {}
        }
    }

    /// Says below the bars what the pointer is over.
    fn mouse_move(&mut self, event: &MouseMoveEvent, _window: &mut Window, context: &mut Context<'_, Self>) {
        let hovered = self.row_at(event.position, context);
        if self.hovered != hovered {
            self.hovered = hovered;
            context.notify();
        }
    }

    /// Returns the levels in view, with one more on each side, where a bar is `bar_height` high. Before the first drawing it is as many as a high window has.
    fn levels_in_view(&self, level_count: usize, bar_height: Pixels) -> Range<usize> {
        let view = self.scroll.bounds().size.height;
        if view <= px(0.0) {
            return 0..level_count.saturating_add(1);
        }
        let level_at = |place: Pixels| (0..=level_count).zip(0_u16..).take_while(|(_, level)| bar_height * f32::from(*level) < place).count();
        let above = -self.scroll.offset().y;
        level_at(above).saturating_sub(2)..level_at(above + view).saturating_add(1)
    }

    /// Returns the names in the bars `parts` that are wide enough for one, in a drawing with `shape`.
    fn render_names(table: &AllocationTable, parts: &[ChartPart], (shape, level_count): (ChartShape, usize), theme: &Theme) -> Vec<AnyElement> {
        let named = parts.iter().filter(|part| part.size_share() * shape.width >= shape.bar_height * LEAST_NAMED_WIDTH);
        let drawn = named.filter_map(|part| {
            let (row, corners) = (part.row?, shape.corners(Some(part), level_count));
            let (left, top) = corners.first().copied()?;
            let name = table.name_of(&table.values(row)?);
            let place = div().debug_selector(move || format!("memory-profiler-bar-{row}")).absolute().left(px(left)).top(px(top));
            let place = place.w(px(part.size_share() * shape.width)).h(px(shape.bar_height)).px(to_pixels(theme.metrics.list_cell_inset));
            Some(place.flex().items_center().overflow_hidden().child(div().min_w_0().truncate().child(name)).into_any_element())
        });
        drawn.collect()
    }

    /// Returns the bars of `table` with the line about the selected one, or the one under the pointer, below them.
    fn render_bars(&self, table: &AllocationTable, bars: &CallBars, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let level_count = bars.chart.level_count();
        let bar_height = to_pixels(theme.metrics.memory_profiler_box_height);
        let levels = self.levels_in_view(level_count, bar_height);
        // The parts are in the order of their levels, so that those in view are found without looking at all.
        let parts = bars.chart.parts();
        let place_of = |level: usize| parts.partition_point(|part| part.level < level);
        let shown = parts.get(place_of(levels.start)..place_of(levels.end)).unwrap_or_default();
        let shape = chart_shape(self.bounds.get(), ChartForm::Bars, theme);
        let rows_height = (0..=level_count).fold(px(0.0), |sum, _| sum + bar_height);
        let uppermost = div().debug_selector(|| "memory-profiler-bar-uppermost".to_owned()).absolute().top_0().left_0().w_full().h(bar_height);
        let uppermost = uppermost.flex().items_center().justify_center().bg(to_color(theme.colors.unfocused_selection_fill)).child(uppermost_text(bars, table));
        let drawing = div()
            .relative()
            .w_full()
            .h(rows_height)
            .child(render_parts((shown, level_count), bars.selected, (ChartForm::Bars, Rc::clone(&self.bounds), context.weak_entity()), theme))
            .child(uppermost)
            .children(Self::render_names(table, shown, (shape, level_count), theme));
        let page = div()
            .id("memory-profiler-bars")
            .debug_selector(|| "memory-profiler-bars".to_owned())
            .flex_1()
            .min_h_0()
            .on_mouse_down(MouseButton::Left, context.listener(Self::mouse_down))
            .on_mouse_move(context.listener(Self::mouse_move))
            .on_hover(context.listener(|this, is_over: &bool, _, hover_context| {
                if !is_over && this.hovered.take().is_some() {
                    hover_context.notify();
                }
            }))
            .child(ScrollArea::new("memory-profiler-bars-page", div().size_full(), drawing).track_scroll(&self.scroll).with_rows_of(bar_height));
        let told = self.hovered.or(bars.selected).and_then(|row| table.values(row).map(|values| (table.name_of(&values), values)));
        let line = told.map(|(name, values)| {
            let text = sizes_label("memory-profiler-bars-line", |write| {
                let own = values.own.map_or(0, |own| own.bytes);
                format!("{name}: about {}, {} of it by itself", write(values.total.bytes), write(own))
            });
            text.flex_none().truncate().p(to_pixels(theme.metrics.list_cell_inset))
        });
        div().size_full().flex().flex_col().child(page).children(line)
    }
}

/// Returns what stands in the uppermost of `bars`: what it is and how much.
fn uppermost_text(bars: &CallBars, table: &AllocationTable) -> String {
    let name = bars.middle.and_then(|row| table.values(row)).map_or_else(|| EVERYTHING.to_owned(), |values| table.name_of(&values));
    format!("{name}: {}", estimate_text(bars.whole))
}

impl Render for CallBarsView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let shown = self.analysis.read(context).allocations();
        let drawn = shown.and_then(|known| Some((&known.listed()?.table, known.bars()?)));
        drawn.map_or_else(div, |(table, bars)| self.render_bars(table, bars, &theme, context))
    }
}
