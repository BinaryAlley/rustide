//! The arrows at the ends of the editor's scroll bars, and the track that they leave between them (EDITOR-036, EDITOR-039, EDITOR-138).

use gpui::{
    AnyElement, App, Axis, Bounds, Context, Div, InteractiveElement as _, IntoElement, Pixels, Point, SharedString, Stateful, Styled as _, Window, px, relative,
};
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{ActiveTheme, DocumentVisibility, ScrollArrow, ScrollTrack};

use crate::{EditorView, editor_view::PointerDrag, held_track::HeldTrack, split_editor::SplitPane};

/// An arrow of a scroll bar while the button that pressed it is held (EDITOR-138).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct HeldArrow {
    /// Which arrow it is.
    pub(crate) arrow: ScrollArrow,
    /// Where it can be pressed, in the window.
    pub(crate) place: Bounds<Pixels>,
    /// Whether the pointer is there. The scrolling rests while it is not.
    pub(crate) is_over: bool,
}

/// The arrows of a vertical scroll bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct VerticalArrows {
    /// How much of the height each takes, where the bar is high enough for both.
    pub(crate) room: f32,
    /// Whether the up arrow is in the bar. That of the upper pane of a split editor is in the row of the navigation bar (SPLIT-009).
    pub(crate) has_up: bool,
}

impl VerticalArrows {
    /// Returns the track of a bar `height` high. In a bar too low for two arrows each gets half of it.
    pub(crate) fn track(self, height: f32) -> ScrollTrack {
        ScrollTrack::between(if self.has_up { self.room } else { 0.0 }, self.room, height)
    }
}

impl EditorView {
    /// Returns the arrows of the vertical scroll bar of the pane that the editor's own fields are about.
    pub(crate) fn vertical_arrows(&self, metrics: &ThemeMetrics, app: &App) -> VerticalArrows {
        let is_up_in_navigation_bar = self.held_pane() == Some(SplitPane::Upper) && self.navigation_bar_is_visible(app);
        VerticalArrows { room: ScrollArrow::room(metrics), has_up: !is_up_in_navigation_bar }
    }

    /// Returns the arrows of the vertical scroll bar, which is `width` wide at the right of the text, over what paints the bar.
    pub(crate) fn render_vertical_arrows(&self, width: f32, theme: &Theme, context: &Context<'_, Self>) -> Vec<AnyElement> {
        let place = |arrow: Stateful<Div>| arrow.absolute().right_0().w(px(width)).h(px(ScrollArrow::room(&theme.metrics))).max_h(relative(0.5));
        let up = self.vertical_arrows(&theme.metrics, context).has_up.then(|| place(self.scroll_arrow(ScrollArrow::Up, theme, context)).top_0());
        let down = place(self.scroll_arrow(ScrollArrow::Down, theme, context)).bottom_0();
        up.into_iter().chain([down]).map(IntoElement::into_any_element).collect()
    }

    /// Returns `arrow` of the horizontal scroll bar, which gives way in a narrow one.
    pub(crate) fn render_horizontal_arrow(&self, arrow: ScrollArrow, theme: &Theme, context: &Context<'_, Self>) -> Stateful<Div> {
        self.scroll_arrow(arrow, theme, context).h_full().w(px(ScrollArrow::room(&theme.metrics))).min_w_0()
    }

    /// Returns `arrow` with what a press on it does.
    fn scroll_arrow(&self, arrow: ScrollArrow, theme: &Theme, context: &Context<'_, Self>) -> Stateful<Div> {
        let pressed =
            context.listener(move |view, place: &Bounds<Pixels>, window, press_context| view.press_scroll_arrow(arrow, *place, window, press_context));
        let id = self.name_in_pane(arrow_selector(arrow));
        arrow.element(id, self.holds_arrow(arrow), theme, pressed).debug_selector(move || arrow_selector(arrow).to_owned())
    }

    /// Returns `name` with the pane that the editor's own fields are about, since the panes of a split editor have the same parts.
    pub(crate) fn name_in_pane(&self, name: &str) -> SharedString {
        self.held_pane().map_or_else(|| name.to_owned().into(), |pane| format!("{name}-{pane:?}").into())
    }

    /// Returns whether `arrow` is held in the pane that the editor's own fields are about.
    pub(crate) fn holds_arrow(&self, arrow: ScrollArrow) -> bool {
        matches!(self.drag, Some(PointerDrag::Arrow(held)) if held.arrow == arrow) && self.holds_focused_pane()
    }

    /// Presses `arrow`, which is at `place`: gives this editor the keyboard, scrolls one step, and goes on while the button is held (EDITOR-138).
    pub(crate) fn press_scroll_arrow(&mut self, arrow: ScrollArrow, place: Bounds<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        window.focus(&self.focus_handle, context);
        self.take_keyboard(context);
        self.scroll_by_arrow(arrow, context);
        self.drag = Some(PointerDrag::Arrow(HeldArrow { arrow, place, is_over: true }));
        self.arrow_repeat.start(Self::repeat_scroll_arrow, context);
        context.notify();
    }

    /// Takes note of whether the pointer, which is at `position`, is over the arrow `held`.
    pub(crate) fn follow_held_arrow(&mut self, position: Point<Pixels>, held: HeldArrow) {
        self.drag = Some(PointerDrag::Arrow(HeldArrow { is_over: held.place.contains(&position), ..held }));
    }

    /// Returns whether an arrow or the track of the horizontal scroll bar is held in the pane that the editor's own fields are about. The bar stays that long.
    pub(crate) fn holds_horizontal_arrow_or_track(&self) -> bool {
        let is_held = matches!(
            self.drag,
            Some(
                PointerDrag::Arrow(HeldArrow { arrow: ScrollArrow::Left | ScrollArrow::Right, .. })
                    | PointerDrag::Track(HeldTrack { axis: Axis::Horizontal, .. })
            )
        );
        is_held && self.holds_focused_pane()
    }

    /// Scrolls another step while an arrow is held, unless the pointer is beside it. Returns whether the scrolling goes on: the arrow is held, the text is on
    /// the screen, and the view could scroll.
    fn repeat_scroll_arrow(&mut self, context: &mut Context<'_, Self>) -> bool {
        let Some(PointerDrag::Arrow(held)) = self.drag else { return false };
        if self.visibility() != DocumentVisibility::Shown {
            self.drag = None;
            return false;
        }
        if !held.is_over {
            return true;
        }
        let has_scrolled = self.scroll_by_arrow(held.arrow, context);
        context.notify();
        has_scrolled
    }

    /// Returns how many columns an arrow scrolls to the side, which is a fixed distance at 100% (SCROLLBAR-010).
    fn columns_of_side_step(&self, app: &App) -> f32 {
        let step = ActiveTheme::of(app).metrics.scroll_arrow_side_step.get();
        self.geometry.map_or(1.0, |geometry| step * geometry.scale / geometry.character_width)
    }

    /// Scrolls one row, or a little to the side, to where `arrow` points, to the right no further than the thumb goes (EDITOR-137). Returns whether the view
    /// moved.
    fn scroll_by_arrow(&mut self, arrow: ScrollArrow, app: &App) -> bool {
        let before = (self.scroll_top, self.scroll_left);
        let side_step = self.columns_of_side_step(app);
        let (top, left) = match arrow {
            ScrollArrow::Up => (before.0 - 1.0, before.1),
            ScrollArrow::Down => (before.0 + 1.0, before.1),
            ScrollArrow::Left => (before.0, before.1 - side_step),
            ScrollArrow::Right => {
                let furthest = self.model().map_or(0.0, |model| {
                    let (columns, shown) = self.scrolled_columns(model);
                    columns - shown
                });
                (before.0, (before.1 + side_step).min(furthest).max(before.1))
            }
        };
        self.scroll_to(top, left);
        before != (self.scroll_top, self.scroll_left)
    }
}

/// Returns the debug selector of `arrow`.
pub(crate) const fn arrow_selector(arrow: ScrollArrow) -> &'static str {
    match arrow {
        ScrollArrow::Up => "editor-scroll-arrow-up",
        ScrollArrow::Down => "editor-scroll-arrow-down",
        ScrollArrow::Left => "editor-scroll-arrow-left",
        ScrollArrow::Right => "editor-scroll-arrow-right",
    }
}

#[cfg(test)]
#[path = "../tests/unit/scroll_arrows.rs"]
mod tests;
