//! The [`KeyboardLoss`] type.

use std::rc::Rc;

use gpui::{Context, FocusHandle, Subscription, Window, WindowId};

/// Tells a view when a part of it, such as a box in which something is typed, loses the keyboard, in whatever window the view is drawn.
///
/// A listener for the focus hears of one window only, but a document leaves its window when it floats and when it is docked again (DOCWELL-067). So the view
/// calls [`KeyboardLoss::follow`] each time it is drawn, and never listens for the loss of the focus by itself.
#[derive(Debug, Default)]
pub struct KeyboardLoss {
    /// The window that is listened to, with the listener.
    followed: Option<(WindowId, Subscription)>,
}

impl KeyboardLoss {
    /// Calls `on_loss` whenever `focus` loses the keyboard in `window` from now on. A view that comes from another window has left the keyboard there, so then
    /// `on_loss` is called too, after the view is drawn; the other window may be gone before it could tell. It can come twice for one move.
    pub fn follow<View: 'static>(
        &mut self,
        focus: &FocusHandle,
        window: &mut Window,
        context: &mut Context<'_, View>,
        on_loss: impl Fn(&mut View, &mut Context<'_, View>) + 'static,
    ) {
        let id = window.window_handle().window_id();
        if self.followed.as_ref().is_some_and(|(followed, _)| *followed == id) {
            return;
        }
        let on_loss = Rc::new(on_loss);
        let on_move = Rc::clone(&on_loss);
        let listener = context.on_blur(focus, window, move |view, _, blur_context| on_loss(view, blur_context));
        if self.followed.replace((id, listener)).is_some() {
            let view = context.weak_entity();
            context.defer(move |app| {
                if view.update(app, |moved, moved_context| on_move(moved, moved_context)).is_err() {
                    tracing::debug!("a view went as it came into another window");
                }
            });
        }
    }
}
