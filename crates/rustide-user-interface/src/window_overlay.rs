//! The window overlay extension point: views that features draw over the main window, such as lists that open above the status bar.

use gpui::{AnyView, App, Entity, Global, Render};

use crate::RegistrationError;

/// The views that features draw over the main window, in the order they were registered.
#[derive(Default)]
struct WindowOverlays {
    /// Each overlay's identifier and its view.
    overlays: Vec<(&'static str, AnyView)>,
}

impl Global for WindowOverlays {}

/// Registers `view` as the overlay with the identifier `id`, which every main window that opens from now on draws over its content.
///
/// This is the window overlay extension point. Its contract:
///
/// - **What a feature gives:** an identifier unique among the overlays of the main window, and the view, as an entity.
/// - **What it gets in return:** the main window draws the view as one of its own children, after its docked tool windows and the lists of its toolbar, and
///   below dialogs and the modal blocker. While the view has nothing to show it returns an element that takes no room, such as an empty `div`. The main window
///   is drawn again whenever the view calls `notify` on its context. A popup draws itself over the whole window with [`crate::popup_backdrop`] and
///   `deferred(anchored()...)` in the window's coordinates, and takes the keyboard focus with [`crate::PopupFocus`] while it is open, giving the focus back to
///   what held it before when it closes.
/// - **What it may rely on:** every feature has registered what it brings before the first main window opens; a Rustide without windows has none. Overlays are
///   drawn in the order they were registered, and two overlays that are open at the same time see to it that one does not cover the controls of the other.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateOverlay`] when an overlay with the identifier `id` is registered already; nothing changes then.
pub fn register_window_overlay<V: Render + 'static>(app: &mut App, id: &'static str, view: Entity<V>) -> Result<(), RegistrationError> {
    let overlays = &mut app.default_global::<WindowOverlays>().overlays;
    if overlays.iter().any(|(registered, _)| *registered == id) {
        return Err(RegistrationError::DuplicateOverlay { id });
    }
    overlays.push((id, AnyView::from(view)));
    Ok(())
}

/// Returns the views of the overlays that features registered, in the order they were registered.
pub(crate) fn window_overlays(app: &App) -> Vec<AnyView> {
    app.try_global::<WindowOverlays>().map_or_else(Vec::new, |overlays| overlays.overlays.iter().map(|(_, view)| view.clone()).collect())
}
