//! The [`DiagnosticToolsWindow`] type and the registration of the window (specs/debugger/diagnostic-tools.md).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Pixels, Point, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandError, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, AgentPermissions, ColumnList, ColumnListEvent, CommandDispatcher, CommandHandler, DefaultPlace, DockSide, DockingService, FileAccess,
    ListRows as _, MenuPopup, MenuPopupEvent, OutputService, READ_PROGRAM_OUTPUT, RegistrationError, SettingsRegistry, SplitAxis, StateRegistry, TextField,
    TextFieldEvent, ToolWindowEntry, ToolWindowId, ViewSplit, ViewSplitBorder, ViewSplitLayout, ViewSplitStyle, dialog_text_field_style, follow_column_setting,
    icon, menu_rows_state, register_tool_window, share_argument, share_number, to_color, to_pixels, tool_window, tool_window_tabs, tool_window_tabs_state,
    tool_window_toolbar, toolbar_state,
};
use serde_json::{Value, json};

use crate::{
    collection_states::register_collection_states,
    diagnostic_tool::{CPU_USAGE_SETTING, DiagnosticTool, ENABLED_SETTING, MEMORY_USAGE_SETTING},
    diagnostic_tools::DiagnosticTools,
    event_column::COLUMNS_SETTING,
    event_list::event_list_content,
    event_rows::{EventRowKey, EventRows},
    numbers::from_count,
    open_menu::OpenMenu,
    session_follower::{Measuring, SessionFollower},
    summary::{render_summary, summary_state},
    switching_on::{ask_to_switch_on, register_switching_on},
    time_area::{TimeArea, TimeAreaEvent},
    time_text::{grouped, session_text},
    tools_toolbars::{MenuButtons, ShownTab, events_items, window_items},
    window_commands::{
        CLOSE_INFORMATION, CLOSE_MENU, GO_TO_SOURCE, MOVE_SPLITTER, OPEN_FILTER_MENU, OPEN_GRAPHS_MENU, OPEN_TOOLS_MENU, SEARCH_EVENTS, SELECT_EVENT,
        SHOW_EVENTS, SHOW_SUMMARY, register_commands, run, show_command, window_commands,
    },
};

/// The tool window identifier of Diagnostic Tools.
pub const DIAGNOSTIC_TOOLS_WINDOW: ToolWindowId = ToolWindowId::new("diagnostic-tools");

/// What the tab and the title bar say, and the name of the output in which the tools report their problems (DIAGTOOLS-014).
pub(crate) const TITLE: &str = "Diagnostic Tools";

/// How the graphs and the tabs divide the height of the window (DIAGTOOLS-011).
const HEIGHT_SPLIT: ViewSplitStyle = ViewSplitStyle {
    selector: "diagnostic-tools-splitter",
    command: MOVE_SPLITTER,
    layout: ViewSplitLayout::Fixed(SplitAxis::Column),
    border: |theme| ViewSplitBorder {
        thickness: theme.metrics.diagnostic_splitter_height,
        color: theme.colors.diagnostic_splitter,
        upper_line: Some(theme.colors.diagnostic_line),
    },
};

/// The state of the window (DIAGTOOLS-121).
const WINDOW_STATE: &str = "diagnostic-tools.window";

/// What the bar says when other tools were chosen than the session has (DIAGTOOLS-016).
const CHANGED_TOOLS: &str = "The chosen tools take effect in the next debugging session.";

/// Adds Diagnostic Tools to `app`: its settings, its commands, its states, its output and the tool window in `docking`, which Debug > Windows > Show Diagnostic
/// Tools shows. From then on it collects every debugging session of the debug service, unless the user has switched that off.
///
/// Returns what was collected.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when something with the same name is registered already, so also when this is called twice.
pub fn register_diagnostic_tools_window(app: &mut App, docking: &Entity<DockingService>) -> Result<Entity<DiagnosticTools>, RegistrationError> {
    for setting in [ENABLED_SETTING, CPU_USAGE_SETTING, MEMORY_USAGE_SETTING] {
        SettingsRegistry::register(app, &setting).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    }
    SettingsRegistry::register(app, &COLUMNS_SETTING).map_err(|name| RegistrationError::DuplicateSetting { name })?;
    let tools = app.new(DiagnosticTools::new);
    register_commands(app, &tools)?;
    register_collection_states(app, &tools)?;
    register_switching_on(app)?;
    let output = OutputService::register(app, TITLE).map_err(|name| RegistrationError::DuplicateOutput { name })?;
    SessionFollower::follow(app, &tools, output, Measuring::default());
    let window = app.new(|context| DiagnosticToolsWindow::new(&tools, docking, context));
    DiagnosticToolsWindow::register_commands(app, &window)?;
    let shown = window.clone();
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The window Diagnostic Tools: its toolbar, the line with the session time, the bar with information or null, the graphs with their headings and whether they are folded, whether the time line has a scroll bar, the box beside the pointer or null, the graphs' part of the height, the tabs with the selected one, the links of Summary, and of Events the toolbar, the rows of the filter's menu, the text that is searched for (null for an agent while the user does not allow it to read what the program writes, and withheld says so), the columns and the line that says how many events were left out; and the open menu with its rows.",
        Rc::new(move |reader_app| shown.read(reader_app).state(reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let entry = ToolWindowEntry::new(TITLE, &window, app);
    let registered = tool_window(entry, DefaultPlace::BesideDocuments(DockSide::Right)).closed_at_first().with_preparation(Rc::new(ask_to_switch_on));
    register_tool_window(app, docking, DIAGNOSTIC_TOOLS_WINDOW, registered, show_command())?;
    Ok(tools)
}

/// The window. What was collected, selected and searched for belongs to [`DiagnosticTools`].
struct DiagnosticToolsWindow {
    /// What was collected.
    tools: Entity<DiagnosticTools>,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The ruler and the graphs.
    time_area: Entity<TimeArea>,
    /// How the height is divided between the graphs and the tabs.
    split: ViewSplit,
    /// The tab in view.
    tab: ShownTab,
    /// What the bar with information said when it was closed.
    closed_information: Option<String>,
    /// The list of the tab Events.
    list: Entity<ColumnList<EventRows>>,
    /// Which rows the list has, by [`DiagnosticTools::rows_revision`].
    listed_revision: Option<u64>,
    /// The event that was selected when the list got its rows.
    listed_selection: Option<u64>,
    /// Whether a key moves the selection in the list right now, and not the mouse.
    is_key_moving: bool,
    /// The search box.
    search_field: Entity<TextField>,
    /// The text that was searched for when the box was filled last.
    filled_text: String,
    /// The menu that is open, as the commands left it. It is open also while the window is not drawn.
    open_menu: Option<OpenMenu>,
    /// The open menu as it is drawn, with the subscription to its events. It follows `open_menu` when the window is drawn.
    popup: Option<(OpenMenu, Entity<MenuPopup>, Subscription)>,
    /// Where a right click asked for the context menu.
    context_menu_position: Option<Point<Pixels>>,
    /// Whether one more frame was asked for because the button of the open menu had not been drawn yet.
    has_asked_for_frame: bool,
    /// Where the buttons that menus hang from were drawn.
    buttons: MenuButtons,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to what is collected, the time line, the list and the search box.
    _subscriptions: [Subscription; 4],
    /// The subscriptions that keep the columns as the setting says.
    _column_subscriptions: [Subscription; 2],
}

/// How the window is made and what its commands do.
impl DiagnosticToolsWindow {
    /// Creates the window that shows what `tools` collect.
    fn new(tools: &Entity<DiagnosticTools>, docking: &Entity<DockingService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let metrics = ActiveTheme::of(context).metrics;
        let time_area = context.new(|area_context| TimeArea::new(tools, area_context));
        let (selecting, list_focus) = (tools.clone(), focus_handle.clone());
        let list = context.new(|_| {
            let shown_columns = event_list_content(&metrics);
            let list = ColumnList::new("diagnostic-events", shown_columns, EventRows::default(), move |app| selecting.read(app).selected_rows(), list_focus);
            list.with_row_height(metrics.diagnostic_event_row_height)
        });
        let style = dialog_text_field_style(context);
        let search_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let subscriptions = [
            context.observe(tools, |this, _, observer_context| this.refresh(observer_context)),
            context.subscribe(&time_area, |this, _, event: &TimeAreaEvent, area_context| match event {
                TimeAreaEvent::MenuRequested(position) => {
                    this.context_menu_position = Some(*position);
                    area_context.defer(|app| run(OPEN_GRAPHS_MENU, &CommandArguments::default(), app));
                }
            }),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<EventRowKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&search_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.search(field.read(field_context).text().to_owned(), field_context),
                // What is typed is searched for at once, and the window handles Esc itself.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        let column_subscriptions = follow_column_setting(&list, COLUMNS_SETTING, context);
        Self {
            tools: tools.clone(),
            docking: docking.clone(),
            time_area,
            split: ViewSplit::new(HEIGHT_SPLIT, metrics.diagnostic_graphs_fraction),
            tab: ShownTab::Summary,
            closed_information: None,
            list,
            listed_revision: None,
            listed_selection: None,
            is_key_moving: false,
            search_field,
            filled_text: String::new(),
            open_menu: None,
            popup: None,
            context_menu_position: None,
            has_asked_for_frame: false,
            buttons: MenuButtons::default(),
            focus_handle,
            _subscriptions: subscriptions,
            _column_subscriptions: column_subscriptions,
        }
    }

    /// Registers the commands that change what `window` shows (DIAGTOOLS-120).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of them is already registered.
    fn register_commands(app: &mut App, window: &Entity<Self>) -> Result<(), CommandError> {
        for command in window_commands() {
            let (id, changed) = (command.id, window.clone());
            let handler: CommandHandler = Rc::new(move |arguments, handler_app| {
                changed.update(handler_app, |this, context| {
                    this.act(id, arguments, context)?;
                    context.notify();
                    Ok(())
                })
            });
            CommandDispatcher::register(app, command, Some(handler))?;
        }
        Ok(())
    }

    /// Does what the command `id` of the window stands for.
    ///
    /// # Errors
    ///
    /// Returns what is wrong with `arguments`.
    fn act(&mut self, id: CommandId, arguments: &CommandArguments, context: &Context<'_, Self>) -> Result<(), String> {
        match id {
            SHOW_SUMMARY => self.tab = ShownTab::Summary,
            SHOW_EVENTS => self.tab = ShownTab::Events,
            CLOSE_INFORMATION => self.closed_information = self.information(context),
            MOVE_SPLITTER => self.split.set_share(share_argument(arguments)?),
            OPEN_TOOLS_MENU => self.set_open_menu(Some(OpenMenu::Tools)),
            OPEN_GRAPHS_MENU => self.set_open_menu(Some(OpenMenu::Graphs)),
            OPEN_FILTER_MENU => {
                // Its button is in this tab.
                self.tab = ShownTab::Events;
                self.set_open_menu(Some(OpenMenu::Filter));
            }
            CLOSE_MENU => self.set_open_menu(None),
            _ => return Err(format!("{id} is no command of this window.")),
        }
        Ok(())
    }

    /// Opens `menu` in place of the open one, or closes the open one. The menu is drawn when the window is.
    fn set_open_menu(&mut self, menu: Option<OpenMenu>) {
        if menu != Some(OpenMenu::Graphs) {
            self.context_menu_position = None;
        }
        self.open_menu = menu;
        self.has_asked_for_frame = false;
    }

    /// Follows what was collected or changed. The list gets its rows when the window is drawn, so that much output costs no more than its frames.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let tools = self.tools.read(context);
        let search = tools.search().to_owned();
        if self.whole_information(context).is_none() {
            self.closed_information = None;
        }
        if self.filled_text != search {
            self.search_field.update(context, |field, field_context| {
                if field.text() != search {
                    field.set_text(&search, field_context);
                }
            });
            self.filled_text = search;
        }
        context.notify();
    }

    /// Lists only the events with `text`, by the command for it.
    fn search(&self, text: String, context: &mut Context<'_, Self>) {
        // The box is filled with what a command searched for, and that needs no command of the user.
        if self.tools.read(context).search() != text {
            context.defer(move |app| run(SEARCH_EVENTS, &CommandArguments::default().with("text", text), app));
        }
    }

    /// Returns the text of the bar with information while there is one and the user has not closed it.
    fn information(&self, app: &App) -> Option<String> {
        self.whole_information(app).filter(|text| self.closed_information.as_ref() != Some(text))
    }

    /// Returns what there is to say in the bar with information: that the user has chosen other tools than the session has (DIAGTOOLS-016), and what is missing
    /// because the runtime does not tell it (DIAGTOOLS-142).
    fn whole_information(&self, app: &App) -> Option<String> {
        let tools = self.tools.read(app);
        let changed = tools.has_other_tools_chosen(chosen_tools(app)).then_some(CHANGED_TOOLS);
        let parts: Vec<&str> = changed.into_iter().chain(tools.runtime_problem()).collect();
        (!parts.is_empty()).then(|| parts.join(" "))
    }

    /// Returns the line above the list of events when old ones were left out (DIAGTOOLS-076).
    fn left_out_text(&self, app: &App) -> Option<String> {
        let count = self.tools.read(app).events().left_out();
        (count > 0).then(|| format!("{} older events were left out.", grouped(from_count(count))))
    }

    /// Returns what a person sees of the window (DIAGTOOLS-121).
    fn state(&self, app: &App) -> Value {
        let tools = self.tools.read(app);
        let has_session = tools.has_data();
        let graphs = tools.graphs().map(|graph| {
            let has_values = tools.measurement(graph).is_some_and(|measurement| measurement.values.latest().is_some());
            json!({ "graph": graph.name(), "heading": graph.heading(has_values), "isFolded": tools.is_folded(graph) })
        });
        let graphs: Vec<Value> = if has_session { graphs.collect() } else { Vec::new() };
        let box_lines = if self.docking.read(app).is_shown(DIAGNOSTIC_TOOLS_WINDOW) { self.time_area.read(app).box_lines(app) } else { None };
        let list = self.list.read(app);
        let withheld = self.withheld_search(app);
        json!({
            "toolbar": toolbar_state(&window_items(tools, self.open_menu, &self.buttons, app), app),
            "message": tools.message(),
            "information": self.information(app),
            "sessionText": has_session.then(|| session_text(tools.now(), tools.selection())),
            "graphs": graphs,
            "hasScrollBar": has_session && tools.view().is_longer_session(tools.now()),
            "box": box_lines,
            "graphsShare": share_number(self.split.share()),
            "tabs": tool_window_tabs_state(&self.tab.tabs(tools), app),
            "selectedTab": self.tab.name(),
            "summary": summary_state(tools, app),
            "eventsToolbar": toolbar_state(&events_items(tools, self.open_menu, &self.buttons, |search_box| search_box, app), app),
            "filterRows": menu_rows_state(&OpenMenu::Filter.rows(tools, app), app),
            "search": withheld.is_none().then(|| tools.search()),
            "withheld": withheld,
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "leftOutText": self.left_out_text(app),
            "eventsMessage": self.events_message(app),
            "openMenu": self.open_menu.map(|menu| json!({ "kind": menu.name(), "rows": menu_rows_state(&menu.rows(tools, app), app) })),
        })
    }

    /// Returns why the one who reads now is not told what is searched for, if something is: a person types what the program wrote (DIAGTOOLS-139).
    fn withheld_search(&self, app: &App) -> Option<String> {
        let is_searching = !self.tools.read(app).search().is_empty();
        if is_searching { AgentPermissions::check_reading(app, &READ_PROGRAM_OUTPUT).err() } else { None }
    }

    /// Returns the text in place of rows when nothing is listed. An agent that may not read what the program writes does not learn that a search found nothing
    /// (DIAGTOOLS-139), and one that may read it learns of a place outside its folders neither that it was found nor that it was not (DIAGTOOLS-148).
    fn events_message(&self, app: &App) -> Option<&'static str> {
        let tools = self.tools.read(app);
        if self.withheld_search(app).is_some() {
            return None;
        }
        match (tools.events().count_in(tools.selection()), tools.told_rows(&FileAccess::now(app)).row_count()) {
            (0, _) => Some("There are no events."),
            (_, 0) => Some("No event matches."),
            (_, _) => None,
        }
    }
}

/// What the user does in the window.
impl DiagnosticToolsWindow {
    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&self, event: ColumnListEvent<EventRowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key: EventRowKey::Link(number), .. } if self.is_key_moving => {
                // The keys go on from the event to the one after it, not into its second row.
                let rows = self.list.read(context).rows();
                let after = rows.position(EventRowKey::Link(number)).and_then(|position| rows.key_at(position.saturating_add(1)));
                if let Some(EventRowKey::Event(next) | EventRowKey::Link(next)) = after {
                    select_event(next, context);
                }
            }
            ColumnListEvent::Selected { key: EventRowKey::Link(_), .. } | ColumnListEvent::Activated(EventRowKey::Link(_)) => go_to_source(context),
            ColumnListEvent::Selected { key: EventRowKey::Event(number), .. } => select_event(number, context),
            ColumnListEvent::Activated(EventRowKey::Event(number)) => {
                select_event(number, context);
                go_to_source(context);
            }
            ColumnListEvent::ContextMenuRequested { key, .. } => {
                if let Some(EventRowKey::Event(number)) = key {
                    select_event(number, context);
                }
            }
            // Its rows have no check boxes, and its headings do not sort and have no filters. What the user does with the columns goes into their setting.
            ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Passes a key pressed in the window, but not in the search box, on to the list while that is in view.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.tab != ShownTab::Events || !self.focus_handle.is_focused(window) {
            return;
        }
        self.is_key_moving = true;
        let is_handled = self.list.update(context, |list, list_context| list.key_down(event, list_context));
        // What the list tells comes before this.
        let window_entity = context.entity();
        context.defer(move |app| window_entity.update(app, |this, _| this.is_key_moving = false));
        if is_handled {
            context.stop_propagation();
        }
    }

    /// Handles Esc in the search box before the box gets it: it empties the box, and goes on to the active document when that is empty (DIAGTOOLS-075).
    fn search_box_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        if is_escape && self.search_field.focus_handle(context).is_focused(window) && !self.search_field.read(context).text().is_empty() {
            self.search(String::new(), context);
            context.stop_propagation();
        }
    }

    /// Draws the open menu when it is not drawn yet, and takes away the drawn one when it is not the open menu any more.
    fn show_open_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.popup.as_ref().map(|(shown, _, _)| *shown) == self.open_menu {
            return;
        }
        if let Some((_, popup, _)) = self.popup.take() {
            // The subscription is gone, so that the menu that takes its place stays open.
            popup.update(context, |menu, menu_context| menu.dismiss(window, menu_context));
        }
        let Some(menu) = self.open_menu else { return };
        let origin = match menu {
            OpenMenu::Graphs => self.context_menu_position.or_else(|| self.time_area.read(context).menu_origin()),
            OpenMenu::Tools | OpenMenu::Filter => self.buttons.origin(menu),
        };
        let Some(origin) = origin else {
            // The button is drawn in this frame for the first time: the menu is drawn in the next one.
            if !self.has_asked_for_frame {
                self.has_asked_for_frame = true;
                context.notify();
            }
            return;
        };
        let rows = menu.rows(self.tools.read(context), context);
        let popup = context.new(|popup_context| MenuPopup::new(rows, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.popup = None;
                this.open_menu = None;
                this.context_menu_position = None;
                popup_context.notify();
            }
        });
        self.popup = Some((menu, popup, subscription));
    }
}

/// How the window is drawn.
impl DiagnosticToolsWindow {
    /// Gives the list the rows that there are now, if they are others than it has, and shows the selected event when that is another one.
    fn refresh_list(&mut self, context: &mut Context<'_, Self>) {
        let tools = self.tools.read(context);
        let (revision, selected) = (Some(tools.rows_revision()), tools.selected_event_number());
        if self.listed_revision == revision {
            return;
        }
        let (rows, message) = (tools.event_rows(), self.events_message(context).map(Into::into));
        let moved_to = selected.filter(|_| selected != self.listed_selection);
        self.listed_revision = revision;
        self.listed_selection = selected;
        self.list.update(context, |list, list_context| {
            list.set_rows(rows, message, list_context);
            if let Some(number) = moved_to {
                list.scroll_to(EventRowKey::Event(number), list_context);
            }
        });
    }

    /// Returns the bar with information (DIAGTOOLS-016, DIAGTOOLS-142).
    fn render_information(&self, theme: &Theme, window: &Window, app: &App) -> Option<Div> {
        let text = self.information(app)?;
        let (colors, gap) = (&theme.colors, to_pixels(theme.metrics.list_cell_inset));
        let close = div()
            .id("diagnostic-tools-close-information")
            .debug_selector(|| format!("{CLOSE_INFORMATION}-button"))
            .flex_none()
            .child(icon("close", window))
            .on_click(|_, _, click_app| click_app.defer(|clicked_app| run(CLOSE_INFORMATION, &CommandArguments::default(), clicked_app)));
        let bar = div().debug_selector(|| "diagnostic-tools-information".to_owned()).flex_none().flex().items_center().px(gap).gap(gap);
        let bar = bar.min_h(to_pixels(theme.metrics.diagnostic_information_height)).bg(to_color(colors.git_message_bar_fill));
        let bar = bar.border_t_1().border_b_1().border_color(to_color(colors.pane_border));
        Some(bar.child(div().flex_none().child(icon("message", window))).child(div().flex_1().min_w_0().child(text)).child(close))
    }

    /// Returns the tabs with the content of the one in view.
    fn render_tabs(&mut self, theme: &Theme, context: &mut Context<'_, Self>) -> AnyElement {
        let tab_body = match self.tab {
            ShownTab::Summary => render_summary(self.tools.read(context), context).into_any_element(),
            ShownTab::Events => {
                self.refresh_list(context);
                let search_field = self.search_field.clone();
                let items = events_items(self.tools.read(context), self.open_menu, &self.buttons, |search_box| search_box.with_field(search_field), context);
                let left_out = self.left_out_text(context).map(|text| {
                    let line = div().debug_selector(|| "diagnostic-tools-left-out".to_owned()).flex_none().px(to_pixels(theme.metrics.list_cell_inset));
                    line.text_color(to_color(theme.colors.text_secondary)).child(text)
                });
                let list = div().flex_1().min_h_0().child(self.list.clone());
                div().flex().flex_col().size_full().child(tool_window_toolbar(items, context)).children(left_out).child(list).into_any_element()
            }
        };
        let tabs = tool_window_tabs(self.tab.tabs(self.tools.read(context)), context).border_b_1().border_color(to_color(theme.colors.tool_window_tab_frame));
        div().flex().flex_col().size_full().child(tabs).child(div().flex_1().min_h_0().child(tab_body)).into_any_element()
    }

    /// Returns what stands below the toolbar: the message while there is nothing to look at, or the time line and the tabs.
    fn render_session(&mut self, theme: &Theme, context: &mut Context<'_, Self>) -> AnyElement {
        let tools = self.tools.read(context);
        let gap = to_pixels(theme.metrics.list_cell_inset);
        if let Some(text) = tools.message() {
            let message = div().debug_selector(|| "diagnostic-tools-message".to_owned()).min_w_0().p(gap).text_center().child(text);
            let room = div().debug_selector(|| "diagnostic-tools-without-data".to_owned()).flex_1().min_h_0().flex().items_center().justify_center();
            return room.child(message).into_any_element();
        }
        let text = session_text(tools.now(), tools.selection());
        let line = div().debug_selector(|| "diagnostic-tools-session".to_owned()).flex_none().px(gap).whitespace_nowrap().overflow_hidden().child(text);
        let tabs = self.render_tabs(theme, context);
        let split = self.split.render((self.time_area.clone().into_any_element(), tabs), |this: &mut Self| &mut this.split, theme, context);
        div().flex_1().min_h_0().flex().flex_col().child(line).child(split).into_any_element()
    }
}

impl Focusable for DiagnosticToolsWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for DiagnosticToolsWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.show_open_menu(window, context);
        let theme = ActiveTheme::of(context);
        let items = window_items(self.tools.read(context), self.open_menu, &self.buttons, context);
        let session = self.render_session(&theme, context);
        div()
            .id("diagnostic-tools-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .capture_key_down(context.listener(Self::search_box_key_down))
            .on_key_down(context.listener(Self::key_down))
            .children(self.render_information(&theme, window, context))
            .child(tool_window_toolbar(items, context))
            .child(session)
            .children(self.popup.as_ref().map(|(_, popup, _)| popup.clone()))
    }
}

/// Returns whether the user wants the use of the processor and the memory to be measured.
fn chosen_tools(app: &App) -> [bool; 2] {
    [DiagnosticTool::CpuUsage, DiagnosticTool::MemoryUsage].map(|tool| tool.is_chosen(app))
}

/// Selects the event `number` after the current update.
fn select_event(number: u64, app: &mut App) {
    let arguments = CommandArguments::default().with("event", number.to_string());
    app.defer(move |later_app| run(SELECT_EVENT, &arguments, later_app));
}

/// Goes to the place of the selected event after the current update, if it has one (DIAGTOOLS-072).
fn go_to_source(app: &mut App) {
    app.defer(|later_app| {
        if CommandDispatcher::is_enabled(later_app, GO_TO_SOURCE) {
            run(GO_TO_SOURCE, &CommandArguments::default(), later_app);
        }
    });
}
