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
        if self.missing_before(writer_id, number) > 0 {
            return Err(HeapEnd::incomplete(HeapSnapshotGap::EventNumbers));
        }
        let _none: u32 = self.take_counted(writer_id, number)?;
        Ok(())
    }

    /// Takes in that the event `number` of the thread `writer_id` has arrived, and returns how many are missing before it.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when there are too many threads.
    pub(crate) fn take_counted(&mut self, writer_id: u64, number: u32) -> Result<u32, TraceEnd> {
        let (missing_count, writer_count) = (self.missing_before(writer_id, number), self.writers.len());
        match self.writers.entry(writer_id) {
            Entry::Vacant(_) if writer_count >= MAXIMUM_WRITERS => return Err(TraceEnd::Unreadable("it has too many threads")),
            Entry::Vacant(place) => {
                place.insert(WriterNumbers { last: number, earlier: None });
            }
            Entry::Occupied(place) => {
                let writer = place.into_mut();
                // The number of a thread that has ended can be given to a new one, which counts from 1.
                if number == 1 && writer.last != 0 {
                    writer.earlier = writer.earlier.max(Some(writer.last));
                }
                writer.last = number;
            }
        }
        Ok(missing_count)
    }

    /// Returns how many events of the thread `writer_id` are missing before the one with `number`. When the numbers go back that is at least one.
    fn missing_before(&self, writer_id: u64, number: u32) -> u32 {
        if number == 1 {
            return 0;
        }
        let last = self.writers.get(&writer_id).map_or(0, |writer| writer.last);
        if number == last.wrapping_add(1) {
            0
        } else if is_ahead(number, last) {
            number.wrapping_sub(last).wrapping_sub(1)
        } else {
            1
        }
    }

    /// Takes in the content of a sequence point, which has the number that the last event of each thread had at some moment before.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotGap::EventNumbers`] when an event is missing that was written until then, and [`TraceEnd::Unreadable`] when the content is not as
    /// the format describes it.
    pub(crate) fn take_point(&self, content: &[u8]) -> Result<(), HeapEnd> {
        for (writer_id, number) in point_entries(content)? {
            if self.missing_until(writer_id, number) > 0 {
                return Err(HeapEnd::incomplete(HeapSnapshotGap::EventNumbers));
            }
        }
        Ok(())
    }

    /// Takes in the content of a sequence point, and returns how many events are missing that were written until then.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when the content is not as the format describes it, or when there are too many threads.
    pub(crate) fn take_counted_point(&mut self, content: &[u8]) -> Result<u64, TraceEnd> {
        let mut missing_count = 0_u64;
        for (writer_id, number) in point_entries(content)? {
            let missing_of_writer = self.missing_until(writer_id, number);
            if missing_of_writer > 0 {
                missing_count = missing_count.saturating_add(u64::from(missing_of_writer));
                // They are not counted a second time.
                let _counted: u32 = self.take_counted(writer_id, number)?;
            }
        }
        Ok(missing_count)
    }

    /// Returns how many events of the thread `writer_id` are missing when `number` is the last one that it has written.
    fn missing_until(&self, writer_id: u64, number: u32) -> u32 {
        let Some(writer) = self.writers.get(&writer_id) else { return number };
        let is_missing = is_ahead(number, writer.last) && writer.earlier.is_none_or(|earlier| is_ahead(number, earlier));
        if is_missing { number.wrapping_sub(writer.last) } else { 0 }
    }
}

/// Returns the number of each thread in the content of a sequence point, with that of its last event.
fn point_entries(content: &[u8]) -> Result<Vec<(u64, u32)>, TraceEnd> {
    let mut fields = ByteCursor::new(content);
    // The time.
    fields.long()?;
    let count = fields.number()?;
    let entry = |bytes| {
        let mut entry = ByteCursor::new(bytes);
        Ok((entry.long()?, entry.number()?))
    };
    fields.entries(count, POINT_ENTRY_LENGTH)?.map(entry).collect()
}

/// Returns whether `number` comes after `other`. The numbers begin again at 0 after the highest one.
const fn is_ahead(number: u32, other: u32) -> bool {
    number.wrapping_sub(other).cast_signed() > 0
}

#[cfg(test)]
#[path = "../tests/unit/event_numbers.rs"]
mod tests;
