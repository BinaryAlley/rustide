//! The [`EarlierEntries`] type.

/// What happens to the entries a project had before a run, when the run is done with the project (ERRORLIST-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EarlierEntries {
    /// They go, because the project was looked at again.
    Remove,
    /// Errors go, and warnings and messages stay, because the project was not compiled again and they still hold.
    KeepWarnings,
}
