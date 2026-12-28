//! The [`RememberedWatches`] type.

use serde_json::{Value, json};

use crate::{
    SolutionStateError, SolutionStateFolder,
    remembered_list::{read_list_at_most, write_list},
};

/// The name of the file in the solution's state folder.
const FILE_NAME: &str = "watches.json";

/// The kind that the file has to be of, and the field with the list.
const KIND: (&str, &str) = ("watches", "watches");

/// How long the content of the file can be, in bytes. The longest expressions fit in, as many as there can be.
const LENGTH_LIMIT: u64 = 64 * 1_048_576;

/// How many windows with watches there are (VARIABLES-110).
const WINDOW_COUNT: usize = 4;

/// The most watches of one window (VARIABLES-119).
pub const MOST_WATCHES: usize = 1_000;

/// The longest expression of a watch, in UTF-16 units (VARIABLES-119, VARIABLES-130).
pub const LONGEST_WATCH: usize = 4_096;

/// The field with the number of the window, counted from one.
const WINDOW: &str = "window";
/// The field with the expression.
const EXPRESSION: &str = "expression";

/// The expressions in the windows Watch 1 to Watch 4 of a solution, as `watches.json` in its state folder keeps them (SOLSTATE-011).
///
/// Reading and writing block, so they run on a background thread (AGENTS.md rule 24).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RememberedWatches {
    /// The expressions of each window, in their order. Each is one line.
    pub windows: [Vec<String>; WINDOW_COUNT],
}

impl RememberedWatches {
    /// Reads what is remembered in `folder`, or returns `None` when nothing is, or nothing that makes sense. Expressions that make no sense and those beyond
    /// the limits are left out.
    pub fn read(folder: &SolutionStateFolder) -> Option<Self> {
        let mut read = Self::default();
        for value in read_list_at_most(folder, FILE_NAME, KIND, LENGTH_LIMIT)? {
            if let Some((index, expression)) = watch_from_json(&value)
                && let Some(window) = read.windows.get_mut(index).filter(|window| window.len() < MOST_WATCHES)
            {
                window.push(expression.to_owned());
            }
        }
        Some(read)
    }

    /// Remembers the expressions in `folder`, in place of what was remembered. Without any the file goes, and nothing is created (SOLSTATE-004).
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::Unwritable`] when the folder says so.
    pub fn write(&self, folder: &SolutionStateFolder) -> Result<(), SolutionStateError> {
        let watches =
            (1_u32..).zip(&self.windows).flat_map(|(number, window)| window.iter().map(move |expression| json!({ WINDOW: number, EXPRESSION: expression })));
        write_list(folder, FILE_NAME, KIND, watches.collect())
    }
}

/// Returns the index of the window and the expression that `value` holds, or `None` when they make no sense.
fn watch_from_json(value: &Value) -> Option<(usize, &str)> {
    let number = usize::try_from(value.get(WINDOW)?.as_u64()?).ok()?;
    let expression = value.get(EXPRESSION)?.as_str()?;
    let makes_sense = !expression.trim().is_empty() && !expression.contains(char::is_control) && expression.encode_utf16().nth(LONGEST_WATCH).is_none();
    let index = number.checked_sub(1)?;
    makes_sense.then_some((index, expression))
}
