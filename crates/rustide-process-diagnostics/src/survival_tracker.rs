//! The [`SurvivalTracker`] and [`OpenCollection`] types.

use std::{collections::BTreeMap, mem};

use crate::{HeapPart, SurvivalError, SurvivedCollection, SurvivedStretch, ToldGeneration, survival_record::SurvivalRecord};

/// The oldest generation, which is collected only together with large and pinned objects.
const OLDEST_GENERATION: u32 = 2;

/// How many bytes a stretch of a generation has at least for an object to have survived in it. A shorter one can be what a runtime leaves free.
const SMALLEST_FILLED_STRETCH: u64 = 256;

/// Puts the events of garbage collections, which arrive in the order of their times, together into whole collections (MEMPROF-044).
///
/// It gives up as soon as something is missing or contradicts what was before, so that nobody ever sees a wrong number.
#[derive(Debug)]
pub(crate) struct SurvivalTracker {
    /// How many stretches a collection can have.
    maximum_stretches: usize,
    /// The number of the collection that has started last.
    last_number: Option<u32>,
    /// Whether every collection that is going on is known. A stream can begin in the middle of one, which has ended when the program stands still for a
    /// collection of everything.
    knows_all: bool,
    /// The collection for which the program stands still.
    blocking: Option<OpenCollection>,
    /// The collection in the background.
    background: Option<OpenCollection>,
    /// The collections that were told completely and that nobody has taken yet.
    finished: Vec<SurvivedCollection>,
}

/// A collection that has started and not ended.
#[derive(Debug)]
struct OpenCollection {
    /// Its number.
    number: u32,
    /// The oldest generation that it looks at.
    generation: u32,
    /// The stretches of the generations before it.
    before: Vec<ToldGeneration>,
    /// Those after it.
    after: Vec<ToldGeneration>,
    /// Whether the stretches of the generations that come now are from after it.
    is_past_survivors: bool,
    /// Whether it has moved objects, once that is told.
    has_moved: Option<bool>,
    /// How each thread has gone through the parts of the heap.
    walks: BTreeMap<WalkKey, Walk>,
    /// What has survived.
    survivors: Vec<SurvivedStretch>,
    /// Whether it was given to whoever wants to know, which for one in the background can be before its end.
    is_told: bool,
}

/// Which thread has gone through which part of the heap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct WalkKey {
    /// The number of the thread.
    writer_id: u64,
    /// Whether it was a part whose objects a collection does not move, unless it compacts it together with the others.
    is_large: bool,
}

/// How a thread has gone through a part of the heap, by the blocks of stretches that it has told.
#[derive(Debug, Clone, Copy, Default)]
struct Walk {
    /// The number of its next block of stretches that stayed.
    next_staying: u32,
    /// The number of its next block of stretches that were moved.
    next_moved: u32,
    /// Whether the runtime had to send a block before the end because it was full.
    has_overflowed: bool,
}

impl SurvivalTracker {
    /// Creates a tracker for which a collection has no more than `maximum_stretches` stretches.
    pub(crate) const fn new(maximum_stretches: usize) -> Self {
        Self { maximum_stretches, last_number: None, knows_all: false, blocking: None, background: None, finished: Vec::new() }
    }

    /// Returns the collections that were told completely since this was asked last, in the order in which their survivors were told.
    pub(crate) fn take_finished(&mut self) -> Vec<SurvivedCollection> {
        mem::take(&mut self.finished)
    }

    /// Takes in `record`, which the thread `writer_id` has written after all those that were taken in before.
    ///
    /// # Errors
    ///
    /// Returns why it is not known any more what survives.
    pub(crate) fn take(&mut self, writer_id: u64, record: SurvivalRecord) -> Result<(), SurvivalError> {
        match record {
            SurvivalRecord::Started { number, generation, is_in_background } => self.take_start(number, generation, is_in_background),
            SurvivalRecord::Ended { number, generation } => self.take_end(number, generation),
            SurvivalRecord::Generation(told) => {
                let maximum = self.maximum_stretches;
                // One that belongs to no collection says nothing about survivors.
                match self.present() {
                    Some(collection) => collection.take_generation(told, maximum),
                    None => Ok(()),
                }
            }
            SurvivalRecord::Summary { has_moved } => {
                if let Some(collection) = &mut self.blocking {
                    collection.has_moved = Some(has_moved);
                    collection.is_past_survivors = true;
                }
                Ok(())
            }
            SurvivalRecord::Survivors { index, is_moved, is_full, stretches } => {
                let (maximum, knows_all, is_blocking) = (self.maximum_stretches, self.knows_all, self.blocking.is_some());
                match self.present() {
                    Some(_) if is_moved && !is_blocking => contradiction("a collection in the background has moved objects"),
                    Some(collection) if !collection.is_told => collection.take_survivors(writer_id, (index, is_moved, is_full), &stretches, maximum),
                    Some(_) => contradiction("a collection has survivors after its end"),
                    None if knows_all => contradiction("there are survivors without a collection"),
                    None => Ok(()),
                }
            }
        }
    }

    /// Returns the collection that an event belongs to: that for which the program stands still, or the one in the background.
    const fn present(&mut self) -> Option<&mut OpenCollection> {
        match &mut self.blocking {
            Some(collection) => Some(collection),
            None => self.background.as_mut(),
        }
    }

    /// Takes in the start of the collection `number`.
    fn take_start(&mut self, number: u32, generation: u32, is_in_background: bool) -> Result<(), SurvivalError> {
        if self.last_number.is_some_and(|last| last.wrapping_add(1) != number) {
            return Err(SurvivalError::EventsLost);
        }
        self.last_number = Some(number);
        if self.blocking.is_some() {
            return contradiction("a collection starts while the program stands still for another one");
        }
        // One in the background tells its survivors all at once while the program stands still. When another one can start, that is over.
        self.tell_background(false)?;
        let collection = OpenCollection::new(number, generation);
        if is_in_background {
            if self.background.is_some() {
                return contradiction("two collections run in the background");
            }
            self.background = Some(collection);
        } else {
            if generation >= OLDEST_GENERATION {
                if self.background.is_some() {
                    return contradiction("everything is collected while a collection runs in the background");
                }
                self.knows_all = true;
            }
            self.blocking = Some(collection);
        }
        Ok(())
    }

    /// Takes in the end of the collection `number`.
    fn take_end(&mut self, number: u32, generation: u32) -> Result<(), SurvivalError> {
        if let Some(collection) = self.blocking.take_if(|collection| collection.number == number) {
            if collection.generation != generation {
                return contradiction("a collection has ended with another generation");
            }
            self.finished.push(collection.finish_blocking()?);
            return Ok(());
        }
        if self.background.as_ref().is_some_and(|collection| collection.number == number) {
            self.tell_background(true)?;
            self.background = None;
            return Ok(());
        }
        if self.knows_all { contradiction("a collection has ended that has not started") } else { Ok(()) }
    }

    /// Tells the collection in the background when its survivors are known, which they have to be when it `has_ended`.
    fn tell_background(&mut self, has_ended: bool) -> Result<(), SurvivalError> {
        let Some(collection) = self.background.as_mut().filter(|collection| !collection.is_told) else { return Ok(()) };
        if collection.walks.is_empty() {
            // Something of the runtime itself always survives in the oldest generation.
            return if has_ended { Err(SurvivalError::EventsLost) } else { Ok(()) };
        }
        let survived = collection.finish_background()?;
        self.finished.push(survived);
        Ok(())
    }
}

impl OpenCollection {
    /// Creates the collection `number`, which looks at the generations up to `generation`.
    const fn new(number: u32, generation: u32) -> Self {
        Self {
            number,
            generation,
            before: Vec::new(),
            after: Vec::new(),
            is_past_survivors: false,
            has_moved: None,
            walks: BTreeMap::new(),
            survivors: Vec::new(),
            is_told: false,
        }
    }

    /// Takes in the stretch `told` of a generation, of which there can be `maximum` before and after.
    fn take_generation(&mut self, told: ToldGeneration, maximum: usize) -> Result<(), SurvivalError> {
        let stretches = if self.is_past_survivors { &mut self.after } else { &mut self.before };
        if stretches.len() >= maximum {
            return Err(SurvivalError::TooMany { limit: maximum });
        }
        stretches.push(told);
        Ok(())
    }

    /// Takes in the block of `stretches` that the thread `writer_id` has told: its number, whether they were moved, and whether it was full. There can be
    /// `maximum` of all blocks together.
    fn take_survivors(
        &mut self,
        writer_id: u64,
        (index, is_moved, is_full): (u32, bool, bool),
        stretches: &[SurvivedStretch],
        maximum: usize,
    ) -> Result<(), SurvivalError> {
        self.is_past_survivors = true;
        let Some(first) = stretches.first() else { return Ok(()) };
        // Large and pinned objects are told apart from the others, each time counted from 0, and only as staying.
        let is_large = !is_moved && self.was_large(first.from.get());
        let walk = self.walks.entry(WalkKey { writer_id, is_large }).or_default();
        let next = if is_moved { &mut walk.next_moved } else { &mut walk.next_staying };
        if index != *next && !(is_large && index == 0) {
            return Err(SurvivalError::EventsLost);
        }
        *next = index.wrapping_add(1);
        walk.has_overflowed |= is_full || index > 0;
        if self.survivors.len().saturating_add(stretches.len()) > maximum {
            return Err(SurvivalError::TooMany { limit: maximum });
        }
        self.survivors.extend_from_slice(stretches);
        Ok(())
    }

    /// Returns whether `address` was in a part for large or pinned objects.
    fn was_large(&self, address: u64) -> bool {
        self.before.iter().any(|told| is_large(told.part) && contains(told, address))
    }

    /// Returns what a collection has left for which the program stood still.
    fn finish_blocking(self) -> Result<SurvivedCollection, SurvivalError> {
        if self.before.is_empty() {
            return contradiction("a collection has looked at nothing");
        }
        if self.may_lack_survivors() {
            return Err(SurvivalError::SurvivorsLeftOut);
        }
        let is_full = self.generation >= OLDEST_GENERATION;
        let mut collected = self.before;
        collected.retain(|told| is_full || is_up_to(told.part, self.generation));
        Ok(SurvivedCollection { number: self.number, collected, survivors: self.survivors })
    }

    /// Returns what a collection in the background has left, and notes that it was told.
    fn finish_background(&mut self) -> Result<SurvivedCollection, SurvivalError> {
        self.is_told = true;
        let mut collected = mem::take(&mut self.before);
        collected.retain(|told| !is_up_to(told.part, 1));
        if collected.is_empty() {
            return contradiction("a collection has looked at nothing");
        }
        Ok(SurvivedCollection { number: self.number, collected, survivors: mem::take(&mut self.survivors) })
    }

    /// Returns whether the runtime can have left out survivors. When one of its two blocks is full, it sends that and empties the other one too, whose
    /// stretches nobody ever sees. No number shows it.
    fn may_lack_survivors(&self) -> bool {
        let has_told_moved = self.walks.values().any(|walk| walk.next_moved > 0);
        // A collection that has moved nothing never fills the block for that, and so loses nothing.
        if self.has_moved == Some(false) && !has_told_moved {
            return false;
        }
        let mut overflowed = self.walks.iter().filter(|(key, walk)| !key.is_large && walk.has_overflowed).map(|(_, walk)| walk).peekable();
        if overflowed.peek().is_none() {
            return false;
        }
        overflowed.any(|walk| walk.next_staying > 0) || self.has_untold_stretch()
    }

    /// Returns whether a generation has a stretch afterwards that it had before too and in which nothing survived, as far as it was told.
    fn has_untold_stretch(&self) -> bool {
        let mut told: Vec<(u64, u64)> = self.survivors.iter().map(|stretch| (stretch.to.get(), stretch.to.get().saturating_add(stretch.length))).collect();
        told.sort_unstable();
        let was_collected = |address| self.before.iter().any(|before| is_up_to(before.part, self.generation) && contains(before, address));
        self.after.iter().filter(|after| after.length > SMALLEST_FILLED_STRETCH && was_collected(after.start.get())).any(|after| {
            let (start, end) = (after.start.get(), after.start.get().saturating_add(after.length));
            // Survivors do not reach into each other, so only the last one before the end can reach into it.
            let last = told.partition_point(|(from, _)| *from < end).checked_sub(1).and_then(|place| told.get(place));
            last.is_none_or(|(_, to)| *to <= start)
        })
    }
}

/// Returns whether `part` is one for large or pinned objects.
const fn is_large(part: HeapPart) -> bool {
    matches!(part, HeapPart::Large | HeapPart::Pinned)
}

/// Returns whether `part` is a generation up to `generation`.
const fn is_up_to(part: HeapPart, generation: u32) -> bool {
    match part {
        HeapPart::Generation0 => true,
        HeapPart::Generation1 => generation >= 1,
        HeapPart::Generation2 => generation >= 2,
        HeapPart::Large | HeapPart::Pinned | HeapPart::Unknown(_) => false,
    }
}

/// Returns whether `address` is in `told`.
const fn contains(told: &ToldGeneration, address: u64) -> bool {
    match address.checked_sub(told.start.get()) {
        Some(distance) => distance < told.length,
        None => false,
    }
}

/// Returns that events contradict each other because of `problem`.
const fn contradiction<Value>(problem: &'static str) -> Result<Value, SurvivalError> {
    Err(SurvivalError::Contradiction { problem })
}

#[cfg(test)]
#[path = "../tests/unit/survival_tracker.rs"]
mod tests;
