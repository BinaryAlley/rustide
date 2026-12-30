//! The [`CoverageWindow`] type and its registration (COVERAGE-050 to COVERAGE-059, COVERAGE-070).

use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Pixels, Point, Render, SharedString, StatefulInteractiveElement as _, Styled, Subscription, Window, div, point,
};
use rustide_commands::{Command, CommandArguments, CommandId};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, ColumnListLook, ColumnSorting, CommandDispatcher, DefaultPlace, DockingService, GroupPlace, ListRows, MenuChoice,
    MenuPopup, MenuPopupEvent, NavigationService, OutputService, RegistrationError, SelectionChange, SettingsRegistry, SortDirection, StateRegistry, TextField,
    TextFieldEvent, TextFieldStyle, ToolWindowEntry, ToolWindowId, ToolbarItem, follow_column_setting, register_tool_window, to_color, to_pixels, tool_window,
    tool_window_tabs, tool_window_toolbar,
};
use rustide_workspace::OutputText;

use crate::{
    coverage_columns::{COLUMNS_SETTING, coverage_content},
    coverage_rows::CoverageRows,
    coverage_settings::SHOW_TOOLBAR,
    coverage_view::CoverageView,
    log_rows::{LogRows, log_content},
    risk_hotspots::{HotspotRows, hotspot_content},
    shown_view::ShownView,
    summary_rows::{SummaryRows, summary_content},
    view_commands::{FILTER, FILTER_HOTSPOTS, OPEN_CLASS, OPEN_METHOD, SELECT_HOTSPOT, SELECT_ROW, SORT, TOGGLE_GROUP},
    window_controls::{BoxList, OpenBox, WindowBoxes, choices_of, notice, table_message, toolbar_items, view_controls, view_tabs},
    window_state::window_state,
};

/// The window's identifier.
pub(crate) const COVERAGE_WINDOW: ToolWindowId = ToolWindowId::new("code-coverage");

/// What the window is called.
const TITLE: &str = "Code Coverage";

/// Where its tab stands below the documents: between those of the Error List and of the Output window (COVERAGE-051).
const PLACE: DefaultPlace = DefaultPlace::BelowDocuments(GroupPlace::new(250));

/// Shows the window.
const SHOW_WINDOW: CommandId = CommandId::new("view.code-coverage");

/// Shows the window from which tests are run.
pub(crate) const SHOW_TESTS: CommandId = CommandId::new("view.test-explorer");

/// The state of the window (COVERAGE-121).
const WINDOW_STATE: &str = "code-coverage.window";

/// What the toolbar shows while a run of tests goes on.
const RUNNING: &str = "Tests are running\u{2026}";

/// What stands in place of the first three views before there are results.
pub(crate) const BEGINNING: &str = "Run tests to see here which code they cover.";

/// What the link beside [`BEGINNING`] says.
pub(crate) const BEGINNING_LINK: &str = "Open Test Explorer";

/// The four lists of the window, of which one is shown.
#[derive(Debug)]
pub(crate) struct WindowLists {
    /// The table of classes.
    pub(crate) classes: Entity<ColumnList<CoverageRows>>,
    /// The numbers of the run.
    summary: Entity<ColumnList<SummaryRows>>,
    /// The hotspots.
    pub(crate) hotspots: Entity<ColumnList<HotspotRows>>,
    /// The lines of the output.
    log: Entity<ColumnList<LogRows>>,
}

/// The tool window. What it shows belongs to the [`CoverageView`].
pub(crate) struct CoverageWindow {
    /// What is shown.
    pub(crate) view: Entity<CoverageView>,
    /// The lists.
    pub(crate) lists: WindowLists,
    /// The box with the text that the classes are filtered by.
    class_field: Entity<TextField>,
    /// The box with the text that the hotspots are filtered by.
    hotspot_field: Entity<TextField>,
    /// Where the boxes with lists are drawn.
    boxes: WindowBoxes,
    /// The open list of a box and the subscription to its events.
    open_list: Option<(BoxList, Entity<MenuPopup>, Subscription)>,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to what is shown, to the lists and to the boxes.
    _subscriptions: Vec<Subscription>,
}

/// Registers the window that shows `view` in `docking`, with its command and its state.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_coverage_window(app: &mut App, view: &Entity<CoverageView>, docking: &Entity<DockingService>) -> Result<(), RegistrationError> {
    let window = app.new(|context| CoverageWindow::new(view, context));
    let (shown, known) = (window.clone(), docking.clone());
    StateRegistry::register(
        app,
        WINDOW_STATE,
        "The window Code Coverage: whether it is shown, its toolbar, its views and which one is chosen, the line below them, the text in place of rows, and what the chosen view shows. For coverage these are the controls above the table, the grouping and those there are to choose from, the filter, the order, the columns with their widths, how many classes are hidden, and up to 200 rows with the number of rows (rowCount) and the position of the first one given (firstRow): the first ones, or those that end with the row selected last. The rows have the assembly, the namespace and the class that the commands ask for. For risk-hotspots it is the same with methods, for summary the names and values of its rows. The lines of the log are those of the output Code Coverage. While rows are made, isUpdating is true. Classes in files whose text is closed to AI agents are left out for them everywhere.",
        Rc::new(move |reader_app| window_state(shown.read(reader_app), known.read(reader_app).is_shown(COVERAGE_WINDOW), reader_app)),
    )
    .map_err(|id| RegistrationError::DuplicateState { id })?;
    let prepared = view.clone();
    StateRegistry::set_preparation(app, WINDOW_STATE, Rc::new(move |prepare_app| CoverageView::prepare(&prepared, prepare_app)));
    let registered = tool_window(ToolWindowEntry::new(TITLE, &window, app), PLACE).closed_at_first();
    let show = Command::new(SHOW_WINDOW, TITLE).with_icon("code-coverage");
    register_tool_window(app, docking, COVERAGE_WINDOW, registered, show)?;
    Ok(())
}

impl WindowLists {
    /// Creates the lists for `view`, which all have the focus of the window, `focus`.
    fn new(view: &Entity<CoverageView>, focus: &FocusHandle, context: &mut Context<'_, CoverageWindow>) -> Self {
        let metrics = ActiveTheme::of(context).metrics;
        let row_height = metrics.coverage_row_height;
        let shown = view.clone();
        let classes = context.new(|_| {
            let rows = CoverageRows::default();
            ColumnList::new("code-coverage", coverage_content(&metrics), rows, move |app| shown.read(app).selection(), focus.clone())
                .with_row_height(row_height)
                .with_minimum_width("name", metrics.coverage_name_minimum_width)
                .with_sortable_headings()
        });
        let of_hotspots = view.clone();
        let hotspots = context.new(|_| {
            let rows = HotspotRows::default();
            ColumnList::new("risk-hotspots", hotspot_content(&metrics), rows, move |app| of_hotspots.read(app).hotspot_selection(), focus.clone())
                .with_row_height(row_height)
        });
        let of_summary = view.clone();
        let summary = context.new(|list_context| {
            let rows = SummaryRows::default();
            let columns = summary_content(&metrics);
            let mut list = ColumnList::new("coverage-summary", columns, rows, move |app| of_summary.read(app).summary_selection(), focus.clone());
            list.set_content(summary_content(&metrics), ColumnListLook::Rows, list_context);
            list.set_row_height(row_height, list_context);
            list
        });
        let of_log = view.clone();
        let log = context.new(|list_context| {
            let mut list = ColumnList::new("coverage-log", log_content(), LogRows::default(), move |app| of_log.read(app).log_selection(), focus.clone());
            list.set_content(log_content(), ColumnListLook::Text, list_context);
            list
        });
        Self { classes, summary, hotspots, log }
    }

    /// Returns the list of the view `shown`.
    fn shown(&self, shown: ShownView) -> AnyElement {
        match shown {
            ShownView::Coverage => self.classes.clone().into_any_element(),
            ShownView::Summary => self.summary.clone().into_any_element(),
            ShownView::RiskHotspots => self.hotspots.clone().into_any_element(),
            ShownView::Log => self.log.clone().into_any_element(),
        }
    }

    /// Passes `event` on to the list of the view `shown`, and returns whether that did something with it.
    fn key_down(&self, shown: ShownView, event: &KeyDownEvent, context: &mut Context<'_, CoverageWindow>) -> bool {
        match shown {
            ShownView::Coverage => self.classes.update(context, |list, list_context| list.key_down(event, list_context)),
            ShownView::Summary => self.summary.update(context, |list, list_context| list.key_down(event, list_context)),
            ShownView::RiskHotspots => self.hotspots.update(context, |list, list_context| list.key_down(event, list_context)),
            ShownView::Log => self.log.update(context, |list, list_context| list.key_down(event, list_context)),
        }
    }
}

impl CoverageWindow {
    /// Creates the window that shows `view`.
    fn new(view: &Entity<CoverageView>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let lists = WindowLists::new(view, &focus_handle, context);
        let theme = ActiveTheme::of(context);
        let style = TextFieldStyle {
            caret: to_color(theme.colors.search_box_caret),
            caret_width: to_pixels(theme.metrics.editor_caret_width),
            selection: to_color(theme.colors.search_box_selection_fill),
        };
        let [class_field, hotspot_field] = [style, style].map(|look| context.new(|field_context| TextField::new("", look, field_context).keeping_focus()));
        let outputs = OutputService::global(context);
        let mut subscriptions = vec![
            context.observe(view, |this, _, observer_context| this.refresh(observer_context)),
            context.observe(&outputs, |this, _, observer_context| this.refresh_log(observer_context)),
            context.observe_global::<SettingsRegistry>(|_, observer_context| observer_context.notify()),
            context.subscribe(&lists.classes, |this, _, event: &ColumnListEvent<u64>, list_context| this.handle_class_event(*event, list_context)),
            context.subscribe(&lists.hotspots, |this, _, event: &ColumnListEvent<u64>, list_context| this.handle_hotspot_event(*event, list_context)),
            context.subscribe(&class_field, |_, field, event: &TextFieldEvent, field_context| filter_by(FILTER, &field, event, field_context)),
            context.subscribe(&hotspot_field, |_, field, event: &TextFieldEvent, field_context| filter_by(FILTER_HOTSPOTS, &field, event, field_context)),
        ];
        subscriptions.extend(follow_column_setting(&lists.classes, COLUMNS_SETTING, context));
        let mut window = Self {
            view: view.clone(),
            lists,
            class_field,
            hotspot_field,
            boxes: WindowBoxes::default(),
            open_list: None,
            focus_handle,
            _subscriptions: subscriptions,
        };
        window.refresh(context);
        window.refresh_log(context);
        window
    }

    /// Shows the rows as they are now.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let view = self.view.read(context);
        let (rows, hotspots, sorting) = (view.table().rows.clone(), view.hotspots().clone(), view.choices().sorting);
        let summary = view.run().map_or_default(|run| SummaryRows::new(run, view.table().totals));
        let messages = [ShownView::Coverage, ShownView::RiskHotspots].map(|shown| table_message(view, shown).map(SharedString::from));
        let filters = [view.choices().filter.clone(), view.hotspot_choices().filter.clone()];
        let [class_message, hotspot_message] = messages;
        self.lists.classes.update(context, |list, list_context| {
            list.set_sorting(Some(sorting), list_context);
            list.set_rows(rows, class_message, list_context);
        });
        self.lists.hotspots.update(context, |list, list_context| list.set_rows(hotspots, hotspot_message, list_context));
        self.lists.summary.update(context, |list, list_context| list.set_rows(summary, None, list_context));
        for (field, filter) in [&self.class_field, &self.hotspot_field].into_iter().zip(filters) {
            field.update(context, |shown, field_context| {
                // What the user has typed keeps its capitals.
                if shown.text().to_lowercase() != filter.to_lowercase() {
                    shown.set_text(&filter, field_context);
                }
            });
        }
        context.notify();
    }

    /// Shows the lines of the output as they are now, and goes on showing the last one when it was in view.
    fn refresh_log(&mut self, context: &mut Context<'_, Self>) {
        let Some(lines) = self.view.read(context).service().read(context).output().map(OutputText::snapshot) else { return };
        let list = self.lists.log.read(context);
        let rows = list.rows().followed_by(lines);
        let was_at_end = list.rows_on_screen(context).end >= list.rows().row_count();
        if rows.row_count() == list.rows().row_count() && rows.key_at(0) == list.rows().key_at(0) {
            return;
        }
        let lowest = rows.row_count().checked_sub(1).and_then(|position| rows.key_at(position)).filter(|_| was_at_end);
        self.lists.log.update(context, |shown, list_context| {
            shown.set_rows(rows, None, list_context);
            if let Some(key) = lowest {
                shown.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Returns the arguments that name the row `key` of the table to the commands, and whether it is a class.
    fn row_arguments(&self, key: u64, app: &App) -> Option<(CommandArguments, bool)> {
        let row = self.view.read(app).table().rows.row_of(key)?;
        let mut arguments = CommandArguments::default();
        if !row.group.assembly.is_empty() {
            arguments = arguments.with("assembly", row.group.assembly.clone());
        }
        if let Some(namespace) = row.group.namespace.clone() {
            arguments = arguments.with("namespace", namespace);
        }
        if let Some(class) = row.class.clone() {
            arguments = arguments.with("class", class);
        }
        Some((arguments, row.class.is_some()))
    }

    /// Reacts to the mouse and the keys in the table by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_class_event(&self, event: ColumnListEvent<u64>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, change } => {
                let Some((arguments, _)) = self.row_arguments(key, context) else { return };
                context.defer(move |app| run(SELECT_ROW, &arguments.with("selection", change.name()), app));
            }
            ColumnListEvent::Activated(key) => {
                let Some((arguments, is_class)) = self.row_arguments(key, context) else { return };
                context.defer(move |app| {
                    run(SELECT_ROW, &arguments.clone().with("selection", SelectionChange::Only.name()), app);
                    if is_class {
                        NavigationService::record_tool_window_activation(app, COVERAGE_WINDOW);
                    }
                    run(if is_class { OPEN_CLASS } else { TOGGLE_GROUP }, &arguments, app);
                });
            }
            ColumnListEvent::HeadingClicked(column) => {
                let sorting = next_sorting(self.view.read(context).choices().sorting, column);
                let arguments = CommandArguments::default().with("column", sorting.column).with("direction", sorting.direction.name());
                context.defer(move |app| run(SORT, &arguments, app));
            }
            // The setting follows the columns by itself, and the table has no menu, no boxes to check and no filters in its headings.
            ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved
            | ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::FilterRequested(_) => {}
        }
    }

    /// Reacts to the mouse and the keys in the list of hotspots, as [`Self::handle_class_event`] does for the table.
    fn handle_hotspot_event(&self, event: ColumnListEvent<u64>, context: &mut Context<'_, Self>) {
        let (key, change, is_opened) = match event {
            ColumnListEvent::Selected { key, change } => (key, change, false),
            ColumnListEvent::Activated(key) => (key, SelectionChange::Only, true),
            ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved
            | ColumnListEvent::ContextMenuRequested { .. }
            | ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::FilterRequested(_) => return,
        };
        let Some(hotspot) = self.view.read(context).hotspots().hotspot_of(key) else { return };
        let arguments =
            CommandArguments::default().with("assembly", hotspot.assembly.clone()).with("class", hotspot.class.clone()).with("method", hotspot.member.clone());
        context.defer(move |app| {
            run(SELECT_HOTSPOT, &arguments.clone().with("selection", change.name()), app);
            if is_opened {
                NavigationService::record_tool_window_activation(app, COVERAGE_WINDOW);
                run(OPEN_METHOD, &arguments, app);
            }
        });
    }

    /// Opens the list of the box `list` below it.
    fn open_box(&mut self, list: BoxList, window: &mut Window, context: &mut Context<'_, Self>) {
        let choices: Vec<MenuChoice> = choices_of(self.view.read(context), list);
        let border = to_pixels(ActiveTheme::of(context).metrics.toolbar_box_border);
        let origin = self.boxes.bounds_of(list).get().map_or_else(Point::default, |drawn| point(drawn.left() + border, drawn.bottom() - border));
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_list = None;
                popup_context.notify();
            }
        });
        self.open_list = Some((list, popup, subscription));
        context.notify();
    }

    /// Passes a key pressed in the window, but not in a control above the list, on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let shown = self.view.read(context).shown();
        if self.focus_handle.is_focused(window) && self.lists.key_down(shown, event, context) {
            context.stop_propagation();
        }
    }

    /// Handles Esc in a filter box before the box gets it: it empties the box, and goes on to the active document when that is empty.
    fn controls_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        for (field, command) in [(&self.class_field, FILTER), (&self.hotspot_field, FILTER_HOTSPOTS)] {
            if is_escape && field.focus_handle(context).is_focused(window) && !field.read(context).text().is_empty() {
                context.defer(move |app| run(command, &CommandArguments::default().with("text", ""), app));
                context.stop_propagation();
            }
        }
    }

    /// Returns the list whose box is open.
    pub(crate) fn opened_box(&self) -> Option<BoxList> {
        self.open_list.as_ref().map(|(list, _, _)| *list)
    }

    /// Returns the controls above the list of the chosen view, which some views do not have.
    fn render_controls(&self, context: &mut Context<'_, Self>) -> Option<Div> {
        let this = context.entity();
        let open: OpenBox =
            Rc::new(move |list: BoxList, window: &mut Window, app: &mut App| this.update(app, |shown, box_context| shown.open_box(list, window, box_context)));
        let fields = [self.class_field.clone(), self.hotspot_field.clone()];
        let prepared = (&self.boxes, fields, open);
        let view = self.view.read(context);
        let assembly = view.hotspot_choices().assembly.as_ref();
        let items: Vec<ToolbarItem> = view_controls(view, assembly, &ActiveTheme::of(context).metrics, self.opened_box(), Some(&prepared));
        (!items.is_empty()).then(|| div().flex_none().capture_key_down(context.listener(Self::controls_key_down)).child(tool_window_toolbar(items, context)))
    }
}

impl Focusable for CoverageWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for CoverageWindow {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let has_toolbar = SettingsRegistry::get(context, &SHOW_TOOLBAR);
        let view = self.view.read(context);
        let (shown, has_run) = (view.shown(), view.run().is_some());
        let is_running = view.service().read(context).is_running();
        let line = notice(view, context);
        let theme = ActiveTheme::of(context);
        let (dim, inset) = (to_color(theme.colors.text_dim), to_pixels(theme.metrics.tool_window_tab_text_inset));
        let text_line = |name: &'static str, text: String| div().debug_selector(move || name.to_owned()).flex_none().px(inset).text_color(dim).child(text);
        let toolbar = has_toolbar.then(|| {
            let running = is_running.then(|| text_line("code-coverage-running", RUNNING.to_owned()));
            let buttons = tool_window_toolbar(toolbar_items(context), context).flex_1().min_w_0();
            div().flex_none().flex().flex_row().items_center().child(buttons).children(running)
        });
        let body = if has_run || shown == ShownView::Log {
            div().flex_1().min_h_0().child(self.lists.shown(shown))
        } else {
            div().flex_1().min_h_0().child(render_beginning(inset, context))
        };
        div()
            .id("code-coverage-window")
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .children(toolbar)
            .child(tool_window_tabs(view_tabs(shown), context))
            .children(self.render_controls(context).filter(|_| has_run))
            .child(body)
            .children(line.map(|text| text_line("code-coverage-notice", text)))
            .children(self.open_list.as_ref().map(|(_, popup, _)| popup.clone()))
    }
}

/// Returns what stands in place of a view before there are results: words, and a link to the window that runs tests, `inset` from the left.
fn render_beginning(inset: Pixels, app: &App) -> Div {
    let colors = &ActiveTheme::of(app).colors;
    let color = if CommandDispatcher::is_implemented(app, SHOW_TESTS) { colors.link_text } else { colors.not_implemented_text };
    let link = div().id("code-coverage-tests-link").debug_selector(|| "code-coverage-tests-link".to_owned());
    let link = link.text_color(to_color(color)).cursor_pointer().hover(Styled::underline).child(BEGINNING_LINK);
    div()
        .p(inset)
        .flex()
        .flex_row()
        .gap(inset)
        .text_color(to_color(colors.text_primary))
        .child(BEGINNING)
        .child(link.on_click(|_, _, click_app| run(SHOW_TESTS, &CommandArguments::default(), click_app)))
}

/// Returns the sorting after a click on the heading of `column` while the rows are sorted as `current` says: upwards at first, and turned around by the next
/// click. There is no state without an order (COVERAGE-053).
fn next_sorting(current: ColumnSorting, column: &'static str) -> ColumnSorting {
    let is_turned = current.column == column && current.direction == SortDirection::Up;
    ColumnSorting { column, direction: if is_turned { SortDirection::Down } else { SortDirection::Up } }
}

/// Filters by the text of `field` with `command` when `event` says that it changed. It runs after the current update.
fn filter_by(command: CommandId, field: &Entity<TextField>, event: &TextFieldEvent, context: &mut Context<'_, CoverageWindow>) {
    match event {
        TextFieldEvent::Changed => {
            let text = field.read(context).text().to_owned();
            context.defer(move |app| run(command, &CommandArguments::default().with("text", text), app));
        }
        TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
    }
}

/// Runs `command` with `arguments`.
fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "Code Coverage");
}

#[cfg(test)]
#[path = "../tests/unit/coverage_window.rs"]
mod tests;
