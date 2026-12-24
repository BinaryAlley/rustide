//! The [`ExceptionSelection`] type.

/// Which types of exceptions something holds for. Each type has its full name as the debugger tells it: a nested type behind a dot, and a generic one with
/// its arguments, such as `Shop.App.Wrapped<int>`. Types derived from a named one are not meant.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ExceptionSelection {
    /// No type.
    #[default]
    None,
    /// Every type.
    All,
    /// These types and no others.
    Only(Vec<String>),
    /// Every type but these.
    AllBut(Vec<String>),
}
