//! The [`RememberedWindowPlace`] type.

use serde_json::Value;

use crate::{
    SolutionStateError, SolutionStateFolder, StateFileName,
    remembered_list::{LENGTH_LIMIT, read_field_at_most, write_field},
};

/// The kind of the file, and the field with the value.
const KIND: (&str, &str) = ("window", "place");

/// What a window showed when its solution was closed, such as what was expanded and selected in it, in the file `windows/<window>.json` of the solution's
/// state folder (SOLSTATE-016). Only the window knows what the value says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedWindowPlace {
    /// The value, or `None` when the window shows what it shows at first.
    pub value: Option<Value>,
}

impl RememberedWindowPlace {
    /// Reads what is remembered of `window` in `folder`. It has no value when there is no file, when it has more than 16 MiB (SOLSTATE-046), or when it is none
    /// that this Rustide writes.
    pub fn read(folder: &SolutionStateFolder, window: &str) -> Self {
        let file = file_of(window).ok();
        Self { value: file.and_then(|file| read_field_at_most(folder, &file, KIND, LENGTH_LIMIT)).filter(|value| !value.is_null()) }
    }

    /// Remembers this of `window` in `folder`. Without a value the file goes, and nothing is created (SOLSTATE-004).
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::InvalidName`] when `window` cannot be the name of a file, and [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder, window: &str) -> Result<(), SolutionStateError> {
        let file = file_of(window)?;
        match &self.value {
            Some(value) => write_field(folder, &file, KIND, value),
            None => folder.remove(&file),
        }
    }
}

/// Returns the name of the file of `window`.
///
/// # Errors
///
/// Returns [`SolutionStateError::InvalidName`] when `window` cannot be the name of a file.
fn file_of(window: &str) -> Result<StateFileName, SolutionStateError> {
    StateFileName::try_new(format!("windows/{window}.json"))
}
