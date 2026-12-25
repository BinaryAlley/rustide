//! The [`ReferenceDialog`] type: the window of the dialog for references to projects (REFS-001 to REFS-014).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable as _, FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, Window, div, prelude::FluentBuilder as _, size,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::{Theme, ThemeMetrics};
use rustide_user_interface::{
    ActiveTheme, CellTone, CheckState, ColumnList, ColumnListContent, ColumnListEvent, ColumnWidth, CommandDispatcher, DialogButton, DialogButtonRole,
    DialogError, DialogGiveUp, DialogKey, ListCell, ListColumn, ListRows as _, ModalDialog, TextField, TextFieldEvent, ToolbarSearchBox, corner_grip,
    dialog_frame, dialog_text_field_style, follow_column_setting, move_focus, to_color, to_pixels,
};

use crate::{
    SolutionExplorer,
    explorer_commands::{CANCEL_REFERENCES, CONFIRM_REFERENCES, SEARCH_REFERENCES, SELECT_REFERENCE, TOGGLE_REFERENCE},
    reference_column::{COLUMNS_SETTING, ReferenceColumn},
    reference_form::ReferenceForm,
    reference_rows::ReferenceRows,
};

/// The keys that move the selection of the table while the search box has the focus, which has no use for them.
const KEYS_OF_THE_TABLE: [&str; 4] = ["up", "down", "pageup", "pagedown"];

/// The content of the dialog's window. It draws the explorer's [`ReferenceForm`] and changes it only with the commands that agents use too.
#[derive(Debug)]
pub(crate) struct ReferenceDialog {
    /// The explorer that has the form.
    explorer: Entity<SolutionExplorer>,
    /// The title.
    title: SharedString,
    /// The table.
    list: Entity<ColumnList<ReferenceRows>>,
    /// The focus of the table.
    list_focus: FocusHandle,
    /// The text in the search box.
    field: Entity<TextField>,
    /// The focus of OK.
    confirm_focus: FocusHandle,
    /// The focus of Cancel.
    cancel_focus: FocusHandle,
    /// The row that was selected when the table was refreshed last, to show another one once it is.
    selected: Option<usize>,
    /// The subscriptions to the form, the table, the search box, the theme and Ctrl+E.
    _subscriptions: [Subscription; 5],
    /// The subscriptions that keep the columns as the setting says.
    _column_subscriptions: [Subscription; 2],
}

impl ReferenceDialog {
    /// Opens the window for the form that `explorer` gets for the project called `project`. Without a main window there is none, and the form is the whole
    /// dialog.
    ///
    /// # Errors
    ///
    /// Returns why no dialog may open now (OPTIONS-005). The explorer gets no form then.
    pub(crate) fn open(explorer: &Entity<SolutionExplorer>, project: &str, app: &mut App) -> Result<Option<ModalDialog>, DialogError> {
        let explorer = explorer.clone();
        let title = SharedString::from(format!("Reference Manager - {project}"));
        let metrics = &ActiveTheme::of(app).metrics;
        let smallest = size(to_pixels(metrics.reference_dialog_minimum_width), to_pixels(metrics.reference_dialog_minimum_height));
        ModalDialog::open_resizable(
            app,
            title.clone(),
            give_up(),
            smallest,
            |_, measuring_app| {
                let measured = &ActiveTheme::of(measuring_app).metrics;
                size(to_pixels(measured.reference_dialog_width), to_pixels(measured.reference_dialog_height))
            },
            move |window, context| Self::new(explorer, title, window, context),
        )
    }

    /// Creates the content, with the focus in the table.
    fn new(explorer: Entity<SolutionExplorer>, title: SharedString, window: &mut Window, context: &mut Context<'_, Self>) -> Self {
        let [list_focus, confirm_focus, cancel_focus] = [(); 3].map(|()| context.focus_handle());
        window.focus(&list_focus, context);
        let style = dialog_text_field_style(context);
        let field = context.new(|field_context| TextField::new("", style, field_context));
        let shown = explorer.read(context).references.as_ref().map(|form| form.rows().clone());
        let metrics = &ActiveTheme::of(context).metrics;
        let (columns, row_height) = (list_content(metrics), metrics.reference_row_height);
        let (selecting, focus) = (explorer.clone(), list_focus.clone());
        let list = context.new(|_| {
            ColumnList::new("references", columns, shown.unwrap_or_default(), move |app| &selecting.read(app).reference_selection, focus)
                .with_row_height(row_height)
        });
        let subscriptions = [
            context.observe(&explorer, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<usize>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&field, |this, _, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.take_typed_text(field_context),
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
            context.observe_global::<ActiveTheme>(|_, theme_context| theme_context.notify()),
            watch_search_key(field.focus_handle(context), window, context),
        ];
        let column_subscriptions = follow_column_setting(&list, COLUMNS_SETTING, context);
        let mut dialog = Self {
            explorer,
            title,
            list,
            list_focus,
            field,
            confirm_focus,
            cancel_focus,
            selected: None,
            _subscriptions: subscriptions,
            _column_subscriptions: column_subscriptions,
        };
        dialog.refresh(context);
        dialog
    }

    /// Shows the form as it is now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        context.notify();
        let explorer = self.explorer.read(context);
        let Some(form) = &explorer.references else { return };
        let (rows, message, searched) = (form.rows().clone(), form.rows_message().map(SharedString::from), form.search_text().to_owned());
        let selected = explorer.selected_reference_row().map(|(_, key)| key);
        let moved_to = selected.filter(|_| selected != self.selected);
        self.selected = selected;
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, message, list_context);
            if let Some(key) = moved_to {
                list.scroll_to(key, list_context);
            }
        });
        self.field.update(context, |field, field_context| {
            if field.text() != searched {
                field.set_text(&searched, field_context);
            }
        });
    }

    /// Searches for what was typed.
    fn take_typed_text(&self, context: &mut Context<'_, Self>) {
        let text = self.field.read(context).text().to_owned();
        if self.explorer.read(context).references.as_ref().is_some_and(|form| form.search_text() != text) {
            run(SEARCH_REFERENCES, &CommandArguments::default().with("text", text), context);
        }
    }

    /// Runs the commands that the mouse and the keys in the table stand for, after the current update.
    fn handle_list_event(&self, event: ColumnListEvent<usize>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, .. } => self.run_on_row(SELECT_REFERENCE, key, context),
            ColumnListEvent::CheckClicked(key) => self.run_on_row(TOGGLE_REFERENCE, key, context),
            ColumnListEvent::Activated(_)
            | ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Runs `command` on the row `key`, after the current update.
    fn run_on_row(&self, command: CommandId, key: usize, context: &mut Context<'_, Self>) {
        let form = self.explorer.read(context).references.as_ref();
        if let Some(project) = form.and_then(|form| form.rows().project(key)) {
            let arguments = CommandArguments::default().with("project", project.path.to_string_lossy());
            context.defer(move |app| run(command, &arguments, app));
        }
    }

    /// Does what the key of `event` says to the dialog (QUESTION-025, REFS-014). It sees the keys before the search box does, which keeps all the others.
    fn press_key(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let buttons = [(&self.confirm_focus, CONFIRM_REFERENCES), (&self.cancel_focus, CANCEL_REFERENCES)];
        let pressed = buttons.iter().find(|(focus, _)| focus.is_focused(window)).map(|(_, command)| *command);
        let search_focus = self.field.focus_handle(context);
        let is_searching = search_focus.is_focused(window);
        let (key, modifiers) = (event.keystroke.key.as_str(), event.keystroke.modifiers);
        match DialogKey::of(event) {
            Some(DialogKey::GiveUp) => run_later(CANCEL_REFERENCES, context),
            Some(DialogKey::Confirm) => run_later(pressed.unwrap_or(CONFIRM_REFERENCES), context),
            Some(DialogKey::Press) if is_searching => return,
            Some(DialogKey::Press) => match (pressed, self.selected) {
                (Some(command), _) => run_later(command, context),
                (None, Some(row)) => self.run_on_row(TOGGLE_REFERENCE, row, context),
                (None, None) => {}
            },
            Some(direction @ (DialogKey::NextControl | DialogKey::PreviousControl)) => {
                let can_confirm = CommandDispatcher::is_enabled(context, CONFIRM_REFERENCES);
                let confirm = can_confirm.then(|| self.confirm_focus.clone());
                let controls: Vec<FocusHandle> =
                    [self.list_focus.clone(), search_focus].into_iter().chain(confirm).chain([self.cancel_focus.clone()]).collect();
                move_focus(&controls, direction == DialogKey::NextControl, window, context);
            }
            None if self.list_focus.is_focused(window) || (is_searching && !modifiers.modified() && KEYS_OF_THE_TABLE.contains(&key)) => {
                if !self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
                    return;
                }
            }
            None if pressed.is_some() && !modifiers.modified() && ["left", "right"].contains(&key) => {
                move_focus(&buttons.map(|(focus, _)| focus.clone()), key == "right", window, context);
            }
            None => return,
        }
        context.stop_propagation();
        context.notify();
    }

    /// Returns what is beside the table: the name of the selected project (REFS-002).
    fn render_side(&self, metrics: &ThemeMetrics, context: &Context<'_, Self>) -> Div {
        let selected = self.explorer.read(context).selected_reference_row().and_then(|(rows, key)| rows.project(key)).map(|project| project.name.clone());
        let name = selected.map(|name| {
            div().debug_selector(|| "reference-name".to_owned()).child(div().font_weight(FontWeight::BOLD).child("Name:")).child(div().truncate().child(name))
        });
        div().flex_none().w(to_pixels(metrics.reference_dialog_side_width)).min_w_0().children(name)
    }

    /// Returns the buttons, in one row at the right.
    fn render_buttons(&self, metrics: &ThemeMetrics) -> Div {
        let button = |label: &'static str, command: CommandId, role: DialogButtonRole, focus: &FocusHandle| {
            DialogButton::new(label.into(), command, CommandArguments::default(), role, focus.clone())
                .with_size(metrics.reference_dialog_button_width, metrics.reference_dialog_button_height)
        };
        div()
            .flex_none()
            .flex()
            .justify_end()
            .gap(to_pixels(metrics.reference_dialog_gap))
            .child(button("OK", CONFIRM_REFERENCES, DialogButtonRole::Default, &self.confirm_focus))
            .child(button("Cancel", CANCEL_REFERENCES, DialogButtonRole::Plain, &self.cancel_focus))
    }

    /// Returns the table, with a border that shows whether it has the focus.
    fn render_table(&self, theme: &Theme, window: &Window) -> Div {
        let border = if self.list_focus.is_focused(window) { theme.colors.focus_outline } else { theme.colors.dialog_list_border };
        div()
            .debug_selector(|| "reference-list".to_owned())
            .track_focus(&self.list_focus)
            .flex_1()
            .min_w_0()
            .h_full()
            .border_1()
            .border_color(to_color(border))
            .child(self.list.clone())
    }
}

impl Render for ReferenceDialog {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let gap = to_pixels(metrics.reference_dialog_gap);
        let search_box = ToolbarSearchBox::new(SEARCH_REFERENCES, "Search (Ctrl+E)", metrics.reference_dialog_side_width)
            .with_field(self.field.clone())
            .with_cross()
            .in_its_place();
        let message = self.explorer.read(context).references.as_ref().and_then(ReferenceForm::message).map(str::to_owned);
        let message_line = message.map(|text| div().debug_selector(|| "reference-message".to_owned()).flex_none().child(text));
        let body = div()
            .flex()
            .flex_col()
            .gap(gap)
            .p(gap)
            .child(div().flex_none().flex().justify_end().child(search_box))
            .child(div().flex_1().min_h_0().flex().gap(gap).child(self.render_table(&theme, window)).child(self.render_side(metrics, context)))
            .children(message_line)
            .child(self.render_buttons(metrics));
        let grip = corner_grip(false, to_color(theme.colors.grip_dots));
        dialog_frame(self.title.clone(), &give_up(), body, window, context)
            .child(div().absolute().right_0().bottom_0().size(to_pixels(metrics.options_grip_size)).child(grip))
            .map(|frame| frame.capture_key_down(context.listener(Self::press_key)))
    }
}

/// Gives the search box, whose focus is `search_focus`, the focus when Ctrl+E is pressed in `window` (REFS-014). Shortcuts of the main window begin with the
/// same keys and would wait for the next one, which was meant for the box, so this comes before them.
fn watch_search_key(search_focus: FocusHandle, window: &Window, app: &mut App) -> Subscription {
    let dialog = window.window_handle();
    app.intercept_keystrokes(move |event, key_window, key_app| {
        let modifiers = event.keystroke.modifiers;
        if key_window.window_handle() == dialog && event.keystroke.key == "e" && modifiers.secondary(key_app) && modifiers.number_of_modifiers() == 1 {
            key_window.focus(&search_focus, key_app);
            key_app.stop_propagation();
        }
    })
}

/// Returns what the table shows of each project.
fn list_content(metrics: &ThemeMetrics) -> ColumnListContent<ReferenceRows> {
    let column = |column: ReferenceColumn| {
        let width = match column {
            ReferenceColumn::Name => ColumnWidth::Fixed(metrics.reference_name_width),
            ReferenceColumn::Path => ColumnWidth::Rest,
        };
        ListColumn { id: column.id(), heading: column.heading(), width, has_tooltip: true }
    };
    ColumnListContent {
        columns: ReferenceColumn::ALL.map(column).to_vec(),
        cells: |rows, position| rows.key_at(position).map_or_default(|key| cells(rows, key)),
        full_text: |rows, position, id| {
            let project = rows.project(rows.key_at(position)?)?;
            Some(if id == ReferenceColumn::Name.id() { project.name.clone() } else { project.path.to_string_lossy().into_owned() }.into())
        },
    }
}

/// Returns what stands in the columns for the row `key` of `rows`. One that cannot be turned over is dimmed and says why in its tooltip (REFS-009, REFS-021).
fn cells(rows: &ReferenceRows, key: usize) -> Vec<ListCell> {
    let Some(project) = rows.project(key) else { return Vec::new() };
    let check = if rows.is_checked(key) { CheckState::Checked } else { CheckState::Unchecked };
    let texts = [ListCell::text(&project.name).with_check(check), ListCell::text(&project.path.to_string_lossy())];
    // The window is for the user, who may see every name.
    match rows.blocked(key).map(|blocked| blocked.text(|_| true)) {
        Some(reason) => texts.map(|cell| cell.with_tone(CellTone::Faded).explained(reason.clone())).to_vec(),
        None => texts.to_vec(),
    }
}

/// Returns what closing the window does.
fn give_up() -> DialogGiveUp {
    Rc::new(|app| run(CANCEL_REFERENCES, &CommandArguments::default(), app))
}

/// Runs `command` after the current update.
fn run_later(command: CommandId, context: &mut Context<'_, ReferenceDialog>) {
    context.defer(move |app| run(command, &CommandArguments::default(), app));
}

/// Runs `command` with `arguments`.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "the dialog for references");
}
