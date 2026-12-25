//! The [`CopySchedule`] type.

use std::time::{Duration, Instant};

use rustide_text::TextVersion;

/// How long typing has to stop before a document is copied.
const PAUSE: Duration = Duration::from_secs(3);

/// The shortest time between two copies of the same document.
const SHORTEST_INTERVAL: Duration = Duration::from_secs(30);

/// When a document is copied so that a crash does not take its unsaved changes (RECOVER-002): once typing stops or at the interval, whichever comes first, but
/// never right after the last copy.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CopySchedule {
    /// The unsaved changes, while there are some.
    unsaved: Option<UnsavedChanges>,
    /// When the last copy was begun, whatever came of it.
    last_copy: Option<Instant>,
    /// Whether a copy is being written. The next one waits for it (RECOVER-004).
    is_writing: bool,
}

/// What is known of the unsaved changes of a document.
#[derive(Debug, Clone, Copy)]
struct UnsavedChanges {
    /// The version of the text that was seen last.
    version: TextVersion,
    /// When that was seen first.
    changed_at: Instant,
    /// Whether something was changed since the last copy was begun.
    is_newer_than_copy: bool,
    /// From when on the interval counts: the first change, and later the last copy.
    interval_start: Instant,
}

impl CopySchedule {
    /// Takes in that the document has unsaved changes at `now`, and that its text has the version `version`.
    pub(crate) fn note_unsaved(&mut self, version: TextVersion, now: Instant) {
        match &mut self.unsaved {
            Some(unsaved) if unsaved.version == version => {}
            Some(unsaved) => *unsaved = UnsavedChanges { version, changed_at: now, is_newer_than_copy: true, ..*unsaved },
            None => self.unsaved = Some(UnsavedChanges { version, changed_at: now, is_newer_than_copy: true, interval_start: now }),
        }
    }

    /// Takes in that the document has no unsaved changes, and returns whether it had some.
    pub(crate) const fn note_saved(&mut self) -> bool {
        self.unsaved.take().is_some()
    }

    /// Returns whether there are unsaved changes.
    pub(crate) const fn is_unsaved(&self) -> bool {
        self.unsaved.is_some()
    }

    /// Returns when the next copy is due with an `interval` between copies, or `None` while none is to be written.
    ///
    /// Without a change since the last copy one is due at the interval too, because it can have failed, or somebody can have deleted it (RECOVER-003,
    /// RECOVER-015).
    pub(crate) fn due_at(&self, interval: Duration) -> Option<Instant> {
        let unsaved = self.unsaved.as_ref().filter(|_| !self.is_writing)?;
        let at_interval = unsaved.interval_start + interval;
        if !unsaved.is_newer_than_copy {
            return Some(at_interval);
        }
        let wanted = at_interval.min(unsaved.changed_at + PAUSE);
        Some(self.last_copy.map_or(wanted, |last| wanted.max(last + SHORTEST_INTERVAL)))
    }

    /// Takes in that a copy of what there is at `now` is being written.
    pub(crate) const fn begin(&mut self, now: Instant) {
        self.is_writing = true;
        self.last_copy = Some(now);
        if let Some(unsaved) = &mut self.unsaved {
            unsaved.is_newer_than_copy = false;
            unsaved.interval_start = now;
        }
    }

    /// Takes in that the copy was written, or could not be.
    pub(crate) const fn end(&mut self) {
        self.is_writing = false;
    }
}

#[cfg(test)]
#[path = "../tests/unit/copy_schedule.rs"]
mod tests;
