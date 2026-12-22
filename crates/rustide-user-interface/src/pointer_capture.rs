//! Following the pointer anywhere in the window while a drag is in progress.

use std::rc::Rc;

use gpui::{AnyElement, App, DispatchPhase, IntoElement, Modifiers, MouseButton, MouseMoveEvent, MouseUpEvent, Styled as _, Subscription, Window, canvas};

/// How far the pointer moves with the button down before a press becomes a drag, in pixels.
pub const DRAG_THRESHOLD: f32 = 4.0;

/// Ends a drag in a window when Esc is pressed there.
type EscapeHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// Returns an element that calls `on_move` each time the pointer moves and `on_up` when a mouse button is released,
/// wherever the pointer is in the window. Drawn only while a drag is in progress.
///
/// Esc ends the drag where it is, before the key does anything else (DOCK-059): `on_up` is called as if the button had been released there. Whoever draws the
/// element does nothing for that.
pub fn pointer_capture(
    on_move: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    on_up: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let released = Rc::new(on_up);
    let ended = Rc::clone(&released);
    let end = move |window: &mut Window, app: &mut App| {
        let event = MouseUpEvent { button: MouseButton::Left, position: window.mouse_position(), modifiers: Modifiers::none(), click_count: 1 };
        ended(&event, window, app);
    };
    cancellable_pointer_capture(on_move, move |event, window, app| released(event, window, app), end)
}

/// Returns the element of [`pointer_capture`] for a drag that Esc takes back: `on_escape` is called then in place of `on_up`.
pub(crate) fn cancellable_pointer_capture(
    on_move: impl Fn(&MouseMoveEvent, &mut Window, &mut App) + 'static,
    on_up: impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static,
    on_escape: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    canvas(
        move |_, window, app| watch_escape(Rc::new(on_escape), window, app),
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

/// Calls `on_escape` when Esc is pressed in `window`, as long as the element that is being drawn is drawn again in each frame. No shortcut and no other part of
/// the window gets the key then, wherever the focus is.
fn watch_escape(on_escape: EscapeHandler, window: &mut Window, app: &mut App) {
    window.use_keyed_state("pointer-capture", app, |watched_window, context| -> Subscription {
        let dragged_in = watched_window.window_handle();
        context.intercept_keystrokes(move |event, key_window, key_app| {
            if key_window.window_handle() == dragged_in && event.keystroke.key == "escape" && !event.keystroke.modifiers.modified() {
                on_escape(key_window, key_app);
                key_app.stop_propagation();
            }
        })
    });
}
