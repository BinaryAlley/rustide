//! The [`RecycleBinError`] type.

use std::io;

use crate::RecycleBin;

/// Why something could not be put into the [`RecycleBin`]. It is where it was then, as a whole.
#[derive(Debug, thiserror::Error)]
pub enum RecycleBinError {
    /// There is none for this item, such as on many network drives.
    #[error("there is no {} for it", RecycleBin::name())]
    Missing,
    /// There is one, but it would not keep the item, and the system would delete that for good: it is too large, or has a path that is too long.
    #[error("it is too large for the {}, or a path in it is too long", RecycleBin::name())]
    TooLarge,
    /// The operating system could not do it, for example because the item is in use or not there.
    #[error(transparent)]
    Failed(#[from] io::Error),
}
