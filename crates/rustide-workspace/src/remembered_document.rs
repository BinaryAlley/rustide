//! The [`RememberedDocument`] type.

use std::{
    iter,
    path::{Component, Path, PathBuf},
};

use rustide_platform::{is_same_path, plain_path};
use serde_json::{Value, json};

use crate::{DocumentPlace, RememberedFloatingPlace};

/// The field with the path: relative to the solution's folder and with `/` for a file inside it, and the full one otherwise.
const PATH: &str = "path";
/// The field that says whether the tab is pinned.
const IS_PINNED: &str = "isPinned";
/// The field that says how many of the others were used later.
const RECENCY: &str = "recency";
/// The field with the place.
const PLACE: &str = "place";
/// The field with where it floated.
pub(crate) const FLOATING: &str = "floating";

/// A document that was open with a solution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RememberedDocument {
    /// The full path of its file, written plainly.
    pub path: PathBuf,
    /// Whether its tab is pinned.
    pub is_pinned: bool,
    /// How many of the documents were used after it: 0 for the active one (SOLSTATE-028).
    pub recency: usize,
    /// Where the user was in it, or `None` for its start.
    pub place: Option<DocumentPlace>,
    /// Where it floated, or `None` when it had a tab in the document well (SOLSTATE-036).
    pub floating: Option<RememberedFloatingPlace>,
}

impl RememberedDocument {
    /// Returns the document as it is remembered for the solution in `solution_folder`, or `None` when its path is no text.
    pub(crate) fn to_json(&self, solution_folder: &Path) -> Option<Value> {
        let path = path_inside(&self.path, solution_folder).or_else(|| self.path.to_str().map(str::to_owned))?;
        Some(json!({
            PATH: path,
            IS_PINNED: self.is_pinned,
            RECENCY: self.recency,
            PLACE: self.place.as_ref().map(DocumentPlace::to_json),
            FLOATING: self.floating.as_ref().map(RememberedFloatingPlace::to_json),
        }))
    }

    /// Returns the document that `value` holds for the solution in `solution_folder`, or `None` when its path makes no sense. Everything else can be missing.
    pub(crate) fn from_json(value: &Value, solution_folder: &Path) -> Option<Self> {
        Some(Self {
            path: full_path(value.get(PATH)?.as_str()?, solution_folder)?,
            is_pinned: value.get(IS_PINNED).and_then(Value::as_bool).unwrap_or_default(),
            recency: value.get(RECENCY).and_then(Value::as_u64).and_then(|recency| usize::try_from(recency).ok()).unwrap_or(usize::MAX),
            place: value.get(PLACE).and_then(DocumentPlace::from_json),
            floating: value.get(FLOATING).and_then(RememberedFloatingPlace::from_json),
        })
    }
}

/// Returns `path` relative to `folder`, with `/` between its parts, or `None` when it is not inside or no text.
pub(crate) fn path_inside(path: &Path, folder: &Path) -> Option<String> {
    let mut parts = path.components();
    let above: PathBuf = parts.by_ref().take(folder.components().count()).collect();
    let names = parts.map(|part| part.as_os_str().to_str()).collect::<Option<Vec<_>>>()?;
    (is_same_path(&above, folder) && !names.is_empty()).then(|| names.join("/"))
}

/// Returns the path that `written` stands for with the solution in `folder`, or `None` when it is neither a full path nor one that stays inside the folder.
pub(crate) fn full_path(written: &str, folder: &Path) -> Option<PathBuf> {
    if written.contains('\0') {
        return None;
    }
    let path = Path::new(written);
    if path.is_absolute() {
        return plain_path(path);
    }
    written.split('/').all(is_name).then(|| iter::once(folder.as_os_str()).chain(written.split('/').map(str::as_ref)).collect())
}

/// Returns whether `part` is the name of one file or folder, and leads nowhere else.
fn is_name(part: &str) -> bool {
    let mut components = Path::new(part).components();
    matches!(components.next(), Some(Component::Normal(name)) if name == part) && components.next().is_none()
}
