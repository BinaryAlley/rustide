//! The [`NewObjectBytes`] type.

use std::{collections::HashMap, sync::Arc};

use rustide_heap_snapshot::{ObjectComparison, TypeComparison};

use crate::KeptHeap;

/// How many bytes the new objects of each type have in the later of two compared snapshots, for what was collected between them (MEMPROF-095).
#[derive(Debug, Clone)]
pub struct NewObjectBytes {
    /// The types of the comparison.
    pub(crate) types: Arc<[TypeComparison]>,
    /// Which objects are new.
    pub(crate) objects: Arc<ObjectComparison>,
    /// The later snapshot.
    pub(crate) after: KeptHeap,
}

impl NewObjectBytes {
    /// Returns the bytes by the numbers with which the runtime names the types. There can be a million of these, so this belongs on a background thread.
    pub fn by_type(&self) -> HashMap<u64, u64> {
        let types = self.after.types();
        let mut bytes = HashMap::new();
        for (place, row) in self.types.iter().enumerate() {
            let new_type = row.type_after.and_then(|number| types.get(usize::try_from(number.get()).ok()?));
            let Some((new_type, compared)) = new_type.zip(self.objects.row(place)) else { continue };
            let entry: &mut u64 = bytes.entry(new_type.id.get()).or_default();
            *entry = entry.saturating_add(compared.new.bytes);
        }
        bytes
    }
}
