//! The [`Selection`] type.

/// The row that is selected in one of the two lists. It names what the row stands for, so that it holds over reads (CONTAINERS-024, CONTAINERS-034).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Selection {
    /// The group with this name.
    Group(String),
    /// The container with this identifier.
    Container(String),
    /// The image with this identifier, under this name.
    Image {
        /// The image's identifier.
        id: String,
        /// The whole name of the row, or `None` for an image without a name.
        reference: Option<String>,
    },
}
