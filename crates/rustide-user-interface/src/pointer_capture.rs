//! Following the pointer anywhere in the window while a drag is in progress.

use gpui::{AnyElement, App, DispatchPhase, IntoElement, MouseMoveEvent, MouseUpEvent, Styled as _, Window, canvas};

/// How far the pointer moves with the button down before a press becomes a drag.
pub(crate) const DRAG_THRESHOLD: f32 = 4.0;

/// Returns an element that calls `on_move` each time the pointer moves and `on_up` when a mouse button is released,
/// wherever the pointer is in the window. Drawn only while a drag is in progress.
pub(crate) fn pointer_capture(
    on_move: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    on_up: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    canvas(
        |_, _, _| {},
        move |_, (), window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, moved_window, app| {
                if phase == DispatchPhase::Bubble {
                    on_move(event, moved_window, app);
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, released_window, app| {
                if phase == DispatchPhase::Bubble {
                    on_up(event, released_window, app);
                }
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}
