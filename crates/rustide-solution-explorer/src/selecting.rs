//! Selecting one or several nodes of the tree, with commands, clicks and keys, and what acts on several of them at once (FILEOP-140, FILEOP-141).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, ClipboardItem, Context, Entity, Keystroke};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome, MenuItem, split_list_argument};
use rustide_user_interface::{
    CommandDispatcher, NavigationService, OPEN_FILE, SelectedItems, SelectedKind, SelectedProject, SelectionChange, StatusMessage, copy_to_clipboard,
};
use rustide_workspace::{NodeId, NodeKind};

use crate::{
    SOLUTION_EXPLORER_WINDOW, SolutionExplorer,
    context_menu::menu_of_several,
    explorer_commands::{COMPARE_FILES, SELECT_NODE},
    explorer_tree::ExplorerTree,
    selection_saving::SelectionSaving,
    several_nodes::{SeveralNodes, paths_of},
    solution_explorer::{no_selection, no_solution},
};

/// The most files that are opened at once. More are a slip rather than a wish, and each one gets a tab.
const MOST_FILES_OPENED: usize = 100;

/// The value of the argument `selection` that moves the place of the keys and leaves the selection as it is.
const PLACE: &str = "place";

/// What a command does with the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectionStep {
    /// Selects a node, alone or with others.
    Select(SelectionChange),
    /// Has the keys go on from a node, and selects nothing.
    Place,
}

impl SelectionStep {
    /// Returns the step that the argument `selection` of a command names, which is selecting the node alone when it is left out.
    ///
    /// # Errors
    ///
    /// Returns that there is no such step.
    fn from_argument(argument: Option<&str>) -> Result<Self, String> {
        match argument {
            None => Ok(Self::Select(SelectionChange::Only)),
            Some(PLACE) => Ok(Self::Place),
            Some(name) => {
                SelectionChange::from_name(name).map(Self::Select).ok_or_else(|| format!("selection is only, toggle, range or place, and not {name}"))
            }
        }
    }

    /// Returns the value of the argument `selection` that names this step.
    const fn name(self) -> &'static str {
        match self {
            Self::Select(change) => change.name(),
            Self::Place => PLACE,
        }
    }
}

impl SolutionExplorer {
    /// Changes the selection as the arguments `node` and `selection` say, and returns whether it can be another one now.
    pub(crate) fn select_by_command(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<bool, String> {
        let key = arguments.get("node").unwrap_or_default();
        let step = SelectionStep::from_argument(arguments.get("selection"))?;
        match step {
            SelectionStep::Select(SelectionChange::Only) => self.select_node(key, context)?,
            SelectionStep::Select(change) => {
                let node_id = self.find_node(key)?;
                self.shown_tree_mut()?.change_selection(node_id, change);
                self.finish_selecting(context);
            }
            SelectionStep::Place => {
                let node_id = self.find_node(key)?;
                self.shown_tree_mut()?.set_keyboard_place(node_id);
                self.refresh_rows(context);
                self.scroll_to_keyboard_row(context);
            }
        }
        Ok(step != SelectionStep::Place)
    }

    /// Selects the nodes that the argument `nodes` lists and no others, or none when it lists none.
    pub(crate) fn select_nodes(&mut self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let nodes = self.nodes_of_keys(arguments.get("nodes").unwrap_or_default())?;
        self.shown_tree_mut()?.select_nodes(&nodes);
        self.finish_selecting(context);
        Ok(())
    }

    /// Selects every row that the tree shows, without scrolling.
    pub(crate) fn select_all_nodes(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.shown_tree_mut()?.select_all();
        self.show_selection(context);
        Ok(())
    }

    /// Shows the selection after a command changed it, with the row that the keys go on from in view.
    pub(crate) fn finish_selecting(&mut self, context: &mut Context<'_, Self>) {
        self.show_selection(context);
        self.scroll_to_keyboard_row(context);
    }

    /// Shows the selection after a command changed it. An item that was added and is not in the tree yet does not take it away later, and a menu that is open
    /// for several rows closes, since its rows act on what is selected.
    pub(crate) fn show_selection(&mut self, context: &mut Context<'_, Self>) {
        self.new_selection = None;
        self.leave_selection_to_user();
        self.close_menu_of_several(context);
        // Features act on the project whose row alone is selected (PROJPROP-001).
        SelectedProject::select(context, self.project_at(None).ok());
        self.follow_selection(context);
        self.refresh_rows(context);
    }

    /// Scrolls the row into view that the keys go on from.
    pub(crate) fn scroll_to_keyboard_row(&self, context: &Context<'_, Self>) {
        if let Some(row) = self.shown_tree().and_then(ExplorerTree::keyboard_row) {
            self.tree_view.read(context).scroll_to_row(row);
        }
    }

    /// Returns the nodes whose keys `list` has, in its order.
    fn nodes_of_keys(&self, list: &str) -> Result<Vec<NodeId>, String> {
        split_list_argument(list)?.iter().map(|key| self.find_node(key)).collect()
    }

    /// Returns the nodes that a command for one or several acts on: those that its arguments `node` and `nodes` name, or else the selected ones.
    ///
    /// # Errors
    ///
    /// Returns that there is no such node, or none at all.
    pub(crate) fn nodes_or_selected(&self, arguments: &CommandArguments) -> Result<Vec<NodeId>, String> {
        let nodes = match (arguments.get("node"), arguments.get("nodes")) {
            (Some(_), Some(_)) => return Err("node and nodes cannot be given together".to_owned()),
            (Some(key), None) => vec![self.find_node(key)?],
            (None, Some(list)) => self.nodes_of_keys(list)?,
            (None, None) => self.shown_tree().ok_or_else(no_solution)?.selected_nodes(),
        };
        if nodes.is_empty() { Err(no_selection()) } else { Ok(nodes) }
    }

    /// Returns the selected nodes and what they have in common, or `None` unless there are several.
    pub(crate) fn several_nodes(&self, app: &App) -> Option<&SeveralNodes> {
        let tree = self.shown_tree().filter(|tree| tree.is_several_selected())?;
        let session = self.solution.read(app).session()?;
        Some(self.several_nodes.get_or_init(|| SeveralNodes::new(tree.solution_tree(), session, tree.selected_nodes())))
    }

    /// Returns the menu of the selected nodes when the node `node_id` is one of several (SECTX-028).
    pub(crate) fn menu_of_several_with(&self, node_id: NodeId, app: &App) -> Option<Vec<MenuItem>> {
        let several = self.several_nodes(app)?;
        self.shown_tree()?.is_selected(node_id).then(|| menu_of_several(several.common()))
    }

    /// Returns what saving the selected items saves, as far as its label names it (FILECMD-025).
    pub(crate) fn items_to_save(&self) -> SelectedItems {
        if self.shown_tree().is_some_and(ExplorerTree::is_several_selected) {
            return SelectedItems::Several;
        }
        self.selection_saving.as_ref().map_or(SelectedItems::Nothing, |selection| SelectedItems::One { name: selection.name().clone() })
    }

    /// Returns whether saving the selected items saves the file at `path` (FILECMD-022).
    pub(crate) fn saves_file(&self, path: &Path, app: &App) -> bool {
        let of_one = || self.selection_saving.as_ref().is_some_and(|selection| selection.saves_file(path));
        self.several_nodes(app).map_or_else(of_one, |several| several.saves_file(path))
    }

    /// Returns whether one of the selected items could ever be saved.
    pub(crate) fn has_savable_selected(&self, app: &App) -> bool {
        let of_one = || self.selection_saving.as_ref().is_some_and(SelectionSaving::is_savable);
        self.several_nodes(app).map_or_else(of_one, SeveralNodes::is_savable)
    }

    /// Returns what the menus take the selected items for (MENUBAR-052).
    pub(crate) fn kind_selected(&self, app: &App) -> SelectedKind {
        let of_one = || self.selection_saving.as_ref().map_or(SelectedKind::Other, SelectionSaving::selected_kind);
        self.several_nodes(app).map_or_else(of_one, SeveralNodes::selected_kind)
    }

    /// Does what `keystroke`, pressed with Shift or Ctrl, does with the selection, and returns whether it does anything (FILEOP-140): Shift grows or shrinks
    /// the range up to the row that the key goes to, Ctrl takes the place of the keys there, and Ctrl+Space adds the row at that place or takes it away.
    pub(crate) fn press_selecting_key(&self, keystroke: &Keystroke, context: &mut Context<'_, Self>) -> bool {
        let modifiers = keystroke.modifiers;
        let has_command_key = modifiers.secondary(context);
        if modifiers.alt || modifiers.function || (modifiers.shift && has_command_key) {
            return false;
        }
        let Some(tree) = self.shown_tree() else { return false };
        // Ctrl+Space is the same key on every system, since Cmd+Space belongs to macOS.
        let (node_id, step) = if keystroke.key == "space" && modifiers.control && !modifiers.shift {
            (tree.keyboard_node(), SelectionStep::Select(SelectionChange::Toggle))
        } else {
            let step = if modifiers.shift { SelectionStep::Select(SelectionChange::Range) } else { SelectionStep::Place };
            let Some(target) = (modifiers.shift || has_command_key).then(|| self.target_of_key(&keystroke.key, context)).flatten() else { return false };
            (Some(target), step)
        };
        if let Some(key) = node_id.and_then(|found| tree.node(found)).map(|node| node.key().clone()) {
            let arguments = CommandArguments::default().with("node", key.as_str()).with("selection", step.name());
            context.defer(move |app| {
                let outcome = CommandDispatcher::run(SELECT_NODE, &arguments, app);
                tracing::debug!(?outcome, "tree");
            });
        }
        true
    }

    /// Returns the node of the row that the key `key` goes to, if it is one that goes to another row (SETREE-033, SETREE-035).
    pub(crate) fn target_of_key(&self, key: &str, app: &App) -> Option<NodeId> {
        let tree = self.shown_tree()?;
        match key {
            "up" | "down" => tree.neighbor_of_selected(key == "down"),
            "home" => tree.node_at(0),
            "end" => tree.node_at(tree.rows().row_count().checked_sub(1)?),
            "pageup" | "pagedown" => {
                // One row less than fit, so that the row selected before stays in view (SETREE-035).
                let page = self.tree_view.read(app).rows_in_view(app).saturating_sub(1).max(1);
                tree.node_at_distance(page, key == "pagedown")
            }
            _ => None,
        }
    }

    /// Returns the files of `nodes`.
    ///
    /// # Errors
    ///
    /// Returns which one is no file.
    fn files_at(&self, nodes: &[NodeId]) -> Result<Vec<PathBuf>, String> {
        let tree = self.shown_tree().ok_or_else(no_solution)?;
        let file_of = |node_id: &NodeId| {
            let node = tree.node(*node_id).ok_or_else(no_selection)?;
            let path = node.path().filter(|_| matches!(node.kind(), NodeKind::File(_)));
            path.cloned().ok_or_else(|| format!("{} is not a file", node.text()))
        };
        nodes.iter().map(file_of).collect()
    }

    /// Copies the full paths of the nodes that `arguments` name, or of the selected ones, to the clipboard, each on a line of its own.
    pub(crate) fn copy_paths(&self, arguments: &CommandArguments, context: &mut Context<'_, Self>) -> Result<(), String> {
        let nodes = self.nodes_or_selected(arguments)?;
        let tree = Arc::clone(self.shown_tree().ok_or_else(no_solution)?.solution_tree());
        let is_one = nodes.len() == 1;
        let without_path = || if is_one { "The node has no path on disk.".to_owned() } else { "One of the nodes has no path on disk.".to_owned() };
        let paths = paths_of(&tree, &nodes).ok_or_else(without_path)?;
        let lines: Vec<String> = paths.iter().map(|path| path.display().to_string()).collect();
        let text = lines.join("\n");
        let message = if is_one { format!("Copied {text}") } else { format!("Copied {} paths", lines.len()) };
        copy_to_clipboard(ClipboardItem::new_string(text), context);
        StatusMessage::set(context, message);
        Ok(())
    }
}

/// Opens the files of the nodes that `arguments` name, or of the selected ones, in `explorer`, from the top down, so that the last one is active, and records
/// the jump from there (NAVHIST-024). One that cannot be opened does not keep the others from it.
///
/// # Errors
///
/// Returns that one of the nodes is no file or that there are too many, and nothing is opened then, or how many could not be opened and why the first could
/// not.
pub(crate) fn open_files(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let shown = explorer.read(app);
    let files = shown.files_at(&shown.nodes_or_selected(arguments)?)?;
    if files.len() > MOST_FILES_OPENED {
        return Err(format!("{} files are selected, and at most {MOST_FILES_OPENED} are opened at once", files.len()));
    }
    NavigationService::record_tool_window_activation(app, SOLUTION_EXPLORER_WINDOW);
    let mut failures = Vec::new();
    for file in &files {
        failures.extend(run_with_paths(OPEN_FILE, &[("path", file)], "no editor is installed to open files", app).err());
    }
    match (failures.first(), files.len()) {
        (None, _) => Ok(()),
        (Some(reason), 1) => Err(reason.clone()),
        (Some(reason), count) => Err(format!("{} of {count} files could not be opened: {reason}", failures.len())),
    }
}

/// Compares the two selected files of `explorer`, the upper one as the left one (SECTX-023).
///
/// # Errors
///
/// Returns that not two files are selected, or why they cannot be compared.
pub(crate) fn compare_selected(explorer: &Entity<SolutionExplorer>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let shown = explorer.read(app);
    let files = shown.files_at(&shown.nodes_or_selected(arguments)?)?;
    let [left, right] = files.as_slice() else { return Err("Two files have to be selected to compare them.".to_owned()) };
    run_with_paths(COMPARE_FILES, &[("leftPath", left), ("rightPath", right)], "nothing is installed that compares files", app)
}

/// Runs the command `id` of another feature with `paths` as its arguments. `missing` says that there is no such feature.
fn run_with_paths(id: CommandId, paths: &[(&str, &Path)], missing: &str, app: &mut App) -> Result<(), String> {
    let arguments = paths.iter().fold(CommandArguments::default(), |arguments, (name, path)| arguments.with(*name, path.to_string_lossy()));
    match CommandDispatcher::run(id, &arguments, app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
        CommandOutcome::Unknown => Err(missing.to_owned()),
    }
}
