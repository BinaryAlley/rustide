//! The [`TreeFollowing`] type, and showing the later snapshots of the solution's tree as it changes (SETREE-044).

use std::sync::Arc;

use gpui::{Context, Task};
use rustide_user_interface::{BackgroundDrop, drop_in_background};
use rustide_workspace::SolutionTree;

use crate::{SolutionExplorer, explorer_tree::ExplorerTree, shown_tree::ShownTree, visible_rows::VisibleRows};

/// How many nodes may be expanded for the rows of a later snapshot to be built at once. That takes well below a millisecond then, and the tree is never behind
/// the solution. With more it takes tens of milliseconds, so that the background does it.
const MOST_EXPANDED_AT_ONCE: usize = 500;

/// The rows of a later snapshot of the solution, while they are built in the background, and the snapshot that comes after it. Dropping it gives up both.
///
/// The rows are shown even when the solution has changed again by the time they are complete. Otherwise a solution that changes faster than rows are built, as
/// while it loads, would show nothing until it stops.
#[derive(Debug)]
pub(crate) struct TreeFollowing {
    /// The snapshot that the rows are built for.
    tree: Arc<SolutionTree>,
    /// The latest of the snapshots that came since, if any. It is followed next, and those between the two never.
    next: Option<Arc<SolutionTree>>,
    /// Builds the rows and shows them.
    _task: Task<()>,
}

impl SolutionExplorer {
    /// Shows `tree`, a later snapshot of the solution shown, in place of the one before: at once, or when many nodes are expanded as soon as its rows are built
    /// (SETREE-044). When the rows of a snapshot before it are still being built, that comes first.
    pub(crate) fn follow_tree(&mut self, tree: Arc<SolutionTree>, context: &mut Context<'_, Self>) {
        let Some(full_tree) = &self.full_tree else { return };
        let latest = self.following.as_ref().map_or_else(|| full_tree.solution_tree(), |following| following.next.as_ref().unwrap_or(&following.tree));
        if Arc::ptr_eq(&tree, latest) {
            return;
        }
        if full_tree.expansion().listed_count() <= MOST_EXPANDED_AT_ONCE {
            self.following = None;
            self.show_followed(tree, ExplorerTree::follow, context);
            return;
        }
        match &mut self.following {
            Some(following) => {
                if let Some(left_out) = following.next.replace(tree) {
                    drop_in_background(left_out, context);
                }
            }
            None => self.start_following(tree, context),
        }
    }

    /// Shows the rows anew after nodes were expanded with [`ExplorerTree::expand_further`]: at once, or when many are as soon as the rows are built. Rows that
    /// are being built already are built again when they are complete, because what was expanded is not listed.
    pub(crate) fn follow_expansion(&mut self, context: &mut Context<'_, Self>) {
        let Some(full_tree) = self.full_tree.as_ref().filter(|_| self.following.is_none()) else { return };
        let tree = Arc::clone(full_tree.solution_tree());
        if full_tree.expansion().listed_count() <= MOST_EXPANDED_AT_ONCE {
            self.show_followed(tree, ExplorerTree::follow, context);
        } else {
            self.start_following(tree, context);
        }
    }

    /// Builds the rows of `tree` in the background.
    fn start_following(&mut self, tree: Arc<SolutionTree>, context: &mut Context<'_, Self>) {
        let Some(full_tree) = &mut self.full_tree else { return };
        let expansion = full_tree.begin_following();
        let executor = context.background_executor().clone();
        let drop_executor = executor.clone();
        let shown = ShownTree::Full(Arc::clone(&tree));
        let building = executor.spawn(async move { BackgroundDrop::new(VisibleRows::new(shown, &expansion), drop_executor) });
        let task = context.spawn(async move |explorer, task_context| {
            let Some(rows) = building.await.take() else { return };
            if explorer.update(task_context, |this, update_context| this.finish_following(rows, update_context)).is_err() {
                tracing::debug!("the Solution Explorer was gone before its tree followed the solution");
            }
        });
        self.following = Some(TreeFollowing { tree, next: None, _task: task });
        context.notify();
    }

    /// Shows `rows`, which were built in the background, and follows the latest snapshot that came meanwhile. When so much was expanded or collapsed meanwhile
    /// that it is not listed, the rows are of no use, and the latest snapshot is followed in their place.
    fn finish_following(&mut self, rows: VisibleRows, context: &mut Context<'_, Self>) {
        let Some(TreeFollowing { tree, next, .. }) = self.following.take() else {
            drop_in_background(rows, context);
            return;
        };
        let latest = if self.full_tree.as_ref().is_some_and(ExplorerTree::lists_changes) {
            self.show_followed(tree, |full_tree, _| full_tree.finish_following(rows), context);
            next
        } else {
            drop_in_background(rows, context);
            Some(next.unwrap_or(tree))
        };
        if let Some(latest) = latest {
            self.follow_tree(latest, context);
        }
    }

    /// Has the full tree show `tree` with `show`, which returns the rows it replaces, and everything else that shows nodes of the solution follow it.
    fn show_followed(
        &mut self,
        tree: Arc<SolutionTree>,
        show: impl FnOnce(&mut ExplorerTree, Arc<SolutionTree>) -> Arc<VisibleRows>,
        context: &mut Context<'_, Self>,
    ) {
        let has_selected_row = self.shown_tree().and_then(ExplorerTree::selected_row).is_some();
        let top = self.top_to_keep(context);
        let Some(full_tree) = &mut self.full_tree else { return };
        if tree.file_nesting() != full_tree.solution_tree().file_nesting() {
            self.is_selection_to_be_shown = has_selected_row || self.is_selection_to_be_shown;
        }
        let replaced = show(full_tree, tree);
        if self.search.results().is_none() {
            self.follow_selection(context);
            self.refresh_rows(context);
        }
        self.keep_top(top, context);
        self.go_on_returning(context);
        drop_in_background(replaced, context);
        // The pending changes filter shows what it showed until its rows of the new tree are worked out, and so do the results of a search in it.
        if !self.is_pending_changes_filter_on {
            self.update_results(context);
            self.select_new_item(context);
        }
        self.refresh_sources(context);
    }
}

#[cfg(test)]
#[path = "../tests/unit/tree_following.rs"]
mod tests;
