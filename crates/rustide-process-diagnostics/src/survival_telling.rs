//! The [`SurvivalTelling`] type.

use std::{collections::BTreeMap, mem};

use crate::{
    SurvivalError, SurvivedCollection,
    address_length::AddressLength,
    byte_cursor::ByteCursor,
    described_event::DescribedEvent,
    event_block::{TraceEvent, for_each_event},
    event_numbers::EventNumbers,
    survival_end::SurvivalEnd,
    survival_limits::SurvivalLimits,
    survival_record::{SurvivalRecord, SurvivalRecordKind},
    survival_tracker::SurvivalTracker,
    trace_end::TraceEnd,
    trace_object::TraceObject,
};

/// How many kinds of event can be described. A runtime describes each once.
const MAXIMUM_KINDS: usize = 64;

/// Takes in what a .NET runtime tells of its collections, checks that nothing is missing, and puts it in the order in which it has happened (MEMPROF-044).
///
/// The events of one thread come in their order, but those of several threads do not come in the order of their times. So each waits until the stream says that
/// nothing older follows, or until nothing has come for a while.
#[derive(Debug)]
pub(crate) struct SurvivalTelling {
    /// How many stretches can wait.
    maximum_stretches: usize,
    /// How long an address is, once the stream has begun.
    address_length: Option<AddressLength>,
    /// The events that count, by the numbers of their kinds.
    kinds: BTreeMap<u32, SurvivalRecordKind>,
    /// Watches the numbers of all events.
    numbers: EventNumbers,
    /// What waits, in the order in which it has come.
    waiting: Vec<WaitingRecord>,
    /// How many stretches wait.
    waiting_stretches: usize,
    /// The time of the last event that waits no more, in ticks.
    settled_until: Option<i64>,
    /// What puts them together.
    tracker: SurvivalTracker,
}

/// An event that waits until everything before it is there.
#[derive(Debug)]
struct WaitingRecord {
    /// When it has happened, in ticks.
    ticks: i64,
    /// The thread that wrote it.
    writer_id: u64,
    /// What it says.
    record: SurvivalRecord,
}

impl SurvivalTelling {
    /// Creates what takes in no more than `limits` say.
    pub(crate) fn new(limits: &SurvivalLimits) -> Self {
        Self {
            maximum_stretches: limits.maximum_stretches,
            address_length: None,
            kinds: BTreeMap::new(),
            numbers: EventNumbers::default(),
            waiting: Vec::new(),
            waiting_stretches: 0,
            settled_until: None,
            tracker: SurvivalTracker::new(limits.maximum_stretches),
        }
    }

    /// Takes in the next object of the stream.
    ///
    /// # Errors
    ///
    /// Returns why it is not known any more what survives.
    pub(crate) fn take(&mut self, object: &TraceObject) -> Result<(), SurvivalEnd> {
        match object {
            TraceObject::Beginning { address_length, .. } => {
                self.address_length = Some(AddressLength::from_bytes(*address_length)?);
                Ok(())
            }
            TraceObject::Events(block) => for_each_event(block, |event| self.take_event(&event)),
            TraceObject::Descriptions(block) => for_each_event(block, |description| self.take_description(&description)),
            TraceObject::Stacks(_) => Ok(()),
            TraceObject::SequencePoint(content) => {
                self.numbers.take_point(content)?;
                self.settle(Some(ByteCursor::new(content).long()?.cast_signed()))
            }
        }
    }

    /// Takes note that everything that has happened so far is there.
    ///
    /// # Errors
    ///
    /// Returns why it is not known any more what survives.
    pub(crate) fn settle_all(&mut self) -> Result<(), SurvivalEnd> {
        self.settle(None)
    }

    /// Returns the collections that were told completely since this was asked last.
    pub(crate) fn take_finished(&mut self) -> Vec<SurvivedCollection> {
        self.tracker.take_finished()
    }

    /// Takes in what the description of a kind of event says.
    fn take_description(&mut self, description: &TraceEvent<'_>) -> Result<(), SurvivalEnd> {
        let described = DescribedEvent::read(description)?;
        if let Some(kind) = SurvivalRecordKind::from_description(&described) {
            self.kinds.insert(described.kind, kind);
        } else {
            self.kinds.remove(&described.kind);
        }
        if self.kinds.len() > MAXIMUM_KINDS { Err(TraceEnd::Unreadable("it describes the same event too often").into()) } else { Ok(()) }
    }

    /// Takes in `event`, which can also be one that says nothing about survivors.
    fn take_event(&mut self, event: &TraceEvent<'_>) -> Result<(), SurvivalEnd> {
        self.numbers.take(event.writer_id, event.number)?;
        if event.is_sorted {
            self.settle(Some(event.ticks))?;
        }
        let (Some(kind), Some(address_length)) = (self.kinds.get(&event.kind).copied(), self.address_length) else { return Ok(()) };
        if self.settled_until.is_some_and(|settled_until| event.ticks < settled_until) {
            return Err(SurvivalError::Contradiction { problem: "an event comes after later ones" }.into());
        }
        let record = SurvivalRecord::read(kind, event.payload, address_length)?;
        self.waiting_stretches = self.waiting_stretches.saturating_add(record.stretch_count());
        if self.waiting_stretches > self.maximum_stretches {
            return Err(SurvivalError::TooMany { limit: self.maximum_stretches }.into());
        }
        self.waiting.push(WaitingRecord { ticks: event.ticks, writer_id: event.writer_id, record });
        Ok(())
    }

    /// Gives everything that has happened before `horizon`, or everything without one, to the tracker, in the order of the times.
    fn settle(&mut self, horizon: Option<i64>) -> Result<(), SurvivalEnd> {
        let mut settled = mem::take(&mut self.waiting);
        if let Some(horizon) = horizon {
            let (before, later) = settled.into_iter().partition(|waiting| waiting.ticks < horizon);
            (settled, self.waiting) = (before, later);
        }
        // Events of one thread with the same time stay in their order.
        settled.sort_by_key(|waiting| waiting.ticks);
        for WaitingRecord { ticks, writer_id, record } in settled {
            self.settled_until = Some(ticks);
            self.waiting_stretches = self.waiting_stretches.saturating_sub(record.stretch_count());
            self.tracker.take(writer_id, record)?;
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "../tests/unit/survival_telling.rs"]
mod tests;
