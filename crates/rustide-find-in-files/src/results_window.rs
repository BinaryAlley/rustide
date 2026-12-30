//! The [`ResultsWindow`] type: the window with the results (FINDFILES-030 to FINDFILES-035).

use std::{mem, ops::Range, rc::Rc};

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, Styled as _, Subscription, UniformListScrollHandle, Window, div, point, px, uniform_list,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, ColumnListLook, ColumnSorting, CommandDispatcher, DockingService, FileAccess, KeptScrollBar, ListRows as _,
    ListScrollBar, MenuChoice, MenuPopup, MenuPopupEvent, NavigationService, SelectionChange, SettingsRegistry, TextField, TextFieldEvent, TextFieldStyle,
    ToolWindowId, ToolWindowNavigation, ToolbarButtonBounds, menu_rows_state, progress_line, to_color, to_pixels, tool_window_toolbar, toolbar_state,
};
use serde_json::{Value, json};

use crate::{
    FindInFiles,
    column_filter_list::ColumnFilterList,
    column_filters::FilteredColumn,
    file_filter::FileFilter,
    find_commands::{FIND_KEY_CONTEXT, GO_TO_RESULT},
    grouping::Grouping,
    replaced_files::{ReplacedFiles, UnwrittenFile},
    result_columns::{COLUMNS_SETTING, FILE, HIDDEN_AT_FIRST, group_text, result_content, result_line, shown_code, text_content},
    result_row_key::ResultRowKey,
    result_rows::{ResultRowContent, ResultRows},
    result_set::{ColumnFilterRequested, ResultSet},
    results_menu::results_menu,
    results_toolbar::{description, summary, toolbar_items},
    window_commands::{FILTER_RESULTS, GROUP_BY, RESULTS_KEY_CONTEXT, SEARCH_RESULTS, SHOW_COLUMN_FILTER, SORT_RESULTS, UNSORTED},
};

/// The most files that a replacement could not change that show at once. One scrolls to the others.
const MOST_UNWRITTEN_ROWS: usize = 5;

/// A window with results: the toolbar, a line that repeats the search, the list, and a line with the numbers. The results and what is selected among them
/// belong to a [`ResultSet`].
#[derive(Debug)]
pub(crate) struct ResultsWindow {
    /// Find in Files, which knows on which window the commands act.
    service: Entity<FindInFiles>,
    /// The results that the window shows.
    pub(crate) set: Entity<ResultSet>,
    /// The tool window that it is in.
    tool_window: ToolWindowId,
    /// The tool windows, which know whether this one can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    pub(crate) list: Entity<ColumnList<ResultRows>>,
    /// Whether the list shows plain text.
    is_text: bool,
    /// The row that was selected last when the list was refreshed, to show it once another is.
    current: Option<ResultRowKey>,
    /// The search whose results the list shows.
    operation: Option<u64>,
    /// The focus handle of the whole window.
    pub(crate) focus_handle: FocusHandle,
    /// The box with the text that the shown results have.
    search_field: Entity<TextField>,
    /// The text by which the results were filtered when the box was filled last.
    filled_text: String,
    /// The boxes of the toolbar that open a list, each with its command and where it is drawn.
    list_boxes: [(CommandId, ToolbarButtonBounds); 2],
    /// The open list with the command of its box.
    open_list: Option<(CommandId, Entity<MenuPopup>, Subscription)>,
    /// The list of a column's values, while the user has it open or waits for it.
    pub(crate) column_filter: Option<ColumnFilterList>,
    /// How far the list of the files that a replacement could not change is scrolled.
    unwritten_scroll: UniformListScrollHandle,
    /// Where the context menu opens when the window is drawn next.
    pending_context_menu: Option<Point<Pixels>>,
    /// The open context menu.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The subscriptions to the results, the settings, the wishes for the list of a column, the list control and the search box.
    _subscriptions: [Subscription; 5],
}

impl ResultsWindow {
    /// Creates what the tool window `tool_window` of `docking` contains, which shows the results `set` of `service`.
    pub(crate) fn new(
        service: &Entity<FindInFiles>,
        set: &Entity<ResultSet>,
        (docking, tool_window): (&Entity<DockingService>, ToolWindowId),
        context: &mut Context<'_, Self>,
    ) -> Self {
        let focus_handle = context.focus_handle();
        let theme = ActiveTheme::of(context);
        let (columns, row_height) = (result_content(&theme.metrics), theme.metrics.find_results_row_height);
        let rows = set.read(context).results.rows().clone();
        let (selecting, list_focus) = (set.clone(), focus_handle.clone());
        let list = context.new(|_| {
            ColumnList::new("find-results", columns, rows, move |app| &selecting.read(app).selection, list_focus)
                .with_row_height(row_height)
                .with_hidden_at_first(&HIDDEN_AT_FIRST)
                .with_filters(&FilteredColumn::IDS)
                .with_sortable_headings()
                .with_minimum_width(FILE, theme.metrics.find_results_file_minimum_width)
        });
        let style = TextFieldStyle {
            caret: to_color(theme.colors.search_box_caret),
            caret_width: to_pixels(theme.metrics.editor_caret_width),
            selection: to_color(theme.colors.search_box_selection_fill),
        };
        let search_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.refresh(observer_context)),
            context.observe_global::<SettingsRegistry>(Self::refresh),
            context.subscribe(set, |this, _, ColumnFilterRequested(column), set_context| this.open_column_filter(*column, set_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<ResultRowKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&search_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.search_results(field.read(field_context).text().to_owned(), field_context),
                // What is typed is searched for at once, and the window handles Esc itself.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        let mut window = Self {
            service: service.clone(),
            set: set.clone(),
            tool_window,
            unwritten_scroll: UniformListScrollHandle::new(),
            docking: docking.clone(),
            list,
            is_text: false,
            current: None,
            operation: None,
            focus_handle,
            search_field,
            filled_text: String::new(),
            list_boxes: [FILTER_RESULTS, GROUP_BY].map(|command| (command, ToolbarButtonBounds::default())),
            open_list: None,
            column_filter: None,
            pending_context_menu: None,
            context_menu: None,
            _subscriptions: subscriptions,
        };
        window.refresh(context);
        window
    }

    /// Returns how the window `window` takes part in the navigation history: with the row selected last (NAVHIST-024).
    pub(crate) fn navigation(window: &Entity<Self>) -> ToolWindowNavigation {
        let (selected, selecting) = (window.clone(), window.clone());
        ToolWindowNavigation {
            selected_item: Rc::new(move |reader_app| {
                let set = selected.read(reader_app).set.read(reader_app);
                set.selection.current_selected(set.results.rows()).map(|key| key.to_string())
            }),
            select_item: Rc::new(move |item, select_app| {
                let key = ResultRowKey::from_text(item).ok_or_else(|| format!("{item} is not a row of the results"))?;
                let set = selecting.read(select_app).set.clone();
                if set.read(select_app).results.rows().position(key).is_some() {
                    ResultSet::select(&set, key, SelectionChange::Only, select_app);
                }
                Ok(())
            }),
        }
    }

    /// Shows the results as they are now, those of a new search from the top (FINDFILES-020), and the row selected last if that is another one than before
    /// (FINDFILES-035).
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let set = self.set.read(context);
        let rows = set.results.rows().clone();
        let current = set.selection.current(&rows);
        let is_text = set.is_shown_as_text();
        let has_other_look = mem::replace(&mut self.is_text, is_text) != is_text;
        let is_moved = current != self.current;
        self.current = current;
        let operation = set.search.as_ref().map(|search| search.operation);
        let is_new_search = operation != self.operation;
        self.operation = operation;
        let filter_text = set.filters.text().to_owned();
        let sorting = set.sorting;
        let filtered = set.filters.columns().filtered_columns().map(FilteredColumn::id).collect();
        if self.filled_text != filter_text {
            self.search_field.update(context, |field, field_context| {
                if field.text() != filter_text {
                    field.set_text(&filter_text, field_context);
                }
            });
            self.filled_text = filter_text;
        }
        let theme = ActiveTheme::of(context);
        let arrangement = SettingsRegistry::get(context, &COLUMNS_SETTING);
        self.list.update(context, |list, list_context| {
            if has_other_look {
                let (shown, look) = if is_text { (text_content(), ColumnListLook::Text) } else { (result_content(&theme.metrics), ColumnListLook::Table) };
                list.set_content(shown, look, list_context);
            }
            list.set_arrangement(arrangement, list_context);
            list.set_filtered_columns(filtered, list_context);
            list.set_sorting(sorting, list_context);
            list.set_rows(rows, None, list_context);
            if is_new_search {
                list.scroll_to_top(list_context);
            }
            if let Some(key) = current.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        self.update_filter_values(context);
        context.notify();
    }

    /// Makes the commands act on this window, because the user does something in it (FINDFILES-073).
    pub(crate) fn become_used(&self, context: &mut Context<'_, Self>) {
        self.service.update(context, |find, find_context| find.use_window(&self.set, find_context));
    }

    /// Shows only the results with `text`, by the command for it. It runs after the current update.
    fn search_results(&self, text: String, context: &mut Context<'_, Self>) {
        if self.set.read(context).filters.text() == text {
            return;
        }
        self.become_used(context);
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(SEARCH_RESULTS, &CommandArguments::default().with("text", text), app);
            tracing::debug!(?outcome, "searching the results");
        });
    }

    /// Reacts to the mouse and the keys in the list by running the command that these stand for (AGENTS.md rule 22). It runs after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<ResultRowKey>, context: &mut Context<'_, Self>) {
        self.become_used(context);
        let (key, change, moves_focus) = match event {
            ColumnListEvent::Selected { key, change } => (key, change, false),
            ColumnListEvent::Activated(key) => (key, SelectionChange::Only, true),
            ColumnListEvent::ContextMenuRequested { key, position } => {
                // Several selected rows stay selected when the pointer is on one of them.
                if let Some(row) = key.filter(|row| !self.set.read(context).selection.contains(*row)) {
                    context.defer(move |app| select_only(row, app));
                }
                self.pending_context_menu = Some(position);
                context.notify();
                return;
            }
            // Its rows have no check boxes.
            ColumnListEvent::CheckClicked(_) => return,
            ColumnListEvent::HeadingClicked(column) => {
                let sorting = ColumnSorting::after_click(self.set.read(context).sorting, column);
                context.defer(move |app| {
                    let direction = sorting.map_or(UNSORTED, |next| next.direction.name());
                    let outcome = CommandDispatcher::run(SORT_RESULTS, &CommandArguments::default().with("column", column).with("direction", direction), app);
                    tracing::debug!(column, ?outcome, "a heading was clicked");
                });
                return;
            }
            ColumnListEvent::FilterRequested(column) => {
                context.defer(move |app| {
                    let outcome = CommandDispatcher::run(SHOW_COLUMN_FILTER, &CommandArguments::default().with("column", column), app);
                    tracing::debug!(column, ?outcome, "the filter of a column was clicked");
                });
                return;
            }
            ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => {
                if let Some(arrangement) = self.list.read(context).arrangement().cloned() {
                    context.defer(move |app| SettingsRegistry::set(app, &COLUMNS_SETTING, arrangement));
                }
                return;
            }
        };
        let tool_window = self.tool_window;
        context.defer(move |app| {
            if moves_focus {
                // The place that the user leaves is the window with this row selected.
                NavigationService::record_tool_window_activation(app, tool_window);
            }
            let arguments =
                CommandArguments::default().with("result", key.to_string()).with("selection", change.name()).with("moveFocus", moves_focus.to_string());
            let outcome = CommandDispatcher::run(GO_TO_RESULT, &arguments, app);
            tracing::debug!(%key, ?outcome, "Find Results");
        });
    }

    /// Opens the context menu at `position` in the window (FINDFILES-040).
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let popup = context.new(|popup_context| MenuPopup::new(results_menu(popup_context), position, window, popup_context));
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

    /// Passes a key pressed in the window, but not in a control of its toolbar, on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        if let Some(first) = self.first_result_below_heading(event, context) {
            self.list.update(context, |list, list_context| {
                list.focus_heading(None, list_context);
                list.scroll_to(first, list_context);
            });
            self.handle_list_event(ColumnListEvent::Selected { key: first, change: SelectionChange::Only }, context);
            context.stop_propagation();
        } else if self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Returns the first result that is shown if `event` is the key Down, which goes there from a heading while no row was selected (FINDFILES-089).
    fn first_result_below_heading(&self, event: &KeyDownEvent, app: &App) -> Option<ResultRowKey> {
        let set = self.set.read(app);
        let is_from_heading = event.keystroke.key == "down" && !event.keystroke.modifiers.modified() && self.list.read(app).focused_heading().is_some();
        let rows = set.results.rows();
        if is_from_heading && set.selection.current(rows).is_none() { rows.shown_keys().next() } else { None }
    }

    /// Handles Esc in the search box before the box gets it: it empties the box, and goes back to the list when that is empty (FINDFILES-072).
    fn toolbar_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_escape = event.keystroke.key == "escape" && !event.keystroke.modifiers.modified();
        if !is_escape || !self.search_field.focus_handle(context).is_focused(window) {
            return;
        }
        if self.search_field.read(context).text().is_empty() {
            window.focus(&self.focus_handle, context);
        } else {
            self.search_results(String::new(), context);
        }
        context.stop_propagation();
    }

    /// Opens the list of the box that runs `command` below it.
    fn open_list(&mut self, command: CommandId, window: &mut Window, context: &mut Context<'_, Self>) {
        let set = self.set.read(context);
        let choice = |label: String, is_checked: bool, argument: (&'static str, String)| MenuChoice {
            label: label.into(),
            is_checked,
            command,
            arguments: CommandArguments::default().with(argument.0, argument.1),
        };
        let choices = if command == GROUP_BY {
            let chosen = set.grouping();
            let row = |grouping: Grouping| choice(grouping.label(), grouping == chosen, ("grouping", grouping.name()));
            set.offered_groupings().into_iter().map(row).collect()
        } else {
            let chosen = set.filters.files();
            FileFilter::ALL.map(|filter| choice(filter.label().to_owned(), filter == chosen, ("filter", filter.name().to_owned()))).to_vec()
        };
        let bounds = self.list_boxes.iter().find(|(known, _)| *known == command).and_then(|(_, drawn)| drawn.get());
        let origin = bounds.map_or_else(Point::default, |drawn| point(drawn.left() + px(1.0), drawn.bottom() - px(1.0)));
        let popup = context.new(|popup_context| MenuPopup::with_choices(choices, origin, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.open_list = None;
                popup_context.notify();
            }
        });
        self.open_list = Some((command, popup, subscription));
        context.notify();
    }

    /// Returns the toolbar, whose boxes open their lists and search the results.
    fn render_toolbar(&self, context: &mut Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let this = context.entity();
        let [filter, grouping] = self.list_boxes.clone().map(|(command, bounds)| {
            let opened = this.clone();
            let open = move |window: &mut Window, app: &mut App| opened.update(app, |shown, list_context| shown.open_list(command, window, list_context));
            (bounds, open)
        });
        let items = toolbar_items((self.set.read(context), self.tool_window), &theme.metrics, |[filter_box, group_box], search_box| {
            let boxes = [filter_box.opening(filter.0, filter.1), group_box.opening(grouping.0, grouping.1)];
            (boxes, search_box.with_field(self.search_field.clone()))
        });
        div().flex_none().capture_key_down(context.listener(Self::toolbar_key_down)).child(tool_window_toolbar(items, context))
    }

    /// Returns the list of the files that a replacement could not change, each with the reason, or `None` when there is none (FINDFILES-055).
    fn render_unwritten_files(&self, theme: &Theme, context: &Context<'_, Self>) -> Option<impl IntoElement + use<>> {
        let files = &self.set.read(context).results.replaced()?.unwritten_files;
        let (row_height, inset) = (to_pixels(theme.metrics.list_row_height), to_pixels(theme.metrics.list_cell_inset));
        let color = to_color(theme.colors.text_primary);
        let set = self.set.clone();
        let rows = move |range: Range<usize>, _: &mut Window, app: &mut App| -> Vec<Div> {
            let replaced = set.read(app).results.replaced();
            let shown = replaced.and_then(|known| known.unwritten_files.get(range)).unwrap_or_default();
            let text = |file: &UnwrittenFile| format!("Not changed: {}: {}", file.path.display(), file.reason);
            shown.iter().map(|file| div().h(row_height).px(inset).truncate().text_color(color).child(text(file))).collect()
        };
        let height = row_height * files.len().min(MOST_UNWRITTEN_ROWS);
        let is_scrolled = files.len() > MOST_UNWRITTEN_ROWS;
        let scroll = self.unwritten_scroll.0.borrow().base_handle.clone();
        let bar = is_scrolled.then(|| KeptScrollBar::new("find-results-unwritten-scroll-bar", &scroll, row_height));
        let right_inset = px(if is_scrolled { ListScrollBar::WIDTH } else { 0.0 });
        (!files.is_empty()).then(|| {
            let list = uniform_list("find-results-unwritten-files", files.len(), rows).track_scroll(&self.unwritten_scroll).pr(right_inset).h(height);
            div().relative().flex_none().h(height).child(list).children(bar)
        })
    }

    /// Returns the toolbar as state, with what its boxes say and what can be done in this window, also while another one was used last (FINDFILES-073).
    pub(crate) fn toolbar_state(&self, app: &App) -> Value {
        let items = toolbar_items((self.set.read(app), self.tool_window), &ActiveTheme::of(app).metrics, |lists, search| (lists, search));
        toolbar_state(&items, app)
    }

    /// Returns what the state calls the list that is open, if one is.
    fn open_list_name(&self) -> Option<&'static str> {
        if self.column_filter.as_ref().is_some_and(ColumnFilterList::is_open) {
            return Some("columnFilter");
        }
        self.open_list.as_ref().map(|(command, ..)| if *command == GROUP_BY { "grouping" } else { "filter" })
    }

    /// Returns what a person sees of the window (FINDFILES-062): the toolbar with what its boxes say, the line that repeats the search, the columns, the rows
    /// on the screen, and the last line, with the files above it that a replacement could not change. Rows are on the screen only while the window is. Of
    /// results that are withheld from whoever reads the state it says only that, and an agent is not told the lines of files in closed folders
    /// (MCPOPTIONS-054).
    pub(crate) fn state(&self, app: &App) -> Value {
        let (list, set) = (self.list.read(app), self.set.read(app));
        if let Err(withheld) = set.check_reading(app) {
            return json!({ "withheld": withheld });
        }
        let in_view = if self.docking.read(app).is_shown(self.tool_window) { list.rows_on_screen(app) } else { 0..0 };
        let access = FileAccess::now(app);
        let row = |position: usize| {
            let state = row_state(set, (list.rows(), position), self.is_text)?;
            Some(without_closed_text(state, &list.rows().row(position)?.content, (&access, app)))
        };
        let rows: Vec<Value> = in_view.filter_map(row).collect();
        json!({
            "toolbar": self.toolbar_state(app),
            "filter": set.filters.files().name(),
            "grouping": set.grouping().name(),
            "searchText": set.filters.text(),
            "sorting": set.sorting.map(|sorting| json!({ "column": sorting.column, "direction": sorting.direction.name() })),
            "openList": self.open_list_name(),
            "columnFilters": set.filters.columns().filtered_columns().map(FilteredColumn::id).collect::<Vec<_>>(),
            "columnFilter": self.column_filter.as_ref().and_then(|open| open.state(app)),
            "description": set.search.as_ref().map(description),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "rows": rows,
            "unwrittenFiles": set.results.replaced().map(ReplacedFiles::unwritten_to_json),
            "contextMenu": menu_rows_state(&results_menu(app), app),
            "isContextMenuOpen": self.context_menu.is_some(),
            "hasMovingLine": set.is_at_work(),
            "summary": set.search.as_ref().map(|search| summary(search, &set.results)),
        })
    }
}

impl Focusable for ResultsWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ResultsWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        self.place_column_filter(window, context);
        let theme = ActiveTheme::of(context);
        let metrics = &theme.metrics;
        let set = self.set.read(context);
        let line = |name: &'static str, text: Option<String>| -> Div {
            div()
                .debug_selector(move || name.to_owned())
                .h(to_pixels(metrics.list_row_height))
                .flex_none()
                .px(to_pixels(metrics.list_cell_inset))
                .truncate()
                .text_color(to_color(theme.colors.text_secondary))
                .children(text)
        };
        // As text the list has it as its first line (FINDFILES-088).
        let repeated = (!self.is_text).then(|| line("find-results-description", set.search.as_ref().map(description)));
        // It takes no room, so that the list stays where it is.
        let progress =
            set.is_at_work().then(|| div().relative().flex_none().h_0().child(progress_line(("find-results-progress", "find-results-progress-part"), context)));
        let numbers = line("find-results-summary", set.search.as_ref().map(|search| summary(search, &set.results)));
        // The window is one of Find in Files, and has shortcuts of its own for the list. In the search box the same keys belong to its text.
        let is_searching = self.search_field.focus_handle(context).is_focused(window);
        let key_context = if is_searching { FIND_KEY_CONTEXT.to_owned() } else { format!("{FIND_KEY_CONTEXT} {RESULTS_KEY_CONTEXT}") };
        div()
            .id(("find-results-window", set.number))
            .key_context(key_context.as_str())
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .capture_any_mouse_down(context.listener(|this, _, _, press_context| this.become_used(press_context)))
            .on_key_down(context.listener(Self::key_down))
            .child(self.render_toolbar(context))
            .children(repeated)
            .children(progress)
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.render_unwritten_files(&theme, context))
            .child(numbers)
            .children(self.open_list.as_ref().map(|(_, popup, _)| popup.clone()))
            .children(self.column_filter.as_ref().and_then(ColumnFilterList::popup))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Selects the row `key` alone, by the command for it, without going there (FINDFILES-074).
fn select_only(key: ResultRowKey, app: &mut App) {
    let arguments = CommandArguments::default().with("result", key.to_string()).with("onlySelect", "true");
    let outcome = CommandDispatcher::run(GO_TO_RESULT, &arguments, app);
    tracing::debug!(%key, ?outcome, "Find Results");
}

/// Returns `state`, that of a row with `content`, without the text of its line when somebody with `access` is not told it (MCPOPTIONS-054, OUTPUT-063).
fn without_closed_text(mut state: Value, content: &ResultRowContent<'_>, (access, app): (&FileAccess, &App)) -> Value {
    let withheld = match content {
        ResultRowContent::Result { file, result, .. } => file.withheld_text(result, access, app),
        ResultRowContent::Search(_) | ResultRowContent::Group { .. } => None,
    };
    if let Some((fields, words)) = state.as_object_mut().zip(withheld) {
        // As text the row has all in one, and else the line has a column of its own.
        for name in ["text", "code"] {
            if let Some(text) = fields.get_mut(name) {
                *text = Value::Null;
            }
        }
        fields.insert("withheld".to_owned(), words.into());
    }
    state
}

/// Returns the row at `position` of `rows` as state: what the list shows of it, which is one text when it `is_text`, its id, and whether it is selected.
fn row_state(set: &ResultSet, (rows, position): (&ResultRows, usize), is_text: bool) -> Option<Value> {
    let (key, row) = (rows.key_at(position)?, rows.row(position)?);
    let is_selected = set.selection.contains(key);
    Some(match row.content {
        ResultRowContent::Search(text) => json!({ "kind": "search", "level": row.level, "text": text, "isSelected": false }),
        ResultRowContent::Group { name, count } => json!({
            "kind": "group",
            "id": key.to_string(),
            "level": row.level,
            "text": group_text(&name, count),
            "count": count,
            "isSelected": is_selected,
        }),
        ResultRowContent::Result { file, result, position: place } if is_text => json!({
            "kind": "result",
            "id": key.to_string(),
            "level": row.level,
            "text": result_line(&file.path, place.line, &result.text),
            "isSelected": is_selected,
        }),
        ResultRowContent::Result { file, result, position: place } => json!({
            "kind": "result",
            "id": key.to_string(),
            "level": row.level,
            "code": shown_code(result).0,
            "file": file.name(),
            "line": place.line.to_string(),
            "column": place.column.map(|column| column.to_string()),
            "path": file.folder(),
            "extension": file.extension(),
            "isSelected": is_selected,
        }),
    })
}
