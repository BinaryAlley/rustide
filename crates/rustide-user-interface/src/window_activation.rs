//! The [`WindowActivation`] type.

use gpui::{App, Context, Global, Subscription, Window};

use crate::{ModalDialog, PathDialog};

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

    /// Brings Rustide to the front while the user works in another program, because something happened there that they wait for, such as a pause of the
    /// debugged program. The window that comes is that of the dialog which everything else waits for, or else the main window, and the keyboard focus in it
    /// stays where it was.
    ///
    /// Nothing changes while a window of Rustide is active or one of the operating system's dialogs for a path is open, because the user works there, and
    /// without a main window. The operating system has the last word: some let a program that is not in front only ask for attention in the taskbar.
    pub fn bring_to_front(app: &mut App) {
        if Self::is_any_active(app) || PathDialog::is_any_open(app) {
            return;
        }
        if ModalDialog::is_any_open(app) {
            ModalDialog::bring_last_to_front(app);
        } else {
            let Some(main) = ModalDialog::main_window(app) else { return };
            if main.update(app, |_, window, _| window.activate_window()).is_err() {
                tracing::debug!("the main window has closed, so it cannot come to the front");
                return;
            }
        }
        // On macOS a window comes only before the other windows of its own program, unless the program itself comes to the front.
        app.activate(true);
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
