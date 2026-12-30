//! Following a floating tool window while the system moves it (DOCK-055): the [`FloatingMove`] type, and where the steps come from.

use async_channel::Receiver;
use gpui::{AnyWindowHandle, App, Context, Pixels, Point, Task, WeakEntity};
use rustide_platform::{NarrowTopBorder, NativeWindow, PointerState, WindowMove, WindowMoveWatch};

use crate::{ActiveTheme, DockArea, GroupId, screen_places::position_in_window};

/// A step of a move of a floating window by its title bar (DOCK-055). The system moves the window; this says where the pointer is meanwhile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FloatingMove {
    /// The window has moved, or Ctrl was pressed or let go.
    Moved {
        /// The pointer in the main window; `None` while it is not over it, or over another window that covers it there.
        position: Option<Point<Pixels>>,
        /// Whether Ctrl is held, which keeps the window from docking (DOCK-027).
        is_control_held: bool,
    },
    /// The user let the window go.
    Ended {
        /// The pointer in the main window; `None` when it is not over it, or over another window that covers it there.
        position: Option<Point<Pixels>>,
        /// Whether Ctrl is held, which keeps the window from docking (DOCK-027).
        is_control_held: bool,
    },
    /// The user gave up the move, and the system puts the window back.
    Cancelled,
}

/// Tells the dock area of each step while the user moves one floating window, until it is dropped.
#[derive(Debug)]
pub(crate) struct FloatingDragWatch {
    /// What hears the moves.
    _watch: WindowMoveWatch,
    /// What tells the dock area of them.
    _following: Task<()>,
    /// What leaves the title bar of the window to moving it (DOCK-078).
    _top_border: Option<NarrowTopBorder>,
}

impl FloatingDragWatch {
    /// Tells `area`, which is drawn in the window `main`, of the moves of `floating`, the window of `group`. Returns `None` where the system does not say how
    /// a window is moved.
    pub(crate) fn start(floating: AnyWindowHandle, group: GroupId, main: AnyWindowHandle, area: WeakEntity<DockArea>, app: &mut App) -> Option<Self> {
        let moved = move |dock_area: &mut DockArea, step: FloatingMove, context: &mut Context<'_, DockArea>| {
            dock_area.floating_window_moved(group, step, context);
        };
        Self::start_telling(floating, main, area, DockArea::guide_window, moved, app)
    }

    /// Tells `listener`, which is drawn in the window `main`, of the moves of `floating` by calling `moved`. `guides` returns the window of the guides that it
    /// shows meanwhile. Returns `None` where the system does not say how a window is moved.
    pub(crate) fn start_telling<Listener: 'static>(
        floating: AnyWindowHandle,
        main: AnyWindowHandle,
        listener: WeakEntity<Listener>,
        guides: fn(&Listener, &App) -> Option<NativeWindow>,
        moved: impl Fn(&mut Listener, FloatingMove, &mut Context<'_, Listener>) + 'static,
        app: &mut App,
    ) -> Option<Self> {
        let dragged = floating.update(app, |_, window, _| NativeWindow::of(window)).ok()??;
        let (sender, receiver) = async_channel::unbounded();
        // This is called in the middle of handling a message, when anything may be borrowed, so a task does the rest. The system goes on with the move
        // meanwhile, and gpui runs its tasks during it.
        let watch = dragged.on_moved_by_user(move |step| {
            if sender.try_send(step).is_err() {
                tracing::debug!("a floating window was moved after its group was gone");
            }
        });
        let watch = match watch {
            Ok(watch) => watch,
            Err(error) => {
                tracing::debug!(%error, "the moves of a floating window cannot be followed");
                return None;
            }
        };
        let following = app.spawn(async move |task_app| {
            while let Ok(first) = receiver.recv().await {
                let step = newest_step(first, &receiver);
                let told = task_app.update(|task| {
                    let guide_window = listener.upgrade().and_then(|shown| guides(shown.read(task), task));
                    let mut place = |pointer| place_in_main_window(pointer, dragged, main, guide_window, task);
                    let step = match step {
                        WindowMove::Moved(pointer) => FloatingMove::Moved { position: place(pointer), is_control_held: pointer.is_control_held },
                        WindowMove::Ended(pointer) => FloatingMove::Ended { position: place(pointer), is_control_held: pointer.is_control_held },
                        WindowMove::Cancelled => FloatingMove::Cancelled,
                    };
                    listener.update(task, |told_listener, context| moved(told_listener, step, context))
                });
                if told.is_err() {
                    return;
                }
            }
        });
        Some(Self { _watch: watch, _following: following, _top_border: narrowed_top_border(dragged, app) })
    }
}

/// Leaves the title bar of `window` to moving it: only the outermost edge at the top resizes the window, until what this returns is dropped (DOCK-078). Returns
/// `None` where the system has no such border.
pub(crate) fn narrowed_top_border(window: NativeWindow, app: &App) -> Option<NarrowTopBorder> {
    let border = window.narrow_top_border(ActiveTheme::of(app).metrics.floating_window_top_border.get());
    border.inspect_err(|error| tracing::debug!(%error, "the upper border of a window stays as it is")).ok()
}

/// Returns the step to go by when `first` has come and others may wait in `receiver`: of several moves in a row only the last one counts, so that the guides
/// do not fall behind the pointer.
fn newest_step(first: WindowMove, receiver: &Receiver<WindowMove>) -> WindowMove {
    let mut step = first;
    while matches!(step, WindowMove::Moved(_))
        && let Ok(next) = receiver.try_recv()
    {
        step = next;
    }
    step
}

/// Returns where `pointer` is in the window `main`; `None` when it is not over it, or when another window than `dragged` and `guides` covers it.
fn place_in_main_window(
    pointer: PointerState,
    dragged: NativeWindow,
    main: AnyWindowHandle,
    guides: Option<NativeWindow>,
    app: &mut App,
) -> Option<Point<Pixels>> {
    let (window, scale_factor) = main.update(app, |_, window, _| NativeWindow::of(window).map(|native| (native, window.scale_factor()))).ok()??;

    let besides: Vec<NativeWindow> = [Some(dragged), guides].into_iter().flatten().collect();
    match window.is_topmost_at(pointer.x, pointer.y, &besides).and_then(|is_topmost| Ok((is_topmost, window.content_origin()?))) {
        Ok((true, origin)) => Some(position_in_window((pointer.x, pointer.y), origin, scale_factor)),
        Ok((false, _)) => None,
        Err(error) => {
            tracing::debug!(%error, "the main window could not be found under the pointer");
            None
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/floating_drag.rs"]
mod tests;
