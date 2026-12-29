//! The [`NumberGroups`] type.

use crate::{
    AnalysisProgress, HeapSnapshotError, NumberArray, SnapshotPart,
    analysis_progress::WorkMeter,
    memory_room::filled,
    numbers::{read, to_count, to_number, to_place, write},
};

/// The most references that a snapshot may have (MEMPROF-124).
pub const MAXIMUM_REFERENCE_COUNT: usize = 4_000_000_000;

/// An odd number whose bits have no pattern, which spreads those of a pair of numbers.
const MIXER: u64 = 0x9E37_79B9_7F4A_7C15;

/// Numbers in groups, one group after the other in one array: the objects that each object refers to, those that refer to it, or the objects of each type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumberGroups<'snapshot> {
    /// Where the members of each group start, and at last where those of the last one end.
    starts: &'snapshot [u32],
    /// The members of all groups.
    members: &'snapshot [u32],
}

impl<'snapshot> NumberGroups<'snapshot> {
    /// Creates groups from the place where each starts in `members`, with the end of the last one behind them. Every member has to be below `member_count`.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when the starts do not rise from 0 to the number of members, a member is not there, or there are too many.
    pub fn new(starts: &'snapshot [u32], members: &'snapshot [u32], member_count: usize, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let part = SnapshotPart::References;
        check_reference_count(members.len())?;
        let mut meter = progress.begin(starts.len().saturating_add(members.len()))?;
        let mut previous = 0;
        for (place, start) in starts.iter().enumerate() {
            if *start < previous || (place == 0 && *start != 0) {
                return Err(HeapSnapshotError::NotRising { part, place });
            }
            previous = *start;
            meter.advance(1)?;
        }
        let last = starts.last().ok_or(HeapSnapshotError::LengthMismatch { part, expected: 1, actual: 0 })?;
        if to_place(*last) != members.len() {
            return Err(HeapSnapshotError::LengthMismatch { part, expected: to_place(*last), actual: members.len() });
        }
        check_numbers(part, members, member_count, &mut meter)?;
        meter.finish();
        Ok(Self { starts, members })
    }

    /// Returns how many groups there are.
    pub const fn group_count(&self) -> usize {
        self.starts.len().saturating_sub(1)
    }

    /// Returns the members of the group `number`; none when it is not there.
    #[inline]
    pub fn members_of(&self, number: u32) -> &'snapshot [u32] {
        let place = to_place(number);
        let range = self.starts.get(place).zip(self.starts.get(place.saturating_add(1)));
        range.and_then(|(start, end)| self.members.get(to_place(*start)..to_place(*end))).unwrap_or_default()
    }

    /// Returns for each of `member_count` members the groups that it is in, in their order: the references backwards.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] when `progress` is canceled, and [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn reversed(&self, member_count: usize, progress: &AnalysisProgress) -> Result<NumberGroupsBuffer, HeapSnapshotError> {
        let mut meter = progress.begin(self.members.len().saturating_mul(2))?;
        let mut starts = counted_ends(self.members, member_count, &mut meter)?;
        let mut members = filled(0, self.members.len())?;
        for group in (0..to_number(self.group_count())).rev() {
            for member in self.members_of(group).iter().rev() {
                put_before(&mut starts, &mut members, *member, group);
                meter.advance(1)?;
            }
        }
        meter.finish();
        Ok(NumberGroupsBuffer { starts: starts.into(), members: members.into() })
    }

    /// Checks that these groups, which come from outside, are `forwards` in the other direction, as [`Self::reversed`] gives them. It looks at each reference
    /// once in both, one after the other, and compares sums over them, so that only an unlikely accident hides a difference.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Contradiction`] when they are not, or [`HeapSnapshotError::Canceled`].
    pub fn check_reverse_of(&self, forwards: &Self, progress: &AnalysisProgress) -> Result<(), HeapSnapshotError> {
        let (part, place) = (SnapshotPart::References, self.members.len());
        if place != forwards.members.len() {
            return Err(HeapSnapshotError::Contradiction { part, place });
        }
        let mut meter = progress.begin(place.saturating_mul(2))?;
        let backwards_sum = self.sum_of(|holder, object| (object, holder), &mut meter)?;
        let forwards_sum = forwards.sum_of(|object, target| (object, target), &mut meter)?;
        meter.finish();
        if backwards_sum == forwards_sum { Ok(()) } else { Err(HeapSnapshotError::Contradiction { part, place }) }
    }

    /// Checks that these groups, which come from outside, put the places in `keys` that have the same key together, as [`NumberGroupsBuffer::by_key`] does.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Contradiction`] when they do not, or [`HeapSnapshotError::Canceled`].
    pub fn check_keys(&self, keys: &[u32], progress: &AnalysisProgress) -> Result<(), HeapSnapshotError> {
        let part = SnapshotPart::Types;
        if self.members.len() != keys.len() {
            return Err(HeapSnapshotError::LengthMismatch { part, expected: keys.len(), actual: self.members.len() });
        }
        let mut meter = progress.begin(keys.len())?;
        for group in 0..to_number(self.group_count()) {
            let mut previous = None;
            for member in self.members_of(group) {
                // As many places as there are, none of them twice, are all of them.
                if previous >= Some(member) || keys.get(to_place(*member)) != Some(&group) {
                    return Err(HeapSnapshotError::Contradiction { part, place: to_place(*member) });
                }
                previous = Some(member);
                meter.advance(1)?;
            }
        }
        meter.finish();
        Ok(())
    }

    /// Returns a sum over all pairs that `pair_of` makes of a group and a member of it, which does not depend on their order.
    fn sum_of(&self, pair_of: impl Fn(u32, u32) -> (u32, u32), meter: &mut WorkMeter<'_>) -> Result<u64, HeapSnapshotError> {
        let mut sum = 0_u64;
        for group in 0..to_number(self.group_count()) {
            for member in self.members_of(group) {
                let (first, second) = pair_of(group, *member);
                let mixed = ((u64::from(first) << 32) | u64::from(second)).wrapping_add(1).wrapping_mul(MIXER);
                sum = sum.wrapping_add((mixed ^ (mixed >> 29)).wrapping_mul(MIXER));
                meter.advance(1)?;
            }
        }
        Ok(sum)
    }

    /// Returns the number of members of all groups together.
    pub(crate) const fn total_member_count(&self) -> usize {
        self.members.len()
    }
}

/// The arrays of [`NumberGroups`] as they were worked out, to be written to a file or used from memory. The default has no groups.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NumberGroupsBuffer {
    /// Where the members of each group start, and at last where those of the last one end.
    pub starts: NumberArray<u32>,
    /// The members of all groups.
    pub members: NumberArray<u32>,
}

impl NumberGroupsBuffer {
    /// Puts the places in `keys` that have the same key together, in their order: with the type of each object, the objects of each type (MEMPROF-121).
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when a key is not below `key_count`, there is too little memory, or `progress` is canceled.
    pub fn by_key(keys: &[u32], key_count: usize, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let mut meter = progress.begin(keys.len().saturating_mul(3))?;
        check_numbers(SnapshotPart::Types, keys, key_count, &mut meter)?;
        let mut starts = counted_ends(keys, key_count, &mut meter)?;
        let mut members = filled(0, keys.len())?;
        for (place, key) in keys.iter().enumerate().rev() {
            put_before(&mut starts, &mut members, *key, to_number(place));
            meter.advance(1)?;
        }
        meter.finish();
        Ok(Self { starts: starts.into(), members: members.into() })
    }

    /// Returns the groups. Arrays that were worked out by this crate fit together; others are checked by [`NumberGroups::new`].
    pub fn as_groups(&self) -> NumberGroups<'_> {
        NumberGroups { starts: &self.starts, members: &self.members }
    }
}

/// Checks that there are not more than `count` references allowed.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::TooMany`] when there are.
pub(crate) fn check_reference_count(count: usize) -> Result<(), HeapSnapshotError> {
    if count > MAXIMUM_REFERENCE_COUNT {
        return Err(HeapSnapshotError::TooMany { part: SnapshotPart::References, limit: to_count(MAXIMUM_REFERENCE_COUNT), count: to_count(count) });
    }
    Ok(())
}

/// Checks that every one of `numbers` is below `count`.
///
/// # Errors
///
/// Returns [`HeapSnapshotError::OutOfRange`] with the first that is not, or [`HeapSnapshotError::Canceled`].
pub(crate) fn check_numbers(part: SnapshotPart, numbers: &[u32], count: usize, meter: &mut WorkMeter<'_>) -> Result<(), HeapSnapshotError> {
    for (place, number) in numbers.iter().enumerate() {
        if to_place(*number) >= count {
            return Err(HeapSnapshotError::OutOfRange { part, place, number: *number, count });
        }
        meter.advance(1)?;
    }
    Ok(())
}

/// Returns where the group of each of `key_count` keys ends when equal `keys` stand together, and at last how many keys there are.
fn counted_ends(keys: &[u32], key_count: usize, meter: &mut WorkMeter<'_>) -> Result<Vec<u32>, HeapSnapshotError> {
    let mut ends = filled(0_u32, key_count.saturating_add(1))?;
    for key in keys {
        let count = read(&ends, *key).saturating_add(1);
        write(&mut ends, *key, count);
        meter.advance(1)?;
    }
    let mut sum = 0_u32;
    for end in &mut ends {
        sum = sum.saturating_add(*end);
        *end = sum;
    }
    Ok(ends)
}

/// Puts `member` before those that the group of `key` has already. When all are in, `ends` are the starts.
fn put_before(ends: &mut [u32], members: &mut [u32], key: u32, member: u32) {
    let place = read(ends, key).saturating_sub(1);
    write(ends, key, place);
    write(members, place, member);
}

#[cfg(test)]
#[path = "../tests/unit/number_groups.rs"]
mod tests;
