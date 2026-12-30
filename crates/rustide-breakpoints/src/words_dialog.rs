//! The [`WordsDialog`] type: the window of the dialogs New Breakpoint Group and Edit breakpoint labels (BREAKPOINT-067, BREAKPOINT-069, THEMEDARK-662,
//! THEMEDARK-663).

use std::{ops::Range, rc::Rc};

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton,
    ParentElement as _, Pixels, Render, Size, Styled as _, Subscription, WeakEntity, Window, div, px, size, uniform_list,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, BreakpointId, CommandDispatcher, DialogButton, DialogButtonRole, DialogGiveUp, DialogKey, ModalDialog, Scrolled as _, TextField,
    TextFieldEvent, dialog_frame, dialog_text_box, dialog_text_field_style, mixed_check_box, move_focus, outlined_check_box, to_color, to_pixels,
};

use crate::{
    breakpoints_view::BreakpointsView,
    label_row::{LabelCheck, LabelRow},
    labels_list::LabelsList,
    window_commands::{ADD_DIALOG_LABEL, CANCEL_DIALOG, CONFIRM_DIALOG, DEPEND_ON_BREAKPOINT, SET_DIALOG_TEXT, TOGGLE_DIALOG_LABEL},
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
    /// The list of the labels, which the dialog for a new group does not show.
    labels: LabelsList,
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
            context.observe_in(view, window, |this, _, window, context| this.follow_form(window, context)),
            context.observe_global::<ActiveTheme>(|_, context| context.notify()),
        ];
        Self {
            view: view.downgrade(),
            purpose,
            field,
            labels: LabelsList::new(context),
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

    /// Shows the text of the form in the box when a command changed it. Once Add has emptied the box, it is dimmed, and the box has the keyboard again
    /// (BREAKPOINT-069).
    fn follow_form(&self, window: &mut Window, context: &mut Context<'_, Self>) {
        context.notify();
        let Some((text, _)) = self.form(context) else { return };
        if text.is_empty() && self.labels.add_focus().is_focused(window) {
            window.focus(&self.field.focus_handle(context), context);
        }
        self.field.update(context, |field, field_context| {
            if field.text() != text {
                field.set_text(&text, field_context);
            }
        });
    }

    /// Does what the key of `event` says to the dialog (QUESTION-025). It sees the keys before the box does, which keeps all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.labels.is_focused(window) && self.press_key_in_list(event, context) {
            context.stop_propagation();
            context.notify();
            return;
        }
        let add_focus = self.labels.add_focus().clone();
        let buttons = [(&self.confirm_focus, CONFIRM_DIALOG), (&self.cancel_focus, CANCEL_DIALOG)];
        let focused_button =
            buttons.iter().chain([&(&add_focus, ADD_DIALOG_LABEL)]).find(|(focus_handle, _)| focus_handle.is_focused(window)).map(|(_, command)| *command);
        let key = event.keystroke.key.as_str();
        match (DialogKey::of(event), focused_button) {
            (Some(DialogKey::Confirm), button) => run(button.unwrap_or(CONFIRM_DIALOG), &CommandArguments::default(), context),
            (Some(DialogKey::Press), Some(button)) => run(button, &CommandArguments::default(), context),
            (Some(DialogKey::GiveUp), _) => run(CANCEL_DIALOG, &CommandArguments::default(), context),
            (Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)), _) => {
                let list = match self.purpose {
                    WordsPurpose::NewGroup => Vec::new(),
                    WordsPurpose::Labels => {
                        let can_add = CommandDispatcher::is_enabled(context, ADD_DIALOG_LABEL);
                        can_add.then(|| add_focus.clone()).into_iter().chain([self.labels.focus().clone()]).collect()
                    }
                };
                let answers = [self.confirm_focus.clone(), self.cancel_focus.clone()];
                let controls: Vec<FocusHandle> = [self.field.focus_handle(context)].into_iter().chain(list).chain(answers).collect();
                move_focus(&controls, direction == DialogKey::NextControl, window, context);
            }
            (None, Some(button)) if button != ADD_DIALOG_LABEL && ["left", "right"].contains(&key) && !event.keystroke.modifiers.modified() => {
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

    /// Does what the key of `event` says to the list of labels, which has the focus: the arrow keys, Home and End choose a row, and Space turns its check box
    /// around. Returns whether it was such a key.
    fn press_key_in_list(&mut self, event: &KeyDownEvent, context: &mut Context<'_, Self>) -> bool {
        let Some(view) = self.view.upgrade() else { return false };
        let Some(form) = view.read(context).form(context) else { return false };
        if DialogKey::of(event) == Some(DialogKey::Press) {
            if let Some(row) = form.labels().get(self.labels.chosen()) {
                let label = row.label().to_owned();
                toggle_label(&label, context);
            }
            return true;
        }
        let count = form.labels().len();
        !event.keystroke.modifiers.modified() && self.labels.press_key(&event.keystroke.key, count)
    }

    /// Returns the parts of the dialog for labels above its buttons: the box with Add, and the list.
    fn render_labels(&self, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Div {
        let metrics = &theme.metrics;
        let gap = to_pixels(metrics.dialog_list_gap);
        let can_add = CommandDispatcher::is_enabled(context, ADD_DIALOG_LABEL);
        let add = DialogButton::new("Add".into(), ADD_DIALOG_LABEL, CommandArguments::default(), DialogButtonRole::Plain, self.labels.add_focus().clone());
        let add = add.with_size(metrics.breakpoint_labels_add_width, metrics.dialog_text_box_height).enabled_when(can_add);
        let count = self.view.upgrade().and_then(|view| view.read(context).form(context).map(|form| form.labels().len())).unwrap_or_default();
        let caption = |text: &'static str| div().flex_none().h(to_pixels(metrics.dialog_question_line_height)).child(text);
        let text_box = div().flex_1().min_w_0().child(dialog_text_box(&self.field, "".into(), window, context));
        div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(gap)
            .child(caption(self.purpose.label()))
            .child(div().flex_none().flex().items_center().gap(gap).child(text_box).child(add))
            .child(caption("Existing labels:"))
            .child(self.render_list(count, theme, window, context))
    }

    /// Returns the list of the `count` labels, of which only those in view are drawn.
    fn render_list(&self, count: usize, theme: &Theme, window: &Window, context: &mut Context<'_, Self>) -> Div {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let is_focused = self.labels.is_focused(window);
        let rows = uniform_list(
            "breakpoints-dialog-label-rows",
            count,
            context.processor(move |this, range: Range<usize>, _, row_context| {
                let row_theme = ActiveTheme::of(row_context);
                let Some(view) = this.view.upgrade() else { return Vec::new() };
                let Some(form) = view.read(row_context).form(row_context) else { return Vec::new() };
                let shown = form.labels().get(range.clone()).unwrap_or_default();
                range.zip(shown).map(|(index, row)| this.render_label(index, row, is_focused, &row_theme, row_context)).collect::<Vec<_>>()
            }),
        );
        let (scroll, bar) = self.labels.scrolling();
        let base = scroll.0.borrow().base_handle.clone();
        let is_bar_shown = bar.is_needed(&base);
        div()
            .debug_selector(|| "breakpoints-dialog-labels".to_owned())
            .track_focus(self.labels.focus())
            .relative()
            .flex_none()
            .h(to_pixels(metrics.breakpoint_labels_list_height))
            .flex()
            .border_1()
            .border_color(to_color(if is_focused { colors.focus_outline } else { colors.dialog_text_box_border }))
            .bg(to_color(colors.dialog_text_box_fill))
            .child(rows.track_scroll(scroll).flex_1().min_w_0().h_full())
            .child(bar.keep_in_step(&base, is_bar_shown, context))
            .children(is_bar_shown.then(|| {
                bar.render(
                    &base.with_rows_of(to_pixels(metrics.tree_row_height)),
                    "breakpoints-dialog-labels-scroll-bar",
                    |dialog: &mut Self| dialog.labels.bar(),
                    theme,
                    context,
                )
            }))
    }

    /// Returns the row of the label `row` at `index` in the list, which `is_focused` when it has the keyboard.
    fn render_label(&self, index: usize, row: &LabelRow, is_focused: bool, theme: &Theme, context: &Context<'_, Self>) -> AnyElement {
        let (colors, metrics) = (&theme.colors, &theme.metrics);
        let name = format!("breakpoints-dialog-label-{index}");
        let square = (metrics.list_check_box_size, metrics.list_check_box_size);
        let (outline, mark) = (colors.dialog_check_box_outline, colors.dialog_check_box_mark);
        let check_box = match row.check() {
            LabelCheck::On => outlined_check_box(true, format!("{name}-on"), square, outline, mark),
            LabelCheck::Off => outlined_check_box(false, format!("{name}-off"), square, outline, mark),
            LabelCheck::Some => mixed_check_box(format!("{name}-some"), square, outline, mark),
        };
        let (label, check_selector) = (row.label().to_owned(), format!("{name}-check"));
        let check_area = div().debug_selector(move || check_selector).flex_none().child(check_box);
        let line = div()
            .debug_selector(move || name)
            .h(to_pixels(metrics.tree_row_height))
            .w_full()
            .flex()
            .items_center()
            .gap(to_pixels(metrics.list_check_box_gap))
            .px(to_pixels(metrics.list_cell_inset))
            .on_mouse_down(
                MouseButton::Left,
                context.listener(move |this, _, _, press_context| {
                    this.labels.choose(index);
                    press_context.notify();
                }),
            )
            .child(check_area.on_mouse_down(MouseButton::Left, move |_, _, app| toggle_label(&label, app)))
            .child(div().min_w_0().truncate().child(row.label().to_owned()));
        let is_chosen = is_focused && self.labels.chosen() == index;
        if is_chosen { line.bg(to_color(colors.highlight_fill)).into_any_element() } else { line.into_any_element() }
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
        if self.purpose == WordsPurpose::Labels {
            let inset = to_pixels(metrics.breakpoint_labels_inset);
            let body = div().flex().flex_col().px(inset).pt(inset).child(self.render_labels(&theme, window, context));
            let body = body.child(self.render_buttons(can_confirm, &theme).pb(inset));
            let frame = dialog_frame(self.purpose.title().into(), &give_up(self.view.clone()), body, window, context);
            return frame.capture_key_down(context.listener(Self::press_key));
        }
        let gap = to_pixels(metrics.dialog_list_gap);
        let words = div().flex_none().flex().items_center().gap(gap).child(div().flex_none().child(self.purpose.label()));
        let words = words.child(div().flex_1().min_w_0().child(dialog_text_box(&self.field, "".into(), window, context)));
        let check_box = depends_row(&theme, context).mt(gap);
        let body = div()
            .flex()
            .flex_col()
            .px(to_pixels(metrics.dialog_content_inset))
            .pt(to_pixels(metrics.dialog_question_top))
            .child(words)
            .child(check_box)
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
    let shared = [metrics.dialog_title_bar_height, metrics.dialog_text_box_height, metrics.dialog_button_top, metrics.dialog_button_height];
    let (width, parts) = match purpose {
        WordsPurpose::NewGroup => {
            let around = [metrics.dialog_question_top, metrics.dialog_button_bottom];
            (metrics.breakpoints_dialog_width, [around.as_slice(), &[metrics.dialog_list_gap, metrics.dialog_question_line_height]].concat())
        }
        WordsPurpose::Labels => {
            let captions = [metrics.dialog_question_line_height; 2];
            let around = [metrics.breakpoint_labels_inset, metrics.breakpoint_labels_inset, metrics.breakpoint_labels_list_height];
            (metrics.breakpoint_labels_dialog_width, [captions.as_slice(), &around, &[metrics.dialog_list_gap; 3]].concat())
        }
    };
    size(to_pixels(width), shared.into_iter().chain(parts).fold(px(0.0), |height, part| height + to_pixels(part)))
}

/// Returns what closing the window of the dialog does: Cancel.
fn give_up(view: WeakEntity<BreakpointsView>) -> DialogGiveUp {
    Rc::new(move |app| {
        if view.upgrade().is_some() {
            run(CANCEL_DIALOG, &CommandArguments::default(), app);
        }
    })
}

/// Turns the check box of `label` around.
fn toggle_label(label: &str, app: &mut App) {
    run(TOGGLE_DIALOG_LABEL, &CommandArguments::default().with("label", label), app);
}

/// Runs `command` with `arguments`, as a control of the dialog does.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "a dialog for breakpoints");
}
