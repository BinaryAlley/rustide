//! The [`VariablesList`] type.

use crate::variables_window_kind::VariablesWindowKind;

/// What the commands call [`VariablesList::Value`].
const VALUE: &str = "value";

/// One of the lists of rows with variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VariablesList {
    /// That of a window.
    Window(VariablesWindowKind),
    /// That of the box with the value at the pointer (VARIABLES-104).
    Value,
}

impl VariablesList {
    /// Returns what the commands call the list.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Window(kind) => kind.name(),
            Self::Value => VALUE,
        }
    }

    /// Returns the list that the commands call `name`.
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        if name == VALUE { Some(Self::Value) } else { VariablesWindowKind::from_name(name).map(Self::Window) }
    }
}

impl From<VariablesWindowKind> for VariablesList {
    fn from(kind: VariablesWindowKind) -> Self {
        Self::Window(kind)
    }
}
