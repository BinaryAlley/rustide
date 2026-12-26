//! The [`DialogWindow`] type.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render, Styled as _,
    Subscription, Window, div, size,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, move_focus, to_color, to_pixels,
    wide_dialog_frame,
};

use crate::{
    dialog_commands::{CLOSE_DIALOG, NEXT, run_later},
    kind_page_view::KindPageView,
    new_project_dialog::NewProjectDialog,
};

/// The window of the dialog for new projects: its frame, the page that is shown, and the buttons below it (NEWPROJ-003).
#[derive(Debug)]
pub(crate) struct DialogWindow {
    /// The dialog.
    dialog: Entity<NewProjectDialog>,
    /// The first page.
    kinds: Entity<KindPageView>,
    /// The focus of the button that goes on.
    next_focus: FocusHandle,
    /// The subscriptions to the dialog, the theme and Alt+S.
    _subscriptions: [Subscription; 3],
}

impl DialogWindow {
    /// Opens the window of `dialog`. Without a main window there is none, and the form is the whole dialog.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005).
    pub(crate) fn open(dialog: &Entity<NewProjectDialog>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let shown = dialog.clone();
        let metrics = &ActiveTheme::of(app).metrics;
        let smallest = size(to_pixels(metrics.project_dialog_minimum_width), to_pixels(metrics.project_dialog_minimum_height));
        ModalDialog::open_resizable(
            app,
            "New Project".into(),
            give_up(),
            smallest,
            |_, measuring_app| {
                let measured = &ActiveTheme::of(measuring_app).metrics;
                size(to_pixels(measured.project_dialog_width), to_pixels(measured.project_dialog_height))
            },
            move |window, context| Self::new(shown, window, context),
        )
    }

    /// Creates the content of the window.
    fn new(dialog: Entity<NewProjectDialog>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let kinds = context.new(|page_context| KindPageView::new(dialog.clone(), window, page_context));
        let subscriptions = [
            context.observe(&dialog, |_, _, dialog_context| dialog_context.notify()),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
            watch_search_key(kinds.read(context).search_focus(context), window, context),
        ];
        Self { dialog, kinds, next_focus: context.focus_handle(), _subscriptions: subscriptions }
    }

    /// Does what the key of `event` says to the dialog. It sees the keys before the controls do, which keep all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.kinds.read(context).has_open_list() {
            return;
        }
        let is_at_next = self.next_focus.is_focused(window);
        let is_page_key = !is_at_next && self.kinds.update(context, |page, page_context| page.press_key(event, window, page_context));
        if !is_page_key {
            match DialogKey::of(event) {
                Some(DialogKey::GiveUp) => run_later(CLOSE_DIALOG, CommandArguments::default(), context),
                Some(DialogKey::Confirm) => go_on(context),
                Some(DialogKey::Press) if is_at_next => go_on(context),
                Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                    let next = CommandDispatcher::is_enabled(context, NEXT).then(|| self.next_focus.clone());
                    let controls: Vec<FocusHandle> = self.kinds.read(context).controls(context).into_iter().chain(next).collect();
                    move_focus(&controls, direction == DialogKey::NextControl, window, context);
                }
                // The list is above the button (NEWPROJ-017).
                None if is_at_next && ["up", "down"].contains(&event.keystroke.key.as_str()) => {
                    let list_focus = self.kinds.read(context).list_focus().clone();
                    window.focus(&list_focus, context);
                }
                Some(DialogKey::Press) | None => return,
            }
        }
        context.stop_propagation();
        context.notify();
    }

    /// Returns the row below the page: what goes on at the left, and the buttons at the right.
    fn render_buttons(&self, theme: &Theme, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        // Without any kinds the page says so in the place of the list.
        let is_listing = self.dialog.read(context).form().is_some_and(|form| form.kinds.is_listing() && !form.kinds.rows().has_none());
        let listing = is_listing.then(|| {
            div()
                .debug_selector(|| "project-listing".to_owned())
                .min_w_0()
                .truncate()
                .text_color(to_color(theme.colors.text_dim))
                .child("Asking the .NET SDK for its kinds of projects...")
        });
        let next = DialogButton::new("Next".into(), NEXT, CommandArguments::default(), DialogButtonRole::Accent, self.next_focus.clone())
            .with_size(metrics.project_dialog_button_width, metrics.project_dialog_button_height);
        div().flex_none().pt(to_pixels(metrics.project_dialog_margin)).flex().items_center().child(div().flex_1().min_w_0().children(listing)).child(next)
    }
}

impl Render for DialogWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let margin = to_pixels(theme.metrics.project_dialog_margin);
        let body =
            div().flex().flex_col().px(margin).pb(margin).child(div().flex_1().min_h_0().child(self.kinds.clone())).child(self.render_buttons(&theme, context));
        wide_dialog_frame(&give_up(), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns the heading `text` of a page.
pub(crate) fn dialog_heading(text: &'static str, theme: &Theme) -> Div {
    div()
        .debug_selector(|| "project-dialog-heading".to_owned())
        .text_size(to_pixels(theme.fonts.dialog_heading_size))
        .line_height(to_pixels(theme.metrics.project_dialog_heading_height))
        .truncate()
        .child(text)
}

/// Goes on to the next page when that is possible.
fn go_on(app: &mut App) {
    if CommandDispatcher::is_enabled(app, NEXT) {
        run_later(NEXT, CommandArguments::default(), app);
    }
}

/// Gives the search box, whose focus is `search_focus`, the focus when Alt+S is pressed in `window` (NEWPROJ-014). Shortcuts of the main window can begin with
/// the same keys and would wait for the next one, which was meant for the box, so this comes before them.
fn watch_search_key(search_focus: FocusHandle, window: &Window, app: &mut App) -> Subscription {
    let dialog = window.window_handle();
    app.intercept_keystrokes(move |event, key_window, key_app| {
        let modifiers = event.keystroke.modifiers;
        if key_window.window_handle() == dialog && event.keystroke.key == "s" && modifiers.alt && modifiers.number_of_modifiers() == 1 {
            key_window.focus(&search_focus, key_app);
            key_app.stop_propagation();
        }
    })
}

/// Returns what closing the window does.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run_later(CLOSE_DIALOG, CommandArguments::default(), app))
}
