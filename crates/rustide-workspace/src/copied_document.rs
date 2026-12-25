//! The [`CopiedDocument`] type.

use std::path::{Path, PathBuf};

use rustide_text::{LineEnding, TextEncoding};
use serde_json::{Map, Value, json};

use crate::FileFingerprint;

/// The name of the file's path in what is kept.
const PATH: &str = "path";

/// The name of the document's name in what is kept.
const NAME: &str = "name";

/// The name of the encoding in what is kept.
const ENCODING: &str = "encoding";

/// The name of the kind of line ends in what is kept.
const LINE_ENDING: &str = "lineEnding";

/// The name of what the file held in what is kept.
const BASE: &str = "base";

/// The name of the number of bytes in [`BASE`].
const LENGTH: &str = "length";

/// The name of the checksum in [`BASE`].
const CHECKSUM: &str = "checksum";

/// The name of the solution's path in what is kept.
const SOLUTION: &str = "solution";

/// What is kept of a document with unsaved changes beside its text (RECOVER-005).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedDocument {
    /// The full path of its file, or `None` when it was never saved. One that is no text cannot be kept, so the document comes back without a file then.
    pub path: Option<PathBuf>,
    /// The name on its tab.
    pub name: String,
    /// The encoding that saving it uses.
    pub encoding: TextEncoding,
    /// The line ending that new lines get, or `None` when it has a single line.
    pub line_ending: Option<LineEnding>,
    /// What its file held that the changes were made to, or `None` when there is no file or nobody knows.
    pub base: Option<FileFingerprint>,
    /// The solution file that was open.
    pub solution: Option<PathBuf>,
}

impl CopiedDocument {
    /// Returns the names and values that are kept.
    pub(crate) fn to_values(&self) -> Map<String, Value> {
        let mut values = Map::new();
        let mut keep = |name: &str, value: Option<Value>| values.extend(value.map(|known| (name.to_owned(), known)));
        let text_of = |path: &Option<PathBuf>| path.as_deref().and_then(Path::to_str).map(Value::from);
        keep(PATH, text_of(&self.path));
        keep(NAME, Some(self.name.as_str().into()));
        keep(ENCODING, Some(self.encoding.name().into()));
        keep(LINE_ENDING, self.line_ending.map(|line_ending| line_ending.name().into()));
        keep(BASE, self.base.map(|base| json!({ LENGTH: base.length(), CHECKSUM: base.checksum() })));
        keep(SOLUTION, text_of(&self.solution));
        values
    }

    /// Returns the document that `values` were kept of, or `None` when no Rustide has written them.
    pub(crate) fn from_values(values: &Map<String, Value>) -> Option<Self> {
        Some(Self {
            path: optional(values, PATH, full_path)?,
            name: values.get(NAME)?.as_str()?.to_owned(),
            encoding: TextEncoding::of_name(values.get(ENCODING)?.as_str()?)?,
            line_ending: optional(values, LINE_ENDING, line_ending)?,
            base: optional(values, BASE, |base| Some(FileFingerprint::new(base.get(LENGTH)?.as_u64()?, base.get(CHECKSUM)?.as_u64()?)))?,
            solution: optional(values, SOLUTION, full_path)?,
        })
    }
}

/// Returns what `read` makes of the value with the name `name`, `Some(None)` when there is none, and `None` when `read` cannot make anything of it.
#[expect(clippy::option_option, reason = "a value that is missing and one that makes no sense are different things here")]
fn optional<T>(values: &Map<String, Value>, name: &str, read: impl Fn(&Value) -> Option<T>) -> Option<Option<T>> {
    values.get(name).map_or(Some(None), |value| read(value).map(Some))
}

/// Returns the path that `value` holds, if it is a full one.
fn full_path(value: &Value) -> Option<PathBuf> {
    value.as_str().map(PathBuf::from).filter(|path| path.is_absolute())
}

/// Returns the kind of line ends whose name `value` holds.
fn line_ending(value: &Value) -> Option<LineEnding> {
    let name = value.as_str()?;
    [LineEnding::LineFeed, LineEnding::CarriageReturnLineFeed, LineEnding::CarriageReturn].into_iter().find(|known| known.name() == name)
}
