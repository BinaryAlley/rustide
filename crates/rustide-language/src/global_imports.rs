//! The [`GlobalImports`] type.

/// Whether a request for the inheritance margin lists the global imports in scope at the top of the document too (INHERIT-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalImports {
    /// They are listed too.
    Included,
    /// They are left out.
    LeftOut,
}
