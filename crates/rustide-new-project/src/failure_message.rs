//! The [`FailureMessage`] type.

use std::rc::Rc;

use gpui::{
    App, Context, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render, SharedString, Size,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, size,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, dialog_frame, dialog_text_block, dialog_text_height, icon,
    to_pixels,
};

use crate::dialog_commands::{CLOSE_MESSAGE, run_later};

/// The title of the window.
const TITLE: &str = "New Project";

/// The window over the dialog that says why a project could not be created (NEWPROJ-045, NEWPROJ-111).
#[derive(Debug)]
pub(crate) struct FailureMessage {
    /// What it says.
    text: SharedString,
    /// The focus of its button.
    button_focus: FocusHandle,
    /// The subscription to the theme.
    _subscription: Subscription,
}

impl FailureMessage {
    /// Opens the window that says `text`. Without a main window there is none.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005).
    pub(crate) fn open(text: String, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let text = SharedString::from(text);
        let measured = text.clone();
        ModalDialog::open(
            app,
            TITLE.into(),
            give_up(),
            move |window, measuring_app| window_size(&measured, &ActiveTheme::of(measuring_app), window),
            move |window, context| Self::new(text, window, context),
        )
    }

    /// Creates the content of the window, with the focus on its button.
    fn new(text: SharedString, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let button_focus = context.focus_handle();
        window.focus(&button_focus, context);
        Self { text, button_focus, _subscription: context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()) }
    }

    /// Closes the window with the keys that press its button and with Esc.
    fn press_key(event: &KeyDownEvent, context: &mut Context<'_, Self>) {
        match DialogKey::of(event) {
            Some(DialogKey::Confirm | DialogKey::Press | DialogKey::GiveUp) => run_later(CLOSE_MESSAGE, CommandArguments::default(), context),
            // There is only one control.
            Some(DialogKey::NextControl | DialogKey::PreviousControl) => {}
            None => return,
        }
        context.stop_propagation();
    }
}

impl Render for FailureMessage {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        // What the .NET SDK says can be longer than the screen is high.
        let text = div().id("project-failure-text").flex_1().min_w_0().max_h_full().overflow_y_scroll().child(dialog_text_block(&self.text, "project-failure"));
        let row = div().flex_1().min_h_0().flex().items_start().gap(to_pixels(metrics.dialog_list_gap)).child(icon("error", window)).child(text);
        let button = DialogButton::new("OK".into(), CLOSE_MESSAGE, CommandArguments::default(), DialogButtonRole::Default, self.button_focus.clone());
        let buttons = div().flex_none().flex().justify_end().pt(to_pixels(metrics.dialog_button_top)).pb(to_pixels(metrics.dialog_button_bottom)).child(button);
        let body = div().flex().flex_col().px(to_pixels(metrics.dialog_content_inset)).pt(to_pixels(metrics.dialog_question_top)).child(row).child(buttons);
        dialog_frame(TITLE.into(), &give_up(), body, window, context)
            .capture_key_down(context.listener(|_, event: &KeyDownEvent, _, key_context| Self::press_key(event, key_context)))
    }
}

/// Returns how large the window that says `text` is: as wide as a question can be, and as high as the text needs.
fn window_size(text: &str, theme: &Theme, window: &Window) -> Size<Pixels> {
    let metrics = &theme.metrics;
    let width = to_pixels(metrics.question_maximum_width);
    let text_width = width - to_pixels(metrics.dialog_content_inset) * 2.0 - to_pixels(metrics.icon_size) - to_pixels(metrics.dialog_list_gap);
    let height = dialog_text_height(text, text_width, theme, window).max(to_pixels(metrics.icon_size));
    let others =
        [metrics.dialog_title_bar_height, metrics.dialog_question_top, metrics.dialog_button_top, metrics.dialog_button_height, metrics.dialog_button_bottom];
    size(width, others.into_iter().fold(height, |sum, part| sum + to_pixels(part)))
}

/// Returns what closing the window does.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run_later(CLOSE_MESSAGE, CommandArguments::default(), app))
}
