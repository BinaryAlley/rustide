//! The [`RememberedTree`] type.

use std::{collections::HashSet, path::Path, sync::Arc};

use rustide_user_interface::RememberedPlace;
use rustide_workspace::{NodeId, NodeKey, NodeKind, SolutionNode, SolutionTree};
use serde_json::{Map, Value};

/// How many expanded nodes are remembered at most (SOLSTATE-046).
const MOST_EXPANDED: usize = 50_000;

/// How many bytes the names of the expanded nodes have together at most (SOLSTATE-046).
const EXPANDED_LENGTH_LIMIT: usize = 8 * 1_048_576;

/// How many selected nodes are remembered at most (SOLSTATE-046).
pub(crate) const MOST_SELECTED: usize = 1_000;

/// What the key of a project begins with, in front of the path of its file.
const PROJECT_PREFIX: &str = "project|";

/// What the tree of the Solution Explorer showed: what was expanded and selected in it, and how far it was scrolled (SOLSTATE-040).
#[derive(Debug, Clone, Default)]
pub(crate) struct RememberedTree {
    /// The keys of the expanded nodes, which the tree shares.
    pub(crate) expanded: Arc<HashSet<NodeKey>>,
    /// The keys of the selected nodes. The one selected last is at the end.
    pub(crate) selected: Vec<NodeKey>,
    /// The key of the first node in view, or `None` when the tree was at its top.
    pub(crate) top: Option<NodeKey>,
    /// The solution whose nodes these are, to leave out those that are gone, or `None` when it is not known what is there.
    pub(crate) tree: Option<Arc<SolutionTree>>,
}

/// How keys are written: those that begin with a path in the solution's folder begin with a letter for it, so that they fit after the folder was moved.
struct KeyForm {
    /// The path of the solution file, with which the keys of the solution and its solution folders begin.
    solution: String,
    /// What the keys of the projects in the solution's folder begin with.
    projects: String,
}

impl RememberedPlace for RememberedTree {
    fn to_value(&self, solution_path: &Path) -> Option<Value> {
        let form = KeyForm::new(solution_path);
        let unread: HashSet<NodeId> = self.tree.iter().flat_map(|tree| tree.unread_nodes()).copied().collect();
        let is_left = |key: &&NodeKey| self.tree.as_ref().is_none_or(|tree| has_or_awaits(tree, &unread, key));
        let mut expanded: Vec<&NodeKey> = self.expanded.iter().filter(is_left).collect();
        // Those nearest to the root have the shortest keys, and in this order the same nodes are always written in the same way.
        expanded.sort_unstable_by_key(|key| (key.as_str().len(), key.as_str()));
        let mut length = 0_usize;
        let fits = |written: &String| {
            length = length.saturating_add(written.len());
            length <= EXPANDED_LENGTH_LIMIT
        };
        let expanded: Vec<Value> = expanded.into_iter().map(|key| form.write(key)).take_while(fits).take(MOST_EXPANDED).map(Value::String).collect();
        let selected = self.selected.iter().filter(is_left).take(MOST_SELECTED).map(|key| Value::String(form.write(key))).collect::<Vec<_>>();
        let top = self.top.as_ref().filter(is_left).map(|key| Value::String(form.write(key)));
        let lists = [("expanded", expanded), ("selected", selected)].into_iter().filter(|(_, keys)| !keys.is_empty());
        let fields = lists.map(|(name, keys)| (name.to_owned(), Value::Array(keys))).chain(top.map(|key| ("top".to_owned(), key)));
        let place: Map<String, Value> = fields.collect();
        (!place.is_empty()).then_some(Value::Object(place))
    }

    fn from_value(value: &Value, solution_path: &Path) -> Self {
        let form = KeyForm::new(solution_path);
        let read = |written: &Value| written.as_str().and_then(|text| form.read(text));
        let listed = |name: &str| value.get(name).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        Self {
            expanded: Arc::new(listed("expanded").iter().take(MOST_EXPANDED).filter_map(read).collect()),
            selected: listed("selected").iter().take(MOST_SELECTED).filter_map(read).collect(),
            top: value.get("top").and_then(read),
            tree: None,
        }
    }
}

impl KeyForm {
    /// Returns how the keys of the solution at `solution_path` are written.
    fn new(solution_path: &Path) -> Self {
        let folder = solution_path.parent().unwrap_or(solution_path);
        Self { solution: solution_path.to_string_lossy().into_owned(), projects: format!("{PROJECT_PREFIX}{}", folder.to_string_lossy()) }
    }

    /// Returns what is written for `key`.
    fn write(&self, key: &NodeKey) -> String {
        let text = key.as_str();
        // Another path can begin with the same letters, so the next part has to begin there.
        let after = |start: &str| text.strip_prefix(start).filter(|rest| rest.is_empty() || rest.starts_with(['/', '\\']));
        if let Some(rest) = after(&self.solution) {
            return format!("s{rest}");
        }
        after(&self.projects).map_or_else(|| format!("k{text}"), |rest| format!("p{rest}"))
    }

    /// Returns the key that is written as `text`, or `None` when none is.
    fn read(&self, text: &str) -> Option<NodeKey> {
        let key = match text.split_at_checked(1)? {
            ("s", rest) => format!("{}{rest}", self.solution),
            ("p", rest) => format!("{}{rest}", self.projects),
            ("k", rest) if !rest.is_empty() => rest.to_owned(),
            _ => return None,
        };
        Some(NodeKey::from(key.as_str()))
    }
}

/// Returns whether `tree` has the node whose key is `key`, or can still get it: the nearest node above it that is there is a project whose contents are not
/// known, or is one of the `unread` nodes, whose folders were not read yet.
fn has_or_awaits(tree: &SolutionTree, unread: &HashSet<NodeId>, key: &NodeKey) -> bool {
    if tree.find(key).is_some() {
        return true;
    }
    let mut below = key.as_str();
    while let Some((above, _)) = below.rsplit_once('/') {
        if let Some(node_id) = tree.find(&NodeKey::from(above)) {
            let kind = tree.node(node_id).map(SolutionNode::kind);
            let is_project = matches!(kind, Some(NodeKind::Project(_) | NodeKind::FailedProject | NodeKind::UnloadedProject));
            return unread.contains(&node_id) || (is_project && !tree.is_loaded_project(node_id));
        }
        below = above;
    }
    false
}

#[cfg(test)]
#[path = "../tests/unit/remembered_tree.rs"]
mod tests;
