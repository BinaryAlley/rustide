//! The [`TableView`] type.

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId, MenuItem};
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, ColumnListLook, ColumnListPointerEvent, ColumnSorting, MenuPopup, MenuPopupEvent, SettingsRegistry,
    SortDirection, TextField, TextFieldEvent, ToolbarButton, ToolbarItem, ToolbarSearchBox, command_tooltip, dialog_text_field_style, is_context_menu_key,
    tool_window_toolbar,
};
use serde_json::{Map, Value};

use crate::{
    comparison_side::ComparisonSide,
    memory_analysis::MemoryAnalysis,
    profiler_commands::{ATTACH, FILTER, REFRESH_PROGRAMS, SELECT_ROW, SORT, run_later},
    shown_table::ShownTable,
    snapshot_commands::{GO_TO_SOURCE, OPEN_OBJECT, OPEN_TYPE},
    table_cells::table_content,
    table_kind::{TableColumn, TableKind},
    table_rows::{RowKey, TableRows},
};

/// The table of a document: the row with the filter and the list (MEMPROF-003). What it lists and what is selected belongs to the [`MemoryAnalysis`].
pub(crate) struct TableView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// The list control.
    list: Entity<ColumnList<TableRows>>,
    /// Which table the list has, the number of its rows and the text in place of them.
    listed: Option<(TableKind, u64, Option<SharedString>)>,
    /// The filter box.
    filter_field: Entity<TextField>,
    /// The open menu of a row and the subscription to its events.
    row_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where the menu was asked for, and whether it is that of a row and not that of the headings. It is opened at the next render, where a window is at hand.
    pending_row_menu: Option<(Point<Pixels>, bool)>,
    /// The focus handle of the table.
    focus_handle: FocusHandle,
    /// The subscriptions to the analysis, the settings, the list and the filter box.
    _subscriptions: [Subscription; 5],
}

impl TableView {
    /// Creates the view of the table of `analysis`.
    pub(crate) fn new(analysis: &Entity<MemoryAnalysis>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let metrics = ActiveTheme::of(context).metrics;
        let columns = table_content(TableKind::Programs, &metrics);
        let (selecting, list_focus) = (analysis.clone(), focus_handle.clone());
        let list = context.new(|_| {
            let list = ColumnList::new("memory-profiler-rows", columns, TableRows::none(), move |app| selecting.read(app).selection(), list_focus);
            list.with_sortable_headings().with_minimum_width(TableColumn::Name.id(), metrics.memory_profiler_name_column_minimum_width)
        });
        let style = dialog_text_field_style(context);
        let filter_field = context.new(|field_context| TextField::new("", style, field_context).keeping_focus());
        let subscriptions = [
            context.observe(analysis, |this, _, observer_context| {
                this.follow_filter(observer_context);
                this.refresh_list(observer_context);
            }),
            context.observe_global::<SettingsRegistry>(|this, settings_context| this.arrange_columns(settings_context)),
            context.subscribe(&list, |this, _, event: &ColumnListEvent<RowKey>, list_context| this.handle_list_event(*event, list_context)),
            context.subscribe(&list, |_, _, event: &ColumnListPointerEvent<RowKey>, list_context| match event {
                ColumnListPointerEvent::LinkClicked { key, column } => {
                    let side = if *column == TableColumn::ObjectsBefore.id() { ComparisonSide::Before } else { ComparisonSide::After };
                    run_later(OPEN_TYPE, CommandArguments::default().with("row", key.text()).with("side", side.name()), list_context);
                }
                // The table has no groups, and nothing follows the pointer.
                ColumnListPointerEvent::ExpanderClicked(_) | ColumnListPointerEvent::RowHovered(_) => {}
            }),
            context.subscribe(&filter_field, |this, field, event: &TextFieldEvent, field_context| match event {
                TextFieldEvent::Changed => this.filter(field.read(field_context).text().to_owned(), field_context),
                // What is typed filters at once, and the table handles Esc itself.
                TextFieldEvent::Submitted(_) | TextFieldEvent::Cancelled => {}
            }),
        ];
        Self {
            analysis: analysis.clone(),
            list,
            listed: None,
            filter_field,
            row_menu: None,
            pending_row_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
        }
    }

    /// Returns the columns of the list and their widths, as fields of the state of the table (LISTCOL-012).
    pub(crate) fn columns_state(&self, app: &App) -> Map<String, Value> {
        let list = self.list.read(app);
        [("columns", list.columns_state()), ("columnWidths", list.column_widths_state(app))].map(|(name, value)| (name.to_owned(), value)).into_iter().collect()
    }

    /// Arranges the columns as the user did for the kind of table in the list (MEMPROF-007).
    fn arrange_columns(&self, context: &mut Context<'_, Self>) {
        let Some((kind, ..)) = self.listed else { return };
        let arrangement = SettingsRegistry::get(context, &kind.columns_setting());
        self.list.update(context, |list, list_context| list.set_arrangement(arrangement, list_context));
    }

    /// Keeps how the user has arranged the columns with the mouse, for the kind of table in the list (LISTCOL-010).
    fn keep_columns(&self, context: &mut Context<'_, Self>) {
        let Some((kind, ..)) = self.listed else { return };
        if let Some(arrangement) = self.list.read(context).arrangement().cloned() {
            context.defer(move |app| SettingsRegistry::set(app, &kind.columns_setting(), arrangement));
        }
    }

    /// Returns the focus handle of the filter box.
    pub(crate) fn filter_focus(&self, app: &App) -> FocusHandle {
        self.filter_field.focus_handle(app)
    }

    /// Shows in the box what the table in view is filtered by, when a command or another view changed it.
    fn follow_filter(&self, context: &mut Context<'_, Self>) {
        let text = self.analysis.read(context).table().map_or_default(|table| table.filter().to_owned());
        self.filter_field.update(context, |field, field_context| {
            if field.text() != text {
                field.set_text(&text, field_context);
            }
        });
        context.notify();
    }

    /// Filters the table by `text`, by the command for it.
    fn filter(&self, text: String, context: &mut Context<'_, Self>) {
        // The box is filled with what a command filters by, and that needs no command of the user.
        if self.analysis.read(context).table().is_some_and(|table| table.filter() != text) {
            run_later(FILTER, CommandArguments::default().with("text", text), context);
        }
    }

    /// Gives the list the rows that there are now, if they are others than it has.
    fn refresh_list(&mut self, context: &mut Context<'_, Self>) {
        let Some(table) = self.analysis.read(context).table() else { return };
        let (kind, sorting) = (table.kind(), Some(table.sorting()));
        let message: Option<SharedString> = table.message().map(|text| text.to_owned().into());
        let listed = Some((kind, table.revision(), message.clone()));
        if self.listed == listed {
            self.list.update(context, |list, list_context| list.set_sorting(sorting, list_context));
            return;
        }
        let rows = table.rows().clone();
        let is_other_kind = self.listed.as_ref().is_none_or(|(before, ..)| *before != kind);
        self.listed = listed;
        let columns = is_other_kind.then(|| table_content(kind, &ActiveTheme::of(context).metrics));
        self.list.update(context, |list, list_context| {
            if let Some(content) = columns {
                list.set_content(content, ColumnListLook::Table, list_context);
            }
            list.set_rows(rows, message, list_context);
            list.set_sorting(sorting, list_context);
            if is_other_kind {
                list.scroll_to_top(list_context);
            }
        });
        if is_other_kind {
            self.arrange_columns(context);
        }
    }

    /// Reacts to the mouse and the keys in the list by running the commands that these stand for (AGENTS.md rule 22). They run after the current update.
    fn handle_list_event(&mut self, event: ColumnListEvent<RowKey>, context: &mut Context<'_, Self>) {
        match event {
            ColumnListEvent::Selected { key, .. } => select_row(key, context),
            ColumnListEvent::Activated(key) => {
                select_row(key, context);
                if let Some(command) = opening(key) {
                    run_later(command, CommandArguments::default(), context);
                }
            }
            ColumnListEvent::ContextMenuRequested { key, position } => {
                if let Some(row) = key {
                    select_row(row, context);
                }
                self.pending_row_menu = Some((position, key.is_some()));
                context.notify();
            }
            ColumnListEvent::HeadingClicked(column) => {
                // The table always has an order, so that a third click begins anew.
                let current = self.analysis.read(context).table().map(ShownTable::sorting);
                let sorting = ColumnSorting::after_click(current, column).unwrap_or(ColumnSorting { column, direction: SortDirection::Up });
                let arguments = CommandArguments::default().with("column", sorting.column).with("direction", sorting.direction.name());
                run_later(SORT, arguments, context);
            }
            ColumnListEvent::WidthsChanged | ColumnListEvent::ColumnMoved => self.keep_columns(context),
            // Its rows have no check boxes, and its headings no filters.
            ColumnListEvent::CheckClicked(_) | ColumnListEvent::FilterRequested(_) => {}
        }
    }

    /// Opens the menu of the selected row at `position` in the window, or that of the headings when it is not `is_of_row`.
    fn open_row_menu(&mut self, (position, is_of_row): (Point<Pixels>, bool), window: &mut Window, context: &mut Context<'_, Self>) {
        let Some(kind) = self.analysis.read(context).table().map(ShownTable::kind) else { return };
        let mut items = if is_of_row { row_menu(kind) } else { Vec::new() };
        if is_of_row {
            items.push(MenuItem::Separator);
        }
        items.push(kind.columns_menu(context));
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                this.row_menu = None;
                this.list.update(popup_context, |list, list_context| list.set_context_menu_open(false, list_context));
                popup_context.notify();
            }
        });
        self.row_menu = Some((popup, subscription));
        self.list.update(context, |list, list_context| list.set_context_menu_open(true, list_context));
    }

    /// Handles a key pressed in the table, but not in its filter box: those that open the menu of the selected row (MEMPROF-069), and the list has the others.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if !self.focus_handle.is_focused(window) {
            return;
        }
        if is_context_menu_key(&event.keystroke) {
            let selected = self.analysis.read(context).table().and_then(ShownTable::selected);
            self.pending_row_menu = Some((self.list.read(context).menu_place(selected, context), selected.is_some()));
            context.notify();
        } else if !self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            return;
        }
        context.stop_propagation();
    }

    /// Handles Esc in the filter box before the box gets it: it empties the box, and goes back to the list when that is empty (MEMPROF-062).
    fn filter_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        let is_in_box = self.filter_field.focus_handle(context).is_focused(window);
        if !is_in_box || event.keystroke.key != "escape" || event.keystroke.modifiers.modified() {
            return;
        }
        if self.filter_field.read(context).text().is_empty() {
            window.focus(&self.focus_handle, context);
        } else {
            self.filter(String::new(), context);
        }
        context.stop_propagation();
    }
}

/// Returns the controls of the row above a table of `kind`; `place` puts the box for the filter in it.
pub(crate) fn table_items(kind: TableKind, place: impl FnOnce(ToolbarSearchBox) -> ToolbarSearchBox, app: &App) -> Vec<ToolbarItem> {
    let placeholder = match kind {
        TableKind::Programs => "Filter Programs",
        TableKind::Types | TableKind::Comparison => "Filter Types",
        TableKind::Objects => "Filter Addresses",
    };
    let width = ActiveTheme::of(app).metrics.diagnostic_search_box_width;
    let filter = ToolbarItem::SearchBox(place(ToolbarSearchBox::new(FILTER, placeholder, width).with_cross().in_its_place()));
    if kind != TableKind::Programs {
        return vec![filter];
    }
    let attach = ToolbarButton::new(ATTACH, "attach-to-process", command_tooltip(ATTACH, app)).with_text("Attach");
    let refresh = ToolbarButton::new(REFRESH_PROGRAMS, "refresh", command_tooltip(REFRESH_PROGRAMS, app));
    vec![ToolbarItem::Button(attach), ToolbarItem::Button(refresh), filter]
}

/// Returns the menu of a row of a table of `kind`.
pub(crate) fn row_menu(kind: TableKind) -> Vec<MenuItem> {
    match kind {
        TableKind::Programs => vec![MenuItem::Command(ATTACH), MenuItem::Command(REFRESH_PROGRAMS)],
        TableKind::Types => vec![MenuItem::Command(OPEN_TYPE), MenuItem::Command(GO_TO_SOURCE)],
        TableKind::Objects => vec![MenuItem::Command(OPEN_OBJECT)],
        TableKind::Comparison => vec![MenuItem::Command(OPEN_TYPE)],
    }
}

/// Returns the command that a double-click on the row `key` runs.
const fn opening(key: RowKey) -> Option<CommandId> {
    match key {
        RowKey::Program(_) => Some(ATTACH),
        RowKey::Type(_) | RowKey::Compared(_) => Some(OPEN_TYPE),
        RowKey::Object(_) => Some(OPEN_OBJECT),
        RowKey::Total => None,
    }
}

/// Selects the row `key` by the command for it.
fn select_row(key: RowKey, app: &mut App) {
    run_later(SELECT_ROW, CommandArguments::default().with("row", key.text()), app);
}

impl Focusable for TableView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TableView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        self.refresh_list(context);
        if let Some(place) = self.pending_row_menu.take() {
            self.open_row_menu(place, window, context);
        }
        let field = self.filter_field.clone();
        let kind = self.analysis.read(context).table().map(ShownTable::kind);
        let items = kind.map_or_default(|known| table_items(known, |search_box| search_box.with_field(field), context));
        div()
            .id("memory-profiler-table")
            .track_focus(&self.focus_handle)
            .size_full()
            .flex()
            .flex_col()
            .capture_key_down(context.listener(Self::filter_key_down))
            .on_key_down(context.listener(Self::key_down))
            .child(tool_window_toolbar(items, context))
            .child(div().flex_1().min_h_0().child(self.list.clone()))
            .children(self.row_menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}
