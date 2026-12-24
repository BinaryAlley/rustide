//! The [`SearchedTree`] type.

use std::{
    collections::{HashMap, HashSet},
    ops::Range,
    sync::Arc,
};

use rustide_text::ByteOffset;

use crate::{NodeId, NodeKind, SearchQuery, SolutionNode, SolutionTree};

/// What a search shows of a [`SolutionTree`]: the nodes whose text matches a [`SearchQuery`] and, above each, its parents up to the solution
/// (SESEARCH-040 to SESEARCH-042).
///
/// The search goes on in steps, each as long as its caller asks for, from the top of the tree to its bottom. Between two steps it can be shown, cloned to go on
/// elsewhere, or dropped, which stops it. What one step found stays as it is in the next; new matches are added below it or at the ends of its nodes.
#[derive(Debug, Clone)]
pub struct SearchedTree {
    /// The tree that is searched.
    tree: Arc<SolutionTree>,
    /// What is searched for.
    query: SearchQuery,
    /// The nodes to examine next, the last one first. A node's children follow once it was examined.
    pending: Vec<NodeId>,
    /// The children shown of each node that shows any, in the tree's order.
    children: HashMap<NodeId, Vec<NodeId>>,
    /// The matches, each with its part of `highlights`.
    matches: HashMap<NodeId, Range<usize>>,
    /// The highlighted parts of every match, one match after the other.
    highlights: Vec<Range<ByteOffset>>,
    /// The topmost match.
    first_match: Option<NodeId>,
    /// The nodes that may be examined, when the search is limited to them, such as the nodes the pending changes filter shows (GITLINK-024). A node that
    /// is not among them is skipped with everything below it.
    included: Option<Arc<HashSet<NodeId>>>,
}

impl SearchedTree {
    /// Creates a search for `query` in `tree` that has not examined anything yet.
    pub fn new(tree: Arc<SolutionTree>, query: SearchQuery) -> Self {
        Self::with_included(tree, query, None)
    }

    /// Creates a search for `query` among the nodes of `tree` that are in `included`, and nothing else. A node that is not included is skipped with
    /// everything below it.
    pub fn within(tree: Arc<SolutionTree>, query: SearchQuery, included: Arc<HashSet<NodeId>>) -> Self {
        Self::with_included(tree, query, Some(included))
    }

    /// Creates a search for `query` in `tree`, limited to `included` when it is there.
    fn with_included(tree: Arc<SolutionTree>, query: SearchQuery, included: Option<Arc<HashSet<NodeId>>>) -> Self {
        let pending = vec![tree.root()];
        Self { tree, query, pending, children: HashMap::new(), matches: HashMap::new(), highlights: Vec::new(), first_match: None, included }
    }

    /// Goes on with the search for `node_count` nodes, or until every node was examined.
    pub fn advance(&mut self, node_count: usize) {
        let tree = Arc::clone(&self.tree);
        for _ in 0..node_count {
            let Some(node_id) = self.pending.pop() else { break };
            if self.included.as_ref().is_some_and(|included| !included.contains(&node_id)) {
                continue;
            }
            let Some(node) = tree.node(node_id) else { continue };
            // The row below a project that is not loaded says the same as the project, which is found already (SETREE-042).
            if node.kind() != NodeKind::UnloadedProjectText
                && let Some(found) = self.query.find_in(node.text())
            {
                self.add_match(node_id, found);
            }
            if let Some(included) = &self.included {
                self.pending.extend(node.children().iter().rev().filter(|child| included.contains(child)));
            } else {
                self.pending.extend(node.children().iter().rev());
            }
        }
    }

    /// Returns whether every node was examined.
    pub const fn is_finished(&self) -> bool {
        self.pending.is_empty()
    }

    /// Returns how many matches were found so far.
    pub fn match_count(&self) -> usize {
        self.matches.len()
    }

    /// Returns the tree that is searched.
    pub const fn tree(&self) -> &Arc<SolutionTree> {
        &self.tree
    }

    /// Returns what is searched for.
    pub const fn query(&self) -> &SearchQuery {
        &self.query
    }

    /// Returns the topmost match found so far, which later steps do not change.
    pub const fn first_match(&self) -> Option<NodeId> {
        self.first_match
    }

    /// Returns whether the node `node_id` is shown: it matches, or a node below it does.
    pub fn contains(&self, node_id: NodeId) -> bool {
        self.matches.contains_key(&node_id) || self.children.contains_key(&node_id)
    }

    /// Returns the children of the node `node_id` that are shown, in the tree's order.
    pub fn children(&self, node_id: NodeId) -> &[NodeId] {
        self.children.get(&node_id).map_or(&[], Vec::as_slice)
    }

    /// Returns the highlighted parts of the text of the node `node_id`, which can be none, or `None` when it does not match.
    pub fn highlights(&self, node_id: NodeId) -> Option<&[Range<ByteOffset>]> {
        self.matches.get(&node_id).map(|range| self.highlights.get(range.clone()).unwrap_or_default())
    }

    /// Adds the match `node_id` with its highlighted parts, and those of its parents that are not shown yet.
    fn add_match(&mut self, node_id: NodeId, highlights: Vec<Range<ByteOffset>>) {
        let start = self.highlights.len();
        self.highlights.extend(highlights);
        // A node is examined before everything below it, so a match is not shown yet when it is found, and belongs after every child its parent shows.
        let mut child = node_id;
        while let Some(parent) = self.tree.node(child).and_then(SolutionNode::parent) {
            let is_parent_shown = self.contains(parent);
            self.children.entry(parent).or_default().push(child);
            if is_parent_shown {
                break;
            }
            child = parent;
        }
        self.matches.insert(node_id, start..self.highlights.len());
        self.first_match = self.first_match.or(Some(node_id));
    }
}

#[cfg(test)]
#[path = "../tests/unit/searched_tree.rs"]
mod tests;
