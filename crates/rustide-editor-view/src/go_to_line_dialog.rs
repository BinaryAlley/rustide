//! The [`GoToLineDialog`] type: the window of the dialog "Go To Line" (GOTOLINE-002, GOTOLINE-003).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    Size, Styled as _, Subscription, WeakEntity, Window, div, px, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, TextField, TextFieldEvent, dialog_frame,
    dialog_text_box, dialog_text_field_style, move_focus, to_pixels,
};

use crate::{
    EditorView,
    go_to_line::{CANCEL_GO_TO_LINE, CONFIRM_GO_TO_LINE, GoToLineForm, SET_LINE_TO_GO_TO},
};

/// The title (GOTOLINE-002).
const TITLE: &str = "Go To Line";

/// The content of the dialog's window. It draws the editor's [`GoToLineForm`] and changes it only with the commands that agents use too.
#[derive(Debug)]
pub(crate) struct GoToLineDialog {
    /// The editor that has the form. The dialog does not keep a closed document.
    editor: WeakEntity<EditorView>,
    /// The box for the number.
    field: Entity<TextField>,
    /// The focus of OK.
    ok_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The subscriptions to the box, the editor, its end and the theme.
    _subscriptions: [Subscription; 4],
}

impl GoToLineDialog {
    /// Opens the window for the form that `editor` gets. Without a main window there is none, and the form is the whole dialog.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005). The editor gets no form then.
    pub(crate) fn open(editor: &Entity<EditorView>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let editor = editor.clone();
        ModalDialog::open(
            app,
            TITLE.into(),
            give_up(editor.downgrade()),
            |_, measuring_app| dialog_size(&ActiveTheme::of(measuring_app)),
            move |window, context| Self::new(&editor, window, context),
        )
    }

    /// Creates the content, with the focus in the box and its number selected.
    fn new(editor: &Entity<EditorView>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let text = editor.read(context).go_to_line.as_ref().map_or_default(GoToLineForm::text).to_owned();
        let field = context.new(|field_context| TextField::new(&text, style, field_context));
        field.update(context, TextField::select_all);
        window.focus(&field.focus_handle(context), context);
        let subscriptions = [
            context.subscribe(&field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.take_typed_text(context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.observe(editor, |this, _, context| this.follow_form(context)),
            context.observe_release(editor, |_, closed_editor, context| {
                if let Some(form) = closed_editor.go_to_line.take() {
                    form.close(context);
                }
            }),
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
        ];
        Self { editor: editor.downgrade(), field, ok_focus: context.focus_handle(), cancel_focus: context.focus_handle(), _subscriptions: subscriptions }
    }

    /// Returns what the form of the editor holds, or `None` once there is none.
    fn form_text(&self, app: &App) -> Option<String> {
        Some(self.editor.upgrade()?.read(app).go_to_line.as_ref()?.text().to_owned())
    }

    /// Returns whether OK can be pressed.
    fn can_confirm(&self, app: &App) -> bool {
        self.editor.upgrade().is_some_and(|editor| editor.read(app).go_to_line.as_ref().is_some_and(GoToLineForm::can_confirm))
    }

    /// Puts what was typed in the form.
    fn take_typed_text(&self, context: &mut Context<'_, Self>) {
        let text = self.field.read(context).text().to_owned();
        if self.form_text(context).is_some_and(|held| held != text) {
            run(&self.editor, SET_LINE_TO_GO_TO, Some(text), context);
        }
    }

    /// Shows the form's text in the box when a command changed it.
    fn follow_form(&self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some(text) = self.form_text(context) else { return };
        self.field.update(context, |field, field_context| {
            if field.text() != text {
                field.set_text(&text, field_context);
            }
        });
    }

    /// Does what the key of `event` says to the dialog (QUESTION-025). It sees the keys before the box does, which keeps all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let buttons = [(&self.ok_focus, CONFIRM_GO_TO_LINE), (&self.cancel_focus, CANCEL_GO_TO_LINE)];
        let focused_button = buttons.iter().find(|(focus_handle, _)| focus_handle.is_focused(window)).map(|(_, command)| *command);
        let key = event.keystroke.key.as_str();
        match (DialogKey::of(event), focused_button) {
            (Some(DialogKey::Confirm), button) => run(&self.editor, button.unwrap_or(CONFIRM_GO_TO_LINE), None, context),
            (Some(DialogKey::Press), Some(button)) => run(&self.editor, button, None, context),
            (Some(DialogKey::GiveUp), _) => run(&self.editor, CANCEL_GO_TO_LINE, None, context),
            (Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)), _) => {
                let mut controls = vec![self.field.focus_handle(context)];
                let can_confirm = self.can_confirm(context);
                let usable = buttons.iter().filter(|(_, command)| *command != CONFIRM_GO_TO_LINE || can_confirm);
                controls.extend(usable.map(|(focus_handle, _)| (*focus_handle).clone()));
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
}

impl Render for GoToLineDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let line_count = self.editor.upgrade().map_or(0, |editor| editor.read(context).line_count());
        let label = div()
            .debug_selector(|| "go-to-line-label".to_owned())
            .flex_none()
            .h(to_pixels(metrics.dialog_question_line_height))
            .mb(to_pixels(metrics.dialog_list_gap))
            .truncate()
            .child(format!("Line number (1 - {line_count}):"));
        let button = |text: &'static str, command: CommandId, role: DialogButtonRole, focus_handle: &FocusHandle| {
            let editor = self.editor.clone();
            DialogButton::new(text.into(), command, CommandArguments::default(), role, focus_handle.clone())
                .pressed_by(move |_, press_app| run(&editor, command, None, press_app))
        };
        let buttons = div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(to_pixels(metrics.dialog_button_gap))
            .pt(to_pixels(metrics.dialog_button_top))
            .pb(to_pixels(metrics.dialog_button_bottom))
            .child(button("OK", CONFIRM_GO_TO_LINE, DialogButtonRole::Default, &self.ok_focus).enabled_when(self.can_confirm(context)))
            .child(button("Cancel", CANCEL_GO_TO_LINE, DialogButtonRole::Plain, &self.cancel_focus));
        let body = div()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.dialog_content_inset))
            .pt(to_pixels(metrics.dialog_question_top))
            .child(label)
            .child(dialog_text_box(&self.field, "".into(), window, context).flex_none())
            .child(buttons);
        dialog_frame(TITLE.into(), &give_up(self.editor.clone()), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns what closing the window of the dialog of `editor` does.
fn give_up(editor: WeakEntity<EditorView>) -> DialogGiveUp {
    Rc::new(move |app| run(&editor, CANCEL_GO_TO_LINE, None, app))
}

/// Runs `command` for the document of `editor`, as a button of the dialog does, with `text` for the box if there is one.
fn run(editor: &WeakEntity<EditorView>, command: CommandId, text: Option<String>, app: &mut App) {
    let Some(view) = editor.upgrade() else { return };
    let arguments = CommandArguments::default().with("path", view.read(app).file_path().to_string_lossy());
    let arguments = if let Some(text) = text { arguments.with("text", text) } else { arguments };
    let outcome = CommandDispatcher::run(command, &arguments, app);
    tracing::debug!(%command, ?outcome, "the dialog for a line number");
}

/// Returns how large the dialog is.
fn dialog_size(theme: &Theme) -> Size<Pixels> {
    let metrics = &theme.metrics;
    let parts = [
        metrics.dialog_title_bar_height,
        metrics.dialog_question_top,
        metrics.dialog_question_line_height,
        metrics.dialog_list_gap,
        metrics.dialog_text_box_height,
        metrics.dialog_button_top,
        metrics.dialog_button_height,
        metrics.dialog_button_bottom,
    ];
    size(to_pixels(metrics.go_to_line_dialog_width), parts.into_iter().fold(px(0.0), |height, part| height + to_pixels(part)))
}
