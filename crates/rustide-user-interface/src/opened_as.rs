//! The [`OpenedAs`] type.

/// Which kind of tab a document is opened for (DOCWELL-023, DOCWELL-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum OpenedAs {
    /// An ordinary tab, which stays until it is closed. A document that is open as a preview is kept.
    Ordinary,
    /// The preview, whose place the next one takes, unless the settings let nothing open so. A document that is open already keeps the tab it has.
    Preview,
}
