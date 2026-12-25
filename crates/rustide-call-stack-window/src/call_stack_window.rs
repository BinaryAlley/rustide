//! The [`CallStackWindow`] type and its registration (specs/debugger/running-and-stepping.md, DEBUGRUN-050 to DEBUGRUN-056 and DEBUGRUN-110 to DEBUGRUN-117).

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, CommandDispatcher, DefaultPlace, DockingService, GroupPlace, RegistrationError, SettingsRegistry, StateRegistry,
    ToolWindowEntry, ToolWindowId, follow_column_setting, register_tool_window, tool_window, tool_window_toolbar, toolbar_state,
};
use serde_json::{Value, json};

use crate::{
    call_column::{COLUMNS_SETTING, CallColumn},
    call_rows::{CallRowKey, CallRows},
    call_stack_columns::call_stack_content,
    call_stack_service::{CallStackService, EXTERNAL_CODE},
    call_stack_toolbar::toolbar_items,
    window_commands::{SELECT_ROW, SET_CURRENT_FRAME, register_commands, show_command},
};

/// The tool window identifier of the Call Stack.
pub const CALL_STACK_WINDOW: ToolWindowId = ToolWindowId::new("call-stack");

/// What the tab and the title bar say.
const TITLE: &str = "Call Stack";

/// Where the tab stands below the documents: after that of the Task List and before Exception Settings, with room for Breakpoints between them.
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(155));

/// The state with the frames (DEBUGRUN-116).
const FRAMES_STATE: &str = "debug.call-stack";

/// The state of the window (DEBUGRUN-116).
const WINDOW_STATE: &str = "call-stack.window";

/// Adds the Call Stack to `app`: its settings, its commands, the states `debug.call-stack` and `call-stack.window`, and the tool window in `docking`, which
/// Debug > Windows > Call Stack shows. Its dots follow the breakpoints when their service is registered before.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_call_stack_window(app: &mut App, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    SettingsRegistry::register(app, &EXTERNAL_CODE).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let service = app.new(CallStackService::new);
    register_commands(app, &service)?;
    let listed = service.clone();
    StateRegistry::register(
        app,
        FRAMES_STATE,
        "While a debugged program is paused, the frames of the thread that paused, the newest first: for each its number, the method with its module and line, the language, the path and the line of its source, whether it is external code without a source, whether it is the newest and the current one, and whether a breakpoint is at it; how many frames are not listed; or why the debugger did not list them.",
        Rc::new(move |reader_app| listed.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let window = app.new(|context| CallStackWindow::new(&service, docking, context));
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The window Call Stack: its toolbar, whether the frames of external code are listed, the columns in the order shown with their widths in pixels, the rows on the screen, and the text in place of rows.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new(TITLE, &window, app);
    register_tool_window(app, docking, CALL_STACK_WINDOW, tool_window(entry, PLACE).closed_at_first(), show_command())?;
    Ok(())
}

/// The window: the toolbar and the list. What is shown and selected belongs to the [`CallStackService`].
#[derive(Debug)]
struct CallStackWindow {
    /// The frames.
    service: Entity<CallStackService>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<CallRows>>,
    /// The row that was selected when the list was refreshed, to show it once another is.
    selected: Option<CallRowKey>,
    /// The focus handle of the window.
    focus_handle: FocusHandle,
    /// The subscriptions to the frames and the list control.
    _subscriptions: [Subscription; 2],
    /// The subscriptions that keep the columns as the setting says.
    _column_subscriptions: [Subscription; 2],
}

impl CallStackWindow {
    /// Creates the window that shows the frames of `service`.
    fn new(service: &Entity<CallStackService>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let metrics = &ActiveTheme::of(context).metrics;
        let (columns, mark_width) = (call_stack_content(metrics), metrics.call_stack_mark_width);
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let list = context.new(|_| {
            ColumnList::new("call-stack", columns, CallRows::default(), move |app| selecting.read(app).selection(), list_focus)
                .with_minimum_width(CallColumn::Mark.id(), mark_width)
        });
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&list, |_, _, event: &ColumnListEvent<CallRowKey>, list_context| handle_list_event(*event, list_context)),
        ];
        let column_subscriptions = follow_column_setting(&list, COLUMNS_SETTING, context);
        Self {
            service: service.clone(),
            docking: docking.clone(),
            list,
            selected: None,
            focus_handle,
            _subscriptions: subscriptions,
            _column_subscriptions: column_subscriptions,
        }
    }

    /// Shows the frames as they are now, and the selected row if that is another one than before.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let (rows, message) = (service.rows().clone(), service.message().map(|reason| SharedString::from(reason.to_owned())));
        let selected = service.selection().current(&rows);
        let is_moved = selected != self.selected;
        self.selected = selected;
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, message, list_context);
            if let Some(key) = selected.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Handles a key pressed in the window: all of them are those of the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Returns what a person sees of the window. Rows are on the screen only while the window is.
    fn state(&self, app: &App) -> Value {
        let (list, service) = (self.list.read(app), self.service.read(app));
        let is_shown = self.docking.read(app).is_shown(CALL_STACK_WINDOW);
        let positions = if is_shown { list.rows_on_screen(app) } else { 0..0 };
        json!({
            "isShown": is_shown,
            "toolbar": toolbar_state(&toolbar_items(service.shows_external_code(), &ActiveTheme::of(app).metrics), app),
            "showsExternalCode": service.shows_external_code(),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "rows": service.rows_state(positions, app),
            "message": service.message(),
        })
    }
}

impl Focusable for CallStackWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for CallStackWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let items = toolbar_items(self.service.read(context).shows_external_code(), &ActiveTheme::of(context).metrics);
        div()
            .id("call-stack-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(items, context))
            .child(div().flex_1().min_h_0().child(self.list.clone()))
    }
}

/// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
fn handle_list_event(event: ColumnListEvent<CallRowKey>, context: &mut Context<'_, CallStackWindow>) {
    match event {
        ColumnListEvent::Selected { key, .. } => run_on_row(SELECT_ROW, key, context),
        ColumnListEvent::Activated(key) => run_on_row(SET_CURRENT_FRAME, key, context),
        ColumnListEvent::ContextMenuRequested { key, .. } => {
            if let Some(row) = key {
                run_on_row(SELECT_ROW, row, context);
            }
        }
        // There are no check boxes, and the headings neither sort nor filter. What the user does with the columns goes into their setting.
        ColumnListEvent::CheckClicked(_)
        | ColumnListEvent::HeadingClicked(_)
        | ColumnListEvent::FilterRequested(_)
        | ColumnListEvent::WidthsChanged
        | ColumnListEvent::ColumnMoved => {}
    }
}

/// Runs `command` on the frame of the row `key`, after the current update.
fn run_on_row(command: CommandId, key: CallRowKey, context: &mut Context<'_, CallStackWindow>) {
    let Some(index) = key.frame_index() else { return };
    let arguments = CommandArguments::default().with("frame", index.saturating_add(1).to_string());
    context.defer(move |app| {
        let outcome = CommandDispatcher::run(command, &arguments, app);
        tracing::debug!(%command, ?outcome, "Call Stack");
    });
}
