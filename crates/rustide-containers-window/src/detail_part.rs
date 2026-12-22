//! The [`DetailPart`] type.

/// What the detail tabs read of the selected container or image, each with a read of its own (CONTAINERS-013).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DetailPart {
    /// The description, which serves every tab but those of the log and the layers.
    Description,
    /// The log of a container.
    Log,
    /// The layers of an image.
    Layers,
}
