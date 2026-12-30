//! The [`ChangesPlace`] type.

use std::{
    array,
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_user_interface::RememberedPlace;
use serde_json::{Map, Value, json};

use crate::{
    RepositoryPath,
    changes_view::{ChangesArrangement, SelectedRow},
};

/// How many collapsed folders of a section are remembered at most (SOLSTATE-046).
const MOST_COLLAPSED: usize = 20_000;

/// How far the window can be scrolled at most, in pixels, for a number that somebody wrote into the file.
const FARTHEST_SCROLL: u64 = 10_000_000;

/// What the sections are called in the file, by [`crate::changes_model::TREE_SECTIONS`].
const SECTIONS: [&str; 3] = ["unmerged", "staged", "changes"];

/// What the Git Changes window showed for a repository: what was expanded, collapsed and selected, and how far it was scrolled (SOLSTATE-042).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ChangesPlace {
    /// The top folder of the repository, or `None` when there was none.
    pub(crate) top_folder: Option<PathBuf>,
    /// What was expanded, collapsed and selected in the sections.
    pub(crate) arrangement: ChangesArrangement,
    /// The commit of the stash that was selected.
    pub(crate) selected_stash: Option<String>,
    /// How far it was scrolled.
    pub(crate) scrolling: ChangesScrolling,
}

/// How far the Git Changes window and its lists are scrolled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct ChangesScrolling {
    /// The index of the first row in view in the list of each section.
    pub(crate) first_rows: [usize; 3],
    /// How many pixels of the window are above what is in view.
    pub(crate) window: u64,
}

impl RememberedPlace for ChangesPlace {
    fn to_value(&self, solution_path: &Path) -> Option<Value> {
        let top_folder = self.top_folder.as_deref()?;
        if *self == (Self { top_folder: self.top_folder.clone(), ..Self::default() }) {
            return None;
        }
        let sections = SECTIONS.iter().enumerate().map(|(index, name)| ((*name).to_owned(), self.section_value(index)));
        Some(json!({
            "repository": written_folder(top_folder, solution_path),
            "sections": sections.collect::<Map<String, Value>>(),
            "isStashesExpanded": self.arrangement.is_stashes_expanded,
            "selectedStash": self.selected_stash,
            "scroll": self.scrolling.window,
        }))
    }

    fn from_value(value: &Value, solution_path: &Path) -> Self {
        let Some(top_folder) = value.get("repository").and_then(|written| read_folder(written, solution_path)) else { return Self::default() };
        let section = |index: usize, field: &str| SECTIONS.get(index).and_then(|name| value.get("sections")?.get(name)?.get(field));
        let is = |index: usize, field: &str| section(index, field).and_then(Value::as_bool);
        let arrangement = ChangesArrangement {
            collapsed: array::from_fn(|index| {
                let listed = section(index, "collapsed").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
                Arc::new(listed.iter().take(MOST_COLLAPSED).filter_map(Value::as_str).filter_map(RepositoryPath::from_text).collect())
            }),
            are_roots_collapsed: array::from_fn(|index| is(index, "isRepositoryCollapsed").unwrap_or_default()),
            expanded_sections: array::from_fn(|index| is(index, "isExpanded").unwrap_or(true)),
            selected: array::from_fn(|index| section(index, "selected").and_then(read_row)),
            is_stashes_expanded: value.get("isStashesExpanded").and_then(Value::as_bool).unwrap_or_default(),
        };
        let first_rows = array::from_fn(|index| {
            let row = section(index, "firstRow").and_then(Value::as_u64);
            row.and_then(|row| usize::try_from(row.min(FARTHEST_SCROLL)).ok()).unwrap_or_default()
        });
        let window = value.get("scroll").and_then(Value::as_u64).unwrap_or_default().min(FARTHEST_SCROLL);
        let selected_stash = value.get("selectedStash").and_then(Value::as_str).map(str::to_owned);
        Self { top_folder: Some(top_folder), arrangement, selected_stash, scrolling: ChangesScrolling { first_rows, window } }
    }
}

impl ChangesPlace {
    /// Returns what is written about the section with the number `index`.
    fn section_value(&self, index: usize) -> Value {
        let ChangesArrangement { collapsed, are_roots_collapsed, expanded_sections, selected, .. } = &self.arrangement;
        let folders: Vec<String> =
            collapsed.get(index).into_iter().flat_map(|folders| folders.iter()).take(MOST_COLLAPSED).map(RepositoryPath::to_text).collect();
        json!({
            "isExpanded": expanded_sections.get(index),
            "isRepositoryCollapsed": are_roots_collapsed.get(index),
            "collapsed": folders,
            "selected": selected.get(index).and_then(Option::as_ref).map(written_row),
            "firstRow": self.scrolling.first_rows.get(index),
        })
    }
}

/// Returns what is written for the row `selected`.
fn written_row(selected: &SelectedRow) -> Value {
    match selected {
        SelectedRow::Repository => json!("repository"),
        SelectedRow::Folder(path) => json!({ "folder": path.to_text() }),
        SelectedRow::File(path) => json!({ "file": path.to_text() }),
    }
}

/// Returns the row that is written as `written`, or `None` when none is.
fn read_row(written: &Value) -> Option<SelectedRow> {
    if written.as_str() == Some("repository") {
        return Some(SelectedRow::Repository);
    }
    let path = |field: &str| written.get(field).and_then(Value::as_str).and_then(RepositoryPath::from_text);
    path("folder").map(SelectedRow::Folder).or_else(|| path("file").map(SelectedRow::File))
}

/// Returns what is written for the top folder `top_folder` of a repository: how many folders it is above that of the solution at `solution_path`, so that it is
/// found again when both were moved, or else its path.
fn written_folder(top_folder: &Path, solution_path: &Path) -> Value {
    let levels = solution_path.parent().and_then(|folder| folder.ancestors().position(|above| above == top_folder));
    levels.map_or_else(|| json!(top_folder.to_string_lossy()), |levels| json!(levels))
}

/// Returns the folder that is written as `written` for the solution at `solution_path`, or `None` when there is none.
fn read_folder(written: &Value, solution_path: &Path) -> Option<PathBuf> {
    if let Some(path) = written.as_str() {
        return (!path.is_empty()).then(|| PathBuf::from(path));
    }
    let levels = usize::try_from(written.as_u64()?).ok()?;
    solution_path.parent()?.ancestors().nth(levels).map(Path::to_path_buf)
}

#[cfg(test)]
#[path = "../tests/unit/changes_place.rs"]
mod tests;
