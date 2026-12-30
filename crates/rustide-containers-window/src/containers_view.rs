//! The [`ContainersView`] type.

use std::ops::Range;

use gpui::{
    App, AppContext as _, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, Pixels, Point,
    Render, SharedString, Styled as _, Subscription, Window, div,
};
use rustide_commands::{CommandArguments, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ColumnList, CommandDispatcher, MenuPopup, MenuPopupEvent, RowExpansion, TreeRow, TreeView, TreeViewEvent, follow_column_setting, to_color,
    to_pixels, tool_window_tabs, tool_window_toolbar,
};

use crate::{
    containers_service::ContainersService,
    detail_columns::{COLUMNS_SETTING, detail_content},
    detail_rows::DetailRows,
    detail_tab::DetailTab,
    list_row::{ListRow, RowKind},
    read_status::ReadStatus,
    service_state::MORE_ROWS_TEXT,
    window_commands::{CONTAINER_ARGUMENT, GROUP_ARGUMENT, IMAGE_ARGUMENT, SELECT_CONTAINER, SELECT_GROUP, SELECT_IMAGE, TOGGLE_GROUP},
    window_controls::{context_menu, detail_tabs, list_tabs, list_toolbar, logs_toolbar},
};

/// The key context of the window, for the shortcuts that hold only in it.
const KEY_CONTEXT: &str = "ContainersWindow";

/// The Containers window: at the left the tabs, the toolbar and the tree of the selected list, at the right the detail tabs and what the selected one shows
/// (CONTAINERS-003). What it shows belongs to the [`ContainersService`]; clicks and keys become commands (AGENTS.md rule 22).
#[derive(Debug)]
pub(crate) struct ContainersView {
    /// What the window shows.
    service: Entity<ContainersService>,
    /// The tree of the selected list.
    tree: Entity<TreeView>,
    /// The table or the lines of the selected detail tab.
    details: Entity<ColumnList<DetailRows>>,
    /// The detail tab whose columns the table has now.
    shown_tab: DetailTab,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// Where a context menu was asked for by a right click. It is opened at the next render, where a window is at hand.
    pending_context_menu: Option<Point<Pixels>>,
    /// The focus handle of the whole window.
    focus_handle: FocusHandle,
    /// The subscriptions to the service, to the tree, and to how the user arranges the columns.
    _subscriptions: Vec<Subscription>,
}

impl ContainersView {
    /// Creates the window that shows `service`.
    pub(crate) fn new(service: &Entity<ContainersService>, context: &mut Context<'_, Self>) -> Self {
        let focus_handle = context.focus_handle();
        let tree_focus = focus_handle.clone();
        let tree = context.new(|_| TreeView::new().with_name("containers-list").without_status_slot().with_focus_handle(tree_focus));
        // The table starts with the columns of the first tab and without rows; what the service shows follows right below.
        let shown_tab = DetailTab::Environment;
        let (columns, _) = detail_content(shown_tab, &ActiveTheme::of(context).metrics);
        let (selecting, list_focus) = (service.clone(), focus_handle.clone());
        let details = context.new(|_| {
            let no_rows = DetailRows::new(None, shown_tab);
            ColumnList::new("containers-details", columns, no_rows, move |app| selecting.read(app).detail_selection(), list_focus)
        });
        let mut subscriptions = vec![
            context.observe(service, |this, _, context| this.refresh(context)),
            context.subscribe(&tree, |this, _, event: &TreeViewEvent, context| this.handle_tree_event(*event, context)),
        ];
        subscriptions.extend(follow_column_setting(&details, COLUMNS_SETTING, context));
        let mut view = Self {
            service: service.clone(),
            tree,
            details,
            shown_tab,
            context_menu: None,
            pending_context_menu: None,
            focus_handle,
            _subscriptions: subscriptions,
        };
        view.refresh(context);
        view
    }

    /// Returns the table or the lines of the selected detail tab, for the state of the details.
    pub(crate) const fn details(&self) -> &Entity<ColumnList<DetailRows>> {
        &self.details
    }

    /// Shows what the service has now. The rows of the tree are made as they scroll into view, so their number does not slow this down (CONTAINERS-114).
    fn refresh(&mut self, context: &mut Context<'_, Self>) {
        let has_menu = self.context_menu.is_some() || self.pending_context_menu.is_some();
        let service = self.service.read(context);
        let (row_count, selected) = (service.rows().len(), service.selected_row());
        let (tab, detail_rows) = (service.detail_tab(), service.detail_rows());
        let message = service.detail_message().map(SharedString::from);
        let reading = self.service.clone();
        self.tree.update(context, |tree, tree_context| {
            let build_rows = move |range: Range<usize>, app: &App| -> Vec<TreeRow> {
                reading.read(app).rows().get(range).unwrap_or_default().iter().map(tree_row).collect()
            };
            tree.set_row_source(row_count, build_rows, selected, tree_context);
            // New rows take the mark of the row with the open menu away. That row is the selected one: a right click selects first.
            tree.set_context_row(selected.filter(|_| has_menu), tree_context);
        });
        let new_content = (tab != self.shown_tab).then(|| detail_content(tab, &ActiveTheme::of(context).metrics));
        self.shown_tab = tab;
        self.details.update(context, |list, list_context| {
            if let Some((content, look)) = new_content {
                list.set_content(content, look, list_context);
            }
            list.set_rows(detail_rows, message, list_context);
        });
        context.notify();
    }

    /// Reacts to the mouse and the keys in the tree by running the commands that these stand for. They run after the current update.
    fn handle_tree_event(&mut self, event: TreeViewEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeViewEvent::Selected(index) => self.select_row(index, context),
            TreeViewEvent::Toggled(index) => self.toggle_row(index, context),
            TreeViewEvent::Activated(index) => {
                if self.row(index, context).is_some_and(|row| row.kind == RowKind::Group) {
                    self.toggle_row(index, context);
                }
            }
            TreeViewEvent::ContextMenuRequested { index, position } => {
                // A right click selects the row first, and a group has no menu (CONTAINERS-053).
                self.select_row(index, context);
                if self.row(index, context).is_some_and(|row| row.kind != RowKind::Group) {
                    self.pending_context_menu = Some(position);
                    self.tree.update(context, |tree, tree_context| tree.set_context_row(Some(index), tree_context));
                    context.notify();
                }
            }
            // Its rows have no buttons and check boxes, and it is shown without headings.
            TreeViewEvent::ButtonPressed { .. }
            | TreeViewEvent::HeadingClicked(_)
            | TreeViewEvent::CheckClicked(_)
            | TreeViewEvent::SelectionChanged { .. } => {}
        }
    }

    /// Returns the row at `index` of the selected list.
    fn row(&self, index: usize, app: &App) -> Option<ListRow> {
        self.service.read(app).rows().get(index).cloned()
    }

    /// Selects the row at `index` by its command, which gets what no other row has: the name of a group, or the identifier of the row (CONTAINERS-104).
    fn select_row(&self, index: usize, context: &mut Context<'_, Self>) {
        let service = self.service.read(context);
        let Some(row) = service.rows().get(index) else { return };
        let (command, argument, value) = match row.kind {
            RowKind::Group => (SELECT_GROUP, GROUP_ARGUMENT, Some(row.text.clone())),
            RowKind::Container(_) => (SELECT_CONTAINER, CONTAINER_ARGUMENT, service.row_id(row.kind)),
            RowKind::Image(_) => (SELECT_IMAGE, IMAGE_ARGUMENT, service.row_id(row.kind)),
        };
        if let Some(value) = value {
            context.defer(move |app| run(command, argument, value, app));
        }
    }

    /// Opens or closes the group at `index` by its command.
    fn toggle_row(&self, index: usize, context: &mut Context<'_, Self>) {
        if let Some(row) = self.row(index, context).filter(|row| row.kind == RowKind::Group) {
            context.defer(move |app| run(TOGGLE_GROUP, GROUP_ARGUMENT, row.text, app));
        }
    }

    /// Opens the context menu of the selected list's rows at `position` in the window (CONTAINERS-053).
    fn open_context_menu(&mut self, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let items = context_menu(self.service.read(context).list_tab);
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.context_menu = None;
                this.tree.update(context, |tree, tree_context| tree.set_context_row(None, tree_context));
                context.notify();
            }
        });
        self.context_menu = Some((popup, subscription));
    }

    /// Passes a key pressed in the window, but not in a control of a toolbar, on to the tree.
    fn key_down(&mut self, event: &KeyDownEvent, window: &mut Window, context: &mut Context<'_, Self>) {
        if self.focus_handle.is_focused(window) && self.tree.update(context, |tree, tree_context| tree.key_down(event, tree_context)) {
            context.stop_propagation();
        }
    }

    /// Returns the left pane: the list tabs, the toolbar of the selected list, and the list in its frame or what stands in its place.
    fn render_list_pane(&self, theme: &Theme, app: &App) -> Div {
        let service = self.service.read(app);
        let frame = div().flex_1().min_h_0().border_1().border_color(to_color(theme.colors.pane_border));
        let list = match service.list_message() {
            Some(message) => {
                frame.child(message_block("containers-list-message", &message, service.list_error().and_then(|error| error.client_error()), theme))
            }
            None => frame.child(self.tree.clone()),
        };
        let notice = service.has_more_rows().then(|| message_block("containers-list-notice", MORE_ROWS_TEXT, None, theme).flex_none());
        div()
            .debug_selector(|| "containers-list-pane".to_owned())
            .flex()
            .flex_col()
            .flex_none()
            .h_full()
            .w(to_pixels(theme.metrics.containers_list_pane_width))
            .child(tool_window_tabs(list_tabs(service.list_tab), app))
            .child(tool_window_toolbar(list_toolbar(service.list_tab), app))
            .child(list)
            .children(notice)
    }

    /// Returns the right pane: the detail tabs, the toolbar of the log, and the rows of the selected tab or what stands in their place.
    fn render_details_pane(&self, theme: &Theme, app: &App) -> Div {
        let service = self.service.read(app);
        let tab = service.detail_tab();
        let read = service.detail_read(tab);
        // A table that was read and is empty keeps its headings, and the list says below them that it is empty.
        let is_table_shown = service.subject.is_some() && read.status == ReadStatus::Read;
        let content = match service.detail_message().filter(|_| !is_table_shown) {
            Some(message) => message_block("containers-details-message", &message, read.client_error().filter(|_| service.subject.is_some()), theme),
            None => div().size_full().child(self.details.clone()),
        };
        let notice = service.detail_notice().map(|text| message_block("containers-details-notice", text, None, theme).flex_none());
        div()
            .debug_selector(|| "containers-details-pane".to_owned())
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .h_full()
            .border_l_1()
            .border_color(to_color(theme.colors.pane_border))
            .child(tool_window_tabs(detail_tabs(service.list_tab, tab), app))
            .children((tab == DetailTab::Logs).then(|| tool_window_toolbar(logs_toolbar(), app)))
            .child(div().flex_1().min_h_0().child(content))
            .children(notice)
    }
}

impl Focusable for ContainersView {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ContainersView {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(position) = self.pending_context_menu.take() {
            self.open_context_menu(position, window, context);
        }
        let theme = ActiveTheme::of(context);
        div()
            .id("containers-window")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .flex()
            .flex_row()
            .size_full()
            .on_key_down(context.listener(Self::key_down))
            .child(self.render_list_pane(&theme, context))
            .child(self.render_details_pane(&theme, context))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}

/// Returns the row of the tree for `row` of a list.
fn tree_row(row: &ListRow) -> TreeRow {
    let expansion = match (row.kind, row.is_expanded) {
        (RowKind::Group, true) => RowExpansion::Expanded,
        (RowKind::Group, false) => RowExpansion::Collapsed,
        (RowKind::Container(_) | RowKind::Image(_), _) => RowExpansion::None,
    };
    TreeRow { expansion, ..TreeRow::new(row.depth(), row.text.clone(), row.icon) }.with_tooltip(row.text.clone())
}

/// Returns `message`, and below it `client_error` when the client wrote one, as what stands in place of rows: in the dimmer gray, wrapped (CONTAINERS-016).
/// `selector` names it for tests.
fn message_block(selector: &'static str, message: &str, client_error: Option<&str>, theme: &Theme) -> Div {
    let inset = to_pixels(theme.metrics.list_cell_inset);
    let lines = client_error.into_iter().flat_map(str::lines).map(|line| div().child(line.to_owned()));
    div()
        .debug_selector(move || selector.to_owned())
        .flex()
        .flex_col()
        .p(inset)
        .gap(inset)
        .text_color(to_color(theme.colors.text_dim))
        .child(div().child(message.to_owned()))
        .children(lines)
}

/// Runs `command` with the argument `argument` set to `value`.
fn run(command: CommandId, argument: &'static str, value: String, app: &mut App) {
    let outcome = CommandDispatcher::run(command, &CommandArguments::default().with(argument, value), app);
    tracing::debug!(%command, ?outcome, "Containers window");
}
