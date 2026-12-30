//! The [`ClosedGroups`] type.

use std::{collections::BTreeSet, path::Path};

use serde_json::{Value, json};

use crate::RememberedPlace;

/// How many closed groups of a window are remembered at most (SOLSTATE-046).
const MOST_CLOSED_GROUPS: usize = 20_000;

/// The names of the groups that are closed in a window whose groups the user names, such as the folders of bookmarks. It is what comes back of such a window
/// with a solution (SOLSTATE-043).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ClosedGroups {
    /// The names.
    pub names: BTreeSet<String>,
}

impl RememberedPlace for ClosedGroups {
    fn to_value(&self, _solution_path: &Path) -> Option<Value> {
        (!self.names.is_empty()).then(|| json!({ "closed": self.names.iter().take(MOST_CLOSED_GROUPS).collect::<Vec<_>>() }))
    }

    fn from_value(value: &Value, _solution_path: &Path) -> Self {
        let listed = value.get("closed").and_then(Value::as_array).into_iter().flatten().take(MOST_CLOSED_GROUPS);
        Self { names: listed.filter_map(Value::as_str).map(str::to_owned).collect() }
    }
}

#[cfg(test)]
#[path = "../tests/unit/closed_groups.rs"]
mod tests;
