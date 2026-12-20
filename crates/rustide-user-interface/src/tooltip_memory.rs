//! The [`TooltipMemory`] type.

use std::rc::Rc;

use gpui::{
    AnyView, App, Div, Entity, InteractiveElement as _, IntoElement, MouseExitEvent, MouseMoveEvent, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Window, canvas, div, px,
};

use crate::{ToolbarButtonBounds, TooltipShape, TooltipView};

/// What a toolbar button, or another control with a 1 px border, remembers from one frame to the next so that its tooltip opens below it and stays away once
/// the user has done something with it, until the pointer has left the control and rests on it again (MAINWIN-042).
///
/// The control holds one in an entity, draws [`render_recorder`](Self::render_recorder) as its last child, calls [`press`](Self::press) when the mouse is
/// pressed on it, and takes its tooltip from [`tooltip`](Self::tooltip). It is drawn again whenever the entity notifies.
#[derive(Debug)]
pub struct TooltipMemory {
    /// Where the control was drawn.
    bounds: ToolbarButtonBounds,
    /// Whether the pointer is on the control.
    is_pointer_inside: bool,
    /// Whether the tooltip stays away for as long as the pointer does not leave the control.
    is_kept_away: bool,
}

impl TooltipMemory {
    /// Creates the memory of a control that has not been used, which records in `bounds` where it is drawn.
    pub const fn new(bounds: ToolbarButtonBounds) -> Self {
        Self { bounds, is_pointer_inside: false, is_kept_away: false }
    }

    /// Returns a builder of the tooltip `text` below the control, for gpui's `tooltip` method, or `None` while the tooltip is kept away.
    pub fn tooltip(&self, text: impl Into<SharedString>) -> Option<impl Fn(&mut Window, &mut App) -> AnyView + 'static> {
        let text = text.into();
        self.tooltip_from(move |_| text.clone(), false)
    }

    /// Returns what [`tooltip`](Self::tooltip) does for the text that `text` returns when the tooltip shows. It is laid out as `shape`
    /// says.
    pub(crate) fn tooltip_from(
        &self,
        text: impl Fn(&App) -> SharedString + 'static,
        shape: impl Into<TooltipShape>,
    ) -> Option<impl Fn(&mut Window, &mut App) -> AnyView + 'static> {
        (!self.is_kept_away).then(|| TooltipView::builder_below(text, Rc::clone(&self.bounds), shape))
    }

    /// Returns `element`, a control without a border that is known by `key` in its view, with the tooltip that `text` words when it shows. A press on the
    /// element keeps the tooltip away. The tooltip is laid out as `shape` says, for which `true` is one of the usual size whose long lines go on in the next
    /// one. The element has to be a `relative` one.
    pub fn attach(
        element: Stateful<Div>,
        key: &str,
        text: impl Fn(&App) -> SharedString + 'static,
        shape: impl Into<TooltipShape>,
        window: &mut Window,
        app: &mut App,
    ) -> Stateful<Div> {
        let memory = window.use_keyed_state(format!("{key}-tooltip-memory"), app, |_, _| Self::new(ToolbarButtonBounds::default()));
        let pressed = memory.clone();
        // The recorder reaches 1 px out of what holds it, for a border that this control does not have.
        let recorder = div().absolute().inset(px(1.0)).child(Self::render_recorder(&memory, app));
        let remembering = element.capture_any_mouse_down(move |_, _, press_app| Self::press(&pressed, press_app)).child(recorder);
        match memory.read(app).tooltip_from(text, shape) {
            Some(tooltip) => remembering.tooltip(tooltip),
            None => remembering,
        }
    }

    /// Takes the tooltip of the control of `memory` away after a press on it.
    pub fn press(memory: &Entity<Self>, app: &mut App) {
        Self::move_pointer(memory, true, app);
        Self::keep_away(memory, app);
    }

    /// Takes the tooltip of the control of `memory` away, as a press does, after something else the user did with the control, such as typing in it. Nothing
    /// changes while the pointer is elsewhere.
    pub fn keep_away(memory: &Entity<Self>, app: &mut App) {
        let state = memory.read(app);
        if state.is_pointer_inside && !state.is_kept_away {
            memory.update(app, |this, context| {
                this.is_kept_away = true;
                context.notify();
            });
        }
    }

    /// Returns an invisible child of the control that records the control's bounds and follows the pointer.
    pub fn render_recorder(memory: &Entity<Self>, app: &App) -> impl IntoElement + use<> {
        let recorded = Rc::clone(&memory.read(app).bounds);
        let moved = memory.clone();
        let follow_pointer = move |_, (), window: &mut Window, _: &mut App| {
            let exited = moved.clone();
            window.on_mouse_event(move |event: &MouseMoveEvent, _, _, move_app| {
                let is_inside = moved.read(move_app).bounds.get().is_some_and(|drawn| drawn.contains(&event.position));
                Self::move_pointer(&moved, is_inside, move_app);
            });
            window.on_mouse_event(move |_: &MouseExitEvent, _, _, exit_app| Self::move_pointer(&exited, false, exit_app));
        };
        // A child is placed inside the control's border, which belongs to the control (MAINWIN-041).
        let outside = px(-1.0);
        canvas(move |drawn, _, _| recorded.set(Some(drawn)), follow_pointer).absolute().top(outside).left(outside).right(outside).bottom(outside)
    }

    /// Records whether the pointer is on the control of `memory`. Once it has left, the tooltip may show again.
    fn move_pointer(memory: &Entity<Self>, is_inside: bool, app: &mut App) {
        if memory.read(app).is_pointer_inside == is_inside {
            return;
        }
        memory.update(app, |this, context| {
            this.is_pointer_inside = is_inside;
            if !is_inside && this.is_kept_away {
                this.is_kept_away = false;
                context.notify();
            }
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/tooltip_memory.rs"]
mod tests;
