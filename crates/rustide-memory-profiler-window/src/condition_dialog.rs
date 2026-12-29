//! The [`ConditionDialog`] type: the window of the dialog Snapshot on Condition (MEMPROF-026).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels,
    Render, Size, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div, px, size,
};
use rustide_commands::CommandArguments;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DialogButton, DialogButtonRole, DialogGiveUp, DialogKey, ModalDialog, TextField, TextFieldEvent, dialog_frame, dialog_text_box,
    dialog_text_field_style, move_focus, outlined_check_box, to_color, to_pixels,
};

use crate::{
    condition_commands::{CANCEL_CONDITION, SET_CONDITION, START_CONDITION},
    condition_form::ConditionForm,
    memory_analysis::MemoryAnalysis,
    profiler_commands::run_later,
    snapshot_condition::ConditionKind,
};

/// The title of the dialog.
const TITLE: &str = "Snapshot on Condition";

/// The content of the dialog's window. It draws the form of the analysis and changes it only with the commands that agents use too.
#[derive(Debug)]
struct ConditionDialog {
    /// What has the form.
    analysis: WeakEntity<MemoryAnalysis>,
    /// The boxes for the numbers, in the order of [`ConditionKind::ALL`].
    fields: Vec<(ConditionKind, Entity<TextField>)>,
    /// The focus of Start.
    start_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The subscriptions to the boxes, the analysis and the theme.
    _subscriptions: Vec<Subscription>,
}

/// Opens the dialog for the session of `analysis`. Without a main window it has no window, and the form is the whole dialog.
///
/// # Errors
///
/// Returns why no condition can be started, or why no dialog may open now.
pub(crate) fn open_condition_dialog(analysis: &Entity<MemoryAnalysis>, app: &mut App) -> Result<(), String> {
    analysis.read(app).check_can_start_condition()?;
    if analysis.read(app).condition_form.is_some() {
        return Err("The dialog Snapshot on Condition is open already.".to_owned());
    }
    let shown = analysis.clone();
    let window = ModalDialog::open(
        app,
        TITLE.into(),
        give_up(),
        |_, measuring_app| dialog_size(&ActiveTheme::of(measuring_app)),
        move |window, context| ConditionDialog::new(&shown, window, context),
    );
    let window = window.map_err(|error| error.to_string())?;
    analysis.update(app, |this, context| {
        this.condition_form = Some(ConditionForm::new(window));
        context.notify();
    });
    Ok(())
}

impl ConditionDialog {
    /// Creates the content, whose first box has the focus.
    fn new(analysis: &Entity<MemoryAnalysis>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let style = dialog_text_field_style(context);
        let rows: Vec<(ConditionKind, String)> =
            analysis.read(context).condition_form.iter().flat_map(ConditionForm::rows).map(|(kind, _, text)| (kind, text.to_owned())).collect();
        let mut fields: Vec<(ConditionKind, Entity<TextField>)> = Vec::with_capacity(rows.len());
        for (kind, text) in rows {
            fields.push((kind, context.new(|field_context| TextField::new(&text, style, field_context))));
        }
        let mut subscriptions: Vec<Subscription> = Vec::new();
        for (kind, field) in &fields {
            let changed = *kind;
            subscriptions.push(context.subscribe(field, move |this, box_field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.take_typed(changed, &box_field, field_context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }));
        }
        subscriptions.push(context.observe(analysis, |this, _, observer_context| this.follow_form(observer_context)));
        subscriptions.push(context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()));
        if let Some((_, first)) = fields.first() {
            window.focus(&first.focus_handle(context), context);
        }
        Self {
            analysis: analysis.downgrade(),
            fields,
            start_focus: context.focus_handle(),
            cancel_focus: context.focus_handle(),
            _subscriptions: subscriptions,
        }
    }

    /// Returns each condition with whether it is wanted and what its box says, and whether Start can be pressed.
    fn form(&self, app: &App) -> (Vec<(ConditionKind, bool, String)>, bool) {
        let Some(analysis) = self.analysis.upgrade() else { return (Vec::new(), false) };
        let form = analysis.read(app).condition_form.as_ref();
        let rows = form.into_iter().flat_map(ConditionForm::rows).map(|(kind, is_wanted, text)| (kind, is_wanted, text.to_owned())).collect();
        (rows, form.is_some_and(|open| open.values().is_ok()))
    }

    /// Puts what was typed into the box `field` of `kind` into the form. Whoever types a number wants that condition.
    fn take_typed(&self, kind: ConditionKind, field: &Entity<TextField>, context: &mut Context<'_, Self>) {
        let text = field.read(context).text().to_owned();
        if self.form(context).0.iter().any(|(other, _, known)| *other == kind && *known != text) {
            run_later(SET_CONDITION, of(kind).with("text", text).with("wanted", "true"), context);
        }
    }

    /// Shows the numbers of the form in the boxes when a command changed them.
    fn follow_form(&self, context: &mut Context<'_, Self>) {
        context.notify();
        let (rows, _) = self.form(context);
        for ((_, field), (_, _, text)) in self.fields.iter().zip(rows) {
            field.update(context, |shown, field_context| {
                if shown.text() != text {
                    shown.set_text(&text, field_context);
                }
            });
        }
    }

    /// Does what the key of `event` says to the dialog (QUESTION-025). It sees the keys before the boxes do, which keep all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let buttons = [(&self.start_focus, START_CONDITION), (&self.cancel_focus, CANCEL_CONDITION)];
        let focused = buttons.iter().find(|(focus_handle, _)| focus_handle.is_focused(window)).map(|(_, command)| *command);
        let key = event.keystroke.key.as_str();
        match (DialogKey::of(event), focused) {
            (Some(DialogKey::Confirm), button) => run_later(button.unwrap_or(START_CONDITION), CommandArguments::default(), context),
            (Some(DialogKey::Press), Some(button)) => run_later(button, CommandArguments::default(), context),
            (Some(DialogKey::GiveUp), _) => run_later(CANCEL_CONDITION, CommandArguments::default(), context),
            (Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)), _) => {
                let boxes = self.fields.iter().map(|(_, field)| field.focus_handle(context));
                let controls: Vec<FocusHandle> = boxes.chain([self.start_focus.clone(), self.cancel_focus.clone()]).collect();
                move_focus(&controls, direction == DialogKey::NextControl, window, context);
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

    /// Returns the row of `kind` with its check box, which is checked when it `is_wanted`, and `field` for its number.
    fn render_row((kind, is_wanted): (ConditionKind, bool), field: &Entity<TextField>, theme: &Theme, window: &Window, app: &App) -> Div {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let (before, behind) = kind.words();
        let gap = to_pixels(metrics.dialog_list_gap);
        let square = (metrics.dialog_radio_size, metrics.dialog_radio_size);
        let choice = div()
            .id(kind.name())
            .debug_selector(move || format!("condition-{}", kind.name()))
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(gap)
            .on_click(move |_, _, click_app| run_later(SET_CONDITION, of(kind).with("wanted", (!is_wanted).to_string()), click_app))
            .child(outlined_check_box(is_wanted, kind.name(), square, colors.dialog_check_box_outline, colors.dialog_check_box_mark))
            .child(before);
        let number = div().flex_none().w(to_pixels(metrics.memory_profiler_condition_box_width)).child(dialog_text_box(field, "".into(), window, app));
        let unit = div().flex_none().w(to_pixels(metrics.memory_profiler_condition_unit_width)).text_color(to_color(colors.text_primary)).child(behind);
        div().flex_none().flex().items_center().gap(gap).mb(gap).child(choice).child(number).child(unit)
    }

    /// Returns the row with Start, which can be pressed when it `can_start`, and Cancel.
    fn render_buttons(&self, can_start: bool, theme: &Theme) -> Div {
        let metrics = &theme.metrics;
        let button = |label: &'static str, command, role, focus: &FocusHandle| {
            DialogButton::new(label.into(), command, CommandArguments::default(), role, focus.clone())
        };
        let row = div().flex_none().flex().justify_end().gap(to_pixels(metrics.dialog_button_gap)).pt(to_pixels(metrics.dialog_button_top));
        row.pb(to_pixels(metrics.dialog_button_bottom))
            .child(button("Start", START_CONDITION, DialogButtonRole::Default, &self.start_focus).enabled_when(can_start))
            .child(button("Cancel", CANCEL_CONDITION, DialogButtonRole::Plain, &self.cancel_focus))
    }
}

impl Render for ConditionDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let (rows, can_start) = self.form(context);
        let rows =
            self.fields.iter().zip(&rows).map(|((_, field), (kind, is_wanted, _))| Self::render_row((*kind, *is_wanted), field, &theme, window, context));
        let body = div()
            .flex()
            .flex_col()
            .px(to_pixels(theme.metrics.dialog_content_inset))
            .pt(to_pixels(theme.metrics.dialog_question_top))
            .children(rows)
            .child(self.render_buttons(can_start, &theme));
        dialog_frame(TITLE.into(), &give_up(), body, window, context).capture_key_down(context.listener(Self::press_key))
    }
}

/// Returns the argument that names the condition `kind`.
fn of(kind: ConditionKind) -> CommandArguments {
    CommandArguments::default().with("condition", kind.name())
}

/// Returns how large the dialog is.
fn dialog_size(theme: &Theme) -> Size<Pixels> {
    let metrics = &theme.metrics;
    let ends =
        [metrics.dialog_title_bar_height, metrics.dialog_question_top, metrics.dialog_button_top, metrics.dialog_button_height, metrics.dialog_button_bottom];
    let rows = ConditionKind::ALL.into_iter().flat_map(|_| [metrics.dialog_text_box_height, metrics.dialog_list_gap]);
    let height = ends.into_iter().chain(rows).fold(px(0.0), |height, part| height + to_pixels(part));
    size(to_pixels(metrics.memory_profiler_condition_dialog_width), height)
}

/// Returns what closing the window of the dialog does: Cancel.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run_later(CANCEL_CONDITION, CommandArguments::default(), app))
}
