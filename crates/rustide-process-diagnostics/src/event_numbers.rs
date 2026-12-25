//! The [`EventNumbers`] type.

use std::collections::{BTreeMap, btree_map::Entry};

use crate::{HeapSnapshotGap, byte_cursor::ByteCursor, heap_end::HeapEnd, trace_end::TraceEnd};

/// How many threads can write events. A program with so many threads does not run on any computer.
pub(crate) const MAXIMUM_WRITERS: usize = 100_000;

/// How many bytes a thread has in a sequence point: its number and that of its last event.
const POINT_ENTRY_LENGTH: usize = 12;

/// Watches that no event is missing (MEMPROF-036). A runtime counts the events of each thread from 1, also those that it could not send.
#[derive(Debug, Default)]
pub(crate) struct EventNumbers {
    /// The threads that have written events.
    writers: BTreeMap<u64, WriterNumbers>,
}

/// The numbers of the events of one thread, or of several ones after each other that had the same number.
#[derive(Debug, Clone, Copy)]
struct WriterNumbers {
    /// The number of its last event.
    last: u32,
    /// The highest last number of the threads before it. A sequence point can still speak of them.
    earlier: Option<u32>,
}

impl EventNumbers {
    /// Takes in that the event `number` of the thread `writer_id` has arrived.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotGap::EventNumbers`] when one before it is missing, and [`TraceEnd::Unreadable`] when there are too many threads.
    pub(crate) fn take(&mut self, writer_id: u64, number: u32) -> Result<(), HeapEnd> {
        let writer_count = self.writers.len();
        match self.writers.entry(writer_id) {
            Entry::Vacant(_) if number != 1 => Err(HeapEnd::incomplete(HeapSnapshotGap::EventNumbers)),
            Entry::Vacant(_) if writer_count >= MAXIMUM_WRITERS => Err(TraceEnd::Unreadable("it has too many threads").into()),
            Entry::Vacant(place) => {
                place.insert(WriterNumbers { last: number, earlier: None });
                Ok(())
            }
            Entry::Occupied(place) => {
                let writer = place.into_mut();
                if number != writer.last.wrapping_add(1) {
                    // The number of a thread that has ended can be given to a new one, which counts from 1.
                    if number != 1 {
                        return Err(HeapEnd::incomplete(HeapSnapshotGap::EventNumbers));
                    }
                    writer.earlier = writer.earlier.max(Some(writer.last));
                }
                writer.last = number;
                Ok(())
            }
        }
    }

    /// Takes in the content of a sequence point, which has the number that the last event of each thread had at some moment before.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotGap::EventNumbers`] when an event is missing that was written until then, and [`TraceEnd::Unreadable`] when the content is not as
    /// the format describes it.
    pub(crate) fn take_point(&self, content: &[u8]) -> Result<(), HeapEnd> {
        let mut fields = ByteCursor::new(content);
        // The time.
        fields.long()?;
        let count = fields.number()?;
        for entry in fields.entries(count, POINT_ENTRY_LENGTH)? {
            let mut entry = ByteCursor::new(entry);
            let (writer_id, number) = (entry.long()?, entry.number()?);
            let is_missing = self
                .writers
                .get(&writer_id)
                .map_or(number > 0, |writer| is_ahead(number, writer.last) && writer.earlier.is_none_or(|earlier| is_ahead(number, earlier)));
            if is_missing {
                return Err(HeapEnd::incomplete(HeapSnapshotGap::EventNumbers));
            }
        }
        Ok(())
    }
}

/// Returns whether `number` comes after `other`. The numbers begin again at 0 after the highest one.
const fn is_ahead(number: u32, other: u32) -> bool {
    number.wrapping_sub(other).cast_signed() > 0
}

#[cfg(test)]
#[path = "../tests/unit/event_numbers.rs"]
mod tests;
