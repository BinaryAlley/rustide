//! The [`FoldedGroups`] type.

use std::{
    collections::BTreeMap,
    hash::{DefaultHasher, Hash as _, Hasher as _},
    path::Path,
    sync::Arc,
};

use rustide_user_interface::RememberedPlace;
use rustide_workspace::{full_path, path_inside};
use serde_json::{Value, json};

use crate::test_rows::RowKind;

/// How many folded groups are remembered at most (SOLSTATE-046).
const MOST_FOLDED: usize = 20_000;

/// The kinds of groups, from the outermost inwards.
const GROUP_KINDS: [RowKind; 4] = [RowKind::Project, RowKind::Namespace, RowKind::Class, RowKind::Method];

/// What names a group of the list for good: the kind and the identity of each group from the project inwards to itself. The identity of a project is what
/// [`project_identity`] returns.
pub(crate) type GroupPath = Vec<(RowKind, String)>;

/// The groups of the list that are folded. Clones share them. It is what comes back of the Test Explorer with a solution (SOLSTATE-043).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct FoldedGroups(Arc<BTreeMap<u64, GroupPath>>);

impl FoldedGroups {
    /// Returns whether the group with the key `key` is folded.
    pub(crate) fn has(&self, key: u64) -> bool {
        self.0.contains_key(&key)
    }

    /// Folds the groups `paths`.
    pub(crate) fn fold(&mut self, paths: Vec<GroupPath>) {
        if !paths.is_empty() {
            Arc::make_mut(&mut self.0).extend(paths.into_iter().map(|path| (key_of(&path), path)));
        }
    }

    /// Unfolds the groups with the keys `keys`.
    pub(crate) fn unfold(&mut self, keys: &[u64]) {
        if keys.iter().any(|key| self.has(*key)) {
            let folded = Arc::make_mut(&mut self.0);
            for key in keys {
                folded.remove(key);
            }
        }
    }
}

impl RememberedPlace for FoldedGroups {
    fn to_value(&self, solution_path: &Path) -> Option<Value> {
        let folder = solution_path.parent()?;
        let written: Vec<Value> = self.0.values().take(MOST_FOLDED).filter_map(|path| written_group(path, folder)).collect();
        (!written.is_empty()).then(|| json!({ "folded": written }))
    }

    fn from_value(value: &Value, solution_path: &Path) -> Self {
        let Some(folder) = solution_path.parent() else { return Self::default() };
        let listed = value.get("folded").and_then(Value::as_array).into_iter().flatten().take(MOST_FOLDED);
        let mut groups = Self::default();
        groups.fold(listed.filter_map(|written| read_group(written, folder)).collect());
        groups
    }
}

/// Returns the key of the row of `kind` that is told by `identity` from others of its kind in the same group, which has the key `above`.
pub(crate) fn row_key(above: Option<u64>, kind: RowKind, identity: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    (above, kind.name(), identity).hash(&mut hasher);
    hasher.finish()
}

/// Returns what tells the group of the project at `project_path`, built for `target_framework`, from others.
pub(crate) fn project_identity(project_path: &Path, target_framework: &str) -> String {
    format!("{}\n{target_framework}", project_path.display())
}

/// Returns the key of the group `path`.
fn key_of(path: &GroupPath) -> u64 {
    let key = path.iter().fold(None, |above, (kind, identity)| Some(row_key(above, *kind, identity)));
    key.unwrap_or_default()
}

/// Returns what is written for the group `path` of the solution in `folder`: the path of the project, the framework, and the other groups by their kinds.
fn written_group(path: &GroupPath, folder: &Path) -> Option<Value> {
    let ((_, project), inner) = path.split_first()?;
    let (project_path, framework) = project.rsplit_once('\n')?;
    let written_path = path_inside(Path::new(project_path), folder).unwrap_or_else(|| project_path.to_owned());
    let groups: Vec<Value> = inner.iter().map(|(kind, identity)| json!([kind.name(), identity])).collect();
    Some(json!({ "project": written_path, "framework": framework, "groups": groups }))
}

/// Returns the group of the solution in `folder` that is written as `written`, or `None` when that makes no sense.
fn read_group(written: &Value, folder: &Path) -> Option<GroupPath> {
    let text = |field: &str| written.get(field).and_then(Value::as_str);
    let project_path = full_path(text("project")?, folder)?;
    let mut path = vec![(RowKind::Project, project_identity(&project_path, text("framework")?))];
    for group in written.get("groups").and_then(Value::as_array).into_iter().flatten().take(GROUP_KINDS.len()) {
        let name = group.get(0)?.as_str()?;
        let kind = GROUP_KINDS.into_iter().find(|kind| kind.name() == name)?;
        path.push((kind, group.get(1)?.as_str()?.to_owned()));
    }
    Some(path)
}

#[cfg(test)]
#[path = "../tests/unit/folded_groups.rs"]
mod tests;
