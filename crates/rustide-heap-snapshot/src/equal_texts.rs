//! The [`EqualTexts`] and [`EqualTextGroup`] types.

use std::{
    cmp::Reverse,
    hash::{BuildHasher, RandomState},
    ops::Range,
};

use crate::{
    AnalysisProgress, HeapObjects, HeapSnapshotError, ObjectContents, ObjectNumber, ObjectSet, analysis_progress::WorkMeter, memory_room::push_into,
    merge_sort::merge_sort, numbers::to_count,
};

/// How many bytes of a text are as much work as one object.
const BYTES_FOR_EACH_STEP: usize = 64;

/// A string with the two halves of the hash of its text, which come first so that equal ones stand together.
type HashedText = (u32, u32, u32);

/// The strings with the same text, of which all but one are wasted (MEMPROF-067).
///
/// Only the objects are kept and never a text. A text is asked for by the first string of its group.
#[derive(Debug, Default)]
pub struct EqualTexts {
    /// The groups, the one that wastes the most first.
    groups: Vec<EqualTextGroup>,
    /// The strings, group by group.
    members: Vec<u32>,
}

/// Strings with the same text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqualTextGroup {
    /// Where they are in the list of all.
    pub range: Range<usize>,
    /// The one with the lowest address.
    pub first: ObjectNumber,
    /// How many there are, at least two.
    pub object_count: u64,
    /// How many bytes all but one of them take.
    pub wasted_bytes: u64,
}

impl EqualTexts {
    /// Finds the equal texts among the strings of `set`, of which `contents` has the bytes. The texts are compared only when their hashes are equal. The hashes
    /// have a key that no program can know, so that none can choose its texts to make this slow.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::OutOfMemory`] when there is too little memory, and [`HeapSnapshotError::Canceled`] when `progress` is canceled.
    pub fn find(objects: &HeapObjects<'_>, contents: &ObjectContents, set: &ObjectSet<'_>, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        let hashed = merge_sort(hashed_texts(objects, contents, set, progress)?, progress)?;
        let mut found = Self::default();
        let mut meter = progress.begin(hashed.len())?;
        for run in hashed.chunk_by(|one, other| (one.0, one.1) == (other.0, other.1)) {
            if run.len() > 1 {
                found.add_equal(run, objects, contents, &mut meter)?;
            }
            meter.advance(run.len())?;
        }
        meter.finish();
        drop(hashed);
        found.groups.sort_unstable_by_key(|group| (Reverse(group.wasted_bytes), group.first.get()));
        Ok(found)
    }

    /// Returns how many bytes of memory [`Self::find`] needs at most for `text_count` strings.
    pub fn required_memory(text_count: u64) -> u64 {
        // The list is sorted into a second one. When nearly all texts are equal in pairs, the groups take the place of that.
        let for_group = to_count(size_of::<EqualTextGroup>()).div_ceil(2).saturating_add(4);
        text_count.saturating_mul(to_count(size_of::<HashedText>()).saturating_mul(2).saturating_add(for_group))
    }

    /// Returns the groups, the one that wastes the most first.
    pub fn groups(&self) -> &[EqualTextGroup] {
        &self.groups
    }

    /// Returns the numbers of the strings of `group`, one of [`Self::groups`], in the order of their addresses.
    pub fn members_of(&self, group: &EqualTextGroup) -> &[u32] {
        self.members.get(group.range.clone()).unwrap_or_default()
    }

    /// Returns the numbers of all strings that have an equal one, group by group.
    pub fn members(&self) -> &[u32] {
        &self.members
    }

    /// Returns how many bytes are wasted together.
    pub fn wasted_bytes(&self) -> u64 {
        self.groups.iter().map(|group| group.wasted_bytes).fold(0, u64::saturating_add)
    }

    /// Adds the groups of equal texts in `run`, strings with the same hash. That is one group, unless two texts have the same hash by accident.
    fn add_equal(
        &mut self,
        run: &[HashedText],
        objects: &HeapObjects<'_>,
        contents: &ObjectContents,
        meter: &mut WorkMeter<'_>,
    ) -> Result<(), HeapSnapshotError> {
        let mut rest: Vec<u32> = Vec::new();
        for (_, _, object) in run {
            push_into(&mut rest, *object)?;
        }
        while let Some(first) = rest.first().map(|object| ObjectNumber::new(*object)) {
            let text = text_of(objects, contents, first);
            let (start, mut others, mut wasted_bytes) = (self.members.len(), Vec::new(), 0_u64);
            for object in rest.iter().copied().map(ObjectNumber::new) {
                if text_of(objects, contents, object) != text {
                    push_into(&mut others, object.get())?;
                    continue;
                }
                push_into(&mut self.members, object.get())?;
                wasted_bytes = wasted_bytes.saturating_add(if object == first { 0 } else { objects.size_of(object) });
                meter.advance(text.len() / BYTES_FOR_EACH_STEP)?;
            }
            let range = start..self.members.len();
            if range.len() > 1 {
                push_into(&mut self.groups, EqualTextGroup { object_count: to_count(range.len()), range, first, wasted_bytes })?;
            } else {
                self.members.truncate(start);
            }
            rest = others;
        }
        Ok(())
    }
}

/// Returns the strings of `set` with the hashes of their texts.
fn hashed_texts(
    objects: &HeapObjects<'_>,
    contents: &ObjectContents,
    set: &ObjectSet<'_>,
    progress: &AnalysisProgress,
) -> Result<Vec<HashedText>, HeapSnapshotError> {
    let state = RandomState::new();
    let mut meter = progress.begin(set.object_count())?;
    let mut hashed = Vec::new();
    for object in set.objects() {
        if let Some(text) = contents.values_of(objects, object).and_then(|values| values.text_bytes()) {
            let hash = state.hash_one(text);
            let halves = (u32::try_from(hash >> 32).unwrap_or(0), u32::try_from(hash & u64::from(u32::MAX)).unwrap_or(0));
            push_into(&mut hashed, (halves.0, halves.1, object.get()))?;
            meter.advance(text.len() / BYTES_FOR_EACH_STEP)?;
        }
        meter.advance(1)?;
    }
    meter.finish();
    Ok(hashed)
}

/// Returns the bytes of the text of the string `object`.
fn text_of<'contents>(objects: &HeapObjects<'_>, contents: &'contents ObjectContents, object: ObjectNumber) -> &'contents [u8] {
    contents.values_of(objects, object).and_then(|values| values.text_bytes()).unwrap_or_default()
}

#[cfg(test)]
#[path = "../tests/unit/equal_texts.rs"]
mod tests;
