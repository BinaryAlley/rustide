//! The [`QuietMoment`] type.

use std::time::Duration;

use gpui::{
    AnyElement, AnyWindowHandle, App, DispatchPhase, Global, IntoElement as _, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Styled as _, Task, canvas,
};

use crate::{ModalDialog, QuestionService, floating_document_window::FloatingDocumentWindow, popup_layer::PopupFocus};

/// How long the user must have pressed no key and no mouse button (QUESTION-040).
const QUIET_TIME: Duration = Duration::from_secs(1);

/// Finds the moment at which something may open that the user did not ask for, so that nobody answers by accident what they have not read (QUESTION-040).
///
/// The time only runs while a question waits, so that a key costs nothing otherwise. It begins when the question begins to wait, and anew with each press, with
/// each answer, and when a window becomes active.
#[derive(Debug, Default)]
pub(crate) struct QuietMoment {
    /// Whether a mouse button is held in a window with documents.
    is_button_held: bool,
    /// What runs when the time is over; `None` while nothing waits for it.
    timer: Option<Task<()>>,
}

impl Global for QuietMoment {}

impl QuietMoment {
    /// Lets the time run if it does not yet, because something has begun to wait.
    pub(crate) fn want(app: &mut App) {
        if app.default_global::<Self>().timer.is_none() {
            Self::start(app);
        }
    }

    /// Lets the time begin anew when something waits for it, because the user did something or has another window in front now.
    pub(crate) fn begin_anew(app: &mut App) {
        if QuestionService::is_any_waiting(app) {
            Self::start(app);
        }
    }

    /// Returns what notices each press and release of a mouse button in the window it is drawn in, whatever is under the pointer.
    pub(crate) fn press_watch() -> AnyElement {
        canvas(
            |_, _, _| {},
            |_, (), window, _| {
                window.on_mouse_event(|_: &MouseDownEvent, phase, _, app| Self::note_button(true, phase, app));
                window.on_mouse_event(|_: &MouseUpEvent, phase, _, app| Self::note_button(false, phase, app));
                // A button that was let go over another program is not reported.
                window.on_mouse_event(|event: &MouseMoveEvent, phase, _, app| {
                    if event.pressed_button.is_none() && app.try_global::<Self>().is_some_and(|moment| moment.is_button_held) {
                        Self::note_button(false, phase, app);
                    }
                });
            },
        )
        .absolute()
        .size_0()
        .into_any_element()
    }

    /// Records in the first `phase` of an event whether a mouse button is held.
    fn note_button(is_held: bool, phase: DispatchPhase, app: &mut App) {
        if phase == DispatchPhase::Capture {
            app.default_global::<Self>().is_button_held = is_held;
            Self::begin_anew(app);
        }
    }

    /// Lets the time run from now on.
    fn start(app: &mut App) {
        let timer = app.background_executor().timer(QUIET_TIME);
        let task = app.spawn(async move |later_app| {
            timer.await;
            later_app.update(Self::end);
        });
        app.default_global::<Self>().timer = Some(task);
    }

    /// Lets what waits happen if nothing is in the way. Otherwise the time runs again, except while no window with documents is the active one: it begins anew
    /// when that changes.
    fn end(app: &mut App) {
        app.default_global::<Self>().timer = None;
        if Self::is_now(app) {
            QuestionService::show_waiting(app);
        }
        if QuestionService::is_any_waiting(app) && document_window(app).is_some() {
            Self::start(app);
        }
    }

    /// Returns whether the user works in a window with documents and nothing is open or held there.
    fn is_now(app: &mut App) -> bool {
        let is_held = app.default_global::<Self>().is_button_held || app.has_active_drag();
        !is_held && !ModalDialog::is_any_open(app) && document_window(app).is_some_and(|window| !is_popup_open(window, app))
    }
}

/// Returns the window that the user works in when it is the main window or that of a floating document, which belongs to the document as its tab does.
fn document_window(app: &App) -> Option<AnyWindowHandle> {
    let (main, active) = (ModalDialog::main_window(app)?, app.active_window()?);
    (active == main || active.downcast::<FloatingDocumentWindow>().is_some()).then_some(active)
}

/// Returns whether a menu or a list is open in `shown`, which has the focus then. A window that is busy counts as one with a menu.
fn is_popup_open(shown: AnyWindowHandle, app: &mut App) -> bool {
    shown.update(app, |_, window, window_app| window.focused(window_app).is_some_and(|focus| PopupFocus::is_popup(&focus, window_app))).unwrap_or(true)
}
