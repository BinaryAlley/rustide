//! The [`RecoveryDialog`] type: the dialog that offers unsaved work after a crash (RECOVER-040).

use std::{rc::Rc, time::SystemTime};

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Render,
    SharedString, Size, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px, size,
};
use jiff::{Timestamp, tz::TimeZone};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{Theme, ThemeMetrics};
use rustide_workspace::LeftCopyId;

use crate::{
    ActiveTheme, CellTone, CheckState, ColumnList, ColumnListContent, ColumnListEvent, ColumnWidth, CommandDispatcher, DialogButton, DialogButtonRole,
    DialogError, DialogGiveUp, DialogKey, ListCell, ListColumn, ListRows as _, ModalDialog, RecoveryService, SettingsRegistry,
    asked_question::on_one_line,
    check_box::outlined_check_box,
    dialog_frame, follow_column_setting, move_focus,
    offered_copy::OfferedCopy,
    question_dialog::{dialog_text_block, dialog_text_height},
    recovery_choice::{OfferedSolution, RecoveryRows},
    recovery_columns::COLUMNS_SETTING,
    recovery_commands::{CLOSE, DECLINE, RECOVER, SELECT_COPY, TOGGLE_COPY, TOGGLE_SOLUTION},
    recovery_settings::DAYS_KEPT,
    to_color,
};

/// The title.
const TITLE: &str = "Recover Unsaved Work";

/// What the dialog asks.
const TEXT: &str = "Rustide did not end normally. These files had changes that were not saved. Which ones do you want back?";

/// The buttons, the default one first.
const BUTTONS: [(&str, CommandId, DialogButtonRole); 2] =
    [("Recover", RECOVER, DialogButtonRole::Default), ("Don't Recover", DECLINE, DialogButtonRole::Plain)];

/// The content of the dialog's window. It draws what the [`RecoveryService`] knows and runs its commands.
#[derive(Debug)]
pub(crate) struct RecoveryDialog {
    /// What the user has chosen.
    service: Entity<RecoveryService>,
    /// The list of the copies.
    list: Entity<ColumnList<RecoveryRows>>,
    /// The focus of the list.
    list_focus: FocusHandle,
    /// The focus of the check box for the solution.
    solution_focus: FocusHandle,
    /// The focus of each button, in the order of [`BUTTONS`].
    button_focus: [FocusHandle; 2],
    /// Follow the service, the list, the theme, and how the user arranges the columns.
    _subscriptions: [Subscription; 5],
}

impl RecoveryDialog {
    /// Opens the dialog of `service`.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now.
    pub(crate) fn open(service: &Entity<RecoveryService>, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let (measured, shown) = (service.clone(), service.clone());
        ModalDialog::open(
            app,
            TITLE.into(),
            give_up(),
            move |window, measuring_app| dialog_size(&measured, window, measuring_app),
            move |window, context| Self::new(shown, window, context),
        )
    }

    /// Creates the content, with the focus on the default button.
    fn new(service: Entity<RecoveryService>, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let [list_focus, solution_focus, recover_focus, decline_focus] = [(); 4].map(|()| context.focus_handle());
        window.focus(&recover_focus, context);
        let rows = service.read(context).choice().rows.clone();
        let metrics = ActiveTheme::of(context).metrics;
        let (selecting, focus) = (service.clone(), list_focus.clone());
        let list = context.new(|_| {
            let list = ColumnList::new("recovery", list_content(&metrics), rows, move |app| &selecting.read(app).choice().selection, focus);
            list.with_minimum_width("folder", metrics.recovery_folder_minimum_width)
        });
        service.update(context, |shown_service, _| shown_service.set_list(&list));
        let [setting, arranging] = follow_column_setting(&list, COLUMNS_SETTING, context);
        let subscriptions = [
            context.observe(&service, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<LeftCopyId>, list_context| this.handle_list_event(event, list_context)),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
            setting,
            arranging,
        ];
        Self { service, list, list_focus, solution_focus, button_focus: [recover_focus, decline_focus], _subscriptions: subscriptions }
    }

    /// Shows what the user has chosen now.
    fn refresh(&self, context: &mut Context<'_, Self>) {
        let rows = self.service.read(context).choice().rows.clone();
        self.list.update(context, |list, list_context| list.set_rows(rows, None, list_context));
        context.notify();
    }

    /// Runs the commands that the mouse and the keys in the list stand for, after the current update.
    fn handle_list_event(&self, event: &ColumnListEvent<LeftCopyId>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, .. } => self.run_on_row(SELECT_COPY, *key, context),
            ColumnListEvent::CheckClicked(key) | ColumnListEvent::Activated(key) => self.run_on_row(TOGGLE_COPY, *key, context),
            ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            // The setting keeps these.
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Runs `command` on the row of the copy `key`, after the current update.
    fn run_on_row(&self, command: CommandId, key: LeftCopyId, context: &mut Context<'_, Self>) {
        if let Some(position) = self.service.read(context).choice().rows.position(key) {
            let arguments = CommandArguments::default().with("row", position.saturating_add(1).to_string());
            context.defer(move |app| run(command, &arguments, app));
        }
    }

    /// Does what the key of `event` says: Tab goes around the controls, Space turns a tick around or presses a button, Enter presses a button, and the other
    /// keys belong to the list (QUESTION-025).
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let pressed = BUTTONS.iter().zip(&self.button_focus).find(|(_, focus)| focus.is_focused(window)).map(|((_, command, _), _)| *command);
        let is_in_list = self.list_focus.is_focused(window);
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) => run_later(CLOSE, context),
            Some(DialogKey::Confirm) => run_later(pressed.unwrap_or(RECOVER), context),
            Some(DialogKey::Press) if self.solution_focus.is_focused(window) => run_later(TOGGLE_SOLUTION, context),
            Some(DialogKey::Press) if is_in_list => {
                let choice = self.service.read(context).choice();
                if let Some(key) = choice.selection.current_selected(&choice.rows) {
                    self.run_on_row(TOGGLE_COPY, key, context);
                }
            }
            Some(DialogKey::Press) => {
                if let Some(command) = pressed {
                    run_later(command, context);
                }
            }
            Some(key @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                let solution = self.service.read(context).choice().solution.as_ref().map(|_| self.solution_focus.clone());
                let controls: Vec<FocusHandle> = [self.list_focus.clone()].into_iter().chain(solution).chain(self.button_focus.iter().cloned()).collect();
                move_focus(&controls, key == DialogKey::NextControl, window, context);
            }
            None if is_in_list => {
                if !self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
                    return;
                }
            }
            None => {
                let key = event.keystroke.key.as_str();
                if event.keystroke.modifiers.modified() || pressed.is_none() || !["left", "right"].contains(&key) {
                    return;
                }
                move_focus(&self.button_focus, key == "right", window, context);
            }
        }
        context.stop_propagation();
        context.notify();
    }

    /// Returns the check box for the solution (RECOVER-045).
    fn render_solution(&self, solution: &OfferedSolution, theme: &Theme, window: &Window) -> Div {
        let (metrics, colors) = (&theme.metrics, &theme.colors);
        let square = metrics.options_check_box_size;
        let outline = if self.solution_focus.is_focused(window) { colors.focus_outline } else { colors.dialog_check_box_outline };
        let check = outlined_check_box(solution.is_ticked, "recovery-solution", (square, square), outline, colors.dialog_check_box_mark);
        let row = div()
            .id("recovery-solution")
            .debug_selector(|| "recovery-solution".to_owned())
            .track_focus(&self.solution_focus)
            .flex()
            .items_center()
            .gap(px(metrics.options_check_box_label_gap.get()))
            .h(px(metrics.tree_row_height.get()))
            .overflow_hidden()
            .child(check)
            .child(div().whitespace_nowrap().child(solution_label(solution)))
            .on_click(|_, _, app| run(TOGGLE_SOLUTION, &CommandArguments::default(), app));
        div().flex_none().mt(px(metrics.dialog_list_gap.get())).child(row)
    }

    /// Returns the buttons, in one row at the right.
    fn render_buttons(&self, metrics: &ThemeMetrics) -> Div {
        let buttons = BUTTONS
            .iter()
            .zip(&self.button_focus)
            .map(|((label, command, role), focus)| DialogButton::new((*label).into(), *command, CommandArguments::default(), *role, focus.clone()));
        div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(px(metrics.dialog_button_gap.get()))
            .pt(px(metrics.dialog_button_top.get()))
            .pb(px(metrics.dialog_button_bottom.get()))
            .children(buttons)
    }
}

impl Render for RecoveryDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let gap = px(metrics.dialog_list_gap.get());
        let border = if self.list_focus.is_focused(window) { theme.colors.focus_outline } else { theme.colors.dialog_list_border };
        // On a screen that is too low the list gets what the rest leaves (QUESTION-031).
        let list = div()
            .id("recovery-list")
            .debug_selector(|| "recovery-list".to_owned())
            .track_focus(&self.list_focus)
            .mt(gap)
            .flex_1()
            .min_h_0()
            .border_1()
            .border_color(to_color(border))
            .child(self.list.clone());
        let solution = self.service.read(context).choice().solution.clone();
        let body = div()
            .flex()
            .flex_col()
            .px(px(metrics.dialog_content_inset.get()))
            .pt(px(metrics.dialog_question_top.get()))
            .child(dialog_text_block(TEXT, "recovery-text"))
            .child(list)
            .children(solution.map(|offered| self.render_solution(&offered, &theme, window)))
            .child(dialog_text_block(&note(context), "recovery-note").mt(gap))
            .child(self.render_buttons(metrics));
        dialog_frame(TITLE.into(), &give_up(), body, window, context).on_key_down(context.listener(Self::press_key))
    }
}

/// Returns what the list shows of each copy.
fn list_content(metrics: &ThemeMetrics) -> ColumnListContent<RecoveryRows> {
    let column = |id, heading, width| ListColumn { id, heading, width, has_tooltip: true };
    ColumnListContent {
        columns: vec![
            column("name", "Name", ColumnWidth::Fixed(metrics.recovery_name_width)),
            column("folder", "Folder", ColumnWidth::Rest),
            column("time", "Copied", ColumnWidth::Fixed(metrics.recovery_time_width)),
            column("remark", "Remark", ColumnWidth::Fixed(metrics.recovery_remark_width)),
        ],
        cells: |rows, position| rows.copies().get(position).map_or_default(|copy| cells(rows, copy)),
        full_text: |rows, position, id| {
            let copy = rows.copies().get(position)?;
            Some(match id {
                "name" => copy.name(),
                "folder" => copy.folder(),
                "time" => local_time(copy.written_at),
                _ => copy.remark.text().into(),
            })
        },
    }
}

/// Returns what stands in the columns for `copy` of `rows`. One that cannot be ticked has no check box.
fn cells(rows: &RecoveryRows, copy: &OfferedCopy) -> Vec<ListCell> {
    let name = ListCell::text(&copy.name());
    let others = [ListCell::text(&copy.folder()), ListCell::text(&local_time(copy.written_at)), ListCell::text(copy.remark.text())];
    let first = if copy.can_be_recovered() {
        name.with_check(if rows.is_ticked(copy.id) { CheckState::Checked } else { CheckState::Unchecked })
    } else {
        name.with_tone(CellTone::Faded)
    };
    [first].into_iter().chain(others).collect()
}

/// Returns `time` in the time zone of the computer, or nothing when it is not known.
fn local_time(time: Option<SystemTime>) -> SharedString {
    let timestamp = time.and_then(|written_at| Timestamp::try_from(written_at).ok());
    timestamp.map_or_else(|| "".into(), |known| known.to_zoned(TimeZone::system()).strftime("%Y-%m-%d %H:%M").to_string().into())
}

/// Returns what stands beside the check box for `solution`.
fn solution_label(solution: &OfferedSolution) -> SharedString {
    let name = solution.path.file_name().unwrap_or(solution.path.as_os_str());
    on_one_line(&format!("Open {} too", name.to_string_lossy()).into())
}

/// Returns what stands below the list.
fn note(app: &App) -> String {
    let days = match SettingsRegistry::get(app, &DAYS_KEPT).get() {
        1 => "1 day".to_owned(),
        days => format!("{days} days"),
    };
    format!("Nothing on the disk is changed. What you do not recover is kept for {days}: File > Recover Unsaved Work.")
}

/// Returns how large the dialog of `service` is.
fn dialog_size(service: &Entity<RecoveryService>, window: &Window, app: &App) -> Size<Pixels> {
    let theme = ActiveTheme::of(app);
    let metrics = &theme.metrics;
    let width = px(metrics.recovery_dialog_width.get());
    let gap = metrics.dialog_list_gap.get();
    let solution = if service.read(app).choice().solution.is_some() { gap + metrics.tree_row_height.get() } else { 0.0 };
    let parts = [
        metrics.dialog_title_bar_height,
        metrics.dialog_question_top,
        metrics.question_list_height,
        metrics.dialog_button_top,
        metrics.dialog_button_height,
        metrics.dialog_button_bottom,
    ];
    let fixed = parts.into_iter().fold(solution + gap + gap, |height, part| height + part.get());
    let text_width = width - px(2.0 * metrics.dialog_content_inset.get());
    let texts = [TEXT.to_owned(), note(app)].iter().fold(px(0.0), |height, text| height + dialog_text_height(text, text_width, &theme, window));
    size(width, px(fixed) + texts)
}

/// Returns what closes the dialog without deciding anything (RECOVER-044).
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run(CLOSE, &CommandArguments::default(), app))
}

/// Runs `command` after the current update.
fn run_later(command: CommandId, context: &mut Context<'_, RecoveryDialog>) {
    context.defer(move |app| run(command, &CommandArguments::default(), app));
}

/// Runs `command` with `arguments`.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "Recover Unsaved Work");
}

#[cfg(test)]
#[path = "../tests/unit/recovery_dialog.rs"]
mod tests;
