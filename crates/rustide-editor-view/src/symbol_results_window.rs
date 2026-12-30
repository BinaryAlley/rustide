//! The [`SymbolResultsWindow`] view: what is in a Find Symbol Results tool window (GODEF-004, GODEF-014, GODEF-016 to GODEF-018, FINDREF-003 to FINDREF-020).

use std::mem;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, Styled as _, Subscription, WeakEntity, Window, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListContent, ColumnListEvent, ColumnListLook, ColumnListPointerEvent, CommandDispatcher, DockingService, FileAccess,
    MenuChoice, MenuPopup, MenuPopupEvent, SelectionChange, StatePart, TextField, TextFieldEvent, TextFieldStyle, ToolWindowId, ToolbarButtonBounds,
    follow_column_setting, menu_rows_state, progress_line, to_color, to_pixels, tool_window_toolbar, toolbar_state,
};
use serde_json::{Value, json};

use crate::{
    code_around_box::{CodeAroundBox, ShowsCodeAround},
    reference_list_box::list_link,
    symbol_result_arrangement::SymbolResultGroup,
    symbol_result_grouping::SymbolResultGrouping,
    symbol_result_scope::SymbolResultScope,
    symbol_results::{SearchedRelation, SymbolResults},
    symbol_results_columns::{CODE, COLUMNS_SETTING, PLACE, TEXT, file_content, reference_content, symbol_results_content, text_content},
    symbol_results_commands::{
        COLLAPSE_ALL, GROUP_BY, GROUP_BY_OTHER_PARTS, OPEN_RESULT, REFRESH, RESULTS_KEY_CONTEXT, SCOPE, SEARCH, SELECT_RESULT, TOGGLE_GROUP,
    },
    symbol_results_rows::{SymbolResultKey, SymbolResultsRows},
    symbol_results_state::ToldResults,
    symbol_results_toolbar::{offered_groupings, results_menu, toolbar_items},
    symbol_results_windows::SymbolResultsWindows,
};

/// The line below the results when there are more than the search told (FINDREF-022).
const HAS_MORE: &str = "Only the first 100,000 results are shown.";

/// What the list shows: the columns for what was searched, or plain text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShownContent {
    /// The columns for this.
    Columns(SearchedRelation),
    /// The list view (FINDREF-017).
    Text,
    /// The files with their places, as in the box of a reference hint (REFHINT-052).
    Files,
}

impl ShownContent {
    /// Returns what the list shows of `results`.
    const fn of(results: &SymbolResults) -> Self {
        if results.is_by_file() {
            Self::Files
        } else if results.is_list_view() {
            Self::Text
        } else {
            Self::Columns(results.searched())
        }
    }

    /// Returns the columns with what is in them, and how the list looks.
    fn columns(self, metrics: &ThemeMetrics) -> (ColumnListContent<SymbolResultsRows>, ColumnListLook) {
        match self {
            Self::Columns(SearchedRelation::Implementations) => (symbol_results_content(metrics), ColumnListLook::Table),
            Self::Columns(SearchedRelation::References) => (reference_content(metrics), ColumnListLook::Table),
            Self::Text => (text_content(), ColumnListLook::Text),
            Self::Files => (file_content(), ColumnListLook::Rows),
        }
    }
}

/// A Find Symbol Results window: its toolbar and the list of places in their groups. The results and what is selected among them belong to a
/// [`SymbolResults`].
#[derive(Debug)]
pub(crate) struct SymbolResultsWindow {
    /// All windows with results, which know on which one the commands act.
    windows: WeakEntity<SymbolResultsWindows>,
    /// The results shown.
    results: Entity<SymbolResults>,
    /// The tool window that it is in.
    tool_window: ToolWindowId,
    /// Where the tool windows are, which know whether this window can be seen.
    docking: Entity<DockingService>,
    /// The list control.
    list: Entity<ColumnList<SymbolResultsRows>>,
    /// What the list shows.
    content: ShownContent,
    /// The row that was selected last when the list was refreshed, to show it once another is.
    current: Option<SymbolResultKey>,
    /// The generation of the results the list showed last, so that new results scroll to the top.
    last_generation: u64,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The box with the text that the shown results have.
    search_field: Entity<TextField>,
    /// The text by which the results were filtered when the box was filled last.
    filled_text: String,
    /// The boxes of the toolbar that open a list, each with its command and where it is drawn.
    list_boxes: [(CommandId, ToolbarButtonBounds); 2],
    /// The open list with the command of its box.
    open_list: Option<(CommandId, Entity<MenuPopup>, Subscription)>,
    /// Where the context menu opens when the window is drawn next.
    pending_context_menu: Option<Point<Pixels>>,
    /// The open context menu.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// The box with the lines around the result under the pointer.
    pub(crate) code_box: Option<CodeAroundBox>,
    /// The subscriptions to the results, the list control, the search box and the setting of the columns.
    _subscriptions: Vec<Subscription>,
}

impl SymbolResultsWindow {
    /// Creates what the tool window `tool_window` of `docking` contains, which shows `results` of `windows`.
    pub(crate) fn new(
        windows: &WeakEntity<SymbolResultsWindows>,
        results: &Entity<SymbolResults>,
        (docking, tool_window): (&Entity<DockingService>, ToolWindowId),
        context: &mut Context<'_, Self>,
    ) -> Self {
        let focus_handle = context.focus_handle();
        let theme = ActiveTheme::of(context);
        let shown = results.read(context);
        let (rows, shown_content, last_generation) = (shown.rows(), ShownContent::of(shown), shown.generation());
        let (columns, row_height) = (shown_content.columns(&theme.metrics).0, theme.metrics.find_results_row_height);
        let (reading, list_focus) = (results.clone(), focus_handle.clone());
        let list = context.new(|_| {
            let list = ColumnList::new("symbol-results", columns, rows, move |app| reading.read(app).selection(), list_focus);
            list.with_row_height(row_height).with_groups().with_hovered_rows().with_fold_clicks()
        });
        let style = TextFieldStyle {
            caret: to_color(theme.colors.search_box_caret),
            caret_width: to_pixels(theme.metrics.editor_caret_width),
            selection: to_color(theme.colors.search_box_selection_fill),
        };
        let search_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let mut subscriptions = vec![
            context.observe(results, |this, _, results_context| this.refresh(results_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<SymbolResultKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&list, |this, _, event: &ColumnListPointerEvent<SymbolResultKey>, list_context| match event {
                ColumnListPointerEvent::ExpanderClicked(key) => {
                    this.become_used(list_context);
                    this.toggle_group(*key, list_context);
                }
                // None of its cells is a link.
                ColumnListPointerEvent::LinkClicked { .. }
                | ColumnListPointerEvent::ButtonClicked { .. }
                | ColumnListPointerEvent::SortingAdded(_)
                | ColumnListPointerEvent::CellOpened { .. }
                | ColumnListPointerEvent::RowDropped { .. } => {}
                ColumnListPointerEvent::RowHovered(key) => this.show_code_around(*key, list_context),
            }),
            context.subscribe(&search_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.search_results(field.read(field_context).text().to_owned(), field_context),
                // What is typed is searched for at once, and the window handles Esc itself.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        subscriptions.extend(follow_column_setting(&list, COLUMNS_SETTING, context));
        Self {
            windows: windows.clone(),
            results: results.clone(),
            tool_window,
            docking: docking.clone(),
            list,
            content: shown_content,
            current: None,
            last_generation,
            focus_handle,
            search_field,
            filled_text: String::new(),
            list_boxes: [SCOPE, GROUP_BY].map(|command| (command, ToolbarButtonBounds::default())),
            open_list: None,
            pending_context_menu: None,
            context_menu: None,
            code_box: None,
            _subscriptions: subscriptions,
        }
    }

    /// Shows the results as they are now: new ones from the top, and the row selected last if that is another one than before.
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let results = self.results.read(context);
        let (rows, generation, message, text) = (results.rows(), results.generation(), results.message(results.places().count()), results.text().to_owned());
        let current = results.selection().current(&rows);
        let shown_content = ShownContent::of(results);
        let has_other_content = mem::replace(&mut self.content, shown_content) != shown_content;
        let is_new = mem::replace(&mut self.last_generation, generation) != generation;
        let is_moved = mem::replace(&mut self.current, current) != current;
        if is_new {
            self.code_box = None;
        }
        if self.filled_text != text {
            self.search_field.update(context, |field, field_context| {
                if field.text() != text {
                    field.set_text(&text, field_context);
                }
            });
            self.filled_text = text;
        }
        let theme = ActiveTheme::of(context);
        self.list.update(context, |list, list_context| {
            if has_other_content {
                let (columns, look) = shown_content.columns(&theme.metrics);
                list.set_content(columns, look, list_context);
            }
            // A tree has its arrows in its cells and no strip.
            list.set_group_depth(if shown_content == ShownContent::Files { 0 } else { rows.depth() }, list_context);
            list.set_rows(rows, message.map(Into::into), list_context);
            if is_new {
                list.scroll_to_top(list_context);
            }
            if let Some(key) = current.filter(|_| is_moved) {
                list.scroll_to(key, list_context);
            }
        });
        context.notify();
    }

    /// Makes the commands act on this window, because the user does something in it (FINDREF-018).
    fn become_used(&self, context: &mut Context<'_, Self>) {
        if let Err(error) = self.windows.update(context, |windows, windows_context| windows.use_window(&self.results, windows_context)) {
            tracing::debug!(%error, "the results windows are gone");
        }
    }

    /// Shows only the results with `text`, by the command for it. It runs after the current update.
    fn search_results(&self, text: String, context: &mut Context<'_, Self>) {
        if self.results.read(context).text() == text {
            return;
        }
        self.become_used(context);
        run_later(SEARCH, CommandArguments::default().with("text", text), context);
    }

    /// Returns the id of the group with the number `number`.
    fn group_id(&self, number: usize, app: &App) -> Option<String> {
        self.results.read(app).rows().group(number).map(SymbolResultGroup::id)
    }

    /// Folds or unfolds the group of the heading `key`.
    fn toggle_group(&self, key: SymbolResultKey, context: &mut Context<'_, Self>) {
        let SymbolResultKey::Group(number) = key else { return };
        if let Some(id) = self.group_id(number, context) {
            run_later(TOGGLE_GROUP, CommandArguments::default().with("project", id), context);
        }
    }

    /// Selects the row `key` in the way `change` says.
    fn select(&self, key: SymbolResultKey, change: SelectionChange, context: &mut Context<'_, Self>) {
        let named = match key {
            SymbolResultKey::Location(row) => Some(("row", row.to_string())),
            SymbolResultKey::Group(number) => self.group_id(number, context).map(|id| ("group", id)),
        };
        if let Some((name, value)) = named {
            run_later(SELECT_RESULT, CommandArguments::default().with(name, value).with("selection", change.name()), context);
        }
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<SymbolResultKey>, context: &mut Context<'_, Self>) {
        self.become_used(context);
        match event {
            ColumnListEvent::Selected { key, change } => self.select(key, change, context),
            ColumnListEvent::Activated(SymbolResultKey::Location(row)) => {
                run_later(OPEN_RESULT, CommandArguments::default().with("row", row.to_string()), context);
            }
            ColumnListEvent::Activated(key @ SymbolResultKey::Group(number)) => {
                let is_of_definition = self.results.read(context).is_definition_heading(number);
                if is_of_definition {
                    // Without a row the command opens the one that is selected, which this heading is from then on.
                    self.select(key, SelectionChange::Only, context);
                    run_later(OPEN_RESULT, CommandArguments::default(), context);
                } else {
                    self.toggle_group(key, context);
                }
            }
            ColumnListEvent::ContextMenuRequested { key, position } => {
                // Several selected rows stay selected when the pointer is on one of them. The place of a result is not shown for the menu.
                if let Some(row) = key.filter(|row| !self.results.read(context).is_selected(*row)) {
                    self.results.update(context, |results, results_context| results.select_key(row, SelectionChange::Only, results_context));
                }
                self.pending_context_menu = Some(position);
                self.code_box = None;
                context.notify();
            }
            // What the user does with the columns goes into their setting.
            ColumnListEvent::CheckClicked(_)
            | ColumnListEvent::HeadingClicked(_)
            | ColumnListEvent::FilterRequested(_)
            | ColumnListEvent::WidthsChanged
            | ColumnListEvent::ColumnMoved => {}
        }
    }

    /// Shows the lines around the result of the row `key`, which the pointer is on now, or none for a heading and beside the rows (FINDREF-011).
    fn show_code_around(&mut self, key: Option<SymbolResultKey>, context: &mut Context<'_, Self>) {
        let index = match key {
            Some(SymbolResultKey::Location(index)) => Some(index),
            Some(SymbolResultKey::Group(_)) | None => None,
        };
        if index == self.code_box.as_ref().map(|shown| shown.index) {
            return;
        }
        let results = self.results.read(context);
        let has_box = results.searched() == SearchedRelation::References && self.context_menu.is_none();
        self.code_box = index.filter(|_| has_box).and_then(|place| CodeAroundBox::for_place(place, results, context));
        context.notify();
    }

    /// Opens the context menu at `position` in the window (FINDREF-020).
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let items = results_menu(self.results.read(context), context);
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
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
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
    }

    /// Handles Esc in the search box before the box gets it: it empties the box, and goes back to the list when that is empty (FINDREF-019).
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
        let results = self.results.read(context);
        let choices: Vec<MenuChoice> = if command == GROUP_BY {
            let chosen = results.grouping();
            let choice = |(label, grouping): (&'static str, Option<SymbolResultGrouping>)| MenuChoice {
                label: label.into(),
                is_checked: grouping == Some(chosen),
                command: if grouping.is_some() { GROUP_BY } else { GROUP_BY_OTHER_PARTS },
                arguments: grouping.map_or_else(CommandArguments::default, |known| CommandArguments::default().with("grouping", known.name())),
            };
            offered_groupings(results).into_iter().map(choice).collect()
        } else {
            let chosen = results.scope();
            let choice = |scope: SymbolResultScope| MenuChoice {
                label: scope.label().into(),
                is_checked: scope == chosen,
                command,
                arguments: CommandArguments::default().with("scope", scope.name()),
            };
            SymbolResultScope::ALL.into_iter().map(choice).collect()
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
        let [scope, grouping] = self.list_boxes.clone().map(|(command, bounds)| {
            let opened = this.clone();
            let open = move |window: &mut Window, app: &mut App| opened.update(app, |shown, list_context| shown.open_list(command, window, list_context));
            (bounds, open)
        });
        let items = toolbar_items((self.results.read(context), self.tool_window), &theme.metrics, |[scope_box, group_box], search_box| {
            let boxes = [scope_box.opening(scope.0, scope.1), group_box.opening(grouping.0, grouping.1)];
            (boxes, search_box.with_field(self.search_field.clone()).with_cross())
        });
        div().flex_none().capture_key_down(context.listener(Self::toolbar_key_down)).child(tool_window_toolbar(items, context))
    }

    /// Returns the line at the lower edge of a list by file, with what can be done with it (REFHINT-052).
    fn render_links(context: &Context<'_, Self>) -> Div {
        let theme = ActiveTheme::of(context);
        let line = div().debug_selector(|| "symbol-results-links".to_owned()).flex_none().flex().items_center().h(to_pixels(theme.metrics.list_row_height));
        line.gap(to_pixels(theme.metrics.list_cell_inset))
            .px(to_pixels(theme.metrics.list_cell_inset))
            .child(list_link("symbol-results-collapse-all", "Collapse All", COLLAPSE_ALL, context))
            .child(div().text_color(to_color(theme.colors.text_secondary)).child("|"))
            .child(list_link("symbol-results-refresh", "Refresh", REFRESH, context))
    }

    /// Returns the line below the results that says why they are not all there, or `None` when they are.
    fn render_note(&self, context: &Context<'_, Self>) -> Option<Div> {
        let results = self.results.read(context);
        let note = results.problem().map(|problem| problem.unguarded().clone()).or_else(|| results.has_more().then(|| HAS_MORE.to_owned()))?;
        let theme = ActiveTheme::of(context);
        let line = div().debug_selector(|| "symbol-results-note".to_owned()).flex_none().h(to_pixels(theme.metrics.list_row_height));
        Some(line.px(to_pixels(theme.metrics.list_cell_inset)).truncate().text_color(to_color(theme.colors.text_secondary)).child(note))
    }

    /// Returns what a person sees of the window, as the state `symbol-results.window` shows it, with the places of `part` (GODEF-014, FINDREF-022). An agent is
    /// told of references only in files that it may read.
    pub(crate) fn state(&self, part: StatePart, app: &App) -> Value {
        let (results, list, docking) = (self.results.read(app), self.list.read(app), self.docking.read(app));
        let told = ToldResults::new(results, FileAccess::now(app));
        let is_shown = docking.is_shown(self.tool_window);
        let withheld = |rows: &SymbolResultsRows, position: usize| told.withheld_code(rows.entry_at(position)?);
        let kept = match ShownContent::of(results) {
            ShownContent::Columns(_) => CODE,
            ShownContent::Text => TEXT,
            ShownContent::Files => PLACE,
        };
        let rows = if is_shown { list.rows_state_of(&told.rows, kept, withheld, app) } else { json!([]) };
        // The titles are read where they are drawn from, so that the state says what the title bar and the tab show.
        let titled = docking.tool_window(self.tool_window).map(|registered| &registered.entry);
        let toolbar_controls = toolbar_items((results, self.tool_window), &ActiveTheme::of(app).metrics, |lists, search| (lists, search));
        let code_box = self.code_box.as_ref().filter(|shown| is_shown && told.is_code_told(shown.index));
        let toolbar = if results.is_by_file() { json!([]) } else { toolbar_state(&toolbar_controls, app) };
        // The name of a symbol from a closed file is withheld, and so is the message that names it (MCPOPTIONS-054).
        let named = |text: String| told.named(text, app);
        json!({
            "title": titled.map(|shown| shown.told_title().as_ref()),
            "tabTitle": titled.map(|shown| shown.told_tab_title().as_ref()),
            "searched": results.searched().name(),
            "symbol": named(results.symbol().to_owned()),
            "isShown": is_shown,
            "status": if results.is_grouping() { "grouping" } else { "ready" },
            "isSearching": told.is_searching(),
            "hasMore": results.has_more(),
            "problem": told.problem(app),
            "message": results.message(told.count()).map(named),
            "scope": results.scope().name(),
            "grouping": results.grouping().name(),
            "searchText": results.text(),
            "isListView": results.is_list_view(),
            "isKept": results.is_kept,
            "definitions": told.definitions(),
            "groups": told.groups(),
            "locations": told.locations(part),
            "locationCount": told.count(),
            "firstLocation": part.start(),
            "columns": list.columns_state(),
            "columnWidths": list.column_widths_state(app),
            "rows": rows,
            "codeBox": code_box.map(CodeAroundBox::state),
            "toolbar": toolbar,
            "openList": self.open_list.as_ref().map(|(command, ..)| if *command == GROUP_BY { "grouping" } else { "scope" }),
            "contextMenu": menu_rows_state(&results_menu(results, app), app),
            "isContextMenuOpen": self.context_menu.is_some(),
            "selectedRow": results.selected_location().and_then(|index| told.row_of_place(index)),
        })
    }
}

impl ShowsCodeAround for SymbolResultsWindow {
    fn code_box(&mut self) -> &mut Option<CodeAroundBox> {
        &mut self.code_box
    }
}

impl Focusable for SymbolResultsWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SymbolResultsWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        let code_box = self.code_box.as_mut().and_then(|shown| shown.render(window, context));
        // It takes no room, so that the list stays where it is.
        let progress = self.results.read(context).is_searching().then(|| {
            let line = progress_line(("symbol-results-progress", "symbol-results-progress-part"), context);
            div().relative().flex_none().h_0().child(line)
        });
        let is_by_file = self.results.read(context).is_by_file();
        // In the search box the keys of the list belong to its text.
        let is_in_search_box = self.search_field.focus_handle(context).is_focused(window);
        let key_context = if is_in_search_box { "SymbolResultsSearch" } else { RESULTS_KEY_CONTEXT };
        div()
            .id(self.tool_window.as_str())
            .key_context(key_context)
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .capture_any_mouse_down(context.listener(|this, _, _, press_context| this.become_used(press_context)))
            .on_key_down(context.listener(Self::key_down))
            // The rows move away under the pointer.
            .on_scroll(context.listener(|this, _, _, scroll_context| this.show_code_around(None, scroll_context)))
            .children((!is_by_file).then(|| self.render_toolbar(context)))
            .children(progress)
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.render_note(context))
            .children(is_by_file.then(|| Self::render_links(context)))
            .children(self.open_list.as_ref().map(|(_, popup, _)| popup.clone()))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
            .children(code_box)
    }
}

/// Runs `command` with `arguments` after the current update, as a click or a key in the window does.
pub(crate) fn run_later(command: CommandId, arguments: CommandArguments, app: &mut App) {
    app.defer(move |later_app| {
        let outcome = CommandDispatcher::run(command, &arguments, later_app);
        tracing::debug!(%command, ?outcome, "a list of results");
    });
}
