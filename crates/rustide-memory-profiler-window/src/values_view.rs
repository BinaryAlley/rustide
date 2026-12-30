//! The [`ValuesView`] type.

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, ScrollHandle, StatefulInteractiveElement as _,
    Styled as _, Subscription, UniformListScrollHandle, Window, div, point, px, uniform_list,
};
use rustide_commands::CommandArguments;
use rustide_heap_snapshot::ObjectNumber;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, ListScrollBar, Scrolled as _, group_digits, to_color, to_pixels};
use rustide_workspace::{KeptHeap, MemorySnapshotId, shown_program_name};

use crate::{
    command_link::command_link,
    memory_analysis::MemoryAnalysis,
    shown_object::ShownObject,
    value_list::{ValueList, row_name},
    view_commands::{COPY_VALUE, SHOW_MORE_TEXT},
};

/// How many rows of values are in view at most before they scroll, so that the table below keeps its place.
const ROWS_IN_VIEW: u8 = 8;

/// The values of the open object above what it refers to: its simple fields, the simple elements of an array, or the text of a string (MEMPROF-081,
/// MEMPROF-084). It takes no room when there are none.
pub(crate) struct ValuesView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// The object that was drawn last, with its snapshot.
    drawn: Option<(MemorySnapshotId, ObjectNumber)>,
    /// How far the rows are scrolled.
    scroll: UniformListScrollHandle,
    /// How far the text is scrolled.
    text_scroll: ScrollHandle,
    /// The scroll bar of whichever of the two is shown.
    scroll_bar: ListScrollBar,
    /// The subscription that draws it again when the analysis changes.
    _observation: Subscription,
}

impl ValuesView {
    /// Creates the view of the values of the object that `analysis` has open.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        Self {
            analysis: analysis.clone(),
            drawn: None,
            scroll: UniformListScrollHandle::new(),
            text_scroll: ScrollHandle::new(),
            scroll_bar: ListScrollBar::default(),
            _observation: context.observe(analysis, |_, _, observer_context| observer_context.notify()),
        }
    }

    /// Begins at the top again when another object is shown than was drawn last.
    fn follow_object(&mut self, app: &App) {
        let analysis = self.analysis.read(app);
        let shown = analysis.opened().zip(analysis.object().map(ShownObject::object));
        if self.drawn != shown {
            self.rows_scroll().set_offset(point(px(0.0), px(0.0)));
            self.text_scroll.set_offset(point(px(0.0), px(0.0)));
        }
        self.drawn = shown;
    }

    /// Returns how far the rows are scrolled, as the scroll bar takes it.
    fn rows_scroll(&self) -> ScrollHandle {
        self.scroll.0.borrow().base_handle.clone()
    }

    /// Returns `body`, which `scroll` scrolls, with its scroll bar.
    fn with_scroll_bar(&self, body: AnyElement, scroll: &ScrollHandle, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let is_needed = self.scroll_bar.is_needed(scroll);
        let rows_scroll = scroll.with_rows_of(to_pixels(theme.metrics.tree_row_height));
        let bar = is_needed
            .then(|| self.scroll_bar.render(&rows_scroll, "memory-profiler-values-scroll-bar", |this: &mut Self| &mut this.scroll_bar, theme, context));
        let room = px(if is_needed { ListScrollBar::WIDTH } else { 0.0 });
        let inside = div().size_full().pr(room).child(body);
        div().relative().size_full().child(inside).child(self.scroll_bar.keep_in_step(scroll, is_needed, context)).children(bar).into_any_element()
    }

    /// Returns the `count` rows with the values of `object` in `heap`.
    fn render_rows(&self, (heap, object): (&KeptHeap, ObjectNumber), count: usize, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (heap, row_theme) = (heap.clone(), theme.clone());
        let rows = uniform_list("memory-profiler-values", count, move |range, _, app| {
            let list = ValueList::new(&heap, object);
            range.filter_map(|place| render_row(list.as_ref()?, place, &row_theme, app)).collect::<Vec<_>>()
        });
        let shown = u8::try_from(count).unwrap_or(u8::MAX).min(ROWS_IN_VIEW);
        let body = rows.track_scroll(&self.scroll).size_full().into_any_element();
        let box_with_rows = div().flex_none().h(to_pixels(theme.metrics.tree_row_height) * f32::from(shown));
        box_with_rows.child(self.with_scroll_bar(body, &self.rows_scroll(), theme, context)).into_any_element()
    }

    /// Returns the beginning of the text of the string in `list`, which has `length` characters, up to the character `end`, and the links below it.
    fn render_text(&self, list: &ValueList<'_>, (length, end): (u64, u64), theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let gap = to_pixels(theme.metrics.list_cell_inset);
        // Only the ends of lines are kept of the characters that have no form of their own (MEMPROF-148).
        let text = list.text(end);
        let lines = text.split('\n').map(|line| div().min_h(to_pixels(theme.metrics.tree_row_height)).child(shown_program_name(line.trim_end_matches('\r'))));
        let body = div().id("memory-profiler-value-text").debug_selector(|| "memory-profiler-value-text".to_owned()).size_full().px(gap);
        let body = body.overflow_y_scroll().track_scroll(&self.text_scroll).children(lines).into_any_element();
        let height: Pixels = to_pixels(theme.metrics.tree_row_height) * f32::from(ROWS_IN_VIEW);
        let is_cut = length > end;
        let digits = |number: u64| group_digits(&number.to_string());
        let count = if is_cut { format!("The first {} of {} characters.", digits(end), digits(length)) } else { format!("{} characters.", digits(length)) };
        let more = is_cut.then(|| command_link(SHOW_MORE_TEXT, "link", "Show more", CommandArguments::default(), theme, context));
        let copy = command_link(COPY_VALUE, "text", "Copy the whole text", CommandArguments::default(), theme, context);
        let below = div().flex_none().flex().gap(gap).px(gap).child(div().text_color(to_color(theme.colors.text_secondary)).child(count));
        let text_box = div().flex_none().h(height).child(self.with_scroll_bar(body, &self.text_scroll, theme, context));
        div().flex().flex_col().child(text_box).child(below.children(more).child(copy)).into_any_element()
    }
}

/// Returns the row at `place` of `list`: the name, the value and what copies it.
fn render_row(list: &ValueList<'_>, place: usize, theme: &Theme, app: &App) -> Option<AnyElement> {
    let row = list.row(place)?;
    let (metrics, name) = (&theme.metrics, row_name(place));
    let copy = command_link(COPY_VALUE, &name, "Copy", CommandArguments::default().with("row", name.clone()), theme, app);
    let field = div().flex_none().w(to_pixels(metrics.memory_profiler_name_column_minimum_width)).truncate();
    let element = div()
        .debug_selector(move || format!("memory-profiler-{name}"))
        .h(to_pixels(metrics.tree_row_height))
        .w_full()
        .flex()
        .items_center()
        .gap(to_pixels(metrics.list_cell_inset))
        .px(to_pixels(metrics.list_cell_inset))
        .child(field.text_color(to_color(theme.colors.text_secondary)).child(row.name))
        .child(div().flex_1().min_w_0().truncate().child(row.shown))
        .child(div().flex_none().child(copy));
    Some(element.into_any_element())
}

impl Render for ValuesView {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.follow_object(context);
        let theme = ActiveTheme::of(context);
        let analysis = self.analysis.read(context);
        let shown = analysis.object().and_then(|object| Some((object, ValueList::new(object.heap(), object.object())?)));
        let body = shown.and_then(|(object, list)| {
            if let Some(length) = list.text_length() {
                return Some(self.render_text(&list, (length, object.text_end()), &theme, context));
            }
            let count = list.row_count();
            (count > 0).then(|| self.render_rows((object.heap(), object.object()), count, &theme, context))
        });
        let gap = to_pixels(theme.metrics.list_cell_inset);
        div().flex_none().children(body.map(|element| {
            let heading = div().p(gap).child("Values at the moment of the snapshot");
            div().debug_selector(|| "memory-profiler-values".to_owned()).flex().flex_col().child(heading).child(element)
        }))
    }
}
