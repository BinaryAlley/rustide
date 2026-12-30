//! Dragging files and folders over the tree (FILEOP-150 to FILEOP-154).
//!
//! The tree view follows the pointer. This says what a drop would do there, opens folders on which the pointer rests, and drops by command.

use std::{path::PathBuf, sync::Arc, time::Duration};

use gpui::{AppContext as _, Context, Modifiers, Task};
use rustide_commands::{CommandArguments, list_argument_item};
use rustide_user_interface::{CommandDispatcher, DropEffect, TreeDragEvent};
use rustide_workspace::NodeKey;
use serde_json::{Value, json};

use crate::{
    SolutionExplorer,
    dragged_items::{DraggedItems, DropKeys},
    explorer_commands::EXPAND_NODE,
    item_transferring::command_for,
};

/// How long the pointer rests on a collapsed node until it expands (FILEOP-151).
const EXPAND_AFTER: Duration = Duration::from_secs(1);

/// What a person drags over the tree.
#[derive(Debug, Default)]
pub(crate) struct ItemDragging {
    /// The key of the node on which the button was pressed last.
    pressed: Option<NodeKey>,
    /// The drag, while there is one.
    drag: Option<ItemDrag>,
}

/// Files and folders on their way.
#[derive(Debug)]
struct ItemDrag {
    /// What is dragged.
    source: DragSource,
    /// What is known about it. There is nothing while that is worked out, and afterwards when it cannot go anywhere.
    items: Option<DraggedItems>,
    /// Whether that was worked out.
    is_looked_at: bool,
    /// Works that out.
    _looking: Task<()>,
    /// The node under the pointer, with what expands it when the pointer rests there.
    over: Option<(NodeKey, Option<Task<()>>)>,
    /// The keys that are held.
    keys: DropKeys,
    /// The node of the target and what a drop does there, where one is possible.
    target: Option<(NodeKey, DropEffect)>,
    /// Whether it was dropped before anything was known about it, which can take a while on a slow disk. The drop follows then.
    is_dropped: bool,
}

/// Where dragged files and folders come from.
#[derive(Debug)]
enum DragSource {
    /// They are nodes of the tree, with these keys.
    Nodes(Vec<NodeKey>),
    /// Another program lets them be dragged, and they have these paths (FILEOP-153).
    Files(Vec<PathBuf>),
}

impl DragSource {
    /// Returns how many items there are.
    const fn count(&self) -> usize {
        match self {
            Self::Nodes(keys) => keys.len(),
            Self::Files(paths) => paths.len(),
        }
    }

    /// Returns `arguments` with the items, or `None` when one of them has a name that no list can hold.
    fn add_to(&self, arguments: CommandArguments) -> Option<CommandArguments> {
        match self {
            Self::Nodes(keys) => {
                let nodes: Option<Vec<String>> = keys.iter().map(|key| list_argument_item(key.as_str())).collect();
                Some(arguments.with("nodes", nodes?.join(";")))
            }
            Self::Files(paths) => {
                let files: Option<Vec<String>> = paths.iter().map(|path| list_argument_item(path.to_str()?)).collect();
                Some(arguments.with("paths", files?.join(";")))
            }
        }
    }
}

impl SolutionExplorer {
    /// Follows a drag over the tree.
    pub(crate) fn handle_tree_drag(&mut self, event: &TreeDragEvent, context: &mut Context<'_, Self>) {
        match event {
            TreeDragEvent::Pressed(index) => self.dragging.pressed = self.key_of_row(*index),
            TreeDragEvent::Began => self.begin_dragging_nodes(context),
            TreeDragEvent::FilesEntered(paths) => {
                let files = paths.clone();
                self.begin_drag(DragSource::Files(paths.clone()), move || DraggedItems::of_paths(&files), context);
            }
            TreeDragEvent::Moved { row, modifiers } => self.drag_over(*row, *modifiers, context),
            TreeDragEvent::Dropped => self.drop_items(context),
            TreeDragEvent::Cancelled => self.dragging.drag = None,
        }
    }

    /// Returns what is dragged over the tree, for its state (FILEOP-214).
    pub(crate) fn drag_state(&self) -> Value {
        self.dragging.drag.as_ref().map_or(Value::Null, |drag| {
            json!({
                "count": drag.source.count(),
                "target": drag.target.as_ref().map(|(target, _)| target.as_str()),
                "effect": drag.target.as_ref().map(|(_, effect)| effect.name()),
            })
        })
    }

    /// Returns the key of the node in the row at `index`.
    fn key_of_row(&self, index: usize) -> Option<NodeKey> {
        let tree = self.shown_tree()?;
        Some(tree.node(tree.node_at(index)?)?.key().clone())
    }

    /// Begins to drag the node on which the button was pressed, with everything that is selected if it is (FILEOP-150).
    fn begin_dragging_nodes(&mut self, context: &mut Context<'_, Self>) {
        self.dragging.drag = None;
        let Some(tree) = self.shown_tree() else { return };
        let Some(pressed) = self.dragging.pressed.as_ref().and_then(|key| tree.find(key)) else { return };
        let nodes = if tree.is_selected(pressed) { tree.selected_nodes() } else { vec![pressed] };
        let keys = nodes.iter().filter_map(|node_id| tree.node(*node_id)).map(|node| node.key().clone()).collect();
        let solution_tree = Arc::clone(tree.solution_tree());
        self.begin_drag(DragSource::Nodes(keys), move || DraggedItems::of_nodes(&solution_tree, &nodes), context);
    }

    /// Begins the drag of `source`, about which `look` finds out in the background.
    fn begin_drag(&mut self, source: DragSource, look: impl FnOnce() -> Option<DraggedItems> + Send + 'static, context: &mut Context<'_, Self>) {
        let looking = context.background_spawn(async move { look() });
        let looking = context.spawn(async move |explorer, app| {
            let items = looking.await;
            let known = explorer.update(app, |this, update_context| {
                if let Some(drag) = &mut this.dragging.drag {
                    drag.items = items;
                    drag.is_looked_at = true;
                }
                this.look_at_target(update_context);
                if this.dragging.drag.as_ref().is_some_and(|drag| drag.is_dropped) {
                    this.drop_items(update_context);
                }
            });
            if known.is_err() {
                tracing::debug!("the Solution Explorer was gone while files were dragged");
            }
        });
        self.dragging.drag =
            Some(ItemDrag { source, items: None, is_looked_at: false, _looking: looking, over: None, keys: DropKeys::None, target: None, is_dropped: false });
    }

    /// Notes that the pointer is over the row `row` now, with the keys `modifiers` held.
    fn drag_over(&mut self, row: Option<usize>, modifiers: Modifiers, context: &mut Context<'_, Self>) {
        let over = row.and_then(|index| self.key_of_row(index));
        let is_collapsed = over.as_ref().is_some_and(|key| self.is_collapsed(key));
        let Some(drag) = &mut self.dragging.drag else { return };
        drag.keys = DropKeys::of(modifiers, modifiers.secondary(context));
        if drag.over.as_ref().map(|(known, _)| known) != over.as_ref() {
            drag.over = over.map(|key| {
                let expanding = is_collapsed.then(|| Self::expand_later(key.clone(), context));
                (key, expanding)
            });
        }
        self.look_at_target(context);
    }

    /// Returns whether the node with the key `key` has something below it that is not shown.
    fn is_collapsed(&self, key: &NodeKey) -> bool {
        self.shown_tree().is_some_and(|tree| tree.find(key).is_some_and(|node_id| tree.has_children(node_id) && !tree.is_expanded(node_id)))
    }

    /// Expands the node with the key `key` by command, once the pointer has rested on it.
    fn expand_later(key: NodeKey, context: &Context<'_, Self>) -> Task<()> {
        context.spawn(async move |explorer, app| {
            app.background_executor().timer(EXPAND_AFTER).await;
            let is_still_collapsed = explorer.read_with(app, |this, _| this.is_collapsed(&key));
            if matches!(is_still_collapsed, Ok(true)) {
                let arguments = CommandArguments::default().with("node", key.as_str());
                let outcome = app.update(|run_app| CommandDispatcher::run(EXPAND_NODE, &arguments, run_app));
                tracing::debug!(?outcome, "tree");
            }
        })
    }

    /// Finds what a drop does where the pointer is, and has the tree show it.
    fn look_at_target(&mut self, context: &mut Context<'_, Self>) {
        let target = self.target_of_drag(context);
        let row = target.as_ref().and_then(|(key, _)| {
            let tree = self.shown_tree()?;
            tree.rows().row_of(tree.find(key)?)
        });
        let effect = target.as_ref().map(|(_, effect)| *effect);
        if let Some(drag) = &mut self.dragging.drag {
            drag.target = target;
        }
        self.tree_view.update(context, |tree_view, tree_context| tree_view.set_drop_look(row, effect, tree_context));
    }

    /// Returns the node of the project or folder under the pointer, or of the folder of the file there, with what a drop does (FILEOP-151, FILEOP-152). There
    /// is none while an operation on files runs.
    fn target_of_drag(&self, context: &Context<'_, Self>) -> Option<(NodeKey, DropEffect)> {
        let drag = self.dragging.drag.as_ref()?;
        let items = drag.items.as_ref()?;
        self.check_can_operate(context).ok()?;
        let (over, _) = drag.over.as_ref()?;
        let (_, place) = self.place_for_files(Some(over.as_str()), context).ok()?;
        Some((place.node().clone(), items.effect_at(&place, drag.keys)?))
    }

    /// Does what the last look at the target said, by command, and ends the drag (FILEOP-154).
    fn drop_items(&mut self, context: &mut Context<'_, Self>) {
        if let Some(drag) = self.dragging.drag.as_mut().filter(|drag| !drag.is_looked_at) {
            drag.is_dropped = true;
            return;
        }
        let Some(drag) = self.dragging.drag.take() else { return };
        let Some((target, effect)) = drag.target else { return };
        let Some(arguments) = drag.source.add_to(CommandArguments::default().with("target", target.as_str())) else {
            let reason = "Nothing was dropped, because one of the names has characters that Rustide cannot pass on.";
            context.defer(move |app| CommandDispatcher::tell_reason(app, reason.to_owned()));
            return;
        };
        let command = command_for(effect);
        context.defer(move |app| {
            let outcome = CommandDispatcher::run(command, &arguments, app);
            tracing::debug!(%command, ?outcome, "tree");
        });
    }
}
