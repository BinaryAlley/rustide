//! Reads and writes the lists that a solution's state folder keeps of what was open (SOLSTATE-020, SOLSTATE-035).

use serde_json::Value;

use crate::{SolutionStateError, SolutionStateFolder, StateFileName};

/// The format that this Rustide reads and writes.
const FORMAT: u64 = 1;

/// How long the content of a file can be, in bytes (SOLSTATE-032).
const LENGTH_LIMIT: u64 = 16 * 1_048_576;

/// Returns the list in the file `file_name` of `folder`, which has to be of `kind` and to have the list as `field`, or `None` when there is none like that.
pub(crate) fn read_list(folder: &SolutionStateFolder, file_name: &str, kind: (&str, &str)) -> Option<Vec<Value>> {
    read_list_at_most(folder, file_name, kind, LENGTH_LIMIT)
}

/// Returns what [`read_list`] does, for a file whose content can have `length_limit` bytes.
pub(crate) fn read_list_at_most(folder: &SolutionStateFolder, file_name: &str, (kind, field): (&str, &str), length_limit: u64) -> Option<Vec<Value>> {
    let mut content = serde_json::from_slice::<Value>(&folder.read_at_most(&StateFileName::try_new(file_name).ok()?, length_limit)?).ok()?;
    if content.get("kind")?.as_str()? != kind || content.get("format")?.as_u64()? != FORMAT {
        return None;
    }
    match content.get_mut(field)?.take() {
        Value::Array(listed) => Some(listed),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) | Value::Object(_) => None,
    }
}

/// Writes `listed` as `field` into the file `file_name` of `folder`, which is of `kind` then. The content begins with its kind and the number of its format
/// (ADR 0007). Without anything in the list the file goes, and nothing is created (SOLSTATE-004).
///
/// # Errors
///
/// Returns [`SolutionStateError::Unwritable`] when the folder says so.
pub(crate) fn write_list(folder: &SolutionStateFolder, file_name: &str, (kind, field): (&str, &str), listed: Vec<Value>) -> Result<(), SolutionStateError> {
    let file = state_file(file_name);
    if listed.is_empty() {
        return folder.remove(&file);
    }
    folder.write(&file, format!("{{\"kind\":\"{kind}\",\"format\":{FORMAT},\"{field}\":{}}}\n", Value::Array(listed)).as_bytes())
}

/// Returns `name` as the name of a file in a state folder.
#[expect(clippy::expect_used, reason = "the callers give constants that are ordinary names, which every test that remembers something goes through")]
fn state_file(name: &str) -> StateFileName {
    StateFileName::try_new(name).expect("the constant is an ordinary name")
}
