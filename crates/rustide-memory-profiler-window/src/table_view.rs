//! The [`TableView`] type.

use std::rc::Rc;

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div, point,
};
use rustide_commands::{CommandArguments, CommandId, MenuCommandRow, MenuItem};
use rustide_heap_snapshot::ObjectChange;
use rustide_user_interface::{
    ActiveTheme, ColumnList, ColumnListEvent, ColumnListLook, ColumnListPointerEvent, ColumnSorting, MenuPopup, MenuPopupEvent, RowExpansion, SettingsRegistry,
    SortDirection, TextField, TextFieldEvent, ToolbarButton, ToolbarButtonBounds, ToolbarItem, ToolbarSearchBox, command_tooltip, dialog_text_field_style,
    tool_window_toolbar,
};
use serde_json::{Map, Value};

use crate::{
    comparison_side::{CHANGES, ComparisonSide, change_label, change_name},
    memory_analysis::MemoryAnalysis,
    profiler_commands::{ATTACH, FILTER, REFRESH_PROGRAMS, SELECT_ROW, SORT, run_later},
    shown_table::ShownTable,
    snapshot_commands::{GO_TO_SOURCE, OPEN_COMPARED, OPEN_OBJECT, OPEN_TYPE},
    table_cells::table_content,
    table_content::TableContent,
    table_kind::{TableColumn, TableKind},
    table_menu::TableMenu,
    table_rows::{RowKey, TableRows},
    trail::BlockId,
    view_commands::{
        CLOSE_MENU, NEXT_PATH, ONLY_THIS_PATH, OPEN_DOMINATORS, OPEN_GENERATION, OPEN_GROUPING_MENU, OPEN_KINDS_MENU, OPEN_RETAINED, OPEN_SIMILAR,
        PREVIOUS_PATH, SET_MIDDLE, SHOW_MERGED_PATHS, SHOW_PATHS, TOGGLE_ROW,
    },
};

/// The table of a document: the row with the filter and the list (MEMPROF-003). What it lists and what is selected belongs to the [`MemoryAnalysis`].
pub(crate) struct TableView {
    /// What the document shows.
    analysis: Entity<MemoryAnalysis>,
    /// The list control.
    list: Entity<ColumnList<TableRows>>,
    /// Which table the list has, the number of its rows and the text in place of them.
    listed: Option<(TableKind, u64, Option<SharedString>)>,
    /// The block of the trail whose table the list has.
    listed_block: Option<BlockId>,
    /// The filter box.
    filter_field: Entity<TextField>,
    /// The open menu of a row and the subscription to its events.
    row_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where the menu was asked for, and whether it is that of a row and not that of the headings. It is opened at the next render, where a window is at hand.
    pending_row_menu: Option<(Point<Pixels>, bool)>,
    /// The menu of a button above the table as it is drawn, with the subscription to its events. It follows the analysis when the table is drawn.
    table_menu: Option<(TableMenu, Entity<MenuPopup>, Subscription)>,
    /// Whether one more frame was asked for because the button of the open menu had not been drawn yet.
    has_asked_for_frame: bool,
    /// Where the buttons that the menus hang from were drawn.
    buttons: MenuButtons,
    /// The focus handle of the table.
    focus_handle: FocusHandle,
    /// The subscriptions to the analysis, the settings, the list and the filter box.
    _subscriptions: [Subscription; 5],
}

/// Where the buttons above a table were drawn from which menus hang.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuButtons {
    /// The one with the groupings.
    grouping: ToolbarButtonBounds,
    /// The one with the kinds of types.
    kinds: ToolbarButtonBounds,
}

impl MenuButtons {
    /// Returns the button of `menu`.
    const fn button(&self, menu: TableMenu) -> &ToolbarButtonBounds {
        match menu {
            TableMenu::Grouping => &self.grouping,
            TableMenu::Kinds => &self.kinds,
        }
    }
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
            list.with_fold_clicks().with_sortable_headings().with_minimum_width(TableColumn::Name.id(), metrics.memory_profiler_name_column_minimum_width)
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
                    if let Some((change, _)) = TableKind::ComparedObjects.column(column).and_then(TableColumn::compared_set) {
                        run_later(OPEN_COMPARED, CommandArguments::default().with("row", key.text()).with("set", change_name(change)), list_context);
                        return;
                    }
                    let side = if *column == TableColumn::ObjectsBefore.id() { ComparisonSide::Before } else { ComparisonSide::After };
                    run_later(OPEN_TYPE, CommandArguments::default().with("row", key.text()).with("side", side.name()), list_context);
                }
                ColumnListPointerEvent::ExpanderClicked(key) => run_later(TOGGLE_ROW, of_row(*key), list_context),
                // Nothing follows the pointer.
                ColumnListPointerEvent::ButtonClicked { .. }
                | ColumnListPointerEvent::RowHovered(_)
                | ColumnListPointerEvent::SortingAdded(_)
                | ColumnListPointerEvent::CellOpened { .. }
                | ColumnListPointerEvent::RowDropped { .. } => {}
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
            listed_block: None,
            filter_field,
            row_menu: None,
            pending_row_menu: None,
            table_menu: None,
            has_asked_for_frame: false,
            buttons: MenuButtons::default(),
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
        let analysis = self.analysis.read(context);
        let block = analysis.trail.present_id();
        let Some(table) = analysis.table() else { return };
        let (kind, sorting) = (table.kind(), Some(table.sorting()).filter(|_| table.kind().is_sortable()));
        let message: Option<SharedString> = table.message().map(|text| text.to_owned().into());
        let listed = Some((kind, table.revision(), message.clone()));
        if self.listed == listed {
            self.list.update(context, |list, list_context| list.set_sorting(sorting, list_context));
            return;
        }
        let rows = table.rows().clone();
        let is_other_kind = self.listed.as_ref().is_none_or(|(before, ..)| *before != kind);
        let is_other_table = is_other_kind || self.listed_block != block;
        (self.listed, self.listed_block) = (listed, block);
        let columns = is_other_kind.then(|| table_content(kind, &ActiveTheme::of(context).metrics));
        self.list.update(context, |list, list_context| {
            if let Some(content) = columns {
                list.set_content(content, ColumnListLook::Table, list_context);
            }
            list.set_rows(rows, message, list_context);
            list.set_sorting(sorting, list_context);
            if is_other_table {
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
                if let Some(command) = self.opening(key, context) {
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
                let table = self.analysis.read(context).table();
                if !table.is_some_and(|shown| shown.kind().is_sortable()) {
                    return;
                }
                let current = table.map(ShownTable::sorting);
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
        let Some(table) = self.analysis.read(context).table() else { return };
        let (kind, selected) = (table.kind(), table.selected());
        let mut items = if is_of_row {
            selected.map_or_default(|key| row_menu(kind, key))
        } else if TableMenu::Grouping.is_of(kind) {
            TableMenu::Grouping.rows(table)
        } else {
            Vec::new()
        };
        if !items.is_empty() {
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

    /// Returns the command that a double-click on the row `key` runs.
    fn opening(&self, key: RowKey, app: &App) -> Option<CommandId> {
        match key {
            RowKey::Program(_) => Some(ATTACH),
            RowKey::Type(_) | RowKey::Compared(_) => Some(OPEN_TYPE),
            RowKey::Generation(_) => Some(OPEN_GENERATION),
            RowKey::Similar(_) => Some(OPEN_SIMILAR),
            RowKey::Group(_) => Some(TOGGLE_ROW),
            RowKey::Object(_) | RowKey::Node(_) | RowKey::Step(_) => {
                let table = self.analysis.read(app).table()?;
                if let (TableContent::Dominators(rows), RowKey::Node(number)) = (table.content(), key) {
                    // Around a row that holds nothing else there is nothing to draw, so that its objects are opened (MEMPROF-072).
                    return Some(if rows.has_rows_below(number) { SET_MIDDLE } else { OPEN_DOMINATORS });
                }
                let is_object = table.content().object_in(key).is_some();
                let can_fold = table.rows().expansion_of(key) != RowExpansion::None;
                is_object.then_some(OPEN_OBJECT).or_else(|| can_fold.then_some(TOGGLE_ROW))
            }
            RowKey::Total => None,
        }
    }

    /// Opens the selected row of a tree for the key Right and closes it for Left, or goes to the row above it when it is closed. Returns whether the key
    /// meant that.
    fn fold(&self, event: &KeyDownEvent, context: &mut Context<'_, Self>) -> bool {
        let is_right = event.keystroke.key == "right";
        if event.keystroke.modifiers.modified() || !(is_right || event.keystroke.key == "left") {
            return false;
        }
        let Some(table) = self.analysis.read(context).table() else { return false };
        let Some(key) = table.selected() else { return false };
        let parent = table.rows().parent_of(key);
        match (table.rows().expansion_of(key), is_right) {
            (RowExpansion::Collapsed, true) | (RowExpansion::Expanded, false) => run_later(TOGGLE_ROW, of_row(key), context),
            (RowExpansion::Collapsed | RowExpansion::None, false) if parent.is_some() => {
                if let Some(above) = parent {
                    select_row(above, context);
                }
            }
            _ => return false,
        }
        true
    }

    /// Opens or closes the menu above the table as the analysis has it.
    fn follow_menu(&mut self, window: &mut Window, context: &mut Context<'_, Self>) {
        let analysis = self.analysis.read(context);
        let wanted = analysis.menu.filter(|menu| analysis.table().is_some_and(|table| menu.is_of(table.kind())));
        if self.table_menu.as_ref().map(|(menu, ..)| *menu) == wanted {
            return;
        }
        self.table_menu = None;
        let Some((menu, table)) = wanted.zip(analysis.table()) else {
            self.has_asked_for_frame = false;
            return;
        };
        let items = menu.rows(table);
        let Some(bounds) = self.buttons.button(menu).get() else {
            // The button has a place only after it was drawn, which it is in this frame.
            if !self.has_asked_for_frame {
                self.has_asked_for_frame = true;
                context.on_next_frame(window, |_, _, frame_context| frame_context.notify());
            }
            return;
        };
        let position = point(bounds.left(), bounds.bottom());
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, popup_context| match event {
            MenuPopupEvent::Dismissed => {
                if this.table_menu.take().is_some() && this.analysis.read(popup_context).menu.is_some() {
                    run_later(CLOSE_MENU, CommandArguments::default(), popup_context);
                }
            }
        });
        self.table_menu = Some((menu, popup, subscription));
    }

    /// Passes a key pressed in the table, but not in its filter box, on to the list.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.fold(event, context) {
            context.stop_propagation();
            return;
        }
        if self.focus_handle.is_focused(window) && self.list.update(context, |list, list_context| list.key_down(event, list_context)) {
            context.stop_propagation();
        }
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

/// Returns the controls of the row above `table`, whose menu `open` is open; `place` puts the box for the filter in it. The buttons with menus record in
/// `buttons` where they are drawn.
pub(crate) fn table_items(
    table: &ShownTable,
    open: Option<TableMenu>,
    buttons: &MenuButtons,
    place: impl FnOnce(ToolbarSearchBox) -> ToolbarSearchBox,
    app: &App,
) -> Vec<ToolbarItem> {
    let kind = table.kind();
    let placeholder = match kind {
        TableKind::Programs => "Filter Programs",
        TableKind::Types | TableKind::Comparison | TableKind::ComparedObjects | TableKind::Dominators | TableKind::Similar => "Filter Types",
        TableKind::Generations => "Filter Generations",
        TableKind::Objects | TableKind::RefersTo | TableKind::ReferredToBy | TableKind::PathSteps | TableKind::MergedPaths => "Filter Objects",
    };
    let width = ActiveTheme::of(app).metrics.diagnostic_search_box_width;
    let filter = ToolbarItem::SearchBox(place(ToolbarSearchBox::new(FILTER, placeholder, width).with_cross().in_its_place()));
    let icon_button = |command, icon, text| ToolbarItem::Button(ToolbarButton::new(command, icon, command_tooltip(command, app)).with_text(text));
    let text_button = |command, text: &'static str| ToolbarButton::without_icon(command, text, command_tooltip(command, app));
    let menu_button = |button: ToolbarButton, menu: TableMenu| {
        let button = button.with_drop_down_arrow_menu(menu.rows(table)).drop_down_open(open == Some(menu));
        ToolbarItem::Button(button.recording_bounds(Rc::clone(buttons.button(menu))))
    };
    let kinds = || menu_button(ToolbarButton::new(OPEN_KINDS_MENU, "column-filter", command_tooltip(OPEN_KINDS_MENU, app)), TableMenu::Kinds);
    match kind {
        TableKind::Programs => {
            let refresh = ToolbarButton::new(REFRESH_PROGRAMS, "refresh", command_tooltip(REFRESH_PROGRAMS, app));
            vec![icon_button(ATTACH, "attach-to-process", "Attach"), ToolbarItem::Button(refresh), filter]
        }
        TableKind::Types => vec![filter, kinds(), menu_button(text_button(OPEN_GROUPING_MENU, "Group By"), TableMenu::Grouping)],
        TableKind::Comparison | TableKind::ComparedObjects => vec![filter, kinds()],
        TableKind::PathSteps | TableKind::MergedPaths => {
            let is_merged = kind == TableKind::MergedPaths;
            let mut items = vec![
                ToolbarItem::Button(text_button(SHOW_PATHS, "One by One").checked(!is_merged)),
                ToolbarItem::Button(text_button(SHOW_MERGED_PATHS, "Merged").checked(is_merged)),
            ];
            if !is_merged {
                items.push(ToolbarItem::Button(text_button(PREVIOUS_PATH, "\u{2190} Previous")));
                items.push(ToolbarItem::Button(text_button(NEXT_PATH, "Next \u{2192}")));
            }
            items.push(filter);
            items
        }
        TableKind::Dominators => {
            let is_on = matches!(table.content(), TableContent::Dominators(rows) if rows.only_path().is_some());
            vec![filter, ToolbarItem::Button(text_button(ONLY_THIS_PATH, "Only This Path").checked(is_on))]
        }
        TableKind::Objects | TableKind::Generations | TableKind::RefersTo | TableKind::ReferredToBy | TableKind::Similar => vec![filter],
    }
}

/// Returns the menu of the row `key` of a table of `kind`, or nothing for a row that offers nothing.
pub(crate) fn row_menu(kind: TableKind, key: RowKey) -> Vec<MenuItem> {
    let retained = || MenuItem::CommandRow(MenuCommandRow::new(OPEN_RETAINED).with_argument("row", &key.text()));
    match (kind, key) {
        (TableKind::Programs, _) => vec![MenuItem::Command(ATTACH), MenuItem::Command(REFRESH_PROGRAMS)],
        (TableKind::Types, RowKey::Group(_)) => vec![MenuItem::Command(TOGGLE_ROW)],
        (TableKind::Types, _) => vec![MenuItem::Command(OPEN_TYPE), retained(), MenuItem::Command(GO_TO_SOURCE)],
        (TableKind::Comparison, _) => vec![MenuItem::Command(OPEN_TYPE)],
        (TableKind::ComparedObjects, _) => {
            let row = |(name, change): (&str, ObjectChange)| {
                MenuItem::CommandRow(MenuCommandRow::new(OPEN_COMPARED).with_argument("set", name).with_label(change_label(change)))
            };
            CHANGES.into_iter().map(row).collect()
        }
        (TableKind::Generations, _) => vec![MenuItem::Command(OPEN_GENERATION)],
        (TableKind::Dominators, _) => vec![MenuItem::Command(SET_MIDDLE), MenuItem::Command(ONLY_THIS_PATH), MenuItem::Command(OPEN_DOMINATORS)],
        (TableKind::Similar, _) => vec![MenuItem::Command(OPEN_SIMILAR)],
        (TableKind::Objects | TableKind::RefersTo | TableKind::ReferredToBy | TableKind::PathSteps | TableKind::MergedPaths, _) => {
            vec![MenuItem::Command(OPEN_OBJECT), retained()]
        }
    }
}

/// Returns the argument that names the row `key`.
fn of_row(key: RowKey) -> CommandArguments {
    CommandArguments::default().with("row", key.text())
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
        self.follow_menu(window, context);
        let field = self.filter_field.clone();
        let analysis = self.analysis.read(context);
        let place = |search_box: ToolbarSearchBox| search_box.with_field(field);
        let items = analysis.table().map_or_default(|table| table_items(table, analysis.menu, &self.buttons, place, context));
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
            .children(self.table_menu.as_ref().map(|(_, popup, _)| popup.clone()))
    }
}
