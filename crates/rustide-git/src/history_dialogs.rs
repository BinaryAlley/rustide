//! The dialogs of the Git Repository window: New Tag and Squash Commits (GITHISTORY-060, GITHISTORY-062).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels,
    Render, Size, Styled as _, Subscription, Window, div, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, TextField, TextFieldEvent, dialog_frame,
    dialog_text_box, dialog_text_field_style, move_focus, to_pixels,
};

use crate::{
    history_commands::{CANCEL_NEW_TAG, CANCEL_SQUASH, CONFIRM_NEW_TAG, CONFIRM_SQUASH, SET_NEW_TAG_MESSAGE, SET_NEW_TAG_NAME, SET_SQUASH_MESSAGE},
    history_window::GitRepositoryWindow,
};

/// The title of the New Tag dialog (GITHISTORY-060).
const NEW_TAG_TITLE: &str = "New Tag";

/// The title of the Squash Commits dialog (GITHISTORY-062).
const SQUASH_TITLE: &str = "Squash Commits";

/// The New Tag dialog: a name and an optional message for a tag (GITHISTORY-060).
struct NewTagDialogView {
    /// The window whose form the dialog edits.
    window: gpui::WeakEntity<GitRepositoryWindow>,
    /// The box for the tag's name.
    name_field: Entity<TextField>,
    /// The box for the tag's message.
    message_field: Entity<TextField>,
    /// The focus of Create.
    create_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The subscriptions to the boxes and the window.
    _subscriptions: Vec<Subscription>,
}

impl NewTagDialogView {
    /// Creates the dialog's content with the form that the window holds.
    fn new(window: &Entity<GitRepositoryWindow>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let (name, message) = window.read(context).new_tag_form().map_or((String::new(), String::new()), |form| (form.name, form.message));
        let name_field = context.new(|field_context| TextField::new(&name, style, field_context));
        let message_field = context.new(|field_context| TextField::new(&message, style, field_context));
        let subscriptions = vec![
            context.subscribe(&name_field, |this, _, event: &TextFieldEvent, context| {
                if matches!(event, TextFieldEvent::Changed) {
                    let text = this.name_field.read(context).text().to_owned();
                    run(&this.window, SET_NEW_TAG_NAME, &CommandArguments::default().with("name", text), context);
                }
            }),
            context.subscribe(&message_field, |this, _, event: &TextFieldEvent, context| {
                if matches!(event, TextFieldEvent::Changed) {
                    let text = this.message_field.read(context).text().to_owned();
                    run(&this.window, SET_NEW_TAG_MESSAGE, &CommandArguments::default().with("message", text), context);
                }
            }),
            context.observe(window, |_, _, context| context.notify()),
        ];
        Self {
            window: window.downgrade(),
            name_field,
            message_field,
            create_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Handles the keys of the dialog.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) => run(&self.window, CANCEL_NEW_TAG, &CommandArguments::default(), context),
            Some(DialogKey::Confirm) => run(&self.window, CONFIRM_NEW_TAG, &CommandArguments::default(), context),
            Some(DialogKey::Press) => {
                if self.cancel_focus.is_focused(window) {
                    run(&self.window, CANCEL_NEW_TAG, &CommandArguments::default(), context);
                } else if self.create_focus.is_focused(window) {
                    run(&self.window, CONFIRM_NEW_TAG, &CommandArguments::default(), context);
                } else {
                    return;
                }
            }
            Some(DialogKey::NextControl | DialogKey::PreviousControl) => {
                let controls =
                    [self.name_field.focus_handle(context), self.message_field.focus_handle(context), self.create_focus.clone(), self.cancel_focus.clone()];
                move_focus(&controls, DialogKey::of(event) == Some(DialogKey::NextControl), window, context);
            }
            None => return,
        }
        context.stop_propagation();
    }

    /// Returns how large the dialog is.
    fn size(theme: &Theme) -> Size<Pixels> {
        let metrics = &theme.metrics;
        let height = metrics.dialog_title_bar_height.get()
            + metrics.dialog_question_top.get()
            + 3.0 * (metrics.dialog_question_line_height.get() + metrics.dialog_list_gap.get())
            + 2.0 * metrics.dialog_text_box_height.get()
            + metrics.dialog_button_top.get()
            + metrics.dialog_button_height.get()
            + metrics.dialog_button_bottom.get();
        gpui::size(to_pixels(metrics.identity_dialog_width), px(height))
    }
}

impl Render for NewTagDialogView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let can_create =
            self.window.upgrade().is_some_and(|open_window| open_window.read(context).new_tag_form().is_some_and(|form| !form.name.trim().is_empty()));
        let body = div()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.dialog_content_inset))
            .pt(to_pixels(metrics.dialog_question_top))
            .child(field_label("Name:", "new-tag-name-label", &theme))
            .child(field_box(&self.name_field, "new-tag-name-box", &theme, window, context))
            .child(field_label("Message:", "new-tag-message-label", &theme))
            .child(field_box(&self.message_field, "new-tag-message-box", &theme, window, context))
            .child(buttons("Create", CONFIRM_NEW_TAG, can_create, &self.create_focus, "Cancel", CANCEL_NEW_TAG, &self.cancel_focus, &theme));
        let give_up: DialogGiveUp = {
            let window_entity = self.window.clone();
            Rc::new(move |app| run(&window_entity, CANCEL_NEW_TAG, &CommandArguments::default(), app))
        };
        dialog_frame(NEW_TAG_TITLE.into(), &give_up, body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// The Squash Commits dialog: the message of the commit that replaces the squashed ones (GITHISTORY-062).
struct SquashDialogView {
    /// The window whose form the dialog edits.
    window: gpui::WeakEntity<GitRepositoryWindow>,
    /// The box for the new message.
    message_field: Entity<TextField>,
    /// The focus of Squash.
    squash_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The subscriptions to the box and the window.
    _subscriptions: Vec<Subscription>,
}

impl SquashDialogView {
    /// Creates the dialog's content with the form that the window holds.
    fn new(window: &Entity<GitRepositoryWindow>, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let message = window.read(context).squash_form().map_or(String::new(), |form| form.message);
        let message_field = context.new(|field_context| TextField::with_several_lines(&message, style, field_context));
        let subscriptions = vec![
            context.subscribe(&message_field, |this, _, event: &TextFieldEvent, context| {
                if matches!(event, TextFieldEvent::Changed) {
                    let text = this.message_field.read(context).text().to_owned();
                    run(&this.window, SET_SQUASH_MESSAGE, &CommandArguments::default().with("message", text), context);
                }
            }),
            context.observe(window, |_, _, context| context.notify()),
        ];
        Self {
            window: window.downgrade(),
            message_field,
            squash_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Handles the keys of the dialog.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) => run(&self.window, CANCEL_SQUASH, &CommandArguments::default(), context),
            Some(DialogKey::Confirm) => run(&self.window, CONFIRM_SQUASH, &CommandArguments::default(), context),
            Some(DialogKey::Press) => {
                if self.cancel_focus.is_focused(window) {
                    run(&self.window, CANCEL_SQUASH, &CommandArguments::default(), context);
                } else if self.squash_focus.is_focused(window) {
                    run(&self.window, CONFIRM_SQUASH, &CommandArguments::default(), context);
                } else {
                    return;
                }
            }
            Some(DialogKey::NextControl | DialogKey::PreviousControl) => {
                let controls = [self.message_field.focus_handle(context), self.squash_focus.clone(), self.cancel_focus.clone()];
                move_focus(&controls, DialogKey::of(event) == Some(DialogKey::NextControl), window, context);
            }
            None => return,
        }
        context.stop_propagation();
    }

    /// Returns how large the dialog is.
    fn size(theme: &Theme) -> Size<Pixels> {
        let metrics = &theme.metrics;
        let height = metrics.dialog_title_bar_height.get()
            + metrics.dialog_question_top.get()
            + 2.0 * (metrics.dialog_question_line_height.get() + metrics.dialog_list_gap.get())
            + 3.0 * metrics.dialog_text_box_height.get()
            + metrics.dialog_button_top.get()
            + metrics.dialog_button_height.get()
            + metrics.dialog_button_bottom.get();
        gpui::size(to_pixels(metrics.identity_dialog_width), px(height))
    }
}

impl Render for SquashDialogView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let can_squash =
            self.window.upgrade().is_some_and(|open_window| open_window.read(context).squash_form().is_some_and(|form| !form.message.trim().is_empty()));
        let body = div()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.dialog_content_inset))
            .pt(to_pixels(metrics.dialog_question_top))
            .child(field_label("Message:", "squash-message-label", &theme))
            .child(div().flex_none().h(px(3.0 * metrics.dialog_text_box_height.get())).mb(to_pixels(metrics.dialog_list_gap)).child(dialog_text_box(
                &self.message_field,
                "".into(),
                window,
                context,
            )))
            .child(buttons("Squash", CONFIRM_SQUASH, can_squash, &self.squash_focus, "Cancel", CANCEL_SQUASH, &self.cancel_focus, &theme));
        let give_up: DialogGiveUp = {
            let window_entity = self.window.clone();
            Rc::new(move |app| run(&window_entity, CANCEL_SQUASH, &CommandArguments::default(), app))
        };
        dialog_frame(SQUASH_TITLE.into(), &give_up, body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Opens the New Tag dialog for the form that `window` holds (GITHISTORY-060).
///
/// # Errors
///
/// Returns why no dialog may open now (OPTIONS-005).
pub(crate) fn open_new_tag_dialog(window: &Entity<GitRepositoryWindow>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
    let window = window.clone();
    ModalDialog::open(
        app,
        NEW_TAG_TITLE.into(),
        Rc::new(move |give_up_app| {
            drop(CommandDispatcher::run(CANCEL_NEW_TAG, &CommandArguments::default(), give_up_app));
        }),
        |_, measuring_app| NewTagDialogView::size(&ActiveTheme::of(measuring_app)),
        move |_, context| NewTagDialogView::new(&window, context),
    )
}

/// Opens the Squash Commits dialog for the form that `window` holds (GITHISTORY-062).
///
/// # Errors
///
/// Returns why no dialog may open now (OPTIONS-005).
pub(crate) fn open_squash_dialog(window: &Entity<GitRepositoryWindow>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
    let window = window.clone();
    ModalDialog::open(
        app,
        SQUASH_TITLE.into(),
        Rc::new(move |give_up_app| {
            drop(CommandDispatcher::run(CANCEL_SQUASH, &CommandArguments::default(), give_up_app));
        }),
        |_, measuring_app| SquashDialogView::size(&ActiveTheme::of(measuring_app)),
        move |_, context| SquashDialogView::new(&window, context),
    )
}

/// Returns the label of a field of a dialog.
fn field_label(text: &'static str, selector: &'static str, theme: &Theme) -> Div {
    div()
        .debug_selector(move || selector.to_owned())
        .flex_none()
        .h(to_pixels(theme.metrics.dialog_question_line_height))
        .mb(to_pixels(theme.metrics.dialog_list_gap))
        .truncate()
        .child(text)
}

/// Returns the box of a field of a dialog.
fn field_box(field: &Entity<TextField>, selector: &'static str, theme: &Theme, window: &Window, app: &App) -> Div {
    div().debug_selector(move || selector.to_owned()).flex_none().mb(to_pixels(theme.metrics.dialog_list_gap)).child(dialog_text_box(
        field,
        "".into(),
        window,
        app,
    ))
}

/// Returns the row of buttons of a dialog.
#[expect(clippy::too_many_arguments, reason = "the row names its two buttons and their commands")]
fn buttons(
    confirm_label: &'static str,
    confirm_command: CommandId,
    can_confirm: bool,
    confirm_focus: &FocusHandle,
    cancel_label: &'static str,
    cancel_command: CommandId,
    cancel_focus: &FocusHandle,
    theme: &Theme,
) -> Div {
    div()
        .flex_none()
        .flex()
        .justify_end()
        .gap(to_pixels(theme.metrics.dialog_button_gap))
        .pt(to_pixels(theme.metrics.dialog_button_top))
        .pb(to_pixels(theme.metrics.dialog_button_bottom))
        .child(
            DialogButton::new(confirm_label.into(), confirm_command, CommandArguments::default(), DialogButtonRole::Default, confirm_focus.clone())
                .enabled_when(can_confirm),
        )
        .child(DialogButton::new(cancel_label.into(), cancel_command, CommandArguments::default(), DialogButtonRole::Plain, cancel_focus.clone()))
}

/// Runs `command` with `arguments`, as a field or a button of the dialog does, while the window of the dialog is open.
fn run(entity: &gpui::WeakEntity<GitRepositoryWindow>, command: CommandId, arguments: &CommandArguments, app: &mut App) {
    if entity.upgrade().is_some() {
        let outcome = CommandDispatcher::run(command, arguments, app);
        tracing::debug!(?command, ?outcome, "a dialog of the Git Repository window");
    }
}
