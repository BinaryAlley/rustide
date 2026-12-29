//! The [`WrittenSnapshot`] type.

use std::{borrow::Cow, io};

use rustide_heap_snapshot::{AnalysisProgress, HeapGeneration, HeapSnapshotError, ObjectNumber, RootKind, TypeNumber, room_for};

use crate::{
    HeapType, KeptHeap, MemorySnapshotError, SnapshotFileError,
    kept_contents::KeptContents,
    kept_heap::{KeptLinks, KeptObjects, KeptTree},
    snapshot_description::SnapshotDescription,
    snapshot_file_table::{SnapshotFileTable, padding_after},
    snapshot_part_kind::PartKind,
};

/// How many bytes are written at once, after which somebody can cancel.
const CHUNK_LENGTH: usize = 8 * 1024 * 1024;

/// A type has a name.
pub(crate) const NAMED: u32 = 1;
/// A type is one of arrays.
pub(crate) const ARRAY: u32 = 2;
/// A type is one of delegates.
pub(crate) const DELEGATE: u32 = 4;
/// The objects of a type have a finalizer.
pub(crate) const FINALIZER: u32 = 8;

/// The parts of a snapshot as its file has them (MEMPROF-123, ADR 0009). The large arrays are those of the heap and are not copied.
#[derive(Debug)]
pub(crate) struct WrittenSnapshot<'heap> {
    /// The parts in their order.
    pub(crate) parts: Vec<(PartKind, Cow<'heap, [u8]>)>,
}

impl<'heap> WrittenSnapshot<'heap> {
    /// Creates the parts of `heap`, which `description` is about.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when the objects of the heap are not linked yet, or there is too little memory.
    pub(crate) fn new(heap: &'heap KeptHeap, description: &SnapshotDescription) -> Result<Self, MemorySnapshotError> {
        let links = heap.links.as_deref().ok_or(SnapshotFileError::NotReady)?;
        let described = serde_json::to_vec(description).map_err(|error| SnapshotFileError::Unwritable { reason: error.to_string() })?;
        let held_bytes = heap.tree.as_ref().map_or(0, |tree| tree.held_bytes);
        let mut parts = vec![
            (PartKind::Description, Cow::Owned(described)),
            (PartKind::Figures, owned(&[heap.objects.heap_bytes, held_bytes, links.unknown_address_count])),
        ];
        add_objects(&heap.objects, &mut parts)?;
        add_links(links, &mut parts)?;
        if let Some(tree) = &heap.tree {
            add_tree(tree, &mut parts);
        }
        if let Some(kept) = &heap.objects.contents {
            add_contents(kept, &mut parts)?;
        }
        Ok(Self { parts })
    }

    /// Lets `write` have the whole file piece by piece, after `begin` was told how long it is.
    ///
    /// # Errors
    ///
    /// Returns what `begin` and `write` return, or that `progress` is canceled.
    pub(crate) fn write<Output>(
        &self,
        begin: impl FnOnce(u64) -> io::Result<Output>,
        write: impl Fn(&mut Output, &[u8]) -> io::Result<()>,
        progress: &AnalysisProgress,
    ) -> Result<Output, MemorySnapshotError> {
        let parts: Vec<(PartKind, &[u8])> = self.parts.iter().map(|(kind, bytes)| (*kind, &**bytes)).collect();
        let (beginning, length) = SnapshotFileTable::write(&parts, progress)?;
        let unwritable = |error: io::Error| SnapshotFileError::Unwritable { reason: error.to_string() };
        let mut output = begin(length).map_err(unwritable)?;
        write(&mut output, &beginning).map_err(unwritable)?;
        for (_, bytes) in parts {
            for chunk in bytes.chunks(CHUNK_LENGTH) {
                if progress.is_canceled() {
                    return Err(HeapSnapshotError::Canceled.into());
                }
                write(&mut output, chunk).map_err(unwritable)?;
            }
            write(&mut output, [0_u8; 8].get(..padding_after(bytes.len())).unwrap_or_default()).map_err(unwritable)?;
        }
        Ok(output)
    }
}

/// Adds what is known of the objects and types to `parts`.
fn add_objects<'heap>(kept: &'heap KeptObjects, parts: &mut Vec<(PartKind, Cow<'heap, [u8]>)>) -> Result<(), HeapSnapshotError> {
    let sizes = kept.objects.size_arrays();
    let mut types: Vec<[u32; 4]> = room_for(kept.types.len())?;
    types.extend(kept.types.iter().map(entry_of_type));
    let names = kept.types.iter().filter_map(|kind| kind.name.as_deref());
    let mut stretches: Vec<[u64; 3]> = room_for(kept.stretches.as_slice().len())?;
    stretches.extend(kept.stretches.as_slice().iter().map(|stretch| [stretch.start, stretch.length, number_of_generation(stretch.generation)]));
    parts.extend([
        (PartKind::Types, Cow::Owned(bytemuck::cast_slice(&types).to_vec())),
        (PartKind::TypeNames, Cow::Owned(joined(names)?)),
        (PartKind::Addresses, borrowed(kept.objects.addresses())),
        (PartKind::ObjectTypes, borrowed(kept.objects.types())),
        (PartKind::Sizes, borrowed(&sizes.sizes)),
        (PartKind::LargeObjects, borrowed(&sizes.large_objects)),
        (PartKind::LargeSizes, borrowed(&sizes.large_sizes)),
        (PartKind::TypeStarts, borrowed(&kept.by_type.starts)),
        (PartKind::TypeMembers, borrowed(&kept.by_type.members)),
        (PartKind::Stretches, Cow::Owned(bytemuck::cast_slice(&stretches).to_vec())),
    ]);
    Ok(())
}

/// Adds what refers to the objects to `parts`.
fn add_links<'heap>(links: &'heap KeptLinks, parts: &mut Vec<(PartKind, Cow<'heap, [u8]>)>) -> Result<(), HeapSnapshotError> {
    let told_roots = links.roots.as_slice();
    let mut roots: Vec<[u32; 3]> = room_for(told_roots.len())?;
    roots.extend(told_roots.iter().map(|root| [root.object.get(), number_of_root_kind(root.kind), root.number]));
    let mut fields: Vec<[u32; 2]> = room_for(links.static_fields.len())?;
    fields.extend(links.static_fields.iter().map(|field| [field.type_number.map_or(u32::MAX, TypeNumber::get), length_of(&field.name)]));
    let mut pinned: Vec<u32> = room_for(links.pinned.object_count())?;
    pinned.extend(links.pinned.objects().map(ObjectNumber::get));
    parts.extend([
        (PartKind::ReferenceStarts, borrowed(&links.references.starts)),
        (PartKind::ReferenceMembers, borrowed(&links.references.members)),
        (PartKind::HolderStarts, borrowed(&links.holders.starts)),
        (PartKind::HolderMembers, borrowed(&links.holders.members)),
        (PartKind::Roots, Cow::Owned(bytemuck::cast_slice(&roots).to_vec())),
        (PartKind::StaticFields, Cow::Owned(bytemuck::cast_slice(&fields).to_vec())),
        (PartKind::StaticFieldNames, Cow::Owned(joined(links.static_fields.iter().map(|field| field.name.as_str()))?)),
        (PartKind::Pinned, owned(&pinned)),
        (PartKind::Distances, borrowed(&links.distances)),
    ]);
    Ok(())
}

/// Adds the dominators and the retained sizes to `parts`.
fn add_tree<'heap>(kept: &'heap KeptTree, parts: &mut Vec<(PartKind, Cow<'heap, [u8]>)>) {
    parts.extend([
        (PartKind::Dominators, borrowed(&kept.tree.dominators)),
        (PartKind::TreeOrder, borrowed(&kept.tree.order)),
        (PartKind::TreeEnds, borrowed(&kept.tree.ends)),
        (PartKind::RetainedSizes, borrowed(&kept.tree.retained_sizes)),
        (PartKind::TypeRetainedSizes, borrowed(&kept.retained_by_type)),
    ]);
}

/// Adds the bytes of the objects and what they mean to `parts`.
fn add_contents<'heap>(kept: &'heap KeptContents, parts: &mut Vec<(PartKind, Cow<'heap, [u8]>)>) -> Result<(), HeapSnapshotError> {
    let layouts = kept.contents.layouts();
    let field_count = layouts.iter().map(|layout| layout.fields.len()).fold(0, usize::saturating_add);
    let (mut entries, mut fields): (Vec<[u32; 4]>, Vec<[u32; 3]>) = (room_for(layouts.len())?, room_for(field_count)?);
    for layout in layouts {
        entries.push([layout.shape.number(), layout.first, layout.element_length, u32::try_from(layout.fields.len()).unwrap_or(u32::MAX)]);
        fields.extend(layout.fields.iter().map(|field| [field.place, field.kind.number(), length_of(&field.name)]));
    }
    let names = layouts.iter().flat_map(|layout| &layout.fields).map(|field| field.name.as_str());
    parts.extend([
        (PartKind::ContentFigures, owned(&[u64::from(kept.contents.address_width().bytes()), kept.missing_bytes])),
        (PartKind::Contents, Cow::Borrowed(kept.contents.bytes())),
        (PartKind::Layouts, Cow::Owned(bytemuck::cast_slice(&entries).to_vec())),
        (PartKind::Fields, Cow::Owned(bytemuck::cast_slice(&fields).to_vec())),
        (PartKind::FieldNames, Cow::Owned(joined(names)?)),
    ]);
    Ok(())
}

/// Returns the entry of `kind`: its number for the runtime in two halves, the length of its name in bytes, and what it is.
fn entry_of_type(kind: &HeapType) -> [u32; 4] {
    let flags = [(kind.name.is_some(), NAMED), (kind.is_array, ARRAY), (kind.is_delegate, DELEGATE), (kind.has_finalizer, FINALIZER)];
    let flags = flags.into_iter().filter(|(is_set, _)| *is_set).fold(0, |sum, (_, flag)| sum | flag);
    let id: [u32; 2] = bytemuck::cast(kind.id.get());
    [id[0], id[1], kind.name.as_deref().map_or(0, length_of), flags]
}

/// Returns the number that stands for `generation` in files.
const fn number_of_generation(generation: HeapGeneration) -> u64 {
    match generation {
        HeapGeneration::Generation0 => 0,
        HeapGeneration::Generation1 => 1,
        HeapGeneration::Generation2 => 2,
        HeapGeneration::Large => 3,
        HeapGeneration::Pinned => 4,
        HeapGeneration::Other => 5,
    }
}

/// Returns the number that stands for `kind` in files.
const fn number_of_root_kind(kind: RootKind) -> u32 {
    match kind {
        RootKind::LocalVariable => 0,
        RootKind::StaticField => 1,
        RootKind::ThreadStaticField => 2,
        RootKind::Handle => 3,
        RootKind::PinningHandle => 4,
        RootKind::CountedHandle => 5,
        RootKind::Finalizer => 6,
        RootKind::Other => 7,
        RootKind::WeakHandle => 8,
    }
}

/// Returns how many bytes `name` has.
fn length_of(name: &str) -> u32 {
    u32::try_from(name.len()).unwrap_or(u32::MAX)
}

/// Returns `names` one after the other.
fn joined<'name>(names: impl Iterator<Item = &'name str> + Clone) -> Result<Vec<u8>, HeapSnapshotError> {
    let mut bytes = room_for(names.clone().map(str::len).fold(0, usize::saturating_add))?;
    for name in names {
        bytes.extend_from_slice(name.as_bytes());
    }
    Ok(bytes)
}

/// Returns the bytes of `numbers`.
fn borrowed<Value: bytemuck::NoUninit>(numbers: &[Value]) -> Cow<'_, [u8]> {
    Cow::Borrowed(bytemuck::cast_slice(numbers))
}

/// Returns a copy of the bytes of `numbers`.
fn owned<Value: bytemuck::NoUninit>(numbers: &[Value]) -> Cow<'static, [u8]> {
    Cow::Owned(bytemuck::cast_slice(numbers).to_vec())
}
