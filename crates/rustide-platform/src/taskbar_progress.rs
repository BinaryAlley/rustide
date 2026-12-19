//! The [`TaskbarProgress`] type.

/// What the button of a window in the taskbar shows of something that runs. The colors are the system's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarProgress {
    /// Something runs, and how far it is is not known: a moving band.
    WithoutShare,
    /// A share that fills the button from the left.
    Share {
        /// How much is done. More than `total` counts as all of it.
        completed: usize,
        /// How much there is to do. 0 counts as 1, so that nothing done fills nothing.
        total: usize,
        /// Whether something has failed, which Windows shows in red.
        has_failed: bool,
    },
}
