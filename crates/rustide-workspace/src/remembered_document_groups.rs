//! The [`RememberedDocumentGroups`] type.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::{
    SolutionStateError, SolutionStateFolder,
    remembered_document::{full_path, path_inside},
    remembered_list::{read_list, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "document-groups.json";

/// The kind that the file has to be of, and the field with the list.
const KIND: (&str, &str) = ("document-groups", "groups");

/// How many groups are remembered, more than any screen has room for.
const GROUP_LIMIT: usize = 100;

/// The smallest share of a group that makes sense.
const LEAST_SHARE: f32 = 0.000_1;

/// The field that says whether the group stands below the one before it.
const IS_BELOW: &str = "isBelow";
/// The field with the share of the room.
const SHARE: &str = "share";
/// The field with the paths of the documents.
const DOCUMENTS: &str = "documents";
/// The field with the places of the tabs that are no files.
const TABS: &str = "tabs";

/// The groups in which the documents and tabs of a solution stood, as `document-groups.json` in its state folder keeps them (SOLSTATE-037).
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RememberedDocumentGroups {
    /// The groups, from left to right or from top to bottom; none when all documents stood in one.
    pub groups: Vec<RememberedDocumentGroup>,
}

/// One of the groups.
#[derive(Debug, Clone, PartialEq)]
pub struct RememberedDocumentGroup {
    /// Whether it stood below the one before it, not at the right of it. All groups of a solution stand in the same direction, so any that says so counts for
    /// all.
    pub is_below: bool,
    /// Its share of the room, above 0 and at most 1.
    pub share: f32,
    /// The paths of its documents.
    pub documents: Vec<PathBuf>,
    /// Its tabs that are no files, each as its [place among all tabs](crate::RememberedTab::index).
    pub tabs: Vec<usize>,
}

impl RememberedDocumentGroups {
    /// Reads what is remembered in `folder`, or returns `None` when nothing is, or nothing that makes sense. What makes no sense in a group is left out.
    pub fn read(folder: &SolutionStateFolder) -> Option<Self> {
        let listed = read_list(folder, FILE_NAME, KIND)?;
        let groups = listed.iter().take(GROUP_LIMIT).map(|value| RememberedDocumentGroup::from_json(value, folder.solution_folder())).collect();
        Some(Self { groups })
    }

    /// Remembers the groups in `folder`, in place of what was remembered. When there are not several, the file goes, and nothing is created (SOLSTATE-004).
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder) -> Result<(), SolutionStateError> {
        let written = if self.groups.len() > 1 { self.groups.as_slice() } else { &[] };
        write_list(folder, FILE_NAME, KIND, written.iter().take(GROUP_LIMIT).map(|group| group.to_json(folder.solution_folder())).collect())
    }
}

impl RememberedDocumentGroup {
    /// Returns the group as it is remembered for the solution in `solution_folder`. A path that is no text is left out, as the document is.
    fn to_json(&self, solution_folder: &Path) -> Value {
        let written = |path: &PathBuf| path_inside(path, solution_folder).or_else(|| path.to_str().map(str::to_owned));
        json!({
            IS_BELOW: self.is_below,
            SHARE: self.share,
            DOCUMENTS: self.documents.iter().filter_map(written).collect::<Vec<_>>(),
            TABS: self.tabs,
        })
    }

    /// Returns the group that `value` holds for the solution in `solution_folder`. Everything can be missing.
    fn from_json(value: &Value, solution_folder: &Path) -> Self {
        let list = |field: &str| value.get(field).and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        Self {
            is_below: value.get(IS_BELOW).and_then(Value::as_bool).unwrap_or_default(),
            share: value.get(SHARE).and_then(Value::as_f64).map_or(1.0, share_from),
            documents: list(DOCUMENTS).iter().filter_map(|path| full_path(path.as_str()?, solution_folder)).collect(),
            tabs: list(TABS).iter().filter_map(|index| usize::try_from(index.as_u64()?).ok()).collect(),
        }
    }
}

/// Returns `number` as the share of a group. One that makes no sense becomes the nearest that does.
#[expect(clippy::cast_possible_truncation, reason = "the number is between the least share and 1, where the smaller type has all the precision a share needs")]
fn share_from(number: f64) -> f32 {
    number.clamp(f64::from(LEAST_SHARE), 1.0) as f32
}
