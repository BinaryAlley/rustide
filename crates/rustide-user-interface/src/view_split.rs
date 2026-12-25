//! The [`ViewSplit`], [`ViewSplitStyle`], [`ViewSplitLayout`] and [`ViewSplitBorder`] types.

use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, App, Bounds, Context, InteractiveElement as _, IntoElement as _, MouseButton, MouseDownEvent, ParentElement as _, Pixels, Point, Styled as _,
    Window, canvas, div, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{LogicalPixels, Theme, ThemeColor, ThemeMetrics};

use crate::{ActiveTheme, CommandDispatcher, SplitAxis, pointer_capture, to_color, to_pixels};

/// What a [`ViewSplit`] looks like, and which command moves its border.
#[derive(Debug, Clone, Copy)]
pub struct ViewSplitStyle {
    /// The name of the border for tests.
    pub selector: &'static str,
    /// The command that each step of a drag runs, with the first part's new share as the argument `share`, which [`share_argument`](crate::share_argument)
    /// reads. Its handler gives the share to [`ViewSplit::set_share`].
    pub command: CommandId,
    /// How the two parts stand.
    pub layout: ViewSplitLayout,
    /// Returns what the border between them looks like in a theme.
    pub border: fn(&Theme) -> ViewSplitBorder,
}

/// How the two parts of a [`ViewSplit`] stand.
#[derive(Debug, Clone, Copy)]
pub enum ViewSplitLayout {
    /// Always this way.
    Fixed(SplitAxis),
    /// Side by side from this width on, and one below the other in less.
    SideBySideFrom(fn(&ThemeMetrics) -> LogicalPixels),
}

/// The border between the two parts of a [`ViewSplit`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewSplitBorder {
    /// How wide it is, or how high when the parts stand one below the other.
    pub thickness: LogicalPixels,
    /// Its color.
    pub color: ThemeColor,
    /// The color of a line of one pixel along its upper edge, if it has one.
    pub upper_line: Option<ThemeColor>,
}

/// How a view divides its room between two parts with a border between them that can be dragged. Each step of a drag runs a command, so that the border moves
/// headless too (AGENTS.md rule 22). The view keeps this, draws both parts with [`Self::render`], and its command calls [`Self::set_share`].
#[derive(Debug)]
pub struct ViewSplit {
    /// What it looks like and what moves it.
    style: ViewSplitStyle,
    /// The first part's share of the room that both have together.
    share: f32,
    /// Where both were drawn last, with the border between them.
    area: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// While the border is dragged, how far behind its left or upper edge the pointer holds it.
    grab: Option<Pixels>,
}

impl ViewSplit {
    /// Creates the split of a view that was not drawn yet, whose first part has `share` of the room.
    pub fn new(style: ViewSplitStyle, share: f32) -> Self {
        Self { style, share, area: Rc::default(), grab: None }
    }

    /// Returns the first part's share of the room that both have together.
    pub const fn share(&self) -> f32 {
        self.share
    }

    /// Gives the first part `share` of the room that both have together.
    pub const fn set_share(&mut self, share: f32) {
        self.share = share;
    }

    /// Returns how the parts stand in the room that they were drawn in last. Before they were drawn, those that stand by the width are side by side.
    pub fn axis(&self, metrics: &ThemeMetrics) -> SplitAxis {
        self.style.layout.axis_in(self.area.get(), metrics)
    }

    /// Returns the two `parts` with the border between them, which fill the room that is left in a column. `split_of` returns this split of the view that they
    /// are drawn in, which is drawn again when it turns out that they have to stand the other way.
    pub fn render<V: 'static>(
        &self,
        parts: (AnyElement, AnyElement),
        split_of: fn(&mut V) -> &mut Self,
        theme: &Theme,
        context: &Context<'_, V>,
    ) -> AnyElement {
        let axis = self.axis(&theme.metrics);
        let part = |share: f32, element: AnyElement| div().flex_grow(share).flex_basis(px(0.0)).min_w_0().min_h_0().overflow_hidden().child(element);
        let room = div().relative().flex().flex_1().min_h_0();
        let room = if axis == SplitAxis::Row { room.flex_row() } else { room.flex_col() };
        room.child(self.recorder(axis, context))
            .child(part(self.share, parts.0))
            .child(self.render_border(axis, split_of, theme, context))
            .child(part(1.0 - self.share, parts.1))
            .children(self.grab.is_some().then(|| self.render_drag(split_of, context)))
            .into_any_element()
    }

    /// Returns the border between parts that stand along `axis`.
    fn render_border<V: 'static>(&self, axis: SplitAxis, split_of: fn(&mut V) -> &mut Self, theme: &Theme, context: &Context<'_, V>) -> AnyElement {
        let (look, selector) = ((self.style.border)(theme), self.style.selector);
        let thickness = to_pixels(look.thickness);
        let border = div().debug_selector(|| selector.to_owned()).flex_none().bg(to_color(look.color));
        let border = match axis {
            SplitAxis::Row => border.w(thickness).h_full().cursor_col_resize(),
            SplitAxis::Column => border.h(thickness).w_full().cursor_row_resize(),
        };
        let border = match look.upper_line {
            Some(color) => border.border_t_1().border_color(to_color(color)),
            None => border,
        };
        border
            // The focus stays where it is.
            .on_any_mouse_down(|_, press_window, _| press_window.prevent_default())
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |view, event: &MouseDownEvent, _, press_context| {
                    let pressed_theme = ActiveTheme::of(press_context);
                    split_of(view).press(event.position, &pressed_theme);
                    press_context.notify();
                }),
            )
            .into_any_element()
    }

    /// Returns the element that follows the pointer anywhere in the window while the border is dragged, and ends the drag when the button is released or Esc
    /// is pressed (DOCK-059).
    fn render_drag<V: 'static>(&self, split_of: fn(&mut V) -> &mut Self, context: &Context<'_, V>) -> AnyElement {
        let (view, command) = (context.entity(), self.style.command);
        pointer_capture(
            move |event, _, app| {
                let theme = ActiveTheme::of(app);
                let share = view.update(app, |moved, _| split_of(moved).share_at(event.position, &theme));
                if let Some(share) = share {
                    let outcome = CommandDispatcher::run(command, &CommandArguments::default().with("share", share.to_string()), app);
                    tracing::trace!(%command, ?outcome, "the border between two parts of a view moved");
                }
            },
            context.listener(move |released, _, _, release_context| {
                split_of(released).grab = None;
                release_context.notify();
            }),
        )
    }

    /// Returns how far behind the start of the room `position` is, and how much of the room both parts have together.
    fn place_of(&self, position: Point<Pixels>, theme: &Theme) -> Option<(Pixels, Pixels)> {
        let area = self.area.get()?;
        let (place, length) = match self.axis(&theme.metrics) {
            SplitAxis::Row => (position.x - area.left(), area.size.width),
            SplitAxis::Column => (position.y - area.top(), area.size.height),
        };
        Some((place, length - to_pixels((self.style.border)(theme).thickness))).filter(|(_, room)| *room > px(0.0))
    }

    /// Begins a drag of the border, which was pressed at `position`.
    fn press(&mut self, position: Point<Pixels>, theme: &Theme) {
        self.grab = self.place_of(position, theme).map(|(place, room)| place - room * self.share);
    }

    /// Returns the first part's share with the pointer at `position` while the border is dragged, or `None` when the border is there already.
    fn share_at(&self, position: Point<Pixels>, theme: &Theme) -> Option<f32> {
        let (place, room) = self.place_of(position, theme)?;
        let share = (place - self.grab?) / room;
        (share.to_bits() != self.share.to_bits()).then_some(share)
    }

    /// Returns the element that takes note of the room there is, and draws the view of `context` again when that asks for another arrangement than `drawn`.
    fn recorder<V: 'static>(&self, drawn: SplitAxis, context: &Context<'_, V>) -> AnyElement {
        let (area, layout, view) = (Rc::clone(&self.area), self.style.layout, context.weak_entity());
        let record = move |bounds: Bounds<Pixels>, _: &mut Window, app: &mut App| {
            area.set(Some(bounds));
            if layout.axis_in(Some(bounds), &ActiveTheme::of(app).metrics) != drawn {
                app.defer(move |later_app| {
                    if view.update(later_app, |_, view_context| view_context.notify()).is_err() {
                        tracing::debug!("the view whose parts stand another way now is gone");
                    }
                });
            }
        };
        canvas(record, |_, (), _, _| {}).absolute().size_full().into_any_element()
    }
}

impl ViewSplitLayout {
    /// Returns how the parts stand in `area`, which is `None` before they were drawn.
    fn axis_in(self, area: Option<Bounds<Pixels>>, metrics: &ThemeMetrics) -> SplitAxis {
        match self {
            Self::Fixed(axis) => axis,
            Self::SideBySideFrom(width) => {
                let is_narrow = area.is_some_and(|room| room.size.width < to_pixels(width(metrics)));
                if is_narrow { SplitAxis::Column } else { SplitAxis::Row }
            }
        }
    }
}
