//! The [`ArrivedObjects`] and [`CountedObjects`] types.

use std::sync::Arc;

use rustide_heap_snapshot::{
    AnalysisProgress, HeapGeneration, HeapObjectsBuffer, HeapSnapshotError, HeapStretch, HeapStretches, NumberGroupsBuffer, ObjectNumbering, ObjectSizesBuffer,
    TypeTotal, push_into, room_for,
};
use rustide_process_diagnostics::{HeapBlock, HeapPart, RuntimeTypeId, ToldHeap, ToldObject};

use crate::{
    HeapType, MemorySnapshotError,
    heap_types::{HeapTypes, TypeNumbers},
    kept_heap::KeptObjects,
    memory_watch::MemoryWatch,
    snapshot_budget::SnapshotReservation,
    snapshot_work::SnapshotWork,
};

/// The objects and types of a program in the order in which its runtime has told them.
#[derive(Debug)]
pub(crate) struct ArrivedObjects {
    /// The address of each object.
    addresses: Vec<u64>,
    /// Its own size.
    sizes: Vec<u64>,
    /// The number of its type.
    type_numbers: Vec<u32>,
    /// How many of the references are from it.
    reference_counts: Vec<u32>,
    /// The types.
    types: HeapTypes,
    /// How many bytes of the heap have objects.
    heap_bytes: u64,
    /// The stretches of the heap.
    stretches: Vec<HeapStretch>,
}

/// The objects of a snapshot in the order of their addresses, and what is needed to link them by their references.
#[derive(Debug)]
pub(crate) struct CountedObjects {
    /// What stays.
    pub(crate) objects: KeptObjects,
    /// Finds the objects by their addresses.
    pub(crate) numbering: ObjectNumbering,
    /// How many references each object has, in the order of their arrival.
    pub(crate) reference_counts: Vec<u32>,
    /// Finds the types by the numbers that the runtime gives them.
    pub(crate) type_numbers: TypeNumbers,
}

/// What is needed to link objects by their references.
#[derive(Debug)]
pub(crate) struct UnlinkedObjects {
    /// Finds the objects by their addresses.
    pub(crate) numbering: ObjectNumbering,
    /// How many references each object has, in the order of their arrival.
    pub(crate) reference_counts: Vec<u32>,
    /// Finds the types by the numbers that the runtime gives them.
    pub(crate) type_numbers: TypeNumbers,
}

impl CountedObjects {
    /// Returns what stays, and what is needed to link it.
    pub(crate) fn into_parts(self) -> (KeptObjects, UnlinkedObjects) {
        let Self { objects, numbering, reference_counts, type_numbers } = self;
        (objects, UnlinkedObjects { numbering, reference_counts, type_numbers })
    }
}

impl ArrivedObjects {
    /// How many bytes [`Self::read`] and [`Self::count`] need at most for each object.
    pub(crate) const BYTES_FOR_EACH_OBJECT: u64 = 56;
    /// How many bytes [`CountedObjects`] has at most for each object.
    pub(crate) const BYTES_KEPT_FOR_EACH_OBJECT: u64 = 28;

    /// Reads the objects and types from the file of `told`.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when the file cannot be read, there are too many types, the memory runs out, or `work` is canceled.
    pub(crate) fn read(told: &ToldHeap, watch: &mut MemoryWatch<'_>, work: &SnapshotWork) -> Result<Self, MemorySnapshotError> {
        let count = usize::try_from(told.object_count()).unwrap_or(usize::MAX);
        let mut arrived = Self {
            addresses: room_for(count)?,
            sizes: room_for(count)?,
            type_numbers: room_for(count)?,
            reference_counts: room_for(count)?,
            types: HeapTypes::default(),
            heap_bytes: 0,
            stretches: Vec::new(),
        };
        let mut blocks = told.open()?;
        while let Some(block) = blocks.next_block()? {
            match block {
                HeapBlock::Types(types) => {
                    for told_type in &types {
                        arrived.types.tell(told_type)?;
                        // The type itself, how it is found by its number, and its name.
                        let entry_length = size_of::<HeapType>().saturating_add(size_of::<(RuntimeTypeId, u32)>());
                        watch.note(entry_length.saturating_add(told_type.name.len()))?;
                    }
                }
                HeapBlock::Objects(objects) => {
                    arrived.take_in(&objects)?;
                    work.advance_reading(objects.len())?;
                }
                HeapBlock::Generation(told_part) => {
                    arrived.heap_bytes = arrived.heap_bytes.saturating_add(told_part.length);
                    let stretch = HeapStretch { start: told_part.start.get(), length: told_part.length, generation: generation_of(told_part.part) };
                    push_into(&mut arrived.stretches, stretch)?;
                    watch.note(size_of::<HeapStretch>())?;
                }
                HeapBlock::References(_) | HeapBlock::Roots(_) | HeapBlock::StaticFields(_) | HeapBlock::WeakPairs(_) => work.check()?,
            }
        }
        Ok(arrived)
    }

    /// Puts the objects in the order of their addresses and counts those of each type. The snapshot has the room of `reservation`.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when what has arrived contradicts itself, or `progress` is canceled.
    pub(crate) fn count(self, reservation: SnapshotReservation, progress: &AnalysisProgress) -> Result<CountedObjects, HeapSnapshotError> {
        // Each array is given back as soon as the next one has taken its place.
        let numbering = ObjectNumbering::new(&self.addresses, progress)?;
        drop(self.addresses);
        let type_numbers = numbering.in_order(&self.type_numbers, progress)?;
        drop(self.type_numbers);
        let ordered_sizes = numbering.in_order(&self.sizes, progress)?;
        drop(self.sizes);
        let sizes = ObjectSizesBuffer::new(&ordered_sizes, progress)?;
        drop(ordered_sizes);
        let type_count = self.types.count();
        let objects = HeapObjectsBuffer::new(numbering.shared_addresses(), type_numbers, sizes, type_count, progress)?;
        let totals = TypeTotal::of_all(&objects.as_objects(), progress)?;
        let by_type = NumberGroupsBuffer::by_key(objects.types(), type_count, progress)?;
        let (types, numbers_of_types) = self.types.into_parts();
        let total = TypeTotal::sum(&totals);
        let objects = KeptObjects {
            objects,
            types,
            totals,
            total,
            by_type,
            heap_bytes: self.heap_bytes,
            stretches: HeapStretches::new(self.stretches),
            reservation: Arc::new(reservation),
            contents: None,
        };
        Ok(CountedObjects { objects, numbering, reference_counts: self.reference_counts, type_numbers: numbers_of_types })
    }

    /// Takes in the next `objects`.
    fn take_in(&mut self, objects: &[ToldObject]) -> Result<(), HeapSnapshotError> {
        for object in objects {
            self.addresses.push(object.address.get());
            self.sizes.push(object.size);
            self.type_numbers.push(self.types.number_of(object.type_id)?);
            // One object cannot have more references than all together may, so a number that is cut contradicts the rest.
            self.reference_counts.push(u32::try_from(object.reference_count).unwrap_or(u32::MAX));
        }
        Ok(())
    }
}

/// Returns the part of the heap that a runtime calls `part`.
const fn generation_of(part: HeapPart) -> HeapGeneration {
    match part {
        HeapPart::Generation0 => HeapGeneration::Generation0,
        HeapPart::Generation1 => HeapGeneration::Generation1,
        HeapPart::Generation2 => HeapGeneration::Generation2,
        HeapPart::Large => HeapGeneration::Large,
        HeapPart::Pinned => HeapGeneration::Pinned,
        HeapPart::Unknown(_) => HeapGeneration::Other,
    }
}
