//! What every popup shown over the window shares: the focus it takes while open and gives back when it closes, the
//! backdrop that closes it when the user presses outside it, and the panel it is drawn on.

use std::{fmt, rc::Rc};

use gpui::{
    AnyElement, App, BoxShadow, Context, Div, EventEmitter, FocusHandle, Global, InteractiveElement as _, IntoElement, MouseButton, MouseDownEvent,
    ParentElement as _, Render, Styled as _, WeakFocusHandle, Window, anchored, deferred, div, point, px,
};
use rustide_commands::CommandOrigin;
use rustide_theme::Theme;

use crate::{CommandDispatcher, MenuPopupEvent, to_color};

/// The focus a popup holds while it is open, and what held the focus before it opened. A popup takes it when it opens, tracks [`Self::handle`] on its root
/// element, and gives it back with [`Self::give_back`] when it closes.
#[derive(Debug, Clone)]
pub struct PopupFocus {
    /// The popup's own focus.
    focus_handle: FocusHandle,
    /// What held the focus before the popup opened.
    previous_focus: Option<FocusHandle>,
}

/// Whether a popup that opens gets the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupKeyboard {
    /// It does.
    Taken,
    /// It stays where it is, so that a person who types goes on typing there.
    Left,
}

impl PopupKeyboard {
    /// Returns what holds for a popup that is opened by whoever runs commands now: an agent leaves the keyboard to the person at the window.
    pub fn now(app: &App) -> Self {
        match CommandDispatcher::origin(app) {
            CommandOrigin::Agent(_) => Self::Left,
            CommandOrigin::User | CommandOrigin::Rustide => Self::Taken,
        }
    }
}

impl PopupFocus {
    /// Gives a new popup the focus, remembering what held it.
    pub fn take<V: 'static>(window: &mut Window, context: &mut Context<'_, V>) -> Self {
        Self::open(PopupKeyboard::Taken, window, context)
    }

    /// Creates the focus of a new popup, which gets it when `keyboard` says so, remembering what holds it now. A popup that does not get it can be given it
    /// later, through [`Self::handle`].
    pub fn open<V: 'static>(keyboard: PopupKeyboard, window: &mut Window, context: &mut Context<'_, V>) -> Self {
        let focus_handle = context.focus_handle();
        let previous_focus = window.focused(context);
        let popups = context.default_global::<PopupFocusHandles>();
        popups.0.retain(|handle| handle.upgrade().is_some());
        popups.0.push(focus_handle.downgrade());
        if keyboard == PopupKeyboard::Taken {
            window.focus(&focus_handle, context);
        }
        Self { focus_handle, previous_focus }
    }

    /// Creates the focus of a popup that leaves it where it is, because the user goes on typing there.
    pub(crate) fn leave(app: &App) -> Self {
        Self { focus_handle: app.focus_handle(), previous_focus: None }
    }

    /// Returns whether `handle` is the focus of a popup that is open: the user still works where the focus was before.
    pub fn is_popup(handle: &FocusHandle, app: &App) -> bool {
        app.try_global::<PopupFocusHandles>().is_some_and(|popups| popups.0.iter().any(|popup| popup == handle))
    }

    /// Returns the popup's own focus handle, for its root element to track.
    pub const fn handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Gives the focus back to what held it before the popup opened.
    pub fn give_back(&self, window: &mut Window, app: &mut App) {
        if let Some(previous_focus) = &self.previous_focus {
            window.focus(previous_focus, app);
        }
    }
}

/// What the owner of a popup does with a press beside it, which has just closed the popup and given the focus back: a popup covers the whole window, so
/// nothing under it hears of the press.
#[derive(Clone)]
pub struct PressBeside(Rc<PressHandler>);

/// What is called with a press.
type PressHandler = dyn Fn(&MouseDownEvent, &mut Window, &mut App);

impl PressBeside {
    /// Creates what calls `on_press` with the press.
    pub fn new(on_press: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Self {
        Self(Rc::new(on_press))
    }

    /// Hands `event` on to the owner.
    pub fn hand_on(&self, event: &MouseDownEvent, window: &mut Window, app: &mut App) {
        (self.0)(event, window, app);
    }
}

impl fmt::Debug for PressBeside {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("PressBeside").finish_non_exhaustive()
    }
}

/// The focus handles of the popups opened so far that still exist.
#[derive(Debug, Default)]
struct PopupFocusHandles(Vec<WeakFocusHandle>);

impl Global for PopupFocusHandles {}

/// A list or menu that opens over the window and holds the focus while it is open.
pub(crate) trait Popup: Render + EventEmitter<MenuPopupEvent> {
    /// Returns the focus the popup holds, and what held it before.
    fn focus(&self) -> &PopupFocus;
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
