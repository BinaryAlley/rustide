//! The [`ToldType`] type.

use crate::{RuntimeModuleId, RuntimeTypeId};

/// What stands at the end of a name that was cut.
const CUT: char = '\u{2026}';

/// A type of the program, as a .NET runtime tells of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToldType {
    /// Its number.
    pub id: RuntimeTypeId,
    /// The module that it is in.
    pub module_id: RuntimeModuleId,
    /// Its name with its namespace, and without the type around it (MEMPROF-053), of at most [`Self::MAXIMUM_NAME_LENGTH`] characters.
    pub name: String,
    /// Whether it is a type of arrays.
    pub is_array: bool,
    /// Whether it is a type of delegates.
    pub is_delegate: bool,
    /// Whether its objects have a finalizer.
    pub has_finalizer: bool,
}

impl ToldType {
    /// How many characters the name of a type or of a static field has at most. A longer one is cut to that many, of which the last is an ellipsis
    /// (MEMPROF-124).
    pub const MAXIMUM_NAME_LENGTH: usize = 4_096;
}

/// Returns `name`, cut if it is longer than [`ToldType::MAXIMUM_NAME_LENGTH`].
pub(crate) fn cut_name(name: String) -> String {
    // No name has more characters than bytes.
    if name.len() <= ToldType::MAXIMUM_NAME_LENGTH || name.chars().nth(ToldType::MAXIMUM_NAME_LENGTH).is_none() {
        return name;
    }
    name.chars().take(ToldType::MAXIMUM_NAME_LENGTH - 1).chain([CUT]).collect()
}
