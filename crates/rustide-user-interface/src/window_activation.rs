//! The [`WindowActivation`] type.

use gpui::{App, Context, Global, Subscription, Window};

use crate::ModalDialog;

/// Tells features when a window of Rustide becomes the active one, whichever it is: the main window, that of a floating tool window group or that of a dialog.
#[derive(Debug, Clone, Copy)]
pub struct WindowActivation;

impl Global for WindowActivation {}

impl WindowActivation {
    /// Calls `on_activated` each time a window of Rustide becomes active, until what this returns is dropped.
    pub fn observe<T: 'static>(context: &mut Context<'_, T>, on_activated: impl FnMut(&mut T, &mut Context<'_, T>) + 'static) -> Subscription {
        context.observe_global::<Self>(on_activated)
    }

    /// Returns whether a window of Rustide is active, so that the user sees what happens there.
    pub fn is_any_active(app: &App) -> bool {
        app.active_window().is_some()
    }

    /// Brings `window`, in which the focus has just gone on, to the front when the user works in another window of Rustide, since the keys go to the window in
    /// front. While they work in another program, or a dialog waits for them, nothing changes.
    pub(crate) fn follow_focus(window: &Window, app: &App) {
        if Self::is_any_active(app) && !window.is_window_active() && !ModalDialog::blocks(window, app) {
            window.activate_window();
        }
    }

    /// Reports from now on when `window` becomes active. Every window of Rustide does this when its content is created.
    pub(crate) fn report<T: 'static>(window: &mut Window, context: &Context<'_, T>) {
        let reporting = context.observe_window_activation(window, |_, changed_window, window_context| {
            if changed_window.is_window_active() {
                window_context.set_global(Self);
            }
        });
        reporting.detach();
    }
}
