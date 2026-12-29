//! The [`HeapFields`] type.

use std::slice::ChunksExact;

use crate::{
    HeapBlock, HeapPart, ObjectAddress, RuntimeMethodId, RuntimeModuleId, RuntimeTypeId, SurvivedStretch, ToldGeneration, ToldObject, ToldRoot, ToldRootKind,
    ToldStaticField, ToldType, ToldWeakPair, address_length::AddressLength, byte_cursor::ByteCursor, heap_event::HeapBlockKind, told_type::cut_name,
    trace_end::TraceEnd,
};

/// How many bytes stand between the count and the entries of an event about static fields.
const STATIC_FIELDS_GAP: usize = 10;

/// How many bytes of stretches a runtime puts into one event at most: 63 kB less 256 bytes.
const LONGEST_SURVIVORS: usize = 63 * 1024 - 0x100;

/// Set in the flags of a type of delegates.
const IS_DELEGATE: u32 = 1;
/// Set in the flags of a type whose objects have a finalizer.
const HAS_FINALIZER: u32 = 1 << 1;
/// Set in the flags of a type of arrays.
const IS_ARRAY: u32 = 1 << 3;

/// Set in the flags of a root that keeps its object from being moved.
const IS_PINNING: u32 = 1;
/// Set in the flags of a root that does not keep its object from being collected.
const IS_WEAK: u32 = 1 << 1;
/// Set in the flags of a root that can lead into the middle of its object.
const IS_INTERIOR: u32 = 1 << 2;
/// Set in the flags of a root that only holds its object as long as it is counted as used.
const IS_COUNTED: u32 = 1 << 3;

/// Set in the flags of a static field of which each thread has its own value.
const IS_OF_THREAD: u32 = 1;

/// The fields of an event that tells about the heap, in the form that the public description of the runtime's events gives them. A newer runtime can add more
/// behind them.
///
/// Every method that reads returns [`TraceEnd::Unreadable`] when there is less than the event itself says.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeapFields<'event> {
    /// The fields.
    payload: &'event [u8],
    /// How long an address is.
    address_length: AddressLength,
}

impl<'event> HeapFields<'event> {
    /// Creates the fields `payload` of an event in a program whose addresses are as long as `address_length` says.
    pub(crate) const fn new(payload: &'event [u8], address_length: AddressLength) -> Self {
        Self { payload, address_length }
    }

    /// Reads all of them as an event of the kind `kind`.
    pub(crate) fn block(self, kind: HeapBlockKind) -> Result<HeapBlock, TraceEnd> {
        match kind {
            HeapBlockKind::Types => self.types().map(HeapBlock::Types),
            HeapBlockKind::Roots => self.roots().map(HeapBlock::Roots),
            HeapBlockKind::WeakPairs => self.weak_pairs().map(HeapBlock::WeakPairs),
            HeapBlockKind::Objects => self.numbered_entries(kind)?.1.map(|entry| self.object(entry)).collect::<Result<_, _>>().map(HeapBlock::Objects),
            HeapBlockKind::References => {
                self.numbered_entries(kind)?.1.map(|entry| self.address(&mut ByteCursor::new(entry))).collect::<Result<_, _>>().map(HeapBlock::References)
            }
            HeapBlockKind::Generation => self.generation().map(HeapBlock::Generation),
            HeapBlockKind::StaticFields => self.static_fields().map(HeapBlock::StaticFields),
        }
    }

    /// Reads the number of an event of the kind `kind`, one of those that are counted from 0, and returns it with its entries, which are all there.
    pub(crate) fn numbered_entries(self, kind: HeapBlockKind) -> Result<(u32, ChunksExact<'event, u8>), TraceEnd> {
        let address = self.address_length.bytes();
        let entry_length = match kind {
            // The address, and the size, the type and the count of references.
            HeapBlockKind::Objects => address + 24,
            // The address, and the number of a field that no runtime tells.
            HeapBlockKind::References => address + 4,
            // The address, the kind, the flags and where it was found.
            HeapBlockKind::Roots => address * 2 + 5,
            // The key, the value and the place of the entry.
            HeapBlockKind::WeakPairs => address * 3,
            HeapBlockKind::Types | HeapBlockKind::Generation | HeapBlockKind::StaticFields => return Err(TraceEnd::Unreadable("an event has no number")),
        };
        let mut fields = ByteCursor::new(self.payload);
        let (number, count) = (fields.number()?, fields.number()?);
        // The instance of the runtime.
        fields.short()?;
        Ok((number, fields.entries(count, entry_length)?))
    }

    /// Reads an entry of an event about objects.
    pub(crate) fn object(self, entry: &[u8]) -> Result<ToldObject, TraceEnd> {
        let mut fields = ByteCursor::new(entry);
        Ok(ToldObject {
            address: self.address(&mut fields)?,
            size: fields.long()?,
            type_id: RuntimeTypeId::new(fields.long()?),
            reference_count: fields.long()?,
        })
    }

    /// Reads an event about types.
    pub(crate) fn types(self) -> Result<Vec<ToldType>, TraceEnd> {
        let mut fields = ByteCursor::new(self.payload);
        let count = fields.number()?;
        fields.short()?;
        // No room is made for more than has really arrived.
        let mut types = Vec::new();
        for _ in 0..count {
            types.push(told_type(&mut fields)?);
        }
        Ok(types)
    }

    /// Reads an event about static fields.
    pub(crate) fn static_fields(self) -> Result<Vec<ToldStaticField>, TraceEnd> {
        let mut fields = ByteCursor::new(self.payload);
        let count = fields.number()?;
        fields.bytes(STATIC_FIELDS_GAP)?;
        let mut static_fields = Vec::new();
        for _ in 0..count {
            // Where the field itself is.
            fields.long()?;
            let (object, type_id) = (ObjectAddress::new(fields.long()?), RuntimeTypeId::new(fields.long()?));
            let is_of_thread = fields.number()? & IS_OF_THREAD != 0;
            static_fields.push(ToldStaticField { object, type_id, name: cut_name(fields.text()?), is_of_thread });
        }
        Ok(static_fields)
    }

    /// Reads an event about a stretch of the heap.
    pub(crate) fn generation(self) -> Result<ToldGeneration, TraceEnd> {
        let mut fields = ByteCursor::new(self.payload);
        Ok(ToldGeneration { part: HeapPart::from_number(fields.byte()?), start: self.address(&mut fields)?, length: fields.long()? })
    }

    /// Reads an event about stretches that have survived a collection, in the form for those that were moved if `is_moved` holds. Returns its number, whether
    /// the runtime had no room for more in it, and the stretches.
    pub(crate) fn survivors(self, is_moved: bool) -> Result<(u32, bool, Vec<SurvivedStretch>), TraceEnd> {
        let entry_length = self.address_length.bytes() * if is_moved { 2 } else { 1 } + 8;
        let mut fields = ByteCursor::new(self.payload);
        let (number, count) = (fields.number()?, fields.number()?);
        // The instance of the runtime.
        fields.short()?;
        let stretch = |entry| {
            let mut entry_fields = ByteCursor::new(entry);
            let from = self.address(&mut entry_fields)?;
            let to = if is_moved { self.address(&mut entry_fields)? } else { from };
            Ok(SurvivedStretch { from, to, length: entry_fields.long()? })
        };
        let stretches = fields.entries(count, entry_length)?.map(stretch).collect::<Result<Vec<_>, _>>()?;
        // One entry less than there is room for counts as full too: a wrong yes only costs a comparison, a wrong no would show wrong numbers.
        let is_full = stretches.len().saturating_add(1) >= LONGEST_SURVIVORS / entry_length;
        Ok((number, is_full, stretches))
    }

    /// Reads an event about roots, without the local variables that hold nothing (MEMPROF-058).
    fn roots(self) -> Result<Vec<ToldRoot>, TraceEnd> {
        let (_, entries) = self.numbered_entries(HeapBlockKind::Roots)?;
        let mut roots = Vec::with_capacity(entries.len());
        for entry in entries {
            let root = self.root(entry)?;
            if root.kind != ToldRootKind::LocalVariable || root.object.get() != 0 {
                roots.push(root);
            }
        }
        Ok(roots)
    }

    /// Reads an entry of an event about roots.
    fn root(self, entry: &[u8]) -> Result<ToldRoot, TraceEnd> {
        let mut fields = ByteCursor::new(entry);
        let object = self.address(&mut fields)?;
        let kind = ToldRootKind::from_number(fields.byte()?);
        let flags = fields.number()?;
        let origin = self.address(&mut fields)?.get();
        Ok(ToldRoot {
            object,
            kind,
            is_pinning: flags & IS_PINNING != 0,
            is_weak: flags & IS_WEAK != 0,
            is_interior: flags & IS_INTERIOR != 0,
            is_counted: flags & IS_COUNTED != 0,
            method: (kind == ToldRootKind::LocalVariable && origin != 0).then(|| RuntimeMethodId::new(origin)),
        })
    }

    /// Reads an event about entries of weak tables.
    fn weak_pairs(self) -> Result<Vec<ToldWeakPair>, TraceEnd> {
        let (_, entries) = self.numbered_entries(HeapBlockKind::WeakPairs)?;
        let pair = |entry| {
            let mut fields = ByteCursor::new(entry);
            Ok(ToldWeakPair { key: self.address(&mut fields)?, value: self.address(&mut fields)? })
        };
        entries.map(pair).collect()
    }

    /// Reads an address.
    fn address(self, fields: &mut ByteCursor<'_>) -> Result<ObjectAddress, TraceEnd> {
        let value = match self.address_length {
            AddressLength::Four => u64::from(fields.number()?),
            AddressLength::Eight => fields.long()?,
        };
        Ok(ObjectAddress::new(value))
    }
}

/// Reads the next type of an event about types.
fn told_type(fields: &mut ByteCursor<'_>) -> Result<ToldType, TraceEnd> {
    let (id, module_id) = (RuntimeTypeId::new(fields.long()?), RuntimeModuleId::new(fields.long()?));
    // The number of its name in the module, which has a number for every type.
    fields.number()?;
    let flags = fields.number()?;
    // What kind of value it is.
    fields.byte()?;
    let name = cut_name(fields.text()?);
    let parameter_count = fields.number()?;
    let _parameters: ChunksExact<'_, u8> = fields.entries(parameter_count, 8)?;
    Ok(ToldType { id, module_id, name, is_array: flags & IS_ARRAY != 0, is_delegate: flags & IS_DELEGATE != 0, has_finalizer: flags & HAS_FINALIZER != 0 })
}

#[cfg(test)]
#[path = "../tests/unit/heap_fields.rs"]
mod tests;
