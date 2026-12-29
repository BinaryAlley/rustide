//! The [`ArrivedLinks`] type.

use rustide_heap_snapshot::{
    AnalysisProgress, ArrivedReferences, HeapRoot, HeapRoots, HeapSnapshotError, NumberGroupsBuffer, ObjectNumber, ObjectNumbering, ObjectSet, RootDistances,
    RootKind, push_into, room_for,
};
use rustide_process_diagnostics::{HeapBlock, ObjectAddress, ToldHeap, ToldRoot, ToldRootKind, ToldStaticField};

use crate::{
    HeapStaticField, MemorySnapshotError,
    heap_types::TypeNumbers,
    kept_heap::{KeptLinks, KeptObjects},
    memory_watch::MemoryWatch,
    shown_program_name,
    snapshot_work::SnapshotWork,
};

/// What refers to the objects of a snapshot, as the runtime has told it.
#[derive(Debug, Default)]
pub(crate) struct ArrivedLinks {
    /// The addresses to which the references lead, in the order of the objects that they are from.
    targets: Vec<u64>,
    /// The keys and values of weak tables.
    pairs: Vec<(u64, u64)>,
    /// The roots.
    roots: Vec<HeapRoot>,
    /// The objects that a root keeps at their addresses.
    pinned: Vec<ObjectNumber>,
    /// The static fields, by the numbers that their roots have.
    static_fields: Vec<HeapStaticField>,
    /// How many roots were left out because they lead to no object.
    lost_root_count: u64,
}

impl ArrivedLinks {
    /// How many bytes they need at most for each object, apart from what is known of the objects.
    pub(crate) const BYTES_FOR_EACH_OBJECT: u64 = 8;
    /// How many bytes [`Self::read`] and [`Self::link`] need at most for each reference.
    pub(crate) const BYTES_FOR_EACH_REFERENCE: u64 = 12;

    /// Reads from the file of `told` what refers to `objects`, which `numbering` finds by their addresses, and their types by `type_numbers`.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when the file cannot be read, the memory runs out, or `work` is canceled.
    pub(crate) fn read(
        told: &ToldHeap,
        objects: &KeptObjects,
        numbering: &ObjectNumbering,
        type_numbers: &TypeNumbers,
        watch: &mut MemoryWatch<'_>,
        work: &SnapshotWork,
    ) -> Result<Self, MemorySnapshotError> {
        let count = usize::try_from(told.reference_count()).unwrap_or(usize::MAX);
        let mut arrived = Self { targets: room_for(count)?, ..Self::default() };
        let mut blocks = told.open()?;
        while let Some(block) = blocks.next_block()? {
            match block {
                HeapBlock::References(targets) => {
                    arrived.targets.extend(targets.iter().map(|target| target.get()));
                    work.advance_reading(targets.len())?;
                }
                HeapBlock::WeakPairs(pairs) => {
                    for pair in &pairs {
                        push_into(&mut arrived.pairs, (pair.key.get(), pair.value.get()))?;
                    }
                    watch.note(size_of_val(&*pairs))?;
                }
                HeapBlock::Roots(roots) => {
                    for root in &roots {
                        arrived.take_in_root(root, objects, numbering)?;
                    }
                    watch.note(size_of_val(&*roots))?;
                }
                HeapBlock::StaticFields(fields) => {
                    for field in fields {
                        watch.note(size_of::<HeapStaticField>().saturating_add(field.name.len()))?;
                        arrived.take_in_field(&field, numbering, type_numbers)?;
                    }
                }
                HeapBlock::Types(_) | HeapBlock::Objects(_) | HeapBlock::Generation(_) => work.check()?,
            }
        }
        Ok(arrived)
    }

    /// Links the objects by the references, in both directions, and finds how far each is away from a root. The objects arrived with `reference_counts` and
    /// have the numbers of `numbering`.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when what has arrived contradicts itself, or `progress` is canceled.
    pub(crate) fn link(self, numbering: ObjectNumbering, reference_counts: Vec<u32>, progress: &AnalysisProgress) -> Result<KeptLinks, HeapSnapshotError> {
        let object_count = numbering.addresses().len();
        let arrived = ArrivedReferences { counts: &reference_counts, targets: &self.targets, pairs: &self.pairs };
        let resolved = numbering.references(&arrived, progress)?;
        // From here on nobody needs the addresses, which take the most.
        drop((self.targets, self.pairs, reference_counts, numbering));
        let references: NumberGroupsBuffer = resolved.references;
        let roots = HeapRoots::new(object_count, self.roots, progress)?;
        let distances = RootDistances::work_out(&references.as_groups(), &roots, progress)?;
        let holders = references.as_groups().reversed(object_count, progress)?;
        let pinned = ObjectSet::of_chosen(object_count, self.pinned.into_iter().map(Ok))?;
        let unknown_address_count = resolved.unknown_address_count.saturating_add(self.lost_root_count);
        Ok(KeptLinks { references, holders, roots, pinned, static_fields: self.static_fields, distances: distances.into(), unknown_address_count })
    }

    /// Takes in `root`, unless it holds nothing.
    fn take_in_root(&mut self, root: &ToldRoot, objects: &KeptObjects, numbering: &ObjectNumbering) -> Result<(), HeapSnapshotError> {
        let object = if root.is_interior { objects.objects.as_objects().object_around(root.object.get()) } else { numbering.object_at(root.object.get()) };
        let kind = kind_of(root);
        if let Some(found) = object.filter(|_| root.is_pinning) {
            push_into(&mut self.pinned, found)?;
        }
        if kind.holds() {
            self.push_root(root.object, object, kind, 0)?;
        }
        Ok(())
    }

    /// Takes in the static field `field`, unless it holds nothing.
    fn take_in_field(&mut self, field: &ToldStaticField, numbering: &ObjectNumbering, type_numbers: &TypeNumbers) -> Result<(), HeapSnapshotError> {
        let kind = if field.is_of_thread { RootKind::ThreadStaticField } else { RootKind::StaticField };
        let number = u32::try_from(self.static_fields.len()).unwrap_or(u32::MAX);
        if self.push_root(field.object, numbering.object_at(field.object.get()), kind, number)? {
            let known = HeapStaticField { name: shown_program_name(&field.name), type_number: type_numbers.find(field.type_id) };
            push_into(&mut self.static_fields, known)?;
        }
        Ok(())
    }

    /// Adds a root of `kind` with `number` that leads to `address`, where `object` is, and returns whether there is one. One that leads to no object is
    /// counted, but not one without an address.
    fn push_root(&mut self, address: ObjectAddress, object: Option<ObjectNumber>, kind: RootKind, number: u32) -> Result<bool, HeapSnapshotError> {
        if let Some(object) = object {
            push_into(&mut self.roots, HeapRoot { object, kind, number })?;
        } else if address.get() != 0 {
            self.lost_root_count = self.lost_root_count.saturating_add(1);
        }
        Ok(object.is_some())
    }
}

/// Returns the kind of `root` as the user sees it (MEMPROF-058).
const fn kind_of(root: &ToldRoot) -> RootKind {
    if root.is_weak {
        return RootKind::WeakHandle;
    }
    match root.kind {
        ToldRootKind::LocalVariable => RootKind::LocalVariable,
        ToldRootKind::Finalizer => RootKind::Finalizer,
        ToldRootKind::Handle if root.is_counted => RootKind::CountedHandle,
        ToldRootKind::Handle if root.is_pinning => RootKind::PinningHandle,
        ToldRootKind::Handle => RootKind::Handle,
        ToldRootKind::Other => RootKind::Other,
    }
}
