//! The [`WorkKind`] type.

/// What a process that was started to build does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorkKind {
    /// It builds, and restores the packages first when that is asked for.
    Build,
    /// It only restores the packages (RESTORE-001).
    Restore,
}

impl WorkKind {
    /// Returns what people call it, within a sentence.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Restore => "restore",
        }
    }
}
