//! The [`SolutionExplorer`] type.

use std::{collections::HashSet, path::PathBuf, rc::Rc, sync::Arc};

use gpui::{
    App, AppContext as _, ClipboardItem, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _,
    Pixels, Point, Render, StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, px,
};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, CommandHandler, DockSide, DockingService, MenuPopup, MenuPopupEvent, NavigationService, OPEN_FILE, RowExpansion,
    SelectedItems, SolutionService, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId, ToolWindowNavigation, ToolWindowSaving, ToolbarButton,
    ToolbarItem, TreeRow, TreeView, TreeViewEvent, icon, menu_rows_state, register_tool_window, to_color, tool_window, toolbar_state,
};
use rustide_workspace::{NodeId, NodeKey, NodeKind, SolutionNode, SolutionTree};
use serde_json::{Value, json};

use crate::{
    context_menu::context_menu,
    explorer_commands::{
        COLLAPSE_ALL, COLLAPSE_ALL_DESCENDANTS, COLLAPSE_NODE, COPY_FULL_PATH, EXPAND_NODE, FILE_NESTING, KEY_CONTEXT, OPEN, PENDING_CHANGES_FILTER,
        PREVIEW_SELECTED_ITEMS, PROPERTIES, SEARCH, SELECT_NODE, SHOW_ALL_FILES, SWITCH_VIEWS, SYNC_WITH_ACTIVE_DOCUMENT, explorer_commands,
    },
    node_icon::node_icon,
    selection_saving::SelectionSaving,
    visible_rows::{VisibleNode, subtree_keys, visible_nodes},
};

/// The placeholder of the search box (SESEARCH-002).
const SEARCH_PLACEHOLDER: &str = "Search Solution Explorer (Ctrl+;)";

/// The Solution Explorer: toolbar, search box and the open solution's tree (SETREE-004).
#[derive(Debug)]
pub struct SolutionExplorer {
    /// The tree snapshot shown.
    tree: Option<Arc<SolutionTree>>,
    /// The keys of the expanded nodes.
    expanded: HashSet<NodeKey>,
    /// The key of the selected node.
    selected: Option<NodeKey>,
    /// What saving the selected node saves; `None` while no node of the tree is selected.
    selection_saving: Option<SelectionSaving>,
    /// The visible nodes, in display order.
    visible: Vec<VisibleNode>,
    /// The tree control.
    tree_view: Entity<TreeView>,
    /// The open context menu and the subscription to its events.
    context_menu: Option<(Entity<MenuPopup>, Subscription)>,
    /// A context menu asked for by a right-click, opened at the next render, where a window is at hand: the row and
    /// the pointer's position.
    pending_context_menu: Option<(usize, Point<Pixels>)>,
    /// The focus handle of the tool window's content.
    focus_handle: FocusHandle,
    /// The subscriptions to the solution and the tree control.
    _subscriptions: Vec<Subscription>,
}

impl SolutionExplorer {
    /// Creates the Solution Explorer showing `solution`, and registers its commands.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of its commands is already registered.
    pub fn create(solution: &Entity<SolutionService>, app: &mut App) -> Result<Entity<Self>, CommandError> {
        let explorer = app.new(|context: &mut Context<'_, Self>| {
            let tree_view = context.new(|_| TreeView::new());
            let subscriptions = vec![
                context.observe(solution, |this, solution, context| this.show_tree(solution.read(context).tree(), context)),
                context.subscribe(&tree_view, |this, _, event: &TreeViewEvent, context| this.handle_tree_event(*event, context)),
            ];
            Self {
                tree: None,
                expanded: HashSet::new(),
                selected: None,
                selection_saving: None,
                visible: Vec::new(),
                tree_view,
                context_menu: None,
                pending_context_menu: None,
                focus_handle: context.focus_handle(),
                _subscriptions: subscriptions,
            }
        });
        let current_tree = solution.read(app).tree();
        explorer.update(app, |this, context| this.show_tree(current_tree, context));
        for command in explorer_commands() {
            let handler = handler_for(command.id, &explorer);
            CommandDispatcher::register(app, command, handler)?;
        }
        let state_explorer = explorer.clone();
        let state_reader = Rc::new(move |reader_app: &App| state_explorer.read(reader_app).state(reader_app));
        if let Err(id) = StateRegistry::register(
            app,
            "solution-explorer.tree",
            "The Solution Explorer: its toolbar buttons, its visible rows, the selected node and that node's context menu.",
            state_reader,
        ) {
            tracing::warn!(id, "the Solution Explorer's state is already registered");
        }
        Ok(explorer)
    }

    /// Shows the tree snapshot `tree`, keeping the expansion and selection of nodes that are still there.
    fn show_tree(&mut self, tree: Option<Arc<SolutionTree>>, context: &mut Context<'_, Self>) {
        if self.tree.as_ref().map(|current| current.version()) == tree.as_ref().map(|next| next.version()) && tree.is_some() {
            return;
        }
        if tree.is_none() {
            self.expanded.clear();
            self.selected = None;
        }
        self.tree = tree;
        let selected_node = self.selected.as_ref().and_then(|key| self.tree.as_ref()?.find(key));
        self.follow_selection(selected_node, context);
        self.refresh_rows(context);
    }

    /// Works out what saving the node `selected_node`, which is selected now, saves, and tells the shell that it changed
    /// (FILECMD-037).
    fn follow_selection(&mut self, selected_node: Option<NodeId>, context: &mut Context<'_, Self>) {
        self.selection_saving = self.tree.clone().zip(selected_node).and_then(|(tree, node_id)| SelectionSaving::new(tree, node_id));
        context.notify();
    }

    /// Rebuilds the visible rows from the tree and hands them to the tree control.
    fn refresh_rows(&mut self, context: &mut Context<'_, Self>) {
        let Some(tree) = self.tree.clone() else {
            self.visible.clear();
            self.tree_view.update(context, |tree_view, tree_context| tree_view.set_rows(Vec::new(), None, tree_context));
            return;
        };
        self.visible = visible_nodes(&tree, &self.expanded);
        let rows = self.visible.iter().filter_map(|entry| tree.node(entry.node_id).map(|node| (entry, node))).map(|(entry, node)| TreeRow {
            depth: entry.depth,
            text: node.text().to_owned().into(),
            icon: node_icon(node.kind()),
            expansion: match (entry.depth, node.children().is_empty(), self.expanded.contains(node.key())) {
                (0, ..) | (_, true, _) => RowExpansion::None,
                (_, false, true) => RowExpansion::Expanded,
                (_, false, false) => RowExpansion::Collapsed,
            },
            is_bold: node.kind() == NodeKind::Solution,
        });
        let rows: Vec<TreeRow> = rows.collect();
        let selected = self.selected_index();
        self.tree_view.update(context, |tree_view, tree_context| tree_view.set_rows(rows, selected, tree_context));
    }

    /// Returns the index of the selected node among the visible rows.
    fn selected_index(&self) -> Option<usize> {
        let tree = self.tree.as_ref()?;
        let selected = self.selected.as_ref()?;
        self.visible.iter().position(|entry| tree.node(entry.node_id).is_some_and(|node| node.key() == selected))
    }

    /// Returns the node shown at row `index`.
    fn node_at(&self, index: usize) -> Option<NodeId> {
        self.visible.get(index).map(|entry| entry.node_id)
    }

    /// Returns whether the row at `index` shows a file.
    fn is_file_at(&self, index: usize) -> bool {
        self.node_at(index)
            .and_then(|node_id| self.tree.as_ref().and_then(|tree| tree.node(node_id)))
            .is_some_and(|node| matches!(node.kind(), NodeKind::File(_)))
    }

    /// Returns the key of `node_id`.
    fn key_of(&self, node_id: NodeId) -> Option<NodeKey> {
        self.tree.as_ref().and_then(|tree| tree.node(node_id)).map(|node| node.key().clone())
    }

    /// Reacts to a click in the tree control by running the command a user's click stands for (AGENTS.md rule 22).
    /// The commands run after this update, because their handlers update the explorer themselves.
    fn handle_tree_event(&mut self, event: TreeViewEvent, context: &mut Context<'_, Self>) {
        let (index, toggles) = match event {
            TreeViewEvent::Selected(index) => (index, false),
            TreeViewEvent::Toggled(index) => (index, true),
            TreeViewEvent::Activated(index) => (index, !self.is_file_at(index)),
            TreeViewEvent::ContextMenuRequested { index, position } => {
                self.pending_context_menu = Some((index, position));
                context.notify();
                (index, false)
            }
        };
        let Some(key) = self.node_at(index).and_then(|node_id| self.key_of(node_id)) else { return };
        let mut commands = vec![SELECT_NODE];
        if toggles {
            commands.push(if self.expanded.contains(&key) { COLLAPSE_NODE } else { EXPAND_NODE });
        } else if matches!(event, TreeViewEvent::Activated(_)) {
            commands.push(OPEN);
        }
        let arguments = CommandArguments::default().with("node", key.as_str());
        context.defer(move |app| {
            for command in commands {
                let outcome = CommandDispatcher::run(command, &arguments, app);
                tracing::debug!(%command, ?outcome, "tree click");
            }
        });
    }

    /// Returns the node whose key is `key`, or why there is none.
    fn find_node(&self, key: &str) -> Result<(Arc<SolutionTree>, NodeId), String> {
        let tree = self.tree.clone().ok_or_else(|| "no solution is open".to_owned())?;
        let node_id = tree.find(&NodeKey::from(key)).ok_or_else(|| format!("no node has the key {key}"))?;
        Ok((tree, node_id))
    }

    /// Selects the node whose key is `key`, expanding its ancestors so that it is visible.
    fn select_node(&mut self, key: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (tree, node_id) = self.find_node(key)?;
        let mut ancestor = tree.node(node_id).and_then(SolutionNode::parent);
        while let Some(node) = ancestor.and_then(|parent| tree.node(parent)) {
            self.expanded.insert(node.key().clone());
            ancestor = node.parent();
        }
        self.selected = tree.node(node_id).map(|node| node.key().clone());
        self.follow_selection(Some(node_id), context);
        self.refresh_rows(context);
        if let Some(index) = self.selected_index() {
            self.tree_view.update(context, |tree_view, _| tree_view.scroll_to_row(index));
        }
        Ok(())
    }

    /// Expands the node whose key is `key` when `is_expanded`, or collapses it otherwise.
    fn set_node_expanded(&mut self, key: &str, is_expanded: bool, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (tree, node_id) = self.find_node(key)?;
        let node = tree.node(node_id).ok_or_else(|| format!("no node has the key {key}"))?;
        if node.children().is_empty() {
            return Err(format!("the node {key} has no children"));
        }
        if is_expanded {
            self.expanded.insert(node.key().clone());
        } else {
            self.expanded.remove(node.key());
        }
        self.refresh_rows(context);
        Ok(())
    }

    /// Returns the explorer's state: its toolbar buttons, its visible rows, the selected node and that node's context
    /// menu.
    fn state(&self, app: &App) -> Value {
        let toolbar = toolbar_state(&toolbar_items(), app);
        let Some(tree) = self.tree.as_ref() else {
            return json!({ "toolbar": toolbar, "rows": [], "selectedNode": null, "contextMenu": null, "isContextMenuOpen": false });
        };
        let rows: Vec<Value> = self
            .visible
            .iter()
            .filter_map(|entry| tree.node(entry.node_id).map(|node| (entry, node)))
            .map(|(entry, node)| {
                let expansion = match (entry.depth, node.children().is_empty(), self.expanded.contains(node.key())) {
                    (0, ..) => "root",
                    (_, true, _) => "none",
                    (_, false, true) => "expanded",
                    (_, false, false) => "collapsed",
                };
                json!({
                    "key": node.key().as_str(),
                    "text": node.text(),
                    "depth": entry.depth,
                    "kind": format!("{:?}", node.kind()),
                    "expansion": expansion,
                    "isSelected": self.selected.as_ref() == Some(node.key()),
                })
            })
            .collect();
        let selected = self.selected.as_ref().and_then(|key| tree.find(key)).and_then(|node_id| tree.node(node_id));
        json!({
            "toolbar": toolbar,
            "rows": rows,
            "selectedNode": selected.map(|node| node.key().as_str()),
            "contextMenu": selected.map(|node| menu_rows_state(&context_menu(node.kind(), self.expanded.contains(node.key())), app)),
            "isContextMenuOpen": self.context_menu.is_some(),
        })
    }

    /// Opens the context menu of the row at `index` at `position` in the window (SECTX-001).
    fn open_context_menu(&mut self, index: usize, position: Point<Pixels>, window: &mut Window, context: &mut Context<'_, Self>) {
        let Some((kind, is_expanded)) =
            self.node_at(index).and_then(|node_id| self.tree.as_ref()?.node(node_id)).map(|node| (node.kind(), self.expanded.contains(node.key())))
        else {
            return;
        };
        let items = context_menu(kind, is_expanded);
        if items.is_empty() {
            return;
        }
        let popup = context.new(|popup_context| MenuPopup::new(items, position, window, popup_context));
        let subscription = context.subscribe(&popup, |this, _, event: &MenuPopupEvent, context| match event {
            MenuPopupEvent::Dismissed => {
                this.context_menu = None;
                this.tree_view.update(context, |tree_view, tree_context| tree_view.set_context_row(None, tree_context));
                context.notify();
            }
        });
        self.context_menu = Some((popup, subscription));
        self.tree_view.update(context, |tree_view, tree_context| tree_view.set_context_row(Some(index), tree_context));
        context.notify();
    }

    /// Collapses every node except the root (SETOOL-007).
    fn collapse_all(&mut self, context: &mut Context<'_, Self>) {
        self.expanded.clear();
        self.refresh_rows(context);
    }

    /// Collapses the selected node and every node below it (SECTX-003).
    fn collapse_selected_descendants(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let tree = self.tree.clone().ok_or_else(|| "no solution is open".to_owned())?;
        let node_id = self.selected.as_ref().and_then(|key| tree.find(key)).ok_or_else(|| "no node is selected".to_owned())?;
        for key in subtree_keys(&tree, node_id) {
            self.expanded.remove(&key);
        }
        self.refresh_rows(context);
        Ok(())
    }

    /// Returns the file of the node whose key is `key`, or of the selected node when `key` is `None`, or why it is not
    /// a file that can be opened.
    fn file_path(&self, key: Option<&str>) -> Result<PathBuf, String> {
        let key = match key {
            Some(key) => NodeKey::from(key),
            None => self.selected.clone().ok_or_else(|| "no node is selected".to_owned())?,
        };
        let tree = self.tree.as_ref().ok_or_else(|| "no solution is open".to_owned())?;
        let node = tree.find(&key).and_then(|node_id| tree.node(node_id)).ok_or_else(|| format!("no node has the key {}", key.as_str()))?;
        match (node.kind(), node.path()) {
            (NodeKind::File(_), Some(path)) => Ok(path.clone()),
            _ => Err(format!("{} is not a file", node.text())),
        }
    }

    /// Copies the selected node's full path to the clipboard.
    fn copy_selected_path(&self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let path = self.selected.as_ref().and_then(|key| {
            let tree = self.tree.as_ref()?;
            tree.node(tree.find(key)?)?.path().cloned()
        });
        match path {
            Some(path) => {
                let text = path.display().to_string();
                context.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                StatusMessage::set(context, format!("Copied {text}"));
                Ok(())
            }
            None => Err("The selected node has no path on disk.".to_owned()),
        }
    }

    /// Returns the toolbar (SETOOL-001 to SETOOL-005).
    fn render_toolbar(context: &Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        div().flex().flex_row().items_center().h(px(theme.metrics.tool_window_toolbar_height.get())).flex_none().px(px(3.0)).children(toolbar_items())
    }

    /// Returns the search box (SESEARCH-001 to SESEARCH-006). Typing in it is not supported yet; clicking it says so,
    /// and its placeholder is drawn in the not-implemented red while its command is not implemented (NOTDONE-004).
    fn render_search_box(window: &Window, context: &Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let colors = &theme.colors;
        let placeholder_color = if CommandDispatcher::is_implemented(context, SEARCH) { colors.text_secondary } else { colors.not_implemented_text };
        div()
            .id("solution-explorer-search")
            .flex()
            .flex_row()
            .items_center()
            .h(px(theme.metrics.search_box_height.get()))
            .flex_none()
            .mx(px(2.0))
            .pl(px(5.0))
            .bg(to_color(colors.search_box_fill))
            .border_1()
            .border_color(to_color(colors.search_box_border))
            .text_color(to_color(colors.text_secondary))
            .child(div().flex_1().whitespace_nowrap().overflow_hidden().text_color(to_color(placeholder_color)).child(SEARCH_PLACEHOLDER))
            .child(icon("search", window))
            .child(div().w(px(10.0)).flex().justify_center().overflow_hidden().child(icon("dropdown-arrow", window)))
            .on_click(|_, _, click_app| {
                let outcome = CommandDispatcher::run(SEARCH, &CommandArguments::default(), click_app);
                tracing::debug!(?outcome, "search box clicked");
            })
    }
}

/// Returns the toolbar's buttons and separators, in the order they are drawn (SETOOL-001 to SETOOL-005).
fn toolbar_items() -> [ToolbarItem; 11] {
    [
        ToolbarItem::Button(ToolbarButton::new(SWITCH_VIEWS, "switch-views", "Switch between the solution and the other available views")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(PENDING_CHANGES_FILTER, "pending-changes-filter", "Pending Changes Filter (Ctrl+[, P)").with_drop_down()),
        ToolbarItem::Button(ToolbarButton::new(SYNC_WITH_ACTIVE_DOCUMENT, "sync-with-active-document", "Sync with Active Document (Ctrl+[, S)")),
        ToolbarItem::Button(ToolbarButton::new(COLLAPSE_ALL, "collapse-all", "Collapse All")),
        ToolbarItem::Button(ToolbarButton::new(SHOW_ALL_FILES, "show-all-files", "Show All Files")),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(FILE_NESTING, "file-nesting", "File nesting: on. Settings: Default").with_drop_down().checked(true)),
        ToolbarItem::Separator,
        ToolbarItem::Button(ToolbarButton::new(PROPERTIES, "wrench", "Properties (Alt+Enter)")),
        ToolbarItem::Button(ToolbarButton::new(PREVIEW_SELECTED_ITEMS, "preview-selected-items", "Preview Selected Items")),
    ]
}

/// Returns the handler of the Solution Explorer command `id`, acting on `explorer`, or `None` for commands that do
/// nothing yet.
fn handler_for(id: CommandId, explorer: &Entity<SolutionExplorer>) -> Option<CommandHandler> {
    let explorer = explorer.clone();
    let handler: CommandHandler = match id {
        COLLAPSE_ALL => Rc::new(move |_, app| {
            explorer.update(app, SolutionExplorer::collapse_all);
            Ok(())
        }),
        COLLAPSE_ALL_DESCENDANTS => Rc::new(move |_, app| explorer.update(app, SolutionExplorer::collapse_selected_descendants)),
        COPY_FULL_PATH => Rc::new(move |_, app| explorer.update(app, |this, context| this.copy_selected_path(context))),
        OPEN => Rc::new(move |arguments, app| {
            let path = explorer.read(app).file_path(arguments.get("node"))?;
            NavigationService::record_tool_window_activation(app, SOLUTION_EXPLORER_WINDOW);
            match CommandDispatcher::run(OPEN_FILE, &CommandArguments::default().with("path", path.to_string_lossy()), app) {
                CommandOutcome::Completed => Ok(()),
                CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
                CommandOutcome::Unknown => Err("no editor is installed to open files".to_owned()),
            }
        }),
        SELECT_NODE => {
            Rc::new(move |arguments, app| explorer.update(app, |this, context| this.select_node(arguments.get("node").unwrap_or_default(), context)))
        }
        EXPAND_NODE => Rc::new(move |arguments, app| {
            explorer.update(app, |this, context| this.set_node_expanded(arguments.get("node").unwrap_or_default(), true, context))
        }),
        COLLAPSE_NODE => Rc::new(move |arguments, app| {
            explorer.update(app, |this, context| this.set_node_expanded(arguments.get("node").unwrap_or_default(), false, context))
        }),
        _ => return None,
    };
    Some(handler)
}

/// The Solution Explorer's tool window identifier.
pub const SOLUTION_EXPLORER_WINDOW: ToolWindowId = ToolWindowId::new("solution-explorer");

/// View > Solution Explorer (MENUBAR-024, MENUBAR-027): shows the Solution Explorer, also after it was closed.
const SHOW_SOLUTION_EXPLORER: CommandId = CommandId::new("view.solution-explorer");

impl SolutionExplorer {
    /// Registers `explorer` as a tool window of `docking`, docked along the right edge at first, with the command
    /// that shows it. It takes part in the navigation history with its selected node (NAVHIST-024), and Save Selected
    /// Items saves what that node stands for while the user works in it (FILECMD-022).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when the show command is already registered.
    pub fn register_tool_window(explorer: &Entity<Self>, docking: &Entity<DockingService>, app: &mut App) -> Result<(), CommandError> {
        let entry = ToolWindowEntry::new("Solution Explorer", explorer, app);
        let show = Command::new(SHOW_SOLUTION_EXPLORER, "Solution Explorer").with_shortcut("Ctrl+W, S").with_icon("solution");
        let selected_explorer = explorer.clone();
        let selecting_explorer = explorer.clone();
        let navigation = ToolWindowNavigation {
            selected_item: Rc::new(move |reader_app| selected_explorer.read(reader_app).selected.as_ref().map(|key| key.as_str().to_owned())),
            select_item: Rc::new(move |key, select_app| selecting_explorer.update(select_app, |this, context| this.select_node(key, context))),
        };
        let (named, covering, checked) = (explorer.clone(), explorer.clone(), explorer.clone());
        let saving = ToolWindowSaving {
            selected_items: Rc::new(move |reader_app| match &named.read(reader_app).selection_saving {
                Some(selection) => SelectedItems::One { name: selection.name().clone() },
                None => SelectedItems::Nothing,
            }),
            saves_file: Rc::new(move |path, reader_app| {
                covering.read(reader_app).selection_saving.as_ref().is_some_and(|selection| selection.saves_file(path))
            }),
        };
        let registered = tool_window(entry, DockSide::Right)
            .with_navigation(navigation)
            .with_saving(saving)
            .with_savable_check(Rc::new(move |reader_app| checked.read(reader_app).selection_saving.as_ref().is_some_and(SelectionSaving::is_savable)));
        register_tool_window(app, docking, SOLUTION_EXPLORER_WINDOW, registered, show)
    }
}

impl Focusable for SolutionExplorer {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SolutionExplorer {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some((index, position)) = self.pending_context_menu.take() {
            self.open_context_menu(index, position, window, context);
        }
        let focus_handle = self.focus_handle.clone();
        div()
            .id("solution-explorer")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .flex()
            .flex_col()
            .size_full()
            .on_mouse_down(gpui::MouseButton::Left, move |_, mouse_window, mouse_app| mouse_window.focus(&focus_handle, mouse_app))
            .on_key_down(|event: &KeyDownEvent, _, key_app| {
                if event.keystroke.key == "enter" && !event.keystroke.modifiers.modified() {
                    let outcome = CommandDispatcher::run(OPEN, &CommandArguments::default(), key_app);
                    tracing::debug!(?outcome, "Enter in the Solution Explorer");
                }
            })
            .child(Self::render_toolbar(context))
            .child(Self::render_search_box(window, context))
            .child(div().flex_1().min_h_0().mt(px(2.0)).child(self.tree_view.clone()))
            .children(self.context_menu.as_ref().map(|(popup, _)| popup.clone()))
    }
}
