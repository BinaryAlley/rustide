//! The [`HoldingView`] type.

use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Render, ScrollHandle, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, point,
    prelude::FluentBuilder as _, px,
};
use rustide_commands::CommandArguments;
use rustide_heap_snapshot::ObjectNumber;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, ListScrollBar, group_digits, to_color, to_pixels, triangle};
use rustide_workspace::MemorySnapshotId;

use crate::{
    holding_box::HoldingBox,
    holding_picture::{HoldingPicture, PictureItem, PictureSizes, PlacedItem},
    holding_spot::{HoldingDirection, HoldingSpot},
    memory_analysis::MemoryAnalysis,
    numbers::size_text,
    profiler_commands::{SELECT_ROW, run_later},
    shown_examples::EXAMPLE_PREFIXES,
    shown_object::ShownObject,
    size_label::sizes_label,
    snapshot_commands::{OPEN_OBJECT, SHOW_LEFT_OUT},
};

/// How thick the lines of the drawing are.
const LINE: Pixels = px(1.0);

/// Which object a [`HoldingView`] draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DrawnObject {
    /// The present one of the trail.
    Present,
    /// That of the path at this place beside the groups of similar objects (MEMPROF-075).
    Example(usize),
}

impl DrawnObject {
    /// Returns it, if there is one in `analysis`.
    fn read(self, analysis: &MemoryAnalysis) -> Option<&ShownObject> {
        match self {
            Self::Present => analysis.object(),
            Self::Example(place) => analysis.example(place),
        }
    }

    /// Returns what commands and tests put before the names of its boxes.
    fn prefix(self) -> &'static str {
        match self {
            Self::Present => "",
            Self::Example(place) => EXAMPLE_PREFIXES.get(place).copied().unwrap_or_default(),
        }
    }
}

/// The drawing of What Holds It: the object at the top and what holds it below, with arrows that point at what is held (MEMPROF-056). What it shows and what is
/// selected belongs to the [`MemoryAnalysis`].
pub(crate) struct HoldingView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// Which object of it is drawn.
    source: DrawnObject,
    /// The object that was drawn last, with its snapshot.
    drawn: Option<(MemorySnapshotId, ObjectNumber)>,
    /// What was selected then, to bring it into view once something else is.
    selected: Option<HoldingSpot>,
    /// How far the drawing is scrolled.
    scroll: ScrollHandle,
    /// The scroll bar at the right.
    vertical_bar: ListScrollBar,
    /// The scroll bar at the bottom.
    horizontal_bar: ListScrollBar,
    /// The focus handle.
    focus_handle: FocusHandle,
    /// The subscription that draws it again when the analysis changes.
    _observation: Subscription,
}

impl HoldingView {
    /// Creates the drawing for the object `source` that `analysis` shows.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, source: DrawnObject, context: &mut Context<'_, Self>) -> Self {
        Self {
            analysis: analysis.clone(),
            source,
            drawn: None,
            selected: None,
            scroll: ScrollHandle::new(),
            vertical_bar: ListScrollBar::default(),
            horizontal_bar: ListScrollBar::horizontal(),
            focus_handle: context.focus_handle(),
            _observation: context.observe(analysis, |_, _, observer_context| observer_context.notify()),
        }
    }

    /// Begins at the top again when another object is shown than was drawn last, and brings what is selected into view when that has changed.
    fn follow_object(&mut self, theme: &Theme, app: &App) {
        let analysis = self.analysis.read(app);
        let object = self.source.read(analysis);
        let shown = analysis.opened().zip(object.map(ShownObject::object));
        let selected = object.map(ShownObject::selected);
        if self.drawn != shown {
            self.scroll.set_offset(point(px(0.0), px(0.0)));
        } else if self.selected != selected {
            let sizes = picture_sizes(theme);
            let corner = object.and_then(|known| known.picture(sizes)).zip(selected).and_then(|(picture, spot)| picture.corner_of(spot));
            if let Some(place) = corner {
                self.reveal(place, sizes);
            }
        }
        (self.drawn, self.selected) = (shown, selected);
    }

    /// Scrolls no further than is needed to see the box whose left and top edge in the drawing is `corner`, with the gap around it.
    fn reveal(&self, corner: (f32, f32), sizes: PictureSizes) {
        let (room, offset) = (self.scroll.bounds().size, self.scroll.offset());
        // The drawing begins a gap behind the edge, so that the gap before a box begins where the box is in the drawing.
        let along = |present: Pixels, start: f32, length: f32, seen: Pixels| {
            let end = px(start + length + sizes.gap * 2.0);
            present.min(seen - end).max(-px(start))
        };
        if room.width > px(0.0) && room.height > px(0.0) {
            let left = along(offset.x, corner.0, sizes.box_width, room.width);
            let top = along(offset.y, corner.1, sizes.box_height, room.height);
            self.scroll.set_offset(point(left, top));
        }
    }

    /// Does what the pressed key means in the drawing by the command for it (MEMPROF-069).
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let keystroke = &event.keystroke;
        if !self.focus_handle.is_focused(window) || keystroke.modifiers.modified() {
            return;
        }
        let Some(object) = self.source.read(self.analysis.read(context)) else { return };
        let prefix = self.source.prefix();
        let selected = object.selected();
        let arguments = CommandArguments::default();
        let action = if keystroke.key == "enter" {
            Some(match selected {
                HoldingSpot::Object(place) => (OPEN_OBJECT, arguments.with("row", format!("{prefix}{}", place.text()))),
                HoldingSpot::LeftOut(stretch) => (SHOW_LEFT_OUT, arguments.with("stretch", format!("{prefix}{}", stretch.text()))),
            })
        } else {
            let Some(direction) = HoldingDirection::of_key(&keystroke.key) else { return };
            let picture = object.picture(picture_sizes(&ActiveTheme::of(context)));
            picture.and_then(|drawn| drawn.next(selected, direction)).map(|spot| (SELECT_ROW, arguments.with("row", format!("{prefix}{}", spot.text()))))
        };
        if let Some((command, given)) = action {
            run_later(command, given, context);
        }
        context.stop_propagation();
    }

    /// Returns the part of the document that scrolls, with `picture` of `object` in it, and its scroll bars. Only what is in sight is drawn.
    fn render_picture(&self, object: &ShownObject, picture: &HoldingPicture, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let gap = theme.metrics.memory_profiler_box_gap.get();
        // Before the first layout nobody knows how much is in sight, and it is never more than the window.
        let laid_out = f32::from(self.scroll.bounds().size.height);
        let height = if laid_out > 0.0 { laid_out } else { f32::from(window.viewport_size().height) };
        let top = -f32::from(self.scroll.offset().y) - gap;
        let items = picture.items_in(&(top..top + height));
        let drawing = div()
            .relative()
            .flex_none()
            .w(px(picture.width()))
            .h(px(picture.height()))
            .children(render_branches(picture, theme))
            .children(object.ways_text().map(|text| render_ways_text(text, picture, theme)))
            .children(items.into_iter().map(|placed| render_item(object, placed, self.source.prefix(), theme)));
        let (is_tall, is_wide) = (self.vertical_bar.is_needed(&self.scroll), self.horizontal_bar.is_needed(&self.scroll));
        let room = |is_needed: bool| px(if is_needed { ListScrollBar::WIDTH } else { 0.0 });
        let vertical = is_tall.then(|| {
            let bar = self.vertical_bar.render(&self.scroll, "memory-profiler-holding-scroll-bar", |this: &mut Self| &mut this.vertical_bar, theme, context);
            div().absolute().top_0().right_0().bottom(room(is_wide)).w(room(true)).child(bar)
        });
        let horizontal = is_wide.then(|| {
            let selector = "memory-profiler-holding-horizontal-scroll-bar";
            let bar = self.horizontal_bar.render(&self.scroll, selector, |this: &mut Self| &mut this.horizontal_bar, theme, context);
            div().absolute().left_0().bottom_0().right(room(is_tall)).h(room(true)).child(bar)
        });
        let scrolled = div().id("memory-profiler-holding").absolute().top_0().left_0().right(room(is_tall)).bottom(room(is_wide));
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(scrolled.overflow_scroll().track_scroll(&self.scroll).p(px(gap)).child(drawing))
            .child(self.vertical_bar.keep_in_step(&self.scroll, is_tall, context))
            .child(self.horizontal_bar.keep_in_step(&self.scroll, is_wide, context))
            .children(vertical)
            .children(horizontal)
            .children((is_tall && is_wide).then(|| ListScrollBar::corner("memory-profiler-holding-scroll-bar-corner", theme)))
    }
}

/// Returns how large the parts of the drawing are in `theme`.
fn picture_sizes(theme: &Theme) -> PictureSizes {
    let metrics = &theme.metrics;
    PictureSizes {
        box_width: metrics.memory_profiler_box_width.get(),
        box_height: metrics.memory_profiler_box_height.get(),
        gap: metrics.memory_profiler_box_gap.get(),
    }
}

/// Returns an upright line whose middle is `middle`, from the height `top` on, `length` long. With `has_head` it is an arrow that points up.
fn render_line((middle, top): (f32, f32), length: f32, has_head: bool, theme: &Theme) -> Div {
    let color = to_color(theme.colors.text_dim);
    let head = theme.metrics.memory_profiler_arrow_size.get();
    let point_up = has_head.then(|| {
        let shape = triangle(|bounds| [point(bounds.center().x, bounds.top()), bounds.bottom_right(), bounds.bottom_left()], color);
        shape.flex_none().w(px(head)).h(px(head))
    });
    let place = div().absolute().left(px(middle - head / 2.0)).top(px(top)).w(px(head)).h(px(length));
    place.flex().flex_col().items_center().children(point_up).child(div().flex_1().w(LINE).bg(color))
}

/// Returns the lines that lead from the ways of `picture` to the end of the shared stretch.
fn render_branches(picture: &HoldingPicture, theme: &Theme) -> Vec<Div> {
    let (bottom, branch_top) = (picture.shared_bottom(), picture.branch_top());
    let shared_middle = picture.shared_left() + theme.metrics.memory_profiler_box_width.get() / 2.0;
    let trunk = render_line((shared_middle, bottom), branch_top - bottom, true, theme);
    let stems = picture.way_middles().map(|middle| render_line((middle, branch_top), picture.ways_top() - branch_top, false, theme));
    let ends = picture.way_middles().next().zip(picture.way_middles().last());
    let branch = ends.map(|(first, last)| {
        let line = div().absolute().left(px(first)).top(px(branch_top)).w(px(last - first) + LINE).h(LINE);
        line.bg(to_color(theme.colors.text_dim))
    });
    [trunk].into_iter().chain(stems).chain(branch).collect()
}

/// Returns the line with the number of ways, beside the arrow that leads from them to the shared stretch.
fn render_ways_text(text: String, picture: &HoldingPicture, theme: &Theme) -> Div {
    let gap = theme.metrics.memory_profiler_box_gap.get();
    let left = picture.shared_left() + theme.metrics.memory_profiler_box_width.get() / 2.0 + gap;
    div()
        .debug_selector(|| "memory-profiler-ways".to_owned())
        .absolute()
        .left(px(left))
        .top(px(picture.shared_bottom() + gap / 2.0))
        .h(to_pixels(theme.metrics.memory_profiler_box_height))
        .flex()
        .items_center()
        .whitespace_nowrap()
        .child(text)
}

/// Returns what stands at the place of `placed` in the drawing of `object`, with the arrow above it. Its name begins with `prefix`.
fn render_item(object: &ShownObject, placed: PlacedItem, prefix: &str, theme: &Theme) -> Div {
    let metrics = &theme.metrics;
    let (width, gap) = (metrics.memory_profiler_box_width.get(), metrics.memory_profiler_box_gap.get());
    let arrow = placed.has_arrow.then(|| render_line((width / 2.0, -gap), gap, true, theme));
    let content = match placed.item {
        PictureItem::Object(place) => render_box(object, place, prefix, theme),
        PictureItem::LeftOut(stretch, count) => {
            let (spot, name) = (HoldingSpot::LeftOut(stretch), format!("{prefix}{}", stretch.text()));
            let text = format!("{} more objects", group_digits(&count.to_string()));
            let row = item_element(format!("holding-{prefix}{}", spot.text()), theme).text_color(to_color(theme.colors.link_text)).cursor_pointer();
            let row = row.when(object.selected() == spot, |selected| {
                selected.border_1().border_color(to_color(theme.colors.accent)).bg(to_color(theme.colors.highlight_fill))
            });
            row.child(text).on_mouse_down(MouseButton::Left, move |_, _, app| {
                run_later(SHOW_LEFT_OUT, CommandArguments::default().with("stretch", name.clone()), app);
            })
        }
        PictureItem::Root(place) => {
            let text = object.root_text(place).map_or_default(|root| root.shown());
            let number = place.saturating_add(1);
            item_element(format!("holding-{prefix}way-{number}-root"), theme)
                .text_color(to_color(theme.colors.text_secondary))
                .child(div().truncate().child(text))
        }
    };
    // The name of the field stands beside the arrow, in the gap between the two boxes.
    let field = if let PictureItem::Object(place) = placed.item { object.field_of(place).filter(|_| placed.has_arrow) } else { None };
    let label = field.map(|name| {
        let text = div().absolute().left(px(width / 2.0) + to_pixels(metrics.list_cell_inset)).top(px(-gap)).w(px(width / 2.0)).h(px(gap));
        text.flex().items_center().whitespace_nowrap().text_color(to_color(theme.colors.text_secondary)).child(div().truncate().child(name.to_owned()))
    });
    div().absolute().left(px(placed.left)).top(px(placed.top)).children(arrow).children(label).child(content)
}

/// Returns an element of the size of a box that tests call `name`.
fn item_element(name: String, theme: &Theme) -> Stateful<Div> {
    let metrics = &theme.metrics;
    let selector = name.clone();
    div()
        .id(gpui::SharedString::from(name))
        .debug_selector(move || selector)
        .w(to_pixels(metrics.memory_profiler_box_width))
        .h(to_pixels(metrics.memory_profiler_box_height))
        .px(to_pixels(metrics.list_cell_inset))
        .flex()
        .items_center()
        .justify_center()
        .whitespace_nowrap()
}

/// Returns the box `place` of `object`, whose name begins with `prefix`: a click selects it, a double-click opens what is in it (MEMPROF-059).
fn render_box(object: &ShownObject, place: HoldingBox, prefix: &str, theme: &Theme) -> Stateful<Div> {
    let colors = &theme.colors;
    let is_selected = object.selected() == HoldingSpot::Object(place);
    let (border, fill) = if is_selected { (colors.accent, colors.highlight_fill) } else { (colors.pane_border, colors.tool_window_background) };
    let name = object.object_in(place).and_then(|held| object.type_text(held)).map_or_default(|text| text.name);
    let row = format!("{prefix}{}", place.text());
    item_element(format!("holding-{row}"), theme)
        .border_1()
        .border_color(to_color(border))
        .bg(to_color(fill))
        .cursor_pointer()
        .child(div().truncate().child(name))
        .on_mouse_down(MouseButton::Left, move |event: &MouseDownEvent, _, app| {
            let command = if event.click_count == 2 { OPEN_OBJECT } else { SELECT_ROW };
            run_later(command, CommandArguments::default().with("row", row.clone()), app);
        })
}

/// Returns a line of text over the whole width, which tests call `selector`.
fn render_text(selector: &'static str, text: String, theme: &Theme) -> Div {
    div().debug_selector(|| selector.to_owned()).flex_none().p(to_pixels(theme.metrics.list_cell_inset)).child(text)
}

impl Focusable for HoldingView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for HoldingView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        self.follow_object(&theme, context);
        let page = div().id("memory-profiler-holding-page").track_focus(&self.focus_handle).on_key_down(context.listener(Self::key_down));
        let page = page.size_full().flex().flex_col();
        let Some(object) = self.source.read(self.analysis.read(context)) else { return page };
        let drawing: AnyElement = match object.picture(picture_sizes(&theme)) {
            Some(picture) => self.render_picture(object, &picture, &theme, window, context).into_any_element(),
            None => render_text("memory-profiler-holding-message", object.message().unwrap_or_default().to_owned(), &theme).flex_1().into_any_element(),
        };
        let selected = object.selected_text(size_text).map(|_| {
            let line = sizes_label("memory-profiler-selected-box", |write| object.selected_text(write).unwrap_or_default());
            line.flex_none().p(to_pixels(theme.metrics.list_cell_inset)).border_t_1().border_color(to_color(theme.colors.pane_border))
        });
        let dim = to_color(theme.colors.text_secondary);
        let note = object.note().map(|text| render_text("memory-profiler-field-note", text.to_owned(), &theme).text_color(dim));
        page.child(drawing).children(selected).children(note)
    }
}
