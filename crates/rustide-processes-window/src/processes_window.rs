//! The [`ProcessesWindow`] type and its registration (specs/debugger/processes-window.md).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, ColumnSorting, CommandDispatcher, DefaultPlace, DockingService, GroupPlace, MenuPopup, MenuPopupEvent,
    RegistrationError, SettingsRegistry, StateRegistry, ToolWindowEntry, ToolWindowId, follow_column_setting, menu_rows_state, register_tool_window,
    tool_window, tool_window_toolbar, toolbar_state,
};
use serde_json::{Value, json};

use crate::{
    process_column::{COLUMNS_SETTING, ProcessColumn},
    process_rows::ProcessRows,
    processes_columns::processes_content,
    processes_service::ProcessesService,
    processes_toolbar::toolbar_items,
    window_commands::{CHOOSE_PROGRAM, PROCESSES_KEY_CONTEXT, SELECT_ROW, SORT, context_menu, register_commands, show_command},
};

/// The tool window identifier of Processes.
pub const PROCESSES_WINDOW: ToolWindowId = ToolWindowId::new("processes");

/// What the tab and the title bar say.
const TITLE: &str = "Processes";

/// Where the tab stands below the documents: after those of Call Stack and Exception Settings and before Immediate.
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(165));

/// The state of the window (PROCESSES-021).
const WINDOW_STATE: &str = "processes.window";

/// Adds the window Processes to `app`: its setting, its commands, the state `processes.window`, and the tool window in `docking`, which Debug > Windows >
/// Processes shows.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_processes_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let service = app.new(ProcessesService::new);
    register_commands(app, &service)?;
    let window = app.new(|context| ProcessesWindow::new(&service, docking, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The window Processes, which lists the debugged programs: its toolbar, the columns in the order shown with their widths in pixels, what the rows are sorted by, the rows on the screen with the number of the process, the mark of the current program and the text of each column, and the context menu. debug.programs lists the programs also while the window is closed.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new(TITLE, &window, app);
    register_tool_window(app, docking, PROCESSES_WINDOW, tool_window(entry, PLACE).closed_at_first(), show_command())?;
    Ok(())
}

/// The window: the toolbar and the list. What is shown and selected belongs to the [`ProcessesService`].
#[derive(Debug)]
struct ProcessesWindow {
    /// The programs.
    service: Entity<ProcessesService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<ProcessRows>>,
    /// The row that was selected last when the list was refreshed, to show it once another is.
    selected: Option<u64>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where a context menu was asked for by a right click or a key. It is opened at the next render, where a window is at hand.
    pending_context_menu: Option<Point<Pixels>>,
    /// The focus handle of the window.
    focus_handle: FocusHandle,
    /// The subscriptions to the programs and the list control.
    _subscriptions: [Subscription; 2],
    /// The subscriptions that keep the columns as the setting says.
    _column_subscriptions: [Subscription; 2],
}

impl ProcessesWindow {
    /// Creates the window that shows the programs of `service`.
    fn new(service: &Entity<ProcessesService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let metrics = &ActiveTheme::of(context).metrics;
        let (columns, mark_width) = (processes_content(metrics), metrics.processes_mark_width);
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list = context.new(|_| {
            ColumnList::new("processes", columns, ProcessRows::default(), move |app| selecting.read(app).selection(), list_focus)
                .with_minimum_width(ProcessColumn::Mark.id(), mark_width)
                .with_sortable_headings()
        });
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<u64>, list_context| this.handle_list_event(*event, list_context)),
        ];
        let column_subscriptions = follow_column_setting(&list, COLUMNS_SETTING, context);
        let mut window = Self {
            service: service.clone(),
            docking: docking.clone(),
            list,
            selected: None,
            context_menu: None,
            pending_context_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
            _column_subscriptions: column_subscriptions,
        };
        window.refresh(context);
        window
    }

    /// Shows the programs as they are now, and the row selected last if that is another one than before.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let (rows, sorting) = (service.rows().clone(), service.sorting());
        let selected = service.selection().current(&rows);
        let is_moved = selected != self.selected;
        self.selected = selected;
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, None, list_context);
            list.set_sorting(sorting, list_context);
            if let Some(key) = selected.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<u64>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => self.run_on_row(SELECT_ROW, key, &[("selection", change.name())], context),
            ColumnListEvent::Activated(key) => self.run_on_row(CHOOSE_PROGRAM, key, &[], context),
            ColumnListEvent::HeadingClicked(column) => {
                let sorting = ColumnSorting::after_click(self.service.read(context).sorting(), column);
                let direction = sorting.map_or("none", |sorted| sorted.direction.name());
                run_later(SORT, CommandArguments::default().with("column", column).with("direction", direction), context);
            }
            ColumnListEvent::ContextMenuRequested { key, position } => {
                // A click on one of several selected rows keeps them all.
                if let Some(row) = key.filter(|clicked| !self.service.read(context).selection().contains(*clicked)) {
                    self.run_on_row(SELECT_ROW, row, &[], context);
                }
                self.pending_context_menu = Some(position);
                context.notify();
            }
            // There are no check boxes and no filters. What the user does with the columns goes into their setting.
            ColumnListEvent::CheckClicked(_) | ColumnListEvent::FilterRequested(_) | ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Runs `command` on the process of the row `key` with `more` arguments, after the current update.
    fn run_on_row(&self, command: CommandId, key: u64, more: &[(&'static str, &'static str)], context: &mut Context<'_, Self>) {
        let Some(process_id) = self.service.read(context).rows().row_of(key).and_then(|row| row.process_id) else { return };
        let of_row = CommandArguments::default().with("processId", process_id.to_string());
        let arguments = more.iter().fold(of_row, |arguments, (name, value)| arguments.with(*name, *value));
        run_later(command, arguments, context);
    }

    /// Opens the context menu at `position` in the window.
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let popup = context.new(|popup_context| MenuPopup::new(context_menu(), position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.context_menu = None;
                this.list.update(popup_context, |list, list_context| list.set_context_menu_open(false, list_context));
                popup_context.notify();
            }
        });
        self.context_menu = Some((popup, subscription));
        self.list.update(context, |list, list_context| list.set_context_menu_open(true, list_context));
    }

    /// Passes a key pressed in the window on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Returns what a person sees of the window. Rows are on the screen only while the window is.
    fn state(&self, app: &App) -> Value {
        let (list, service) = (self.list.read(app), self.service.read(app));
        let is_shown = self.docking.read(app).is_shown(PROCESSES_WINDOW);
        let positions = if is_shown { list.rows_on_screen(app) } else { 0..0 };
        json!({
            "isShown": is_shown,
            "toolbar": toolbar_state(&toolbar_items(), app),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "sorting": service.sorting().map(|sorting| json!({ "column": sorting.column, "direction": sorting.direction.name() })),
            "rows": service.rows_state(positions),
            "contextMenu": menu_rows_state(&context_menu(), app),
            "isContextMenuOpen": self.context_menu.is_some(),
        })
    }
}

impl Focusable for ProcessesWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ProcessesWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        div()
            .id("processes-window")
            .track_focus(&self.focus_handle)
            .key_context(PROCESSES_KEY_CONTEXT)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(toolbar_items(), context))
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Runs `command` with `arguments` after the current update.
fn run_later(command: CommandId, arguments: CommandArguments, context: &mut Context<'_, ProcessesWindow>) {
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(command, &arguments, app);
        tracing::debug!(%command, ?outcome, "Processes");
    });
}
