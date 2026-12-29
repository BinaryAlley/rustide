//! The [`ObjectContents`] and [`AddressWidth`] types.

use std::{fmt, ops::Range};

use crate::{
    AnalysisProgress, HeapObjects, HeapSnapshotError, NumberArray, ObjectNumber, ObjectValues, SnapshotPart, TypeLayout,
    memory_room::room_for,
    numbers::{to_count, to_number, to_place},
};

/// For one in so many objects it is kept where its bytes are. The others are found from there by the sizes of those between.
const OBJECTS_FOR_EACH_START: usize = 64;

/// How many bytes an address has in a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddressWidth {
    /// In a program of 32 bits.
    Four,
    /// In a program of 64 bits.
    Eight,
}

/// The bytes of all objects of a snapshot that was made from a dump, and what they mean (MEMPROF-084).
///
/// They can hold every secret of the program, so nothing here ever shows them by itself, not even the text for people who look for errors.
pub struct ObjectContents {
    /// The bytes of the objects, one object after the other in the order of their numbers.
    bytes: NumberArray<u8>,
    /// Where the bytes of the first of each [`OBJECTS_FOR_EACH_START`] objects are.
    starts: Vec<u64>,
    /// The layout of each type, by its number.
    layouts: Vec<TypeLayout>,
    /// How long an address is.
    address_width: AddressWidth,
}

impl AddressWidth {
    /// Returns the width of `count` bytes, or `None` when no computer has it.
    pub const fn from_bytes(count: u32) -> Option<Self> {
        match count {
            4 => Some(Self::Four),
            8 => Some(Self::Eight),
            _ => None,
        }
    }

    /// Returns the count of bytes.
    pub const fn bytes(self) -> u32 {
        match self {
            Self::Four => 4,
            Self::Eight => 8,
        }
    }

    /// Returns how many bytes of an object of `size` bytes are kept: all but the address of its type and what the runtime has before it.
    pub fn kept_of(self, size: u64) -> u64 {
        size.saturating_sub(u64::from(self.bytes()).saturating_mul(2))
    }
}

impl ObjectContents {
    /// Creates the contents of `objects` from their `bytes` and the layout of each of their types.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::LengthMismatch`] when there are fewer or more bytes or layouts than the objects have, [`HeapSnapshotError::OutOfMemory`]
    /// when there is too little memory, and [`HeapSnapshotError::Canceled`] when `progress` is canceled.
    pub fn new(
        objects: &HeapObjects<'_>,
        bytes: NumberArray<u8>,
        layouts: Vec<TypeLayout>,
        address_width: AddressWidth,
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        if layouts.len() != objects.type_count() {
            return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Layouts, expected: objects.type_count(), actual: layouts.len() });
        }
        let count = objects.object_count();
        let mut starts = room_for(count.div_ceil(OBJECTS_FOR_EACH_START))?;
        let mut meter = progress.begin(count)?;
        let mut end = 0_u64;
        for place in 0..count {
            if place.is_multiple_of(OBJECTS_FOR_EACH_START) {
                starts.push(end);
            }
            end = end.saturating_add(address_width.kept_of(objects.size_of(ObjectNumber::new(to_number(place)))));
            meter.advance(1)?;
        }
        if end != to_count(bytes.len()) {
            let expected = usize::try_from(end).unwrap_or(usize::MAX);
            return Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Contents, expected, actual: bytes.len() });
        }
        meter.finish();
        Ok(Self { bytes, starts, layouts, address_width })
    }

    /// Returns the values of `object`, one of the `objects` that these contents are of.
    pub fn values_of<'contents>(&'contents self, objects: &HeapObjects<'_>, object: ObjectNumber) -> Option<ObjectValues<'contents>> {
        let layout = self.layouts.get(to_place(objects.type_of(object)?.get()))?;
        Some(ObjectValues::new(self.bytes.get(self.range_of(objects, object)?)?, layout, self.address_width))
    }

    /// Returns the bytes of all objects, to be written to a file.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Returns the layout of each type, by its number.
    pub fn layouts(&self) -> &[TypeLayout] {
        &self.layouts
    }

    /// Returns how long an address is in the program.
    pub const fn address_width(&self) -> AddressWidth {
        self.address_width
    }

    /// Returns where the bytes of `object` are.
    fn range_of(&self, objects: &HeapObjects<'_>, object: ObjectNumber) -> Option<Range<usize>> {
        let place = to_place(object.get());
        let known = place / OBJECTS_FOR_EACH_START;
        let first = to_number(known.saturating_mul(OBJECTS_FOR_EACH_START));
        let before = (first..object.get()).map(|other| self.address_width.kept_of(objects.size_of(ObjectNumber::new(other))));
        let start = before.fold(*self.starts.get(known)?, u64::saturating_add);
        let end = start.saturating_add(self.address_width.kept_of(objects.size_of(object)));
        Some(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
    }
}

impl fmt::Debug for ObjectContents {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut contents = formatter.debug_struct("ObjectContents");
        contents.field("byte_count", &self.bytes.len()).field("type_count", &self.layouts.len()).finish_non_exhaustive()
    }
}

#[cfg(test)]
#[path = "../tests/unit/object_contents.rs"]
mod tests;
