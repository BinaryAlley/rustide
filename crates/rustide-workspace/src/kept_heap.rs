//! The [`KeptHeap`] and [`ObjectListColumn`] types.

use std::{mem, sync::Arc};

use rustide_heap_snapshot::{
    AnalysisProgress, DirectDominator, DominatorTreeBuffer, HeapObjectsBuffer, HeapRoot, HeapRoots, HeapSnapshotError, HoldingPaths, NumberGroupsBuffer,
    ObjectColumn, ObjectNumber, ObjectSet, RootDistances, RootKind, SortDirection, TypeNumber, TypeTotal,
};

use crate::{HeapStaticField, HeapType, MemoryQueryError, background_drop::drop_in_background, snapshot_budget::SnapshotReservation};

/// The heap of a program as it was at a snapshot. Clones are the same heap, and cost nothing.
///
/// It can be read as soon as the types are counted, and learns the rest later (MEMPROF-034): what needs that is `None` or [`MemoryQueryError::NotReady`] until
/// then. What returns single values returns at once. The methods with a progress go through many objects and belong on a background thread.
///
/// The last clone can be dropped anywhere, also on the UI thread: the arrays and names, which can have some gigabytes, are freed on another thread.
///
/// All names in it were chosen by the program.
#[derive(Debug, Clone)]
pub struct KeptHeap {
    /// The objects and their types.
    objects: Arc<KeptObjects>,
    /// What refers to the objects, once it is known.
    links: Option<Arc<KeptLinks>>,
    /// The dominators and the retained sizes, once they are known.
    tree: Option<Arc<KeptTree>>,
}

/// The objects of a snapshot and their types.
#[derive(Debug)]
pub(crate) struct KeptObjects {
    /// The objects.
    pub(crate) objects: HeapObjectsBuffer,
    /// The types by their numbers.
    pub(crate) types: Vec<HeapType>,
    /// How many objects of each type there are.
    pub(crate) totals: Vec<TypeTotal>,
    /// How many there are of all types together, which is shown again and again.
    pub(crate) total: TypeTotal,
    /// The objects of each type.
    pub(crate) by_type: NumberGroupsBuffer,
    /// How many bytes of the heap have objects.
    pub(crate) heap_bytes: u64,
    /// The room that the snapshot takes of what all may have together.
    #[expect(dead_code, reason = "it is only held, and gives the room back when it is dropped")]
    pub(crate) reservation: SnapshotReservation,
}

/// What refers to the objects of a snapshot.
#[derive(Debug)]
pub(crate) struct KeptLinks {
    /// The objects that refer to each object.
    pub(crate) holders: NumberGroupsBuffer,
    /// The roots.
    pub(crate) roots: HeapRoots,
    /// The static fields, by the numbers of their roots.
    pub(crate) static_fields: Vec<HeapStaticField>,
    /// How far each object is away from a root.
    pub(crate) distances: Vec<u32>,
    /// How many references and roots lead to no object.
    pub(crate) unknown_address_count: u64,
}

/// What each object of a snapshot holds alone.
#[derive(Debug)]
pub(crate) struct KeptTree {
    /// The dominators and the retained sizes.
    tree: DominatorTreeBuffer,
    /// The retained size of each type.
    retained_by_type: Vec<u64>,
    /// How many bytes have the objects that anything holds.
    held_bytes: u64,
}

/// What a list of objects of a snapshot is sorted by (MEMPROF-055).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObjectListColumn {
    /// The address.
    Address,
    /// The own size.
    Size,
    /// The retained size.
    RetainedSize,
}

impl KeptHeap {
    /// Creates the heap with `objects`, of which nothing else is known yet.
    pub(crate) const fn new(objects: Arc<KeptObjects>) -> Self {
        Self { objects, links: None, tree: None }
    }

    /// Adds what refers to the objects.
    pub(crate) fn add_links(&mut self, links: Arc<KeptLinks>) {
        self.links = Some(links);
    }

    /// Adds the dominators and the retained sizes.
    pub(crate) fn add_tree(&mut self, tree: Arc<KeptTree>) {
        self.tree = Some(tree);
    }

    /// Returns the types by their numbers. There can be some without objects.
    pub fn types(&self) -> &[HeapType] {
        &self.objects.types
    }

    /// Returns the type `number`.
    pub fn type_at(&self, number: TypeNumber) -> Option<&HeapType> {
        self.objects.types.get(usize::try_from(number.get()).ok()?)
    }

    /// Returns how many objects each type has, by its number, and how many bytes they take themselves.
    pub fn type_totals(&self) -> &[TypeTotal] {
        &self.objects.totals
    }

    /// Returns the retained size of each type by its number (MEMPROF-051), once it is known.
    pub fn type_retained_sizes(&self) -> Option<&[u64]> {
        self.tree.as_ref().map(|tree| tree.retained_by_type.as_slice())
    }

    /// Returns how many bytes the objects have that anything holds, which is what all types retain together (MEMPROF-050), once it is known.
    pub fn held_bytes(&self) -> Option<u64> {
        self.tree.as_ref().map(|tree| tree.held_bytes)
    }

    /// Returns how many objects there are and how many bytes they take.
    pub fn total(&self) -> TypeTotal {
        self.objects.total
    }

    /// Returns how many bytes of the heap have objects, as the runtime tells it.
    pub fn heap_bytes(&self) -> u64 {
        self.objects.heap_bytes
    }

    /// Returns the address of `object`.
    pub fn address_of(&self, object: ObjectNumber) -> Option<u64> {
        self.objects.objects.as_objects().address_of(object)
    }

    /// Returns the type of `object`.
    pub fn type_of(&self, object: ObjectNumber) -> Option<TypeNumber> {
        self.objects.objects.as_objects().type_of(object)
    }

    /// Returns the own size of `object` in bytes; 0 when it is not there.
    pub fn size_of(&self, object: ObjectNumber) -> u64 {
        self.objects.objects.as_objects().size_of(object)
    }

    /// Returns the retained size of `object` in bytes, once it is known.
    pub fn retained_size_of(&self, object: ObjectNumber) -> Option<u64> {
        self.tree.as_ref().map(|tree| tree.tree.as_tree().retained_size(object))
    }

    /// Returns the object that begins at `address`.
    pub fn object_at(&self, address: u64) -> Option<ObjectNumber> {
        self.objects.objects.as_objects().object_at(address)
    }

    /// Returns the roots that hold `object`, in the order of their kinds, once they are known.
    pub fn roots_of(&self, object: ObjectNumber) -> Option<&[HeapRoot]> {
        self.links.as_ref().map(|links| links.roots.roots_of(object))
    }

    /// Returns the static field that `root` is, when it is one.
    pub fn static_field_of(&self, root: &HeapRoot) -> Option<&HeapStaticField> {
        let is_field = matches!(root.kind, RootKind::StaticField | RootKind::ThreadStaticField);
        let fields = &self.links.as_ref().filter(|_| is_field)?.static_fields;
        fields.get(usize::try_from(root.number).ok()?)
    }

    /// Returns how many references and roots were left out because they lead to no object (MEMPROF-124), once it is known.
    pub fn unknown_address_count(&self) -> Option<u64> {
        self.links.as_ref().map(|links| links.unknown_address_count)
    }

    /// Returns the objects of the type `number`, sorted by `column` in `direction` (MEMPROF-055). Equal ones are in the order of their addresses.
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] when they are to be sorted by retained sizes that are not known, and [`MemoryQueryError::Analysis`] when
    /// `progress` is canceled.
    pub fn objects_of_type(
        &self,
        number: TypeNumber,
        column: ObjectListColumn,
        direction: SortDirection,
        progress: &AnalysisProgress,
    ) -> Result<Vec<ObjectNumber>, MemoryQueryError> {
        let sorted_by = match column {
            ObjectListColumn::Address => ObjectColumn::Address,
            ObjectListColumn::Size => ObjectColumn::Size,
            ObjectListColumn::RetainedSize => ObjectColumn::RetainedSize(self.tree()?.tree.as_tree()),
        };
        let set = ObjectSet::from_range(self.objects.by_type.as_groups().members_of(number.get()));
        Ok(sorted_by.sort(&set, &self.objects.objects.as_objects(), direction, progress)?)
    }

    /// Finds what keeps `object` from being freed (MEMPROF-056).
    ///
    /// # Errors
    ///
    /// Returns [`MemoryQueryError::NotReady`] as long as the dominators are not known, and [`MemoryQueryError::Analysis`] when `progress` is canceled.
    pub fn what_holds(&self, object: ObjectNumber, progress: &AnalysisProgress) -> Result<HoldingPaths, MemoryQueryError> {
        let (links, tree) = (self.links.as_ref().ok_or(MemoryQueryError::NotReady)?, self.tree()?);
        let distances = RootDistances::new(&links.distances, links.distances.len(), progress)?;
        Ok(HoldingPaths::find(object, &links.holders.as_groups(), &links.roots, &tree.tree.as_tree(), &distances, progress)?)
    }

    /// Returns what is needed to work out the retained sizes, when only they are missing.
    pub(crate) fn without_tree(&self) -> Option<(Arc<KeptObjects>, Arc<KeptLinks>)> {
        let links = self.links.as_ref().filter(|_| self.tree.is_none())?;
        Some((Arc::clone(&self.objects), Arc::clone(links)))
    }

    /// Returns the dominators.
    fn tree(&self) -> Result<&KeptTree, MemoryQueryError> {
        self.tree.as_deref().ok_or(MemoryQueryError::NotReady)
    }
}

impl Drop for KeptObjects {
    fn drop(&mut self) {
        drop_in_background((mem::take(&mut self.objects), mem::take(&mut self.types), mem::take(&mut self.totals), mem::take(&mut self.by_type)));
    }
}

impl Drop for KeptLinks {
    fn drop(&mut self) {
        let arrays = (mem::take(&mut self.holders), mem::take(&mut self.roots), mem::take(&mut self.static_fields), mem::take(&mut self.distances));
        drop_in_background(arrays);
    }
}

impl Drop for KeptTree {
    fn drop(&mut self) {
        drop_in_background((mem::take(&mut self.tree), mem::take(&mut self.retained_by_type)));
    }
}

impl KeptTree {
    /// Works out what each of `objects` holds alone. `references` are the objects that each refers to.
    ///
    /// # Errors
    ///
    /// Returns a [`HeapSnapshotError`] when `progress` is canceled or there is too little memory.
    pub(crate) fn work_out(
        objects: &KeptObjects,
        links: &KeptLinks,
        references: NumberGroupsBuffer,
        progress: &AnalysisProgress,
    ) -> Result<Self, HeapSnapshotError> {
        let tree = DominatorTreeBuffer::work_out(&references.as_groups(), &links.holders.as_groups(), &links.roots, &objects.objects.sizes(), progress)?;
        drop(references);
        let (known, told) = (tree.as_tree(), objects.objects.as_objects());
        let retained_by_type = known.retained_by_type(&told, progress)?;
        // What nothing else holds alone retains itself and everything below it, so these sizes have each held object once.
        let outermost = (0_u32..).take(told.object_count()).map(ObjectNumber::new).filter(|object| known.direct_dominator(*object) == DirectDominator::Roots);
        let held_bytes = outermost.map(|object| known.retained_size(object)).fold(0, u64::saturating_add);
        Ok(Self { tree, retained_by_type, held_bytes })
    }
}
