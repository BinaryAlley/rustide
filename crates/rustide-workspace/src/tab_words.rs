//! The [`TabWords`] type.

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use rustide_platform::is_same_path;
use serde_json::{Value, json};

use crate::{
    DocumentPlace,
    remembered_document::{full_path, path_inside},
};

/// The field with the kind.
const KIND: &str = "kind";
/// The field with the paths, each as a document's is written, or [`SOLUTION_FOLDER`].
const PATHS: &str = "paths";
/// The field with the names.
const NAMES: &str = "names";
/// The field with the place.
const PLACE: &str = "place";

/// What stands for the solution's folder itself.
const SOLUTION_FOLDER: &str = ".";

/// How many paths, and how many names, the words of a tab have at most.
const WORD_LIMIT: usize = 8;

/// How long a name is at most, in bytes.
const NAME_LENGTH_LIMIT: usize = 1_000;

/// What a tab that is no file shows, told in words: enough for the feature that owns it to open it again (SOLSTATE-035). It holds names, ids, options and
/// paths, and nothing that a file or a repository holds.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TabWords {
    /// Which kind of tab it is, by which its feature is found.
    pub kind: String,
    /// The paths, by what they are for. Those inside the solution's folder are found again when that has moved.
    pub paths: BTreeMap<String, PathBuf>,
    /// The names, ids and options, by what they are for.
    pub names: BTreeMap<String, String>,
    /// Where the user was in the text, or `None` for where such a tab opens.
    pub place: Option<DocumentPlace>,
}

impl TabWords {
    /// Creates the words of a tab of the kind `kind`, without any path or name.
    pub fn new(kind: impl Into<String>) -> Self {
        Self { kind: kind.into(), ..Self::default() }
    }

    /// Returns the words with `path` as what `purpose` names.
    #[must_use]
    pub fn with_path(mut self, purpose: &str, path: impl Into<PathBuf>) -> Self {
        self.paths.insert(purpose.to_owned(), path.into());
        self
    }

    /// Returns the words with `name` as what `purpose` names.
    #[must_use]
    pub fn with_name(mut self, purpose: &str, name: impl Into<String>) -> Self {
        self.names.insert(purpose.to_owned(), name.into());
        self
    }

    /// Returns the words with `place` as where the user was.
    #[must_use]
    pub fn at_place(self, place: Option<DocumentPlace>) -> Self {
        Self { place, ..self }
    }

    /// Returns the path that `purpose` names.
    pub fn path(&self, purpose: &str) -> Option<&Path> {
        self.paths.get(purpose).map(PathBuf::as_path)
    }

    /// Returns the name that `purpose` names.
    pub fn name(&self, purpose: &str) -> Option<&str> {
        self.names.get(purpose).map(String::as_str)
    }

    /// Returns the words as they are remembered for the solution in `solution_folder`, or `None` when they could not be read again, as with a path that is no
    /// text.
    pub(crate) fn to_json(&self, solution_folder: &Path) -> Option<Value> {
        let written = |path: &Path| {
            if is_same_path(path, solution_folder) {
                return Some(SOLUTION_FOLDER.to_owned());
            }
            path_inside(path, solution_folder).or_else(|| path.to_str().map(str::to_owned))
        };
        let paths = self.paths.iter().map(|(purpose, path)| Some((purpose, written(path)?))).collect::<Option<BTreeMap<_, _>>>()?;
        let value = json!({ KIND: self.kind, PATHS: paths, NAMES: self.names, PLACE: self.place.as_ref().map(DocumentPlace::to_json) });
        Self::from_json(&value, solution_folder).is_some().then_some(value)
    }

    /// Returns the words that `value` holds for the solution in `solution_folder`, or `None` when one of them makes no sense: half a comparison is none. Only a
    /// place that makes no sense is left out.
    pub(crate) fn from_json(value: &Value, solution_folder: &Path) -> Option<Self> {
        let read = |written: &str| if written == SOLUTION_FOLDER { Some(solution_folder.to_path_buf()) } else { full_path(written, solution_folder) };
        let paths = words_in(value.get(PATHS)?)?.map(|(purpose, word)| Some((purpose.clone(), read(word.as_str()?)?))).collect::<Option<_>>()?;
        let names = words_in(value.get(NAMES)?)?.map(|(purpose, word)| Some((purpose.clone(), checked_name(word)?))).collect::<Option<_>>()?;
        Some(Self { kind: checked_name(value.get(KIND)?)?, paths, names, place: value.get(PLACE).and_then(DocumentPlace::from_json) })
    }
}

/// Returns what `value` holds by purpose, or `None` when it is no such list or a longer one than any feature writes.
fn words_in(value: &Value) -> Option<impl Iterator<Item = (&String, &Value)>> {
    value.as_object().filter(|words| words.len() <= WORD_LIMIT).map(|words| words.iter())
}

/// Returns the text of `value`, or `None` when it is none, or none that a name can have.
fn checked_name(value: &Value) -> Option<String> {
    let name = value.as_str()?;
    (name.len() <= NAME_LENGTH_LIMIT && !name.contains(char::is_control)).then(|| name.to_owned())
}
