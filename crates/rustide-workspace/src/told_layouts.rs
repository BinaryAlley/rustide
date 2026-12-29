//! Reading the places of the fields that a host has written for a dump, of which nothing is believed (MEMPROF-113, MEMPROF-124).

use std::collections::HashMap;

use rustide_heap_snapshot::{FieldKind, FieldLayout, HeapSnapshotError, ObjectShape, TypeLayout, push_into, room_for};
use rustide_process_diagnostics::RuntimeTypeId;

use crate::{HeapType, MemorySnapshotError, SnapshotDumpError, shown_program_name};

/// How many bytes a field has at least: its place, its kind and the length of its name.
const MINIMUM_FIELD_LENGTH: usize = 7;

/// Returns the layout of each of `types`, by its number, from `bytes`, the file that the host has written. A type of which the file has nothing gets a layout
/// without fields; one that is no type of the snapshot is left out.
///
/// The file has for each type its number for the runtime, its shape, the place of the first element, the length of an element and how many fields follow, each
/// with its place, its kind, and its name with its length before it.
///
/// # Errors
///
/// Returns [`SnapshotDumpError::Contradiction`] when the file makes no sense, and [`MemorySnapshotError::MemoryRefused`] when there is too little memory.
pub(crate) fn read_layouts(bytes: &[u8], types: &[HeapType]) -> Result<Vec<TypeLayout>, MemorySnapshotError> {
    let mut places: HashMap<RuntimeTypeId, usize> = HashMap::new();
    places.try_reserve(types.len()).map_err(|_| HeapSnapshotError::OutOfMemory { bytes: u64::try_from(types.len()).unwrap_or(u64::MAX) })?;
    places.extend(types.iter().zip(0..).map(|(kind, place)| (kind.id, place)));
    let mut layouts: Vec<TypeLayout> = room_for(types.len())?;
    layouts.resize_with(types.len(), TypeLayout::default);
    let mut rest = bytes;
    while !rest.is_empty() {
        let (id, layout) = next_layout(&mut rest)?;
        if let Some(slot) = places.get(&id).and_then(|place| layouts.get_mut(*place)) {
            *slot = layout;
        }
    }
    Ok(layouts)
}

/// Reads the next type from `rest`.
fn next_layout(rest: &mut &[u8]) -> Result<(RuntimeTypeId, TypeLayout), MemorySnapshotError> {
    let id = RuntimeTypeId::new(u64::from_le_bytes(next(rest)?));
    let [shape] = next(rest)?;
    let shape = ObjectShape::from_number(shape.into()).ok_or(SnapshotDumpError::Contradiction)?;
    let (first, element_length) = (next_number(rest)?, next_number(rest)?);
    let count = usize::try_from(next_number(rest)?).unwrap_or(usize::MAX);
    // Memory is taken only for fields that can be there.
    if count > rest.len() / MINIMUM_FIELD_LENGTH {
        return Err(SnapshotDumpError::Contradiction.into());
    }
    let mut fields = room_for(count)?;
    for _ in 0..count {
        push_into(&mut fields, next_field(rest)?)?;
    }
    Ok((id, TypeLayout { shape, first, element_length, fields }))
}

/// Reads the next field from `rest`.
fn next_field(rest: &mut &[u8]) -> Result<FieldLayout, MemorySnapshotError> {
    let place = next_number(rest)?;
    let [kind] = next(rest)?;
    let kind = FieldKind::from_number(kind.into()).ok_or(SnapshotDumpError::Contradiction)?;
    let length = usize::from(u16::from_le_bytes(next(rest)?));
    let (name, behind) = rest.split_at_checked(length).ok_or(SnapshotDumpError::Contradiction)?;
    *rest = behind;
    let name = str::from_utf8(name).map_err(|_| SnapshotDumpError::Contradiction)?;
    Ok(FieldLayout { place, kind, name: shown_program_name(name) })
}

/// Reads the next number of 32 bits from `rest`.
fn next_number(rest: &mut &[u8]) -> Result<u32, SnapshotDumpError> {
    next(rest).map(u32::from_le_bytes)
}

/// Reads the next `COUNT` bytes from `rest`.
fn next<const COUNT: usize>(rest: &mut &[u8]) -> Result<[u8; COUNT], SnapshotDumpError> {
    let (bytes, behind) = rest.split_first_chunk().ok_or(SnapshotDumpError::Contradiction)?;
    *rest = behind;
    Ok(*bytes)
}

#[cfg(test)]
#[path = "../tests/unit/told_layouts.rs"]
mod tests;
