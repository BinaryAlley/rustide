//! The [`DescendantExpansion`] type, and expanding a node with everything below it in the background (SETREE-036).

use std::sync::Arc;

use gpui::Context;
use rustide_user_interface::{BackgroundDrop, drop_in_background};
use rustide_workspace::{NodeId, NodeKey, SolutionNode};

use crate::{
    SolutionExplorer,
    expansion::Expansion,
    explorer_tree::ExplorerTree,
    shown_tree::ShownTree,
    solution_explorer::{no_selection, no_solution},
    visible_rows::VisibleRows,
};

/// A tree with a node and everything below it expanded, beside what else was expanded. Working it out takes as long as there are nodes below that one, so it
/// belongs on a background thread.
#[derive(Debug)]
pub(crate) struct DescendantExpansion {
    /// What was expanded before.
    pub(crate) earlier: Expansion,
    /// What is expanded then.
    pub(crate) expansion: Expansion,
    /// The rows then, of the tree that this was worked out for.
    pub(crate) rows: Arc<VisibleRows>,
}

impl DescendantExpansion {
    /// Works out `tree`, in which the nodes of `earlier` are expanded, with `node_id` and everything below it expanded too.
    pub(crate) fn new(tree: ShownTree, earlier: Expansion, node_id: NodeId) -> Self {
        let mut expansion = earlier.clone();
        let mut pending = vec![node_id];
        while let Some(parent) = pending.pop() {
            let children = tree.children(parent);
            // The solution is always expanded and not among the expanded nodes (SETREE-011).
            if !children.is_empty()
                && tree.root() != Some(parent)
                && let Some(key) = tree.solution_tree().node(parent).map(SolutionNode::key)
            {
                expansion.set_expanded(key, true);
            }
            pending.extend(children);
        }
        let rows = Arc::new(VisibleRows::new(tree, &expansion));
        Self { earlier, expansion, rows }
    }
}

impl SolutionExplorer {
    /// Begins to expand the node whose key is `key`, or the selected one, with everything below it. The tree shows it when it is worked out (SETREE-036).
    ///
    /// # Errors
    ///
    /// Returns why nothing is expanded: there is no such node, or nothing is below it.
    pub(crate) fn expand_descendants(&mut self, key: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let node_id = match key {
            Some(key) => self.find_node(key)?,
            None => self.shown_tree().ok_or_else(no_solution)?.only_selected()?,
        };
        let tree = self.shown_tree().ok_or_else(no_solution)?;
        let node = tree.node(node_id).ok_or_else(no_selection)?;
        if !tree.has_children(node_id) {
            return Err(format!("{} has nothing below it", node.text()));
        }
        let node_key = node.key().clone();
        self.start_expanding(node_key, context);
        Ok(())
    }

    /// Works out the tree shown with the node whose key is `key` and everything below it expanded, in place of what was being worked out. Nothing happens when
    /// the tree has no such node.
    fn start_expanding(&mut self, key: NodeKey, context: &mut Context<'_, Self>) {
        let Ok(tree) = self.shown_tree_mut() else { return };
        let Some(node_id) = tree.find(&key) else { return };
        let (shown, expansion) = (tree.rows().tree().clone(), tree.begin_expanding());
        let executor = context.background_executor().clone();
        let drop_executor = executor.clone();
        let working = executor.spawn(async move { BackgroundDrop::new(DescendantExpansion::new(shown, expansion, node_id), drop_executor) });
        self.expanding = Some(context.spawn(async move |explorer, task_context| {
            let Some(worked_out) = working.await.take() else { return };
            if explorer.update(task_context, |this, update_context| this.finish_expanding(key, worked_out, update_context)).is_err() {
                tracing::debug!("the Solution Explorer was gone before the nodes were expanded");
            }
        }));
        context.notify();
    }

    /// Shows `worked_out`, unless the tree is another one by now. When that is a later one of the same solution, the node whose key is `key` is expanded in it.
    fn finish_expanding(&mut self, key: NodeKey, worked_out: DescendantExpansion, context: &mut Context<'_, Self>) {
        self.expanding = None;
        context.notify();
        let shown = self.shown_tree().map(|tree| tree.rows().tree());
        if shown.is_some_and(|tree| tree.is_same(worked_out.rows.tree())) {
            if let Ok(tree) = self.shown_tree_mut() {
                let replaced = tree.finish_expanding(worked_out);
                drop_in_background(replaced, context);
            }
            self.refresh_rows(context);
            return;
        }
        let is_later = shown.is_some_and(|tree| tree.is_same_view(worked_out.rows.tree()));
        drop_in_background(worked_out, context);
        if is_later {
            self.start_expanding(key, context);
        }
    }
}

impl ExplorerTree {
    /// Takes over `worked_out`, which was worked out for this tree while the user may have gone on expanding nodes. Those are listed since
    /// [`Self::begin_expanding`]; only without that list all expanded nodes are compared. Returns what it replaces, for the caller to drop.
    pub(crate) fn finish_expanding(&mut self, worked_out: DescendantExpansion) -> DescendantExpansion {
        let DescendantExpansion { earlier, expansion, rows } = worked_out;
        let listed = self.take_changed_while_expanding();
        let changed = listed.or_else(|| self.expansion().changes_since(&earlier)).unwrap_or_default();
        let (replaced_expansion, replaced_rows) = self.replace(expansion, rows);
        for key in changed {
            if let Some(node_id) = self.find(&key) {
                self.set_expanded(node_id, replaced_expansion.is_expanded(&key));
            }
        }
        DescendantExpansion { earlier, expansion: replaced_expansion, rows: replaced_rows }
    }
}

#[cfg(test)]
#[path = "../tests/unit/descendant_expansion.rs"]
mod tests;
