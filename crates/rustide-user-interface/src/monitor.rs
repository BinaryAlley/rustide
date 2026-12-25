//! The [`Monitor`] type, and which monitor a place is on.

use gpui::{App, Bounds, DisplayId, Pixels, Window};
use rustide_platform::monitor_scale_factor;

use crate::{FloatingBounds, MonitorId};

/// What gpui calls the kind of desktop that keeps the places of windows to itself.
pub(crate) const WAYLAND: &str = "Wayland";

/// How much of the width of a title bar must be seen so that the user can take hold of it, in logical pixels (DOCK-051).
const REACHABLE_WIDTH: f32 = 64.0;

/// A monitor of the desktop, and what of it windows can use.
///
/// Every monitor counts in logical pixels of its own size, so two monitors with different scaling can give the same numbers to different places. A place is
/// only known together with its monitor.
#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    /// The name of the monitor, which is kept over a restart.
    pub id: MonitorId,
    /// What gpui calls the monitor.
    pub display: DisplayId,
    /// The part that windows can use, without the taskbar and the like, in logical pixels of this monitor.
    pub usable: Bounds<Pixels>,
    /// How many pixels of the desktop, which all monitors share, one logical pixel of this monitor has.
    pub scale_factor: f32,
}

impl Monitor {
    /// Returns every monitor that is there now. There is none under Wayland, where the desktop neither says where windows are nor lets a program choose it.
    pub fn all(app: &App) -> Vec<Self> {
        if app.compositor_name() == WAYLAND {
            return Vec::new();
        }
        let displays = app.displays();
        displays
            .iter()
            .map(|display| {
                let number = u64::from(display.id());
                Self {
                    id: display.uuid().map_or_else(|_| MonitorId::new(format!("monitor-{number}")), |uuid| MonitorId::new(uuid.to_string())),
                    display: display.id(),
                    usable: display.visible_bounds(),
                    scale_factor: monitor_scale_factor(number).unwrap_or(1.0),
                }
            })
            .collect()
    }

    /// Returns the one of `monitors` that `window` is on.
    pub(crate) fn of<'monitors>(window: &Window, monitors: &'monitors [Self], app: &App) -> Option<&'monitors Self> {
        let display = window.display(app)?.id();
        monitors.iter().find(|monitor| monitor.display == display)
    }

    /// Returns the name of the monitor that `window` is on, if it is known. The system is asked for all monitors, so this is not for every step of a move.
    pub(crate) fn id_of(window: &Window, app: &App) -> Option<MonitorId> {
        Self::of(window, &Self::all(app), app).map(|found| found.id.clone())
    }

    /// Returns the one of `monitors` that `bounds` is on: the one called `named`, and when that is not there, or no name is known, the one that the middle is
    /// on or nearest to.
    pub(crate) fn at<'monitors>(bounds: FloatingBounds, named: Option<&MonitorId>, monitors: &'monitors [Self]) -> Option<&'monitors Self> {
        let is_named = |monitor: &&Self| Some(&monitor.id) == named;
        monitors.iter().find(is_named).or_else(|| nearest(monitors, |monitor| middle_on_desktop(bounds, monitor.scale_factor)))
    }

    /// Returns where a window opens that was at `stored`, as [`reachable_place`] says it, with the monitor itself.
    pub(crate) fn reachable<'monitors>(
        stored: FloatingBounds,
        named: Option<&MonitorId>,
        title_height: f32,
        monitors: &'monitors [Self],
    ) -> Option<(&'monitors Self, FloatingBounds)> {
        let (id, place) = reachable_place(stored, named, title_height, monitors)?;
        Some((monitors.iter().find(|monitor| monitor.id == id)?, place))
    }

    /// Returns whether a title bar at `title`, whose logical pixels each have `scale_factor` pixels of the desktop, can be reached on this monitor: its whole
    /// height can be seen, and enough of its width.
    fn shows_enough_of(&self, title: FloatingBounds, scale_factor: f32) -> bool {
        let on_desktop = |edge: Pixels| f32::from(edge) * self.scale_factor;
        let (left, right) = (title.x * scale_factor, (title.x + title.width) * scale_factor);
        let (top, bottom) = (title.y * scale_factor, (title.y + title.height) * scale_factor);
        let width_seen = right.min(on_desktop(self.usable.right())) - left.max(on_desktop(self.usable.left()));
        let is_whole_height_seen = top >= on_desktop(self.usable.top()) && bottom <= on_desktop(self.usable.bottom());
        is_whole_height_seen && width_seen >= REACHABLE_WIDTH.min(title.width) * scale_factor
    }

    /// Returns the square of how far `(x, y)`, in pixels of the desktop, is from what windows can use of this monitor: zero inside of it.
    fn distance_squared(&self, (x, y): (f32, f32)) -> f32 {
        let beside = |position: f32, start: Pixels, end: Pixels| {
            let [start, end] = [start, end].map(|edge| f32::from(edge) * self.scale_factor);
            (start - position).max(position - end).max(0.0)
        };
        let horizontal = beside(x, self.usable.left(), self.usable.right());
        let vertical = beside(y, self.usable.top(), self.usable.bottom());
        horizontal.mul_add(horizontal, vertical * vertical)
    }
}

/// Returns on which of `monitors` a window is when it is dropped at `dropped`, and its place there (DOCK-043). `dropped` is in logical pixels that each have
/// `scale_factor` pixels of the desktop, as those of the monitor do from which the window was dragged. The place is in logical pixels of the monitor where it
/// is, and the size stays the same in logical pixels. The window belongs to the monitor that its middle is on or nearest to; there is none without monitors.
pub fn place_on_monitor(dropped: FloatingBounds, scale_factor: f32, monitors: &[Monitor]) -> Option<(MonitorId, FloatingBounds)> {
    let monitor = nearest(monitors, |_| middle_on_desktop(dropped, scale_factor))?;
    let rescaled = |position: f32| position * scale_factor / monitor.scale_factor;
    Some((monitor.id.clone(), FloatingBounds { x: rescaled(dropped.x), y: rescaled(dropped.y), ..dropped }))
}

/// Returns where a window opens that was at `stored`, and on which of `monitors`: where it was, if its title bar, the upper `title_height` of it, can be
/// reached there, and otherwise wholly inside of the nearest monitor, smaller if it does not fit (DOCK-051). `stored` counts in the logical pixels of the
/// monitor called `named`, if that is there. There is no place without monitors.
pub fn reachable_place(stored: FloatingBounds, named: Option<&MonitorId>, title_height: f32, monitors: &[Monitor]) -> Option<(MonitorId, FloatingBounds)> {
    let counted_on = Monitor::at(stored, named, monitors)?;
    let title = FloatingBounds { height: title_height, ..stored };
    if monitors.iter().any(|monitor| monitor.shows_enough_of(title, counted_on.scale_factor)) {
        return Some((counted_on.id.clone(), stored));
    }
    let (nearest, place) = place_on_monitor(stored, counted_on.scale_factor, monitors)?;
    let usable = monitors.iter().find(|monitor| monitor.id == nearest)?.usable;
    let inside = |position: f32, length: f32, start: Pixels, end: Pixels| {
        let (start, end) = (f32::from(start), f32::from(end));
        let length = length.min(end - start);
        (position.min(end - length).max(start), length)
    };
    let (x, width) = inside(place.x, place.width, usable.left(), usable.right());
    let (y, height) = inside(place.y, place.height, usable.top(), usable.bottom());
    Some((nearest, FloatingBounds { x, y, width, height }))
}

/// Returns the one of `monitors` that is nearest to the point which `point` gives for it, in pixels of the desktop.
fn nearest(monitors: &[Monitor], point: impl Fn(&Monitor) -> (f32, f32)) -> Option<&Monitor> {
    let distance = |monitor: &Monitor| monitor.distance_squared(point(monitor));
    monitors.iter().min_by(|one, other| distance(one).total_cmp(&distance(other)))
}

/// Returns the middle of `bounds` in pixels of the desktop, when each logical pixel has `scale_factor` of them.
fn middle_on_desktop(bounds: FloatingBounds, scale_factor: f32) -> (f32, f32) {
    ((bounds.x + bounds.width / 2.0) * scale_factor, (bounds.y + bounds.height / 2.0) * scale_factor)
}
