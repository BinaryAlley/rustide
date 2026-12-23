//! The [`NewItemDialog`] type: the window of the dialog "Add New Item" (FILEOP-020 to FILEOP-025).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels,
    Render, Size, Styled as _, Subscription, Window, div, px, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DialogButton, DialogButtonRole, DialogError, DialogGiveUp, DialogKey, ModalDialog, TextField, TextFieldEvent, dialog_frame,
    dialog_text_box, dialog_text_field_style, move_focus, shorten_in_middle, text_width, to_pixels,
};

use crate::{
    SolutionExplorer,
    explorer_commands::{CANCEL_NEW_ITEM, CONFIRM_NEW_ITEM, SET_NEW_ITEM_NAME, SHOW_ALL_TEMPLATES},
    new_item_form::NewItemForm,
};

/// The title (FILEOP-021).
const TITLE: &str = "Add New Item";

/// What the empty box shows as an example of what can be typed (FILEOP-022).
const EXAMPLE: &str = "Order.cs, Data/Order.json or Data/";

/// The content of the dialog's window. It draws the explorer's [`NewItemForm`] and changes it only with the commands that agents use too.
#[derive(Debug)]
pub(crate) struct NewItemDialog {
    /// The explorer that has the form.
    explorer: Entity<SolutionExplorer>,
    /// The box for the name.
    field: Entity<TextField>,
    /// The focus of Show All Templates.
    templates_focus: FocusHandle,
    /// The focus of Add.
    add_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The subscriptions to the box, the form and the theme.
    _subscriptions: [Subscription; 3],
}

impl NewItemDialog {
    /// Opens the window for the form that `explorer` gets. Without a main window there is none, and the form is the whole dialog.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005). The explorer gets no form then.
    pub(crate) fn open(explorer: &Entity<SolutionExplorer>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let explorer = explorer.clone();
        ModalDialog::open(
            app,
            TITLE.into(),
            give_up(),
            |_, measuring_app| dialog_size(&ActiveTheme::of(measuring_app)),
            move |window, context| Self::new(explorer, window, context),
        )
    }

    /// Creates the content, with the focus in the box and the name without its extension selected (FILEOP-022).
    fn new(explorer: Entity<SolutionExplorer>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new("", style, field_context));
        window.focus(&field.focus_handle(context), context);
        let subscriptions = [
            context.subscribe(&field, |this, _, event: &TextFieldEvent, context| match event {
                TextFieldEvent::Changed => this.take_typed_name(context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.observe(&explorer, |this, _, context| this.follow_form(context)),
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
        ];
        let dialog = Self {
            explorer,
            field,
            templates_focus: context.focus_handle(),
            add_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        };
        dialog.follow_form(context);
        dialog
    }

    /// Puts what was typed in the form.
    fn take_typed_name(&self, context: &mut Context<'_, Self>) {
        let name = self.field.read(context).text().to_owned();
        if self.explorer.read(context).new_item.as_ref().is_some_and(|form| form.name() != name) {
            run(SET_NEW_ITEM_NAME, &CommandArguments::default().with("name", name), context);
        }
    }

    /// Shows the form's name in the box when a command changed it.
    fn follow_form(&self, context: &mut Context<'_, Self>) {
        context.notify();
        let Some(form) = &self.explorer.read(context).new_item else { return };
        let name = form.name().to_owned();
        let selected = form.holds_first_name().then(|| form.first_name_stem());
        self.field.update(context, |field, field_context| {
            if field.text() != name {
                field.set_text(&name, field_context);
                if let Some(end) = selected {
                    field.select_range(0..end, field_context);
                }
            }
        });
    }

    /// Does what the key of `event` says to the dialog (QUESTION-025). It sees the keys before the box does, which keeps all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let buttons = [(&self.templates_focus, SHOW_ALL_TEMPLATES), (&self.add_focus, CONFIRM_NEW_ITEM), (&self.cancel_focus, CANCEL_NEW_ITEM)];
        let focused_button = buttons.iter().find(|(focus_handle, _)| focus_handle.is_focused(window)).map(|(_, command)| *command);
        let key = event.keystroke.key.as_str();
        match (DialogKey::of(event), focused_button) {
            (Some(DialogKey::Confirm), button) => run(button.unwrap_or(CONFIRM_NEW_ITEM), &CommandArguments::default(), context),
            (Some(DialogKey::Press), Some(button)) => run(button, &CommandArguments::default(), context),
            (Some(DialogKey::GiveUp), _) => self.escape(context),
            (Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)), _) => {
                let mut controls = vec![self.field.focus_handle(context)];
                let usable = buttons.iter().filter(|(_, command)| *command != CONFIRM_NEW_ITEM || CommandDispatcher::is_enabled(context, CONFIRM_NEW_ITEM));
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

    /// Does what Esc does: it empties the box while that holds the dialog's own name, so that another kind of name can be typed, and otherwise closes the
    /// dialog (FILEOP-022).
    fn escape(&self, context: &mut Context<'_, Self>) {
        let holds_first_name = self.explorer.read(context).new_item.as_ref().is_some_and(|form| form.holds_first_name() && !form.name().is_empty());
        if holds_first_name {
            run(SET_NEW_ITEM_NAME, &CommandArguments::default().with("name", ""), context);
        } else {
            run(CANCEL_NEW_ITEM, &CommandArguments::default(), context);
        }
    }

    /// Returns the row with the folder, shortened in its middle so that the box keeps its width, and the box (FILEOP-021).
    fn render_name(&self, theme: &Theme, window: &Window, context: &Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let folder = self.explorer.read(context).new_item.as_ref().map_or_default(|form| form.place().text());
        let gap = to_pixels(metrics.new_item_folder_gap);
        let room = content_width(theme) - gap - to_pixels(metrics.new_item_name_minimum_width);
        let shown = shorten_in_middle(&folder, room.into(), |text| text_width(window, theme, text).ceil().into());
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(gap)
            .child(div().debug_selector(|| "new-item-folder".to_owned()).flex_none().whitespace_nowrap().child(shown))
            .child(dialog_text_box(&self.field, EXAMPLE.into(), window, context).flex_1().min_w_0())
    }

    /// Returns the row of buttons: one at the left, and those that close the dialog at the right.
    fn render_buttons(&self, theme: &Theme) -> Div {
        let metrics = &theme.metrics;
        let button = |label: &'static str, command: CommandId, role: DialogButtonRole, focus_handle: &FocusHandle| {
            DialogButton::new(label.into(), command, CommandArguments::default(), role, focus_handle.clone())
        };
        div()
            .flex_none()
            .flex()
            .gap(to_pixels(metrics.dialog_button_gap))
            .pt(to_pixels(metrics.dialog_button_top))
            .pb(to_pixels(metrics.dialog_button_bottom))
            .child(button("Show All Templates", SHOW_ALL_TEMPLATES, DialogButtonRole::Plain, &self.templates_focus))
            .child(div().flex_1())
            .child(button("Add", CONFIRM_NEW_ITEM, DialogButtonRole::Default, &self.add_focus))
            .child(button("Cancel", CANCEL_NEW_ITEM, DialogButtonRole::Plain, &self.cancel_focus))
    }
}

impl Render for NewItemDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let message = self.explorer.read(context).new_item.as_ref().and_then(NewItemForm::message).unwrap_or_default().to_owned();
        let message_line = div()
            .debug_selector(|| "new-item-message".to_owned())
            .flex_none()
            .h(to_pixels(metrics.dialog_question_line_height))
            .mt(to_pixels(metrics.dialog_list_gap))
            .truncate()
            .child(message);
        let body = div()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.dialog_content_inset))
            .pt(to_pixels(metrics.dialog_question_top))
            .child(self.render_name(&theme, window, context))
            .child(message_line)
            .child(self.render_buttons(&theme));
        dialog_frame(TITLE.into(), &give_up(), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns what closing the window does.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run(CANCEL_NEW_ITEM, &CommandArguments::default(), app))
}

/// Runs `command` with `arguments`, as a button of the dialog does.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "the dialog for a new item");
}

/// Returns how wide what is inside the dialog can be.
fn content_width(theme: &Theme) -> Pixels {
    px(2.0_f32.mul_add(-theme.metrics.dialog_content_inset.get(), theme.metrics.new_item_dialog_width.get()))
}

/// Returns how large the dialog is.
fn dialog_size(theme: &Theme) -> Size<Pixels> {
    let metrics = &theme.metrics;
    let parts = [
        metrics.dialog_title_bar_height,
        metrics.dialog_question_top,
        metrics.dialog_text_box_height,
        metrics.dialog_list_gap,
        metrics.dialog_question_line_height,
        metrics.dialog_button_top,
        metrics.dialog_button_height,
        metrics.dialog_button_bottom,
    ];
    size(to_pixels(metrics.new_item_dialog_width), parts.into_iter().fold(px(0.0), |height, part| height + to_pixels(part)))
}
