//! Where a window really is, and putting it exactly where it belongs (DOCK-051, MAINWIN-051).

use gpui::{App, AsyncApp, Bounds, Context, Pixels, Render, Window, WindowBounds, WindowHandle, point, px, size};
use rustide_platform::NativeWindow;

use crate::{FloatingBounds, Monitor, MonitorId, place_on_monitor, screen_places::rectangle_on_screen};

/// How far a window may be from its place because pixels are whole.
const ROUNDING: Pixels = px(1.0);

/// Returns where `window` is while it has a place of its own, which is neither the whole monitor nor, as a minimized one has, somewhere out of sight.
pub(crate) fn own_place(window: &Window) -> Option<Bounds<Pixels>> {
    // gpui hears that a window is minimized only after it was moved away.
    let is_minimized = !window.is_visible() || NativeWindow::of(window).is_some_and(NativeWindow::is_minimized);
    match window.window_bounds() {
        WindowBounds::Windowed(_) if !is_minimized => Some(window.bounds()),
        WindowBounds::Windowed(_) | WindowBounds::Maximized(_) | WindowBounds::Fullscreen(_) => None,
    }
}

/// Returns what gpui calls `place`.
pub(crate) fn to_bounds(place: FloatingBounds) -> Bounds<Pixels> {
    Bounds::new(point(px(place.x), px(place.y)), size(px(place.width), px(place.height)))
}

/// Returns what the layout calls `bounds`.
pub(crate) fn to_place(bounds: Bounds<Pixels>) -> FloatingBounds {
    FloatingBounds { x: f32::from(bounds.origin.x), y: f32::from(bounds.origin.y), width: f32::from(bounds.size.width), height: f32::from(bounds.size.height) }
}

/// Returns the place of a floating window that was let go at `dropped`, which counts as `main` does, the window that the drag began in: on the monitor there,
/// in the logical pixels of that one (DOCK-043). Where no monitor is known, it is `dropped`.
pub(crate) fn place_of_drop(dropped: FloatingBounds, main: &Window, app: &App) -> (Option<MonitorId>, FloatingBounds) {
    let monitors = Monitor::all(app);
    let scale_factor = Monitor::of(main, &monitors, app).map_or(1.0, |monitor| monitor.scale_factor);
    place_on_monitor(dropped, scale_factor, &monitors).map_or((None, dropped), |(monitor, bounds)| (Some(monitor), bounds))
}

/// Puts `window`, which has just opened, at `place` of a monitor with `scale_factor`, if it is elsewhere and the system has a way. For a maximized window, this
/// is the place that it has once it no longer is. On Windows, gpui opens a window somewhere else when its middle is on no monitor, also when its title bar can
/// be reached, and with another size when its monitor is scaled differently than the first one. `note` is told before the window is moved and afterwards,
/// because the system reports the move like one of the user.
///
/// The window is told of the move at once, so nothing may be borrowed here.
pub(crate) fn put_at<View: Render>(
    window: WindowHandle<View>,
    place: FloatingBounds,
    scale_factor: f32,
    app: &mut AsyncApp,
    note: impl Fn(&mut View, Placing, &Window, &mut Context<'_, View>),
) {
    let wanted = to_bounds(place);
    let native = window.update(app, |content, opened, context| {
        let is_maximized = opened.is_maximized();
        let native = NativeWindow::of(opened).filter(|_| is_maximized || own_place(opened).is_some_and(|bounds| !is_near(bounds, wanted)));
        if native.is_some() {
            note(content, Placing::Begins, opened, context);
        }
        native.map(|found| (found, is_maximized))
    });
    let Some((native, is_maximized)) = native.ok().flatten() else { return };
    let on_screen = rectangle_on_screen(wanted, (0, 0), scale_factor);
    let (x, y, width, height) = (on_screen.left().into(), on_screen.top().into(), on_screen.size.width.into(), on_screen.size.height.into());
    let placed = if is_maximized { native.place_restored_content(x, y, width, height) } else { native.place_content(x, y, width, height) };
    if let Err(error) = placed {
        tracing::debug!(%error, "a window could not be put at its place");
    }
    if window.update(app, |content, moved, context| note(content, Placing::Ended, moved, context)).is_err() {
        tracing::debug!("a window closed while it was put at its place");
    }
}

/// A step of [`put_at`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Placing {
    /// The window is moved next.
    Begins,
    /// The window is at its place.
    Ended,
}

/// Returns whether `bounds` and `wanted` are the same apart from rounding.
fn is_near(bounds: Bounds<Pixels>, wanted: Bounds<Pixels>) -> bool {
    let edges = |of: Bounds<Pixels>| [of.left(), of.top(), of.size.width, of.size.height];
    edges(bounds).into_iter().zip(edges(wanted)).all(|(is, should)| (is - should).abs() <= ROUNDING)
}

#[cfg(test)]
#[path = "../tests/unit/window_placing.rs"]
mod tests;
