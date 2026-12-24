//! The [`StateFileName`] type.

use rustide_platform::is_device_name;

use crate::SolutionStateError;

/// The name of a file or folder below that of a solution ([`crate::SolutionStateFolder`]), with `/` between its parts, such as `builds/3f9a.json`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StateFileName(String);

impl StateFileName {
    /// Creates a name.
    ///
    /// # Errors
    ///
    /// Returns [`SolutionStateError::InvalidName`] when the name could lead out of the folder or to something else than a file on some system: it is empty or
    /// absolute, or a part is empty, `.` or `..`, has a `\`, a `:` or a control character in it, ends with a dot or a space, which Windows leaves out, or is
    /// one that Windows keeps for a device.
    pub fn try_new(name: impl Into<String>) -> Result<Self, SolutionStateError> {
        let name = name.into();
        if name.split('/').all(is_ordinary) { Ok(Self(name)) } else { Err(SolutionStateError::InvalidName { name }) }
    }

    /// Returns the name.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the names of the folders that lead to the file, and its own.
    pub(crate) fn parts(&self) -> impl Iterator<Item = &str> {
        self.0.split('/')
    }

    /// Returns the name of the folder that the file is in, with `/` between its parts, or an empty text when that is the solution's own.
    pub(crate) fn folder(&self) -> &str {
        self.0.rsplit_once('/').map_or("", |(folder, _)| folder)
    }
}

/// Returns whether every system takes `part` for the name of a file or folder, and for no other than it says.
fn is_ordinary(part: &str) -> bool {
    !part.is_empty()
        && !part.ends_with(['.', ' '])
        && !part.contains(|character: char| matches!(character, '\\' | ':') || character.is_control())
        && !is_device_name(part)
}

#[cfg(test)]
#[path = "../tests/unit/state_file_name.rs"]
mod tests;
