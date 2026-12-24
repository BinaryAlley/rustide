//! The [`WordsDialog`] type: the window of the dialogs New Breakpoint Group and Edit Breakpoint Labels (BREAKPOINT-067, BREAKPOINT-069, THEMEDARK-662).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels,
    Render, Size, Styled as _, Subscription, WeakEntity, Window, div, px, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, BreakpointId, CommandDispatcher, DialogButton, DialogButtonRole, DialogGiveUp, DialogKey, ModalDialog, TextField, TextFieldEvent,
    dialog_frame, dialog_text_box, dialog_text_field_style, move_focus, outlined_check_box, to_color, to_pixels,
};

use crate::{
    breakpoints_view::BreakpointsView,
    window_commands::{CANCEL_DIALOG, CONFIRM_DIALOG, DEPEND_ON_BREAKPOINT, SET_DIALOG_TEXT},
    words_form::WordsPurpose,
};

/// The check box of the dialog New Breakpoint Group.
const DEPENDS_LABEL: &str = "Only enable when the following breakpoint is hit:";

/// The content of the dialog's window. It draws the form of the view and changes it only with the commands that agents use too.
#[derive(Debug)]
struct WordsDialog {
    /// The view that has the form.
    view: WeakEntity<BreakpointsView>,
    /// What the words become.
    purpose: WordsPurpose,
    /// The text box.
    field: Entity<TextField>,
    /// The focus of OK.
    confirm_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The subscriptions to the text box, the view and the theme.
    _subscriptions: [Subscription; 3],
}

/// Opens the dialog for `purpose` and the breakpoints `ids` of `view`. Without a main window it has no window, and the form is the whole dialog.
///
/// # Errors
///
/// Returns why no dialog may open now.
pub(crate) fn open_words_dialog(view: &Entity<BreakpointsView>, purpose: WordsPurpose, ids: Vec<BreakpointId>, app: &mut App) -> Result<(), String> {
    if view.read(app).has_form() {
        return Err("A dialog for breakpoints is open already.".to_owned());
    }
    let mut form = view.read(app).new_form(purpose, ids, app);
    let (shown, text) = (view.clone(), form.text().to_owned());
    let window = ModalDialog::open(
        app,
        purpose.title().into(),
        give_up(view.downgrade()),
        move |_, measuring_app| dialog_size(purpose, &ActiveTheme::of(measuring_app)),
        move |window, context| WordsDialog::new(&shown, purpose, &text, window, context),
    );
    form.set_window(window.map_err(|error| error.to_string())?);
    view.update(app, |this, context| this.set_form(form, context));
    Ok(())
}

impl WordsDialog {
    /// Creates the content with `text` in its box, which has the focus.
    fn new(view: &Entity<BreakpointsView>, purpose: WordsPurpose, text: &str, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new(text, style, field_context));
        window.focus(&field.focus_handle(context), context);
        let subscriptions = [
            context.subscribe(&field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.take_typed(context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.observe(view, |this, _, context| this.follow_form(context)),
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
        ];
        Self {
            view: view.downgrade(),
            purpose,
            field,
            confirm_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns the text of the form and whether OK can be pressed, or `None` once the dialog is closed.
    fn form(&self, app: &App) -> Option<(String, bool)> {
        self.view.upgrade()?.read(app).form(app).map(|form| (form.text().to_owned(), form.outcome().is_ok()))
    }

    /// Puts what was typed into the form.
    fn take_typed(&self, context: &mut Context<'_, Self>) {
        let text = self.field.read(context).text().to_owned();
        if self.form(context).is_some_and(|(known, _)| known != text) {
            run(SET_DIALOG_TEXT, &CommandArguments::default().with("text", text), context);
        }
    }

    /// Shows the text of the form in the box when a command changed it.
    fn follow_form(&self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some((text, _)) = self.form(context) else { return };
        self.field.update(context, |field, field_context| {
            if field.text() != text {
                field.set_text(&text, field_context);
            }
        });
    }

    /// Does what the key of `event` says to the dialog (QUESTION-025). It sees the keys before the box does, which keeps all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let buttons = [(&self.confirm_focus, CONFIRM_DIALOG), (&self.cancel_focus, CANCEL_DIALOG)];
        let focused_button = buttons.iter().find(|(focus_handle, _)| focus_handle.is_focused(window)).map(|(_, command)| *command);
        let key = event.keystroke.key.as_str();
        match (DialogKey::of(event), focused_button) {
            (Some(DialogKey::Confirm), button) => run(button.unwrap_or(CONFIRM_DIALOG), &CommandArguments::default(), context),
            (Some(DialogKey::Press), Some(button)) => run(button, &CommandArguments::default(), context),
            (Some(DialogKey::GiveUp), _) => run(CANCEL_DIALOG, &CommandArguments::default(), context),
            (Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)), _) => {
                let controls = [self.field.focus_handle(context), self.confirm_focus.clone(), self.cancel_focus.clone()];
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

    /// Returns the row with OK, which can be pressed when it `can_confirm`, and Cancel.
    fn render_buttons(&self, can_confirm: bool, theme: &Theme) -> Div {
        let metrics = &theme.metrics;
        let button = |label: &'static str, command, role, focus: &FocusHandle| {
            DialogButton::new(label.into(), command, CommandArguments::default(), role, focus.clone())
        };
        let row = div().flex_none().flex().justify_end().gap(to_pixels(metrics.dialog_button_gap)).pt(to_pixels(metrics.dialog_button_top));
        row.pb(to_pixels(metrics.dialog_button_bottom))
            .child(button("OK", CONFIRM_DIALOG, DialogButtonRole::Default, &self.confirm_focus).enabled_when(can_confirm))
            .child(button("Cancel", CANCEL_DIALOG, DialogButtonRole::Plain, &self.cancel_focus))
    }
}

impl Render for WordsDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let can_confirm = self.form(context).is_some_and(|(_, can_confirm)| can_confirm);
        let gap = to_pixels(metrics.dialog_list_gap);
        let words = div().flex_none().flex().items_center().gap(gap).child(div().flex_none().child(self.purpose.label()));
        let words = words.child(div().flex_1().min_w_0().child(dialog_text_box(&self.field, "".into(), window, context)));
        let check_box = (self.purpose == WordsPurpose::NewGroup).then(|| depends_row(&theme, context).mt(gap));
        let body = div()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.dialog_content_inset))
            .pt(to_pixels(metrics.dialog_question_top))
            .child(words)
            .children(check_box)
            .child(self.render_buttons(can_confirm, &theme));
        dialog_frame(self.purpose.title().into(), &give_up(self.view.clone()), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns the row with the check box that lets the group wait for a breakpoint. It is red until its command is there (AGENTS.md rule 30).
fn depends_row(theme: &Theme, app: &App) -> Div {
    let (metrics, colors) = (&theme.metrics, &theme.colors);
    let is_implemented = CommandDispatcher::is_implemented(app, DEPEND_ON_BREAKPOINT);
    let (outline, text) =
        if is_implemented { (colors.dialog_check_box_outline, colors.text_primary) } else { (colors.not_implemented_text, colors.not_implemented_text) };
    div()
        .debug_selector(|| "breakpoints-dialog-depends".to_owned())
        .flex_none()
        .flex()
        .items_center()
        .gap(to_pixels(metrics.dialog_list_gap))
        .h(to_pixels(metrics.dialog_question_line_height))
        .text_color(to_color(text))
        .child(outlined_check_box(false, "breakpoints-dialog-depends-box", (metrics.dialog_radio_size, metrics.dialog_radio_size), outline, outline))
        .child(DEPENDS_LABEL)
}

/// Returns how large the dialog for `purpose` is.
fn dialog_size(purpose: WordsPurpose, theme: &Theme) -> Size<Pixels> {
    let metrics = &theme.metrics;
    let mut parts = vec![
        metrics.dialog_title_bar_height,
        metrics.dialog_question_top,
        metrics.dialog_text_box_height,
        metrics.dialog_button_top,
        metrics.dialog_button_height,
        metrics.dialog_button_bottom,
    ];
    if purpose == WordsPurpose::NewGroup {
        parts.extend([metrics.dialog_list_gap, metrics.dialog_question_line_height]);
    }
    size(to_pixels(metrics.breakpoints_dialog_width), parts.into_iter().fold(px(0.0), |height, part| height + to_pixels(part)))
}

/// Returns what closing the window of the dialog does: Cancel.
fn give_up(view: WeakEntity<BreakpointsView>) -> DialogGiveUp {
    Rc::new(move |app| {
        if view.upgrade().is_some() {
            run(CANCEL_DIALOG, &CommandArguments::default(), app);
        }
    })
}

/// Runs `command` with `arguments`, as a control of the dialog does.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "a dialog for breakpoints");
}
