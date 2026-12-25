//! The [`MemoryWatch`] type.

use crate::{MemorySnapshotError, memory_tools::MemoryTools};

/// How many bytes of memory have to stay free (MEMPROF-125).
pub(crate) const MINIMUM_FREE_MEMORY: u64 = 512 * 1024 * 1024;
/// After how many bytes that were taken the free memory is looked at again.
const LOOK_INTERVAL: u64 = 64 * 1024 * 1024;

/// Keeps the work on a snapshot from using up the memory of the computer (MEMPROF-125).
#[derive(Debug)]
pub(crate) struct MemoryWatch<'tools> {
    /// What tells how much is free.
    tools: &'tools MemoryTools,
    /// How many bytes were taken since the last look.
    unseen: u64,
}

impl<'tools> MemoryWatch<'tools> {
    /// Creates a watch over the memory of which `tools` tell.
    pub(crate) const fn new(tools: &'tools MemoryTools) -> Self {
        Self { tools, unseen: 0 }
    }

    /// Checks that enough stays free when `needed` more bytes are taken.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySnapshotError::NotEnoughMemory`] when it does not. A system that does not tell how much is free keeps nobody from anything.
    pub(crate) fn check(&self, needed: u64) -> Result<(), MemorySnapshotError> {
        let missing = match (self.tools.free_memory)() {
            Ok(free) => needed.saturating_add(MINIMUM_FREE_MEMORY).saturating_sub(free),
            Err(error) => {
                tracing::warn!(%error, "it is not known how much memory is free");
                0
            }
        };
        if missing > 0 { Err(MemorySnapshotError::NotEnoughMemory { missing }) } else { Ok(()) }
    }

    /// Takes note that `bytes` more were taken of something whose amount nobody knew, and looks now and then whether enough is free.
    ///
    /// # Errors
    ///
    /// Returns [`MemorySnapshotError::NotEnoughMemory`] when it is not.
    pub(crate) fn note(&mut self, bytes: usize) -> Result<(), MemorySnapshotError> {
        self.unseen = self.unseen.saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
        if self.unseen < LOOK_INTERVAL {
            return Ok(());
        }
        self.unseen = 0;
        self.check(0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/memory_watch.rs"]
mod tests;
