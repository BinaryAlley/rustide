//! The [`ExceptionTarget`] type.

use crate::{exception_group::ExceptionGroup, type_name::TypeName};

/// What commands and states call the row of the types that are not in the list (DEBUGRUN-069).
pub(crate) const OTHER_TYPES: &str = "*";

/// The exceptions that a row of the window stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExceptionTarget {
    /// All of a group: the types in its list and the others.
    Group(&'static ExceptionGroup),
    /// All types of the group that are not in its list.
    Others(&'static ExceptionGroup),
    /// One type in the list of the group.
    Type(&'static ExceptionGroup, TypeName),
}

impl ExceptionTarget {
    /// Returns the name and the value of the argument by which commands name it.
    pub(crate) fn argument(&self) -> (&'static str, String) {
        match self {
            Self::Group(group) => ("group", group.id.to_owned()),
            Self::Others(_) => ("type", OTHER_TYPES.to_owned()),
            Self::Type(_, name) => ("type", name.to_string()),
        }
    }
}
