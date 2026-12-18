//! What every popup shown over the window shares: the focus it takes while open and gives back when it closes, the
//! backdrop that closes it when the user presses outside it, and the panel it is drawn on.

use gpui::{
    AnyElement, App, BoxShadow, Context, Div, FocusHandle, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent, ParentElement as _, Styled as _,
    Window, anchored, deferred, div, point, px,
};
use rustide_theme::Theme;

use crate::to_color;

/// The focus a popup holds while it is open, and what held the focus before it opened.
#[derive(Debug, Clone)]
pub(crate) struct PopupFocus {
    /// The popup's own focus.
    focus_handle: FocusHandle,
    /// What held the focus before the popup opened.
    previous_focus: Option<FocusHandle>,
}

impl PopupFocus {
    /// Gives a new popup the focus, remembering what held it.
    pub(crate) fn take<V: 'static>(window: &mut Window, context: &mut Context<'_, V>) -> Self {
        let focus_handle = context.focus_handle();
        let previous_focus = window.focused(context);
        window.focus(&focus_handle, context);
        Self { focus_handle, previous_focus }
    }

    /// Returns the popup's own focus handle, for its root element to track.
    pub(crate) const fn handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Gives the focus back to what held it before the popup opened.
    pub(crate) fn give_back(&self, window: &mut Window, app: &mut App) {
        if let Some(previous_focus) = &self.previous_focus {
            window.focus(previous_focus, app);
        }
    }
}

/// Returns a backdrop over the whole window, drawn under a popup that is deferred with a higher priority than 1, that calls `on_press` when either mouse button
/// is pressed on it.
pub fn popup_backdrop(window: &Window, on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + Clone + 'static) -> AnyElement {
    let viewport = window.viewport_size();
    let backdrop = div()
        .id("popup-backdrop")
        .w(viewport.width)
        .h(viewport.height)
        .occlude()
        .on_mouse_down(MouseButton::Left, on_press.clone())
        .on_mouse_down(MouseButton::Right, on_press);
    deferred(anchored().position(point(px(0.0), px(0.0))).child(backdrop)).with_priority(1).into_any_element()
}

/// Returns the panel a menu or a list that opens over the window is drawn on: the menu fill, border and shadow, and the menu
/// font. Presses inside it do not reach the views around it.
pub fn popup_panel(theme: &Theme) -> Div {
    let colors = &theme.colors;
    let shadow = theme.metrics.menu_shadow.get() / 2.0;
    div()
        .bg(to_color(colors.menu_fill))
        .border_1()
        .border_color(to_color(colors.menu_border))
        .shadow(vec![BoxShadow {
            color: to_color(colors.menu_shadow),
            offset: point(px(shadow), px(shadow)),
            blur_radius: px(shadow),
            spread_radius: px(0.0),
            inset: false,
        }])
        .font_family(theme.fonts.user_interface_family)
        .text_size(px(theme.fonts.user_interface_size.get()))
        .on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation())
        .on_mouse_down(MouseButton::Right, |_, _, app| app.stop_propagation())
}
