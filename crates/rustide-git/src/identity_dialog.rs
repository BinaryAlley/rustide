//! The [`IdentityDialog`] type: the window of the dialog that asks for the name and e-mail address of commits (GITBASE-043).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, ClickEvent, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, ParentElement as _, Pixels, Render, SharedString, Size, Stateful, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity,
    Window, div, px, size, transparent_black,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, TextField, TextFieldEvent, dialog_frame,
    dialog_text_box, dialog_text_field_style, move_focus, radio_button, to_color, to_pixels,
};

use crate::{
    GitService, IdentityScope,
    identity::{CANCEL_IDENTITY, CONFIRM_IDENTITY, SET_IDENTITY_EMAIL, SET_IDENTITY_NAME, SET_IDENTITY_SCOPE},
};

/// The title (GITBASE-043).
const TITLE: &str = "Set Name and E-mail Address";

/// The content of the dialog's window. It draws the service's identity form and changes it only with the commands that agents use too.
#[derive(Debug)]
pub(crate) struct IdentityDialog {
    /// The Git service that has the form. The dialog does not keep a closed service.
    service: WeakEntity<GitService>,
    /// The box for the name.
    name_field: Entity<TextField>,
    /// The box for the e-mail address.
    email_field: Entity<TextField>,
    /// The focus of the choice For all repositories.
    all_focus: FocusHandle,
    /// The focus of the choice For this repository only.
    repository_focus: FocusHandle,
    /// The focus of Save and Commit.
    save_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The subscriptions to the boxes, the service and the theme.
    _subscriptions: [Subscription; 5],
}

impl IdentityDialog {
    /// Opens the window for the form that `service` gets. Without a main window there is none, and the form is the whole dialog.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005). The service gets no form then.
    pub(crate) fn open(service: &Entity<GitService>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let service = service.clone();
        ModalDialog::open(
            app,
            TITLE.into(),
            give_up(service.downgrade()),
            |_, measuring_app| dialog_size(&ActiveTheme::of(measuring_app)),
            move |window, context| Self::new(&service, window, context),
        )
    }

    /// Creates the content, with the focus in the box for the name.
    fn new(service: &Entity<GitService>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let (name, email) =
            service.read(context).identity.form.as_ref().map_or((String::new(), String::new()), |form| (form.name().to_owned(), form.email().to_owned()));
        let name_field = context.new(|field_context| TextField::new(&name, style, field_context));
        let email_field = context.new(|field_context| TextField::new(&email, style, field_context));
        window.focus(&name_field.focus_handle(context), context);
        let subscriptions = [
            context.subscribe(&name_field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.take_typed_name(context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.subscribe(&email_field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.take_typed_email(context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.observe(service, |this, _, context| this.follow_form(context)),
            context.observe_release(service, |_, closed_service, context| {
                if let Some(form) = closed_service.identity.form.take() {
                    form.close(context);
                }
            }),
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
        ];
        Self {
            service: service.downgrade(),
            name_field,
            email_field,
            all_focus: context.focus_handle(),
            repository_focus: context.focus_handle(),
            save_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns what the form holds, or `None` once the dialog is closed.
    fn form_fields(&self, app: &App) -> Option<(String, String)> {
        let service = self.service.upgrade()?;
        let service = service.read(app);
        service.identity.form.as_ref().map(|form| (form.name().to_owned(), form.email().to_owned()))
    }

    /// Returns the scope that is chosen and whether Save and Commit can be pressed, or the choices of a closed dialog.
    fn form_choice(&self, app: &App) -> (IdentityScope, bool) {
        let Some(service) = self.service.upgrade() else { return (IdentityScope::AllRepositories, false) };
        let service = service.read(app);
        service.identity.form.as_ref().map_or((IdentityScope::AllRepositories, false), |form| (form.scope(), form.check_can_save().is_ok()))
    }

    /// Puts what was typed in the box of the name into the form.
    fn take_typed_name(&self, context: &mut Context<'_, Self>) {
        let text = self.name_field.read(context).text().to_owned();
        if self.form_fields(context).is_some_and(|(name, _)| name != text) {
            let arguments = CommandArguments::default().with("name", text);
            run(&self.service, SET_IDENTITY_NAME, &arguments, context);
        }
    }

    /// Puts what was typed in the box of the e-mail address into the form.
    fn take_typed_email(&self, context: &mut Context<'_, Self>) {
        let text = self.email_field.read(context).text().to_owned();
        if self.form_fields(context).is_some_and(|(_, email)| email != text) {
            let arguments = CommandArguments::default().with("email", text);
            run(&self.service, SET_IDENTITY_EMAIL, &arguments, context);
        }
    }

    /// Shows the form in the boxes when a command changed it.
    fn follow_form(&self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some((name, email)) = self.form_fields(context) else { return };
        self.name_field.update(context, |field, field_context| {
            if field.text() != name.as_str() {
                field.set_text(&name, field_context);
            }
        });
        self.email_field.update(context, |field, field_context| {
            if field.text() != email.as_str() {
                field.set_text(&email, field_context);
            }
        });
    }

    /// Does what the key of `event` says to the dialog (QUESTION-025). It sees the keys before the boxes do, which keeps all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let buttons = [(&self.save_focus, CONFIRM_IDENTITY), (&self.cancel_focus, CANCEL_IDENTITY)];
        let focused_button = buttons.iter().find(|(focus_handle, _)| focus_handle.is_focused(window)).map(|(_, command)| *command);
        let key = event.keystroke.key.as_str();
        let choose = |scope: IdentityScope| CommandArguments::default().with("scope", scope.name());
        match (DialogKey::of(event), focused_button) {
            (Some(DialogKey::Confirm), button) => run(&self.service, button.unwrap_or(CONFIRM_IDENTITY), &CommandArguments::default(), context),
            (Some(DialogKey::Press), Some(button)) => run(&self.service, button, &CommandArguments::default(), context),
            (Some(DialogKey::Press), None) if self.all_focus.is_focused(window) => {
                let arguments = choose(IdentityScope::AllRepositories);
                run(&self.service, SET_IDENTITY_SCOPE, &arguments, context);
            }
            (Some(DialogKey::Press), None) if self.repository_focus.is_focused(window) => {
                let arguments = choose(IdentityScope::ThisRepository);
                run(&self.service, SET_IDENTITY_SCOPE, &arguments, context);
            }
            (Some(DialogKey::GiveUp), _) => run(&self.service, CANCEL_IDENTITY, &CommandArguments::default(), context),
            (Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)), _) => {
                let controls = [
                    self.name_field.focus_handle(context),
                    self.email_field.focus_handle(context),
                    self.all_focus.clone(),
                    self.repository_focus.clone(),
                    self.save_focus.clone(),
                    self.cancel_focus.clone(),
                ];
                move_focus(&controls, direction == DialogKey::NextControl, window, context);
            }
            (None, Some(_)) if ["left", "right"].contains(&key) && !event.keystroke.modifiers.modified() => {
                move_focus(&buttons.map(|(focus_handle, _)| focus_handle.clone()), key == "right", window, context);
            }
            // A key that is held down since before the dialog opened is none of its keys.
            (None, None) if ["enter", "escape"].contains(&key) => {}
            (None | Some(DialogKey::Press), None) => return,
            // A button does not take any other key, and nothing behind it may either.
            (None, Some(_)) => {}
        }
        context.stop_propagation();
        context.notify();
    }

    /// Returns the row with Save and Commit and Cancel (GITBASE-043).
    fn render_buttons(&self, can_save: bool, theme: &Theme) -> Div {
        let metrics = &theme.metrics;
        let save =
            DialogButton::new("Save and Commit".into(), CONFIRM_IDENTITY, CommandArguments::default(), DialogButtonRole::Default, self.save_focus.clone())
                .enabled_when(can_save);
        let cancel = DialogButton::new("Cancel".into(), CANCEL_IDENTITY, CommandArguments::default(), DialogButtonRole::Plain, self.cancel_focus.clone());
        div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(to_pixels(metrics.dialog_button_gap))
            .pt(to_pixels(metrics.dialog_button_top))
            .pb(to_pixels(metrics.dialog_button_bottom))
            .child(save)
            .child(cancel)
    }
}

impl Render for IdentityDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let gap = to_pixels(metrics.dialog_list_gap);
        let (scope, can_save) = self.form_choice(context);
        let label = |text: &'static str, selector: &'static str| {
            div().debug_selector(move || selector.to_owned()).flex_none().h(to_pixels(metrics.dialog_question_line_height)).mb(gap).truncate().child(text)
        };
        let body = div()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.dialog_content_inset))
            .pt(to_pixels(metrics.dialog_question_top))
            .child(label("User name", "identity-name-label"))
            .child(field_box(&self.name_field, "identity-name-box", &theme, window, context))
            .child(label("Email", "identity-email-label"))
            .child(field_box(&self.email_field, "identity-email-box", &theme, window, context))
            .child(choice_row(IdentityScope::AllRepositories, scope == IdentityScope::AllRepositories, &self.all_focus, &theme, window, context).mb(gap))
            .child(choice_row(IdentityScope::ThisRepository, scope == IdentityScope::ThisRepository, &self.repository_focus, &theme, window, context))
            .child(self.render_buttons(can_save, &theme));
        dialog_frame(TITLE.into(), &give_up(self.service.clone()), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns the box for `field` with the debug selector `selector`, with the gap below it (GITBASE-043).
fn field_box(field: &Entity<TextField>, selector: &'static str, theme: &Theme, window: &Window, app: &App) -> Div {
    div().debug_selector(move || selector.to_owned()).flex_none().mb(to_pixels(theme.metrics.dialog_list_gap)).child(dialog_text_box(
        field,
        "".into(),
        window,
        app,
    ))
}

/// Returns the row of the choice `choice`, which chooses it when clicked (GITBASE-043).
fn choice_row(
    choice: IdentityScope,
    is_chosen: bool,
    focus: &FocusHandle,
    theme: &Theme,
    window: &Window,
    context: &Context<'_, IdentityDialog>,
) -> Stateful<Div> {
    let (selector, label) = match choice {
        IdentityScope::AllRepositories => ("identity-scope-all", "For all repositories"),
        IdentityScope::ThisRepository => ("identity-scope-repository", "For this repository only"),
    };
    let radio_name = SharedString::from(format!("{selector}-radio"));
    let colors = &theme.colors;
    let border = if focus.is_focused(window) { to_color(colors.focus_outline) } else { transparent_black() };
    let focus_for_down = focus.clone();
    div()
        .id(selector)
        .debug_selector(move || selector.to_owned())
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(to_pixels(theme.metrics.dialog_list_gap))
        .h(to_pixels(theme.metrics.dialog_question_line_height))
        .border_1()
        .border_color(border)
        .track_focus(focus)
        .on_mouse_down(
            MouseButton::Left,
            context.listener(move |_: &mut IdentityDialog, _: &MouseDownEvent, down_window: &mut Window, down_context: &mut Context<'_, IdentityDialog>| {
                down_window.focus(&focus_for_down, down_context);
            }),
        )
        .on_click(context.listener(move |this: &mut IdentityDialog, _: &ClickEvent, _: &mut Window, click_context: &mut Context<'_, IdentityDialog>| {
            let arguments = CommandArguments::default().with("scope", choice.name());
            run(&this.service, SET_IDENTITY_SCOPE, &arguments, click_context);
        }))
        .child(radio_button(is_chosen, &radio_name, theme.metrics.dialog_radio_size, colors.dialog_check_box_outline, colors.dialog_check_box_mark))
        .child(label)
}

/// Returns what closing the window of the dialog does: Cancel (GITBASE-043).
fn give_up(service: WeakEntity<GitService>) -> DialogGiveUp {
    Rc::new(move |app| run(&service, CANCEL_IDENTITY, &CommandArguments::default(), app))
}

/// Runs `command` for the dialog of `service`, as a button of the dialog does, with `arguments`.
fn run(service: &WeakEntity<GitService>, command: CommandId, arguments: &CommandArguments, app: &mut App) {
    if service.upgrade().is_none() {
        return;
    }
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "the dialog for the name and e-mail address");
}

/// Returns how large the dialog is (GITBASE-043).
fn dialog_size(theme: &Theme) -> Size<Pixels> {
    let metrics = &theme.metrics;
    let gap = metrics.dialog_list_gap;
    let parts = [
        metrics.dialog_title_bar_height,
        metrics.dialog_question_top,
        metrics.dialog_question_line_height,
        gap,
        metrics.dialog_text_box_height,
        gap,
        metrics.dialog_question_line_height,
        gap,
        metrics.dialog_text_box_height,
        gap,
        metrics.dialog_question_line_height,
        gap,
        metrics.dialog_question_line_height,
        metrics.dialog_button_top,
        metrics.dialog_button_height,
        metrics.dialog_button_bottom,
    ];
    size(to_pixels(metrics.identity_dialog_width), parts.into_iter().fold(px(0.0), |height, part| height + to_pixels(part)))
}
