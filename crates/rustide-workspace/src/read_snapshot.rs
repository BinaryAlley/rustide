//! Reading a snapshot from its file, of which nothing is believed (MEMPROF-123, MEMPROF-124).

use std::sync::Arc;

use bytemuck::Pod;
use rustide_heap_snapshot::{
    AddressWidth, AnalysisProgress, DominatorTree, DominatorTreeBuffer, FieldKind, FieldLayout, HeapGeneration, HeapObjectsBuffer, HeapRoot, HeapRoots,
    HeapSnapshotError, HeapStretch, HeapStretches, MAXIMUM_TYPE_COUNT, NumberArray, NumberGroups, NumberGroupsBuffer, ObjectAddresses, ObjectContents,
    ObjectNumber, ObjectSet, ObjectShape, ObjectSizes, ObjectSizesBuffer, RootDistances, RootKind, SnapshotPart, TypeLayout, TypeNumber, TypeTotal, room_for,
};
use rustide_process_diagnostics::RuntimeTypeId;

use crate::{
    HeapStaticField, HeapType, KeptHeap, MemorySnapshotError, SnapshotFileError,
    kept_heap::{KeptLinks, KeptObjects, KeptTree},
    snapshot_budget::SnapshotReservation,
    snapshot_description::{SnapshotDescription, checked_name},
    snapshot_file::{SnapshotFile, numbers_in, shared_numbers},
    snapshot_file_table::SnapshotFileTable,
    snapshot_part_kind::PartKind,
    written_snapshot::{ARRAY, DELEGATE, FINALIZER, NAMED},
};

/// Reads the snapshot in `file`. Its large arrays stay there. `reserve` takes the room for as many objects and references as it has.
///
/// # Errors
///
/// Returns a [`MemorySnapshotError`] when this is no snapshot, it is damaged or contradicts itself, it is too large, or `progress` is canceled.
pub(crate) fn read_snapshot(
    file: &Arc<SnapshotFile>,
    reserve: impl FnOnce(u64, u64) -> Result<Arc<SnapshotReservation>, MemorySnapshotError>,
    progress: &AnalysisProgress,
) -> Result<(KeptHeap, SnapshotDescription), MemorySnapshotError> {
    let bytes = file.bytes();
    let table = SnapshotFileTable::read(bytes.get(..SnapshotFileTable::MAXIMUM_LENGTH).unwrap_or(bytes), u64::try_from(bytes.len()).unwrap_or(u64::MAX))?;
    table.check_parts(bytes, progress)?;
    let reader = PartReader { file, table, progress };
    let description = SnapshotDescription::read(reader.bytes(PartKind::Description)?)?;
    let [heap_bytes, held_bytes, unknown_address_count] = reader.listed(PartKind::Figures)? else {
        return Err(damaged(PartKind::Figures));
    };
    let count_of = |entry_count: usize| u64::try_from(entry_count).unwrap_or(u64::MAX);
    let (object_count, reference_count) = (reader.listed::<u32>(PartKind::ObjectTypes)?.len(), reader.listed::<u32>(PartKind::ReferenceMembers)?.len());
    let reservation = reserve(count_of(object_count), count_of(reference_count))?;
    let objects = reader.objects(*heap_bytes, reservation)?;
    let links = reader.links(&objects, *unknown_address_count)?;
    let objects = reader.add_contents(objects, &links)?;
    let tree = reader.tree(&objects, *held_bytes)?;
    Ok((KeptHeap { objects: Arc::new(objects), links: Some(Arc::new(links)), tree: tree.map(Arc::new) }, description))
}

/// Reads the parts of a file whose checksums are right.
#[derive(Debug)]
struct PartReader<'file> {
    /// The file.
    file: &'file Arc<SnapshotFile>,
    /// Where its parts are.
    table: SnapshotFileTable,
    /// Whether somebody has canceled.
    progress: &'file AnalysisProgress,
}

impl<'file> PartReader<'file> {
    /// Returns the bytes of the part `kind`.
    fn bytes(&self, kind: PartKind) -> Result<&'file [u8], MemorySnapshotError> {
        self.listed(kind)
    }

    /// Returns the entries of the part `kind`, which are read here and not kept.
    fn listed<Value: Pod>(&self, kind: PartKind) -> Result<&'file [Value], MemorySnapshotError> {
        let range = self.table.range_of(kind).ok_or_else(|| SnapshotFileError::Missing { part: kind.name() })?;
        numbers_in(self.file.bytes(), &range).ok_or_else(|| damaged(kind))
    }

    /// Returns the entries of the part `kind`, which stay in the file.
    fn shared<Value: Pod + Send + Sync>(&self, kind: PartKind) -> Result<NumberArray<Value>, MemorySnapshotError> {
        let range = self.table.range_of(kind).ok_or_else(|| SnapshotFileError::Missing { part: kind.name() })?;
        shared_numbers(self.file, range).ok_or_else(|| damaged(kind))
    }

    /// Returns numbers in groups, of which the parts `starts` and `members` have the arrays and each is below `member_count`. There have to be `group_count`.
    fn groups(&self, starts: PartKind, members: PartKind, (group_count, member_count): (usize, usize)) -> Result<NumberGroupsBuffer, MemorySnapshotError> {
        let buffer = NumberGroupsBuffer { starts: self.shared(starts)?, members: self.shared(members)? };
        let groups = NumberGroups::new(&buffer.starts, &buffer.members, member_count, self.progress)?;
        if groups.group_count() == group_count { Ok(buffer) } else { Err(damaged(starts)) }
    }

    /// Reads the types.
    fn types(&self) -> Result<Vec<HeapType>, MemorySnapshotError> {
        let (entries, mut names) = (self.listed::<[u32; 4]>(PartKind::Types)?, Names::new(self.bytes(PartKind::TypeNames)?, PartKind::TypeNames));
        if entries.len() > MAXIMUM_TYPE_COUNT {
            let count_of = |count| u64::try_from(count).unwrap_or(u64::MAX);
            let (limit, count) = (count_of(MAXIMUM_TYPE_COUNT), count_of(entries.len()));
            return Err(HeapSnapshotError::TooMany { part: SnapshotPart::Types, limit, count }.into());
        }
        let mut types = room_for(entries.len())?;
        for [first_half, second_half, name_length, flags] in entries {
            let has = |flag: u32| flags & flag != 0;
            types.push(HeapType {
                id: RuntimeTypeId::new(bytemuck::cast([*first_half, *second_half])),
                name: has(NAMED).then(|| names.next(*name_length)).transpose()?,
                is_array: has(ARRAY),
                is_delegate: has(DELEGATE),
                has_finalizer: has(FINALIZER),
            });
        }
        names.end()?;
        Ok(types)
    }

    /// Reads the objects of a heap with `heap_bytes` bytes, which take the room of `reservation`.
    fn objects(&self, heap_bytes: u64, reservation: Arc<SnapshotReservation>) -> Result<KeptObjects, MemorySnapshotError> {
        let types = self.types()?;
        let sizes = ObjectSizesBuffer {
            sizes: self.shared(PartKind::Sizes)?,
            large_objects: self.shared(PartKind::LargeObjects)?,
            large_sizes: self.shared(PartKind::LargeSizes)?,
        };
        ObjectSizes::new(&sizes.sizes, &sizes.large_objects, &sizes.large_sizes, self.progress)?;
        let addresses = Arc::new(ObjectAddresses::new(self.shared(PartKind::Addresses)?));
        let object_types: NumberArray<u32> = self.shared(PartKind::ObjectTypes)?;
        let objects = HeapObjectsBuffer::new(addresses, object_types, sizes, types.len(), self.progress)?;
        let by_type = self.groups(PartKind::TypeStarts, PartKind::TypeMembers, (types.len(), objects.types().len()))?;
        by_type.as_groups().check_keys(objects.types(), self.progress)?;
        let totals = TypeTotal::of_all(&objects.as_objects(), self.progress)?;
        let total = TypeTotal::sum(&totals);
        Ok(KeptObjects { objects, types, totals, total, by_type, heap_bytes, stretches: self.stretches()?, reservation, contents: None })
    }

    /// Reads the stretches of the heap.
    fn stretches(&self) -> Result<HeapStretches, MemorySnapshotError> {
        let entries = self.listed::<[u64; 3]>(PartKind::Stretches)?;
        let mut stretches = room_for(entries.len())?;
        for [start, length, generation] in entries {
            let known = usize::try_from(*generation).ok().and_then(|place| HeapGeneration::ALL.get(place)).ok_or_else(|| damaged(PartKind::Stretches))?;
            stretches.push(HeapStretch { start: *start, length: *length, generation: *known });
        }
        Ok(HeapStretches::new(stretches))
    }

    /// Reads what refers to `objects`, of which `unknown_address_count` references led to none.
    fn links(&self, objects: &KeptObjects, unknown_address_count: u64) -> Result<KeptLinks, MemorySnapshotError> {
        let count = objects.objects.types().len();
        let references = self.groups(PartKind::ReferenceStarts, PartKind::ReferenceMembers, (count, count))?;
        let holders = self.groups(PartKind::HolderStarts, PartKind::HolderMembers, (count, count))?;
        holders.as_groups().check_reverse_of(&references.as_groups(), self.progress)?;
        let static_fields = self.static_fields(objects.types.len())?;
        let roots = self.roots(count, static_fields.len())?;
        let distances: NumberArray<u32> = self.shared(PartKind::Distances)?;
        let checked = RootDistances::new(&distances, count, self.progress)?;
        // Every path that is drawn begins at an object that a root holds.
        if roots.held_objects().iter().any(|object| checked.distance_of(ObjectNumber::new(*object)) != Some(0)) {
            return Err(damaged(PartKind::Distances));
        }
        let pinned = self.listed::<u32>(PartKind::Pinned)?;
        if pinned.iter().any(|object| usize::try_from(*object).map_or(true, |place| place >= count)) {
            return Err(damaged(PartKind::Pinned));
        }
        let pinned = ObjectSet::of_chosen(count, pinned.iter().map(|object| Ok(ObjectNumber::new(*object))))?;
        Ok(KeptLinks { references, holders, roots, pinned, static_fields, distances, unknown_address_count })
    }

    /// Reads the roots of `object_count` objects, among them those of `field_count` static fields.
    fn roots(&self, object_count: usize, field_count: usize) -> Result<HeapRoots, MemorySnapshotError> {
        let entries = self.listed::<[u32; 3]>(PartKind::Roots)?;
        let mut roots = room_for(entries.len())?;
        for [object, kind, number] in entries {
            let kind = root_kind_of(*kind).ok_or_else(|| damaged(PartKind::Roots))?;
            let is_field = matches!(kind, RootKind::StaticField | RootKind::ThreadStaticField);
            if is_field && usize::try_from(*number).map_or(true, |place| place >= field_count) {
                return Err(damaged(PartKind::StaticFields));
            }
            roots.push(HeapRoot { object: ObjectNumber::new(*object), kind, number: *number });
        }
        Ok(HeapRoots::new(object_count, roots, self.progress)?)
    }

    /// Reads the static fields of a snapshot with `type_count` types.
    fn static_fields(&self, type_count: usize) -> Result<Vec<HeapStaticField>, MemorySnapshotError> {
        let entries = self.listed::<[u32; 2]>(PartKind::StaticFields)?;
        let mut names = Names::new(self.bytes(PartKind::StaticFieldNames)?, PartKind::StaticFieldNames);
        let mut fields = room_for(entries.len())?;
        for [kind, name_length] in entries {
            if *kind != u32::MAX && usize::try_from(*kind).map_or(true, |place| place >= type_count) {
                return Err(damaged(PartKind::StaticFields));
            }
            let type_number = (*kind != u32::MAX).then(|| TypeNumber::new(*kind));
            fields.push(HeapStaticField { name: names.next(*name_length)?, type_number });
        }
        names.end()?;
        Ok(fields)
    }

    /// Adds the texts and values to `objects`, which `links` refers to, when the file has them.
    fn add_contents(&self, objects: KeptObjects, links: &KeptLinks) -> Result<KeptObjects, MemorySnapshotError> {
        if self.table.range_of(PartKind::Contents).is_none() {
            return Ok(objects);
        }
        let [address_length, missing_bytes] = self.listed::<u64>(PartKind::ContentFigures)? else {
            return Err(damaged(PartKind::ContentFigures));
        };
        let address_width = u32::try_from(*address_length).ok().and_then(AddressWidth::from_bytes);
        let address_width = address_width.ok_or_else(|| damaged(PartKind::ContentFigures))?;
        let (bytes, layouts) = (self.shared(PartKind::Contents)?, self.layouts()?);
        let contents = ObjectContents::new(&objects.objects.as_objects(), bytes, layouts, address_width, self.progress)?;
        Ok(objects.with_contents(None, (contents, *missing_bytes), links, self.progress)?)
    }

    /// Reads where the values of the objects of each type are. Whether there are as many as types is checked with the contents.
    fn layouts(&self) -> Result<Vec<TypeLayout>, MemorySnapshotError> {
        let (entries, mut rest) = (self.listed::<[u32; 4]>(PartKind::Layouts)?, self.listed::<[u32; 3]>(PartKind::Fields)?);
        let mut names = Names::new(self.bytes(PartKind::FieldNames)?, PartKind::FieldNames);
        let mut layouts = room_for(entries.len())?;
        for [shape, first, element_length, field_count] in entries {
            let shape = ObjectShape::from_number(*shape).ok_or_else(|| damaged(PartKind::Layouts))?;
            let own = usize::try_from(*field_count).ok().and_then(|count| rest.split_at_checked(count));
            let (own, behind) = own.ok_or_else(|| damaged(PartKind::Layouts))?;
            rest = behind;
            let mut fields = room_for(own.len())?;
            for [place, kind, name_length] in own {
                let kind = FieldKind::from_number(*kind).ok_or_else(|| damaged(PartKind::Fields))?;
                fields.push(FieldLayout { place: *place, kind, name: names.next(*name_length)? });
            }
            layouts.push(TypeLayout { shape, first: *first, element_length: *element_length, fields });
        }
        names.end()?;
        if rest.is_empty() { Ok(layouts) } else { Err(damaged(PartKind::Fields)) }
    }

    /// Reads what each of `objects` holds alone, of which `held_bytes` bytes are held, or returns `None` when the file does not have it.
    fn tree(&self, objects: &KeptObjects, held_bytes: u64) -> Result<Option<KeptTree>, MemorySnapshotError> {
        if self.table.range_of(PartKind::Dominators).is_none() {
            return Ok(None);
        }
        let tree = DominatorTreeBuffer {
            dominators: self.shared(PartKind::Dominators)?,
            order: self.shared(PartKind::TreeOrder)?,
            ends: self.shared(PartKind::TreeEnds)?,
            retained_sizes: self.shared(PartKind::RetainedSizes)?,
        };
        DominatorTree::new(&tree.dominators, &tree.order, &tree.ends, &tree.retained_sizes, self.progress)?;
        if tree.dominators.len() != objects.objects.types().len() {
            return Err(damaged(PartKind::Dominators));
        }
        // Nothing retains more than there is, on which the sums over these numbers rely.
        let total = objects.total.bytes;
        if held_bytes > total {
            return Err(damaged(PartKind::Figures));
        }
        if tree.retained_sizes.iter().any(|size| *size > total) {
            return Err(damaged(PartKind::RetainedSizes));
        }
        let listed = self.listed::<u64>(PartKind::TypeRetainedSizes)?;
        if listed.len() != objects.types.len() || listed.iter().any(|size| *size > total) {
            return Err(damaged(PartKind::TypeRetainedSizes));
        }
        let mut retained_by_type = room_for(listed.len())?;
        retained_by_type.extend_from_slice(listed);
        Ok(Some(KeptTree { tree, retained_by_type, held_bytes }))
    }
}

/// Names that stand one after the other.
#[derive(Debug)]
struct Names<'file> {
    /// What was not read yet.
    rest: &'file [u8],
    /// The part that they are in.
    kind: PartKind,
}

impl<'file> Names<'file> {
    /// Creates the names in `bytes`, which are the part `kind`.
    const fn new(bytes: &'file [u8], kind: PartKind) -> Self {
        Self { rest: bytes, kind }
    }

    /// Returns the next name, which has `length` bytes.
    fn next(&mut self, length: u32) -> Result<String, MemorySnapshotError> {
        let split = usize::try_from(length).ok().and_then(|length| self.rest.split_at_checked(length));
        let (name, rest) = split.ok_or_else(|| damaged(self.kind))?;
        self.rest = rest;
        Ok(checked_name(str::from_utf8(name).map_err(|_| damaged(self.kind))?)?)
    }

    /// Checks that no bytes are left.
    fn end(&self) -> Result<(), MemorySnapshotError> {
        if self.rest.is_empty() { Ok(()) } else { Err(damaged(self.kind)) }
    }
}

/// Returns the kind of root for which `number` stands in files. A weak handle holds nothing and is in no file.
const fn root_kind_of(number: u32) -> Option<RootKind> {
    match number {
        0 => Some(RootKind::LocalVariable),
        1 => Some(RootKind::StaticField),
        2 => Some(RootKind::ThreadStaticField),
        3 => Some(RootKind::Handle),
        4 => Some(RootKind::PinningHandle),
        5 => Some(RootKind::CountedHandle),
        6 => Some(RootKind::Finalizer),
        7 => Some(RootKind::Other),
        _ => None,
    }
}

/// Returns that the part `kind` makes no sense.
const fn damaged(kind: PartKind) -> MemorySnapshotError {
    MemorySnapshotError::File { error: SnapshotFileError::Damaged { part: kind.name() } }
}

#[cfg(test)]
#[path = "../tests/unit/read_snapshot.rs"]
mod tests;
