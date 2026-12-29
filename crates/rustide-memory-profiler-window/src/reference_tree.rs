//! The [`ReferenceTree`], [`ReferenceNode`], [`NodeKind`] and [`TreeSource`] types.

use std::sync::Arc;

use rustide_heap_snapshot::{AnalysisProgress, HeapRoot, HeapSnapshotError, ObjectNumber, RootPaths};
use rustide_user_interface::RowExpansion;
use rustide_workspace::{KeptHeap, MemoryQueryError};

use crate::numbers::{to_number, to_place};

/// How many references of an object are listed without groups, and how many each group has (MEMPROF-081).
const GROUP_SIZE: usize = 1_000;

/// How many objects are listed at most that refer to one (MEMPROF-082).
pub(crate) const MOST_HOLDERS: usize = 10_000;

/// What the rows of a tree of objects are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TreeSource {
    /// What each object refers to (MEMPROF-081).
    RefersTo,
    /// What refers to each (MEMPROF-082).
    ReferredToBy,
    /// The paths to the roots, merged (MEMPROF-083).
    MergedPaths,
}

/// A tree of objects around one. Its rows are found when the one above them is opened. A clone costs nothing until one of both changes.
#[derive(Debug, Clone)]
pub(crate) struct ReferenceTree {
    /// The heap.
    heap: KeptHeap,
    /// What the rows are.
    source: TreeSource,
    /// The object.
    object: ObjectNumber,
    /// The paths to its roots, which only the merged ones need, once they are found.
    paths: Option<Arc<RootPaths>>,
    /// The rows that were found.
    #[expect(clippy::rc_buffer, reason = "it grows with every row that is opened, and is copied only when somebody else still has the tree")]
    nodes: Arc<Vec<ReferenceNode>>,
    /// The first rows, once they were looked up.
    top: Option<Arc<[u32]>>,
}

/// A row of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReferenceNode {
    /// What it is.
    pub(crate) kind: NodeKind,
    /// The row above it.
    parent: Option<u32>,
    /// How many references it stands for.
    pub(crate) reference_count: usize,
    /// The rows below it, once it was opened.
    children: Option<Vec<u32>>,
    /// Whether those are shown.
    is_open: bool,
}

/// What a row of the tree is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeKind {
    /// An object.
    Object(ObjectNumber),
    /// The references of the row above from this place on up to the other.
    Group(usize, usize),
    /// A root that holds the object of the row above.
    Root(HeapRoot),
    /// So many objects refer to the one above, too many to list all.
    Cut(usize),
}

impl ReferenceTree {
    /// Creates the tree of `source` around `object` in `heap`, without a row.
    pub(crate) fn new(heap: KeptHeap, source: TreeSource, object: ObjectNumber) -> Self {
        Self { heap, source, object, paths: None, nodes: Arc::default(), top: None }
    }

    /// Returns the heap.
    pub(crate) const fn heap(&self) -> &KeptHeap {
        &self.heap
    }

    /// Returns what the rows are.
    pub(crate) const fn source(&self) -> TreeSource {
        self.source
    }

    /// Returns the tree with the heap as it is now, `heap`.
    pub(crate) fn with_heap(&self, heap: KeptHeap) -> Self {
        Self { heap, ..self.clone() }
    }

    /// Returns the row `number`.
    pub(crate) fn node(&self, number: u32) -> Option<&ReferenceNode> {
        self.nodes.get(to_place(number))
    }

    /// Returns the first rows.
    pub(crate) fn top(&self) -> &[u32] {
        self.top.as_deref().unwrap_or_default()
    }

    /// Returns the rows below the row `number`.
    pub(crate) fn children(&self, number: u32) -> &[u32] {
        self.node(number).and_then(|node| node.children.as_deref()).unwrap_or_default()
    }

    /// Returns how the row `number` is folded.
    pub(crate) fn expansion(&self, number: u32) -> RowExpansion {
        let Some(node) = self.node(number) else { return RowExpansion::None };
        let has_rows = match node.kind {
            NodeKind::Group(..) => true,
            NodeKind::Root(_) | NodeKind::Cut(_) => false,
            NodeKind::Object(object) => match self.source {
                TreeSource::RefersTo => self.heap.references_of(object).is_some_and(|targets| !targets.is_empty()),
                TreeSource::ReferredToBy => self.heap.holders_of(object).is_some_and(|holders| !holders.is_empty()),
                TreeSource::MergedPaths => self.paths.as_ref().is_some_and(|paths| paths.root_count(object) > 0),
            },
        };
        match (has_rows, node.is_open) {
            (false, _) => RowExpansion::None,
            (true, false) => RowExpansion::Collapsed,
            (true, true) => RowExpansion::Expanded,
        }
    }

    /// Returns how many roots are reached through `object`, once the paths are found.
    pub(crate) fn root_count(&self, object: ObjectNumber) -> Option<u64> {
        self.paths.as_ref().map(|paths| u64::from(paths.root_count(object)))
    }

    /// Returns the text of the row `number` when it is no object and no root.
    pub(crate) fn note(&self, number: u32) -> Option<String> {
        let count = |value: usize| rustide_user_interface::group_digits(&value.to_string());
        match self.node(number)?.kind {
            NodeKind::Group(start, end) => Some(format!("References {} to {}", count(start.saturating_add(1)), count(end))),
            NodeKind::Cut(objects) => Some(format!("{} objects refer to it. Only the first {} are listed.", count(objects), count(MOST_HOLDERS))),
            NodeKind::Object(_) | NodeKind::Root(_) => None,
        }
    }

    /// Finds the first rows if they are not there yet, and opens or closes each of the rows `toggled`. This can take long.
    ///
    /// # Errors
    ///
    /// Returns a [`MemoryQueryError`] when the references are not known yet, or `progress` was canceled.
    pub(crate) fn work_out(&mut self, toggled: &[u32], progress: &AnalysisProgress) -> Result<(), MemoryQueryError> {
        if !self.heap.has_links() {
            return Err(MemoryQueryError::NotReady);
        }
        if self.source == TreeSource::MergedPaths && self.paths.is_none() {
            self.paths = Some(Arc::new(self.heap.paths_to_roots(self.object, progress)?));
        }
        if self.top.is_none() {
            let rows = if self.source == TreeSource::MergedPaths {
                let first = self.add(None, vec![(NodeKind::Object(self.object), 0)]);
                for number in &first {
                    self.toggle(*number);
                }
                first
            } else {
                let found = self.below(self.object);
                self.add(None, found)
            };
            self.top = Some(Arc::from(rows));
        }
        for number in toggled {
            if progress.is_canceled() {
                return Err(HeapSnapshotError::Canceled.into());
            }
            self.toggle(*number);
        }
        Ok(())
    }

    /// Adds rows below the row `parent` and returns their numbers.
    fn add(&mut self, parent: Option<u32>, rows: Vec<(NodeKind, usize)>) -> Vec<u32> {
        let nodes = Arc::make_mut(&mut self.nodes);
        let first = to_number(nodes.len());
        nodes.extend(rows.into_iter().map(|(kind, reference_count)| ReferenceNode { kind, parent, reference_count, children: None, is_open: false }));
        (first..to_number(nodes.len())).collect()
    }

    /// Opens the row `number`, or closes it when it is open.
    fn toggle(&mut self, number: u32) {
        let Some(node) = self.node(number).cloned() else { return };
        let children = match (&node.children, node.kind) {
            (Some(known), _) => known.clone(),
            (None, NodeKind::Object(object)) => {
                let found = self.below(object);
                self.add(Some(number), found)
            }
            (None, NodeKind::Group(start, end)) => {
                let around = node
                    .parent
                    .and_then(|parent| self.node(parent))
                    .and_then(|parent| if let NodeKind::Object(object) = parent.kind { Some(object) } else { None });
                let targets = self.heap.references_of(around.unwrap_or(self.object)).and_then(|all| all.get(start..end)).unwrap_or_default();
                let found = counted(targets);
                self.add(Some(number), found)
            }
            (None, NodeKind::Root(_) | NodeKind::Cut(_)) => return,
        };
        if let Some(opened) = Arc::make_mut(&mut self.nodes).get_mut(to_place(number)) {
            opened.children = Some(children);
            opened.is_open = !opened.is_open;
        }
    }

    /// Returns the rows below `object`.
    fn below(&self, object: ObjectNumber) -> Vec<(NodeKind, usize)> {
        match self.source {
            TreeSource::RefersTo => {
                let targets = self.heap.references_of(object).unwrap_or_default();
                if targets.len() <= GROUP_SIZE {
                    return counted(targets);
                }
                let starts = (0..targets.len()).step_by(GROUP_SIZE);
                let group = |start: usize| (start, start.saturating_add(GROUP_SIZE).min(targets.len()));
                starts.map(group).map(|(start, end)| (NodeKind::Group(start, end), end.saturating_sub(start))).collect()
            }
            TreeSource::ReferredToBy => cut(counted(self.heap.holders_of(object).unwrap_or_default())),
            TreeSource::MergedPaths => {
                let Some(paths) = &self.paths else { return Vec::new() };
                let mut roots: Vec<_> = self.heap.roots_of(object).unwrap_or_default().iter().map(|root| (NodeKind::Root(*root), 0)).collect();
                roots.dedup();
                let branches = self.heap.branches_of(object, paths);
                let mut seen: Vec<_> = branches.into_iter().map(|holder| (NodeKind::Object(holder), 0)).collect();
                seen.dedup();
                roots.into_iter().chain(cut(seen)).collect()
            }
        }
    }
}

/// Returns the different ones among `objects` in order, each with how often it is there.
fn counted(objects: &[u32]) -> Vec<(NodeKind, usize)> {
    let mut sorted = objects.to_vec();
    sorted.sort_unstable();
    sorted.chunk_by(|left, right| left == right).filter_map(|same| Some((NodeKind::Object(ObjectNumber::new(*same.first()?)), same.len()))).collect()
}

/// Returns the first of `rows`, and one more that says how many there are when some are left out.
fn cut(mut rows: Vec<(NodeKind, usize)>) -> Vec<(NodeKind, usize)> {
    let count = rows.len();
    if count > MOST_HOLDERS {
        rows.truncate(MOST_HOLDERS);
        rows.push((NodeKind::Cut(count), 0));
    }
    rows
}

#[cfg(test)]
#[path = "../tests/unit/reference_tree.rs"]
mod tests;
