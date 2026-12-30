//! The [`ScrollArea`] type.

use std::fmt;

use gpui::{
    App, Div, ElementId, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, RenderOnce, ScrollHandle, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use crate::{ActiveTheme, ListScrollBar, Scrolled as _};

/// A place whose contents scroll up and down when they are higher than it, with the scroll bar then (SCROLLBAR-006).
///
/// It keeps its scroll bar, and how far it is scrolled, by itself for as long as it is drawn, so that whoever draws it needs no fields for them.
#[derive(IntoElement)]
pub struct ScrollArea {
    /// The name of the place. Its scroll bar is called the same with an ending.
    name: SharedString,
    /// The element around both.
    frame: Div,
    /// What scrolls.
    contents: Div,
    /// How far it is scrolled, when somebody else wants to know or change that.
    scroll: Option<ScrollHandle>,
    /// The height of the rows of the contents, when they all have one.
    row_height: Option<Pixels>,
}

impl ScrollArea {
    /// Creates the place `name`, whose size and whose inset are those of `frame`, with `contents` in it. The mouse does on the scroll bar nothing of what
    /// `frame` does with it.
    pub fn new(name: impl Into<SharedString>, frame: Div, contents: Div) -> Self {
        Self { name: name.into(), frame, contents, scroll: None, row_height: None }
    }

    /// Returns the place, scrolled by `scroll`.
    #[must_use]
    pub fn track_scroll(mut self, scroll: &ScrollHandle) -> Self {
        self.scroll = Some(scroll.clone());
        self
    }

    /// Returns the place, whose rows are all `row_height` high.
    #[must_use]
    pub const fn with_rows_of(mut self, row_height: Pixels) -> Self {
        self.row_height = Some(row_height);
        self
    }
}

impl fmt::Debug for ScrollArea {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ScrollArea").field("name", &self.name).field("row_height", &self.row_height).finish_non_exhaustive()
    }
}

impl RenderOnce for ScrollArea {
    fn render(self, window: &mut Window, app: &mut App) -> impl IntoElement {
        let Self { name, frame, contents, scroll, row_height } = self;
        let kept = window.use_keyed_state(ElementId::Name(format!("{name}-scrolling").into()), app, |_, _| KeptArea::default());
        let (scroll, is_needed, in_step, bar) = kept.update(app, |area, context| {
            let scroll = scroll.unwrap_or_else(|| area.scroll.clone());
            let is_needed = area.bar.is_needed(&scroll);
            let in_step = area.bar.keep_in_step(&scroll, is_needed, context).into_any_element();
            let theme = ActiveTheme::of(context);
            let rows = scroll.with_rows_of(row_height.unwrap_or_else(|| px(theme.metrics.scroll_arrow_row_step.get())));
            let bar = is_needed.then(|| area.bar.render(&rows, format!("{name}-scroll-bar"), |held: &mut KeptArea| &mut held.bar, &theme, context));
            (scroll, is_needed, in_step, bar)
        });
        let right_inset = px(if is_needed { ListScrollBar::WIDTH } else { 0.0 });
        // It is as high as its contents where the frame has no height of its own, and no higher than the frame may get.
        let scrolled = div().id(name).w_full().flex_grow_1().min_h_0().overflow_y_scroll().track_scroll(&scroll).pr(right_inset).child(contents);
        frame.relative().flex().flex_col().child(scrolled).child(in_step).children(bar)
    }
}

/// What a [`ScrollArea`] keeps from one frame to the next.
#[derive(Default)]
struct KeptArea {
    /// How far it is scrolled, when nobody else keeps that.
    scroll: ScrollHandle,
    /// The scroll bar.
    bar: ListScrollBar,
}
