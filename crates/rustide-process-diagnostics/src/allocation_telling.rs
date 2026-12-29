//! The [`AllocationTelling`] type.

use std::{
    collections::{BTreeMap, BTreeSet},
    mem,
    time::Duration,
};

use crate::{
    AllocatedType, AllocationSample, RuntimeTypeId, ToldAllocations,
    address_length::AddressLength,
    byte_cursor::ByteCursor,
    described_event::DescribedEvent,
    event_block::{TraceEvent, for_each_event},
    event_numbers::EventNumbers,
    told_type::cut_name,
    trace_clock::TraceClock,
    trace_end::TraceEnd,
    trace_object::TraceObject,
};

/// How many calls of a stack are kept: those nearest to the allocation (MEMPROF-097).
pub(crate) const MAXIMUM_CALLS: usize = 256;

/// How many kinds of event can be described. A runtime describes each once.
const MAXIMUM_KINDS: usize = 64;
/// How many calls all stacks can have together that wait for their events. The buffer of the runtime has no room for more.
const MAXIMUM_WAITING_CALLS: usize = 8 * 1024 * 1024;
/// How many types are remembered as told. After that each is told once more.
const MAXIMUM_TOLD_TYPES: usize = 1_000_000;

/// The number of the event about the allocation at which a certain count of bytes was reached.
const ALLOCATION_TICK: u32 = 10;
/// The first version of that event that tells the type.
const TICK_WITH_TYPE: u32 = 2;
/// The number of the event about an allocation that was chosen at random.
const ALLOCATION_SAMPLED: u32 = 303;

/// The mean count of allocated bytes from one random sample to the next, as the runtime's documentation says.
const RANDOM_INTERVAL: f64 = 102_400.0;

/// How the runtime has chosen a sample.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SampleChoice {
    /// It is the one with which about 100 KB were reached.
    Regular,
    /// Each byte had the same chance.
    Random,
}

/// Takes in what a .NET runtime tells of its allocations (MEMPROF-097).
#[derive(Debug, Default)]
pub(crate) struct AllocationTelling {
    /// How long an address is and the clock of the events, once the stream has begun.
    beginning: Option<(AddressLength, TraceClock)>,
    /// The events that count, by the numbers of their kinds.
    kinds: BTreeMap<u32, SampleChoice>,
    /// Watches the numbers of all events.
    numbers: EventNumbers,
    /// The stacks that the next events can name, by their numbers.
    stacks: BTreeMap<u32, Vec<u64>>,
    /// How many calls these have.
    waiting_calls: usize,
    /// The types that were told.
    told_types: BTreeSet<RuntimeTypeId>,
    /// Whether the runtime chooses at random. It says so only with its first sample of that kind.
    is_random: bool,
    /// Whether that has become known since the last time that this was asked.
    has_become_random: bool,
    /// What was not taken yet. The times count from the beginning of the stream.
    told: ToldAllocations,
    /// The places of the stacks that it has, by their numbers in the stream.
    stack_places: BTreeMap<u32, usize>,
}

impl AllocationTelling {
    /// Takes in the next object of the stream.
    ///
    /// # Errors
    ///
    /// Returns [`TraceEnd::Unreadable`] when it is not as the format describes it.
    pub(crate) fn take(&mut self, object: &TraceObject) -> Result<(), TraceEnd> {
        match object {
            TraceObject::Beginning { clock, address_length } => {
                self.beginning = Some((AddressLength::from_bytes(*address_length)?, *clock));
                Ok(())
            }
            TraceObject::Events(block) => for_each_event(block, |event| self.take_event(&event)),
            TraceObject::Descriptions(block) => for_each_event(block, |description| self.take_description(&description)),
            TraceObject::Stacks(block) => self.take_stacks(block),
            TraceObject::SequencePoint(content) => {
                let lost_count = self.numbers.take_counted_point(content)?;
                self.told.lost_count = self.told.lost_count.saturating_add(lost_count);
                // The numbers of the stacks begin again.
                self.stacks.clear();
                self.stack_places.clear();
                self.waiting_calls = 0;
                Ok(())
            }
        }
    }

    /// Returns whether it has become known since this was asked last that the runtime chooses at random, so that everything that was taken before is void.
    pub(crate) const fn take_change(&mut self) -> bool {
        mem::replace(&mut self.has_become_random, false)
    }

    /// Returns what was told since this was asked last. `session_time` turns a time since the beginning of the stream into one of the session.
    pub(crate) fn take_told(&mut self, session_time: impl Fn(Duration) -> Duration) -> ToldAllocations {
        self.stack_places.clear();
        let mut told = mem::take(&mut self.told);
        for sample in &mut told.samples {
            sample.time = session_time(sample.time);
        }
        told
    }

    /// Takes in what the description of a kind of event says.
    fn take_description(&mut self, description: &TraceEvent<'_>) -> Result<(), TraceEnd> {
        let described = DescribedEvent::read(description)?;
        let choice = match described.event {
            Some(ALLOCATION_TICK) if described.version >= TICK_WITH_TYPE => Some(SampleChoice::Regular),
            Some(ALLOCATION_SAMPLED) => Some(SampleChoice::Random),
            Some(_) | None => None,
        };
        if let Some(choice) = choice {
            self.kinds.insert(described.kind, choice);
        } else {
            self.kinds.remove(&described.kind);
        }
        if self.kinds.len() > MAXIMUM_KINDS { Err(TraceEnd::Unreadable("it describes the same event too often")) } else { Ok(()) }
    }

    /// Takes in the stacks of the events that follow.
    fn take_stacks(&mut self, block: &[u8]) -> Result<(), TraceEnd> {
        let Some((address_length, _)) = self.beginning else { return Ok(()) };
        let mut fields = ByteCursor::new(block);
        let (first, count) = (fields.number()?, fields.number()?);
        for index in 0..count {
            let size = usize::try_from(fields.number()?).unwrap_or(usize::MAX);
            let calls = fields.bytes(size)?.chunks_exact(address_length.bytes()).take(MAXIMUM_CALLS);
            // Where a call goes on can be the first byte behind the method, so what counts is the byte before.
            let calls = calls.map(|call| Ok(address_length.read(&mut ByteCursor::new(call))?.saturating_sub(1))).collect::<Result<Vec<_>, TraceEnd>>()?;
            self.waiting_calls = self.waiting_calls.saturating_add(calls.len()).saturating_add(1);
            if self.waiting_calls > MAXIMUM_WAITING_CALLS {
                return Err(TraceEnd::Unreadable("it has too many calls"));
            }
            self.stacks.insert(first.wrapping_add(index), calls);
        }
        Ok(())
    }

    /// Takes in `event`, which can also be one that is no sample.
    fn take_event(&mut self, event: &TraceEvent<'_>) -> Result<(), TraceEnd> {
        let lost_count = self.numbers.take_counted(event.writer_id, event.number)?;
        self.told.lost_count = self.told.lost_count.saturating_add(u64::from(lost_count));
        let (Some(choice), Some((address_length, clock))) = (self.kinds.get(&event.kind).copied(), self.beginning) else { return Ok(()) };
        match choice {
            SampleChoice::Regular if self.is_random => return Ok(()),
            SampleChoice::Random if !self.is_random => {
                (self.is_random, self.has_become_random) = (true, true);
                self.told.samples.clear();
                self.told.stacks.clear();
                self.stack_places.clear();
            }
            SampleChoice::Regular | SampleChoice::Random => {}
        }
        let (type_id, name, bytes) = read_sample(choice, event.payload, address_length)?;
        if self.told_types.len() >= MAXIMUM_TOLD_TYPES {
            self.told_types.clear();
        }
        if self.told_types.insert(type_id) {
            self.told.types.push(AllocatedType { id: type_id, name: cut_name(name) });
        }
        let stack = self.stack_place(event.stack_id);
        self.told.samples.push(AllocationSample { time: clock.since_start(event.ticks), type_id, thread_id: event.thread_id, stack, bytes });
        Ok(())
    }

    /// Returns the place of the stack `stack_id` in what is told, where it is put when it is not there yet. Returns `None` when the runtime did not tell it.
    fn stack_place(&mut self, stack_id: u32) -> Option<usize> {
        if let Some(place) = self.stack_places.get(&stack_id) {
            return Some(*place);
        }
        let calls = self.stacks.get(&stack_id).filter(|calls| !calls.is_empty())?;
        let place = self.told.stacks.len();
        self.told.stacks.push(calls.clone());
        self.stack_places.insert(stack_id, place);
        Some(place)
    }
}

/// Reads the fields `payload` of a sample, and returns its type, the name of that, and how many bytes the sample stands for (MEMPROF-091).
fn read_sample(choice: SampleChoice, payload: &[u8], address_length: AddressLength) -> Result<(RuntimeTypeId, String, u64), TraceEnd> {
    let mut fields = ByteCursor::new(payload);
    match choice {
        SampleChoice::Regular => {
            // The amount in four bytes, the kind of heap and the instance of the runtime.
            fields.bytes(10)?;
            let bytes = fields.long()?;
            Ok((RuntimeTypeId::new(address_length.read(&mut fields)?), fields.text()?, bytes))
        }
        SampleChoice::Random => {
            // The kind of heap and the instance of the runtime.
            fields.bytes(6)?;
            let (type_id, name) = (RuntimeTypeId::new(address_length.read(&mut fields)?), fields.text()?);
            // Where the object is.
            address_length.read(&mut fields)?;
            Ok((type_id, name, bytes_of_random_sample(fields.long()?)))
        }
    }
}

/// Returns how many bytes a sample stands for that was chosen at random and has `size` bytes: the size divided by the chance that such an object is chosen.
fn bytes_of_random_sample(size: u64) -> u64 {
    // An object of 4 GB is always chosen.
    let Ok(short_size) = u32::try_from(size) else { return size };
    if short_size == 0 {
        return 0;
    }
    let number = f64::from(short_size);
    let chance = -(number * (-RANDOM_INTERVAL.recip()).ln_1p()).exp_m1();
    // A duration has the only conversion of the standard library that neither wraps nor needs a cast. Here a nanosecond is a byte.
    let whole = Duration::try_from_secs_f64(number / chance / 1e9).unwrap_or_default();
    u64::try_from(whole.as_nanos()).unwrap_or(size).max(size)
}

#[cfg(test)]
#[path = "../tests/unit/allocation_telling.rs"]
mod tests;
