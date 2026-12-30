//! The [`TreeReturning`] type, and bringing back what the tree showed when the solution was closed (SOLSTATE-040, SOLSTATE-041).

use std::sync::Arc;

use gpui::{App, Context};
use rustide_user_interface::SelectedProject;
use rustide_workspace::{NodeKey, SolutionNode};

use crate::{
    SolutionExplorer,
    explorer_tree::ExplorerTree,
    remembered_tree::{MOST_SELECTED, RememberedTree},
};

/// What the tree has yet to get back while the projects of the solution are loaded. What was expanded is not in it, because the tree knows that also of nodes
/// that it does not have yet.
#[derive(Debug)]
pub(crate) struct TreeReturning {
    /// The keys of the nodes to select, with the one selected last at the end. It is empty once they are, and when the user selected something.
    selected: Vec<NodeKey>,
    /// The key of the node that is to be the first in view, until the user does something here.
    top: Option<NodeKey>,
}

impl SolutionExplorer {
    /// Returns what the tree shows, together with what it has yet to get back.
    pub(crate) fn place(&self, app: &App) -> RememberedTree {
        let Some(full_tree) = &self.full_tree else { return self.awaited_place.clone().unwrap_or_default() };
        let awaited = self.returning.as_ref();
        let selected = awaited.map(|returning| &returning.selected).filter(|keys| !keys.is_empty()).cloned();
        let top = awaited.and_then(|returning| returning.top.clone());
        RememberedTree {
            expanded: full_tree.expansion().expanded_keys(),
            selected: selected.unwrap_or_else(|| full_tree.selected_keys(MOST_SELECTED)),
            top: top.or_else(|| self.first_in_view(app).filter(|(row, _)| *row > 0).map(|(_, key)| key)),
            tree: Some(Arc::clone(full_tree.solution_tree())),
        }
    }

    /// Begins to bring back `place`, beside what the user has expanded since the solution was opened. What the user has selected or scrolled to stays.
    pub(crate) fn put_back(&mut self, place: RememberedTree, context: &mut Context<'_, Self>) {
        let is_scrolled = self.first_in_view(context).is_some_and(|(row, _)| row > 0);
        let Some(full_tree) = &mut self.full_tree else {
            self.awaited_place = Some(place);
            return;
        };
        let RememberedTree { expanded, selected, top, .. } = place;
        let selected = if full_tree.last_selected().is_some() { Vec::new() } else { selected };
        self.returning = Some(TreeReturning { selected, top: top.filter(|_| !is_scrolled) });
        if expanded.is_empty() {
            self.go_on_returning(context);
        } else {
            full_tree.expand_further(expanded);
            self.follow_expansion(context);
        }
    }

    /// Selects and scrolls to what is to come back, as far as the tree has it now, and is done once it shows everything that was loaded.
    pub(crate) fn go_on_returning(&mut self, context: &mut Context<'_, Self>) {
        let Some(TreeReturning { selected, top }) = self.returning.take() else { return };
        let solution = self.solution.read(context);
        let latest = solution.tree();
        let shows_latest = self.full_tree.as_ref().zip(latest.as_ref()).is_some_and(|(shown, latest)| Arc::ptr_eq(shown.solution_tree(), latest));
        let is_complete = shows_latest && self.following.is_none() && !solution.is_loading();
        let selected = self.select_returned(selected, is_complete, context);
        if let Some(row) = top.as_ref().and_then(|key| self.row_in_full_tree(key)) {
            self.tree_view.read(context).show_row_at_top(row, context);
            context.notify();
        }
        if !is_complete {
            self.returning = Some(TreeReturning { selected, top });
        }
    }

    /// Selects the nodes whose keys are `keys` once the tree has all of them, or those that it has when it `is_complete`. Nothing is opened, expanded or
    /// scrolled for it. Returns the keys that are still to be selected.
    fn select_returned(&mut self, keys: Vec<NodeKey>, is_complete: bool, context: &mut Context<'_, Self>) -> Vec<NodeKey> {
        let Some(full_tree) = self.full_tree.as_mut().filter(|_| !keys.is_empty()) else { return keys };
        if full_tree.last_selected().is_some() {
            return Vec::new();
        }
        let found: Vec<_> = keys.iter().filter_map(|key| full_tree.find(key).map(|node_id| (key, node_id))).collect();
        if found.is_empty() || (found.len() < keys.len() && !is_complete) {
            return keys;
        }
        match found.as_slice() {
            [(key, _)] => full_tree.select_again((*key).clone()),
            several => {
                // Several nodes are selected by their rows, so one that has none is left out.
                let nodes: Vec<_> = several.iter().map(|(_, node_id)| *node_id).filter(|node_id| full_tree.rows().row_of(*node_id).is_some()).collect();
                full_tree.select_nodes(&nodes);
            }
        }
        SelectedProject::select(context, self.project_at(None).ok());
        self.follow_selection(context);
        self.refresh_rows(context);
        Vec::new()
    }

    /// Has the place of the tree stay where the user has it from now on, instead of going to the remembered one.
    pub(crate) fn leave_place_to_user(&mut self) {
        if let Some(returning) = &mut self.returning {
            returning.top = None;
        }
    }

    /// Has the selection stay as the user makes it from now on, and the place of the tree too.
    pub(crate) fn leave_selection_to_user(&mut self) {
        self.leave_place_to_user();
        if let Some(returning) = &mut self.returning {
            returning.selected.clear();
        }
    }

    /// Returns the first row in view with the key of its node, when it is to stay in its place although others come in above it.
    pub(crate) fn top_to_keep(&self, app: &App) -> Option<(usize, NodeKey)> {
        self.returning.as_ref().filter(|returning| returning.top.is_none())?;
        self.first_in_view(app)
    }

    /// Has the row of the node with the key in `top`, which was the row in `top` before, stay where it is in view.
    pub(crate) fn keep_top(&self, top: Option<(usize, NodeKey)>, app: &App) {
        if let Some((before, now)) = top.and_then(|(row, key)| Some((row, self.row_in_full_tree(&key)?))) {
            self.tree_view.read(app).keep_row_in_place((before, now), app);
        }
    }

    /// Returns the first row in view with the key of its node, while the whole tree is shown.
    fn first_in_view(&self, app: &App) -> Option<(usize, NodeKey)> {
        let tree = self.whole_tree_shown()?;
        let row = self.tree_view.read(app).first_row_in_view(app);
        let key = tree.node_at(row).and_then(|node_id| tree.node(node_id)).map(SolutionNode::key)?;
        Some((row, key.clone()))
    }

    /// Returns the row of the node whose key is `key`, while the whole tree is shown and the node has one.
    fn row_in_full_tree(&self, key: &NodeKey) -> Option<usize> {
        let tree = self.whole_tree_shown()?;
        tree.find(key).and_then(|node_id| tree.rows().row_of(node_id))
    }

    /// Returns the full tree, unless the results of a search or the pending changes are shown in its place.
    fn whole_tree_shown(&self) -> Option<&ExplorerTree> {
        self.full_tree.as_ref().filter(|_| self.search.results().is_none() && !self.is_pending_changes_filter_on)
    }
}
