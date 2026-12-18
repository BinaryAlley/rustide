//! The [`ToolbarList`] type.

use std::rc::Rc;

use gpui::{AppContext as _, Context, Entity, Pixels, Point, Subscription, Window, point, px};
use rustide_commands::{CommandArguments, CommandId};

use crate::{CommandDispatcher, MenuPopup, MenuPopupEvent, ToolbarButtonBounds, popup_layer::Popup};

/// The list the drop-down part of a toolbar button opens, hanging from the button while it is open (MAINWIN-041): a menu, or
/// another kind of popup. Commands open and close it: whether it is open is state kept outside the window, and its owner
/// calls [`ToolbarList::sync`] when that changes.
#[derive(Debug)]
pub(crate) struct ToolbarList<P: Popup = MenuPopup> {
    /// The open list and the subscription to its events.
    popup: Option<(Entity<P>, Subscription)>,
    /// Where the button was drawn in the last frame.
    button: ToolbarButtonBounds,
}

impl<P: Popup> Default for ToolbarList<P> {
    fn default() -> Self {
        Self { popup: None, button: ToolbarButtonBounds::default() }
    }
}

impl<P: Popup> ToolbarList<P> {
    /// Returns where the button records the bounds it is drawn at.
    pub(crate) fn button(&self) -> ToolbarButtonBounds {
        Rc::clone(&self.button)
    }

    /// Returns the open list, for its owner to draw.
    pub(crate) fn popup(&self) -> Option<Entity<P>> {
        self.popup.as_ref().map(|(popup, _)| popup.clone())
    }

    /// Opens the list that `create` makes, given its top left corner, when `is_open` says so and it is not open yet, and
    /// closes it when `is_open` does not. The list's left border is 1 px right of the button's, and its top border runs along
    /// the button's bottom edge. Dismissing the list runs `close_command`; a list closed without a choice gives the focus back
    /// to what held it.
    pub(crate) fn sync<V: 'static>(
        &mut self,
        is_open: bool,
        close_command: CommandId,
        window: &mut Window,
        context: &mut Context<'_, V>,
        create: impl FnOnce(Point<Pixels>, &mut Window, &mut Context<'_, P>) -> P,
    ) {
        if is_open && self.popup.is_none() {
            let origin = self.button.get().map_or_else(|| point(px(0.0), px(0.0)), |bounds| point(bounds.left() + px(1.0), bounds.bottom() - px(1.0)));
            let popup = context.new(|popup_context| create(origin, window, popup_context));
            let subscription = context.subscribe(&popup, move |_, _, event: &MenuPopupEvent, context| match event {
                MenuPopupEvent::Dismissed => {
                    let outcome = CommandDispatcher::run(close_command, &CommandArguments::default(), context);
                    tracing::debug!(%close_command, ?outcome, "toolbar list dismissed");
                }
            });
            self.popup = Some((popup, subscription));
        } else if !is_open && let Some((popup, _)) = self.popup.take() {
            let focus = popup.read(context).focus().clone();
            if focus.handle().is_focused(window) {
                focus.give_back(window, context);
            }
        }
    }
}
