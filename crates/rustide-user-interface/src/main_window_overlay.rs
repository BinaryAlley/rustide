//! The [`MainWindowOverlay`] extension point: views that a feature draws over the main window while it shows them.

use std::{
    fmt::{self, Formatter},
    rc::Rc,
};

use gpui::{AnyElement, App, Global, Window};

use crate::{GroupPlace, RegistrationError};

/// Draws what an overlay puts over the main window, or returns `None` while it shows nothing.
pub type OverlayDraw = Rc<dyn Fn(&mut Window, &App) -> Option<AnyElement>>;

/// Draws what a feature puts over the main window, above its panels and the status bar, or returns `None` while nothing is shown.
///
/// # What a feature gives
///
/// - An identifier, unique among all overlays, and a [`GroupPlace`] that decides where it stands among the others: lower places are drawn first, and at equal
///   places the overlays are ordered by identifier.
/// - The function that draws the overlay. The main window calls it on every drawing and adds what it returns after the status bar, before dialogs that block
///   other windows. It gets the window and the application, and it takes its state from what is in memory. It does not change state while it draws; a command
///   does that.
///
/// # What a feature may rely on
///
/// - The main window draws the overlays again when [`refresh_main_window_overlays`] is called and when any global changes that the feature sets. The main
///   window observes the overlay list as a global, so an overlay takes its state from an entity or global that it reads each time it draws.
/// - An overlay that takes clicks or keys draws its own backdrop and focus, as [`crate::popup_backdrop`] and the popup panels of this crate do. It uses
///   `deferred` with a priority above 1 so that it lies over the panels and status bar and under dialogs.
/// - Without a main window, registering an overlay still succeeds, so that headless runs register the same things.
#[derive(Clone)]
pub struct MainWindowOverlay {
    /// The overlay's identifier, unique among all overlays.
    pub id: &'static str,
    /// Where it stands among the overlays.
    pub place: GroupPlace,
    /// Draws the overlay, or returns `None` while it shows nothing.
    pub draw: OverlayDraw,
}

impl fmt::Debug for MainWindowOverlay {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("MainWindowOverlay").field("id", &self.id).field("place", &self.place).finish_non_exhaustive()
    }
}

/// The overlays that features registered, in the order in which the main window draws them.
#[derive(Debug, Default, Clone)]
pub(crate) struct MainWindowOverlays {
    /// The overlays, ordered.
    overlays: Vec<MainWindowOverlay>,
    /// Grows with each change, so that observing this global tells a drawing that something changed.
    revision: u64,
}

impl Global for MainWindowOverlays {}

/// Registers `overlay` with the main window, which draws it while it returns something.
///
/// # Errors
///
/// Returns [`RegistrationError::DuplicateOverlay`] when an overlay with the same identifier is registered already.
pub fn register_main_window_overlay(app: &mut App, overlay: MainWindowOverlay) -> Result<(), RegistrationError> {
    let registry = app.default_global::<MainWindowOverlays>();
    if registry.overlays.iter().any(|registered| registered.id == overlay.id) {
        return Err(RegistrationError::DuplicateOverlay { id: overlay.id });
    }
    registry.overlays.push(overlay);
    registry.overlays.sort_by(|one, other| one.place.cmp(&other.place).then_with(|| one.id.cmp(other.id)));
    let updated = registry.clone();
    app.set_global(updated);
    Ok(())
}

/// Tells the main window that an overlay shows something else now, so that it draws them again.
pub fn refresh_main_window_overlays(app: &mut App) {
    let Some(registry) = app.try_global::<MainWindowOverlays>() else { return };
    let mut updated = registry.clone();
    updated.revision = updated.revision.wrapping_add(1);
    app.set_global(updated);
}

/// Returns the elements of the overlays of `window`, in the order in which the main window draws them.
pub(crate) fn main_window_overlays(window: &mut Window, app: &App) -> Vec<AnyElement> {
    let overlays: Vec<OverlayDraw> =
        app.try_global::<MainWindowOverlays>().map_or_else(Vec::new, |registry| registry.overlays.iter().map(|overlay| Rc::clone(&overlay.draw)).collect());
    overlays.into_iter().filter_map(|draw| draw(window, app)).collect()
}

#[cfg(test)]
#[path = "../tests/unit/main_window_overlay.rs"]
mod tests;
