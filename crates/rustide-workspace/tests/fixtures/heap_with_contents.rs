//! A small heap with texts and values, for the unit tests of this crate.

use std::sync::Arc;

use rustide_heap_snapshot::{
    AnalysisProgress, HeapGeneration, HeapRoot, HeapRoots, HeapStretch, HeapStretches, NumberGroupsBuffer, ObjectNumber, ObjectSet, RootDistances, RootKind,
    TypeTotal,
    fixtures::{ContentsFixture, ContentsOfHeap, ContentsOverrides},
};
use rustide_process_diagnostics::RuntimeTypeId;
use rustide_testkit::Override;

use crate::{
    HeapType, KeptHeap,
    kept_heap::{KeptLinks, KeptObjects, KeptTree},
    snapshot_budget::SnapshotBudget,
};

/// Returns the objects of [`heap_with_contents`]: three strings, and two objects that have a number and refer to another object.
pub(crate) fn told_contents() -> ContentsOfHeap {
    let texts = ["ab", "ab", "once"].map(str::to_owned).to_vec();
    ContentsFixture::default().create_with(ContentsOverrides { texts: Override::Fixed(texts), nodes: Override::Fixed(vec![(7, 0x1000), (8, 0)]) })
}

/// Returns what [`heap_with_contents`] has without its contents.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
pub(crate) fn objects_and_links() -> (KeptObjects, KeptLinks) {
    let progress = AnalysisProgress::default();
    let kind = |number: u64, name: &str| HeapType {
        id: RuntimeTypeId::new(number),
        name: Some(name.to_owned()),
        is_array: false,
        is_delegate: false,
        has_finalizer: false,
    };
    let objects = told_contents().objects();
    let totals = TypeTotal::of_all(&objects.as_objects(), &progress).expect("nobody cancels");
    let objects = KeptObjects {
        by_type: NumberGroupsBuffer::by_key(objects.types(), 2, &progress).expect("each type is there"),
        total: TypeTotal::sum(&totals),
        totals,
        types: vec![kind(1, "System.String"), kind(2, "Shop.Order")],
        heap_bytes: 0x1000,
        stretches: HeapStretches::new(vec![HeapStretch { start: 0x1000, length: 0x1000, generation: HeapGeneration::Generation2 }]),
        reservation: Arc::new(Arc::new(SnapshotBudget::new(100, 100)).reserve(5, 1).expect("there is room")),
        contents: None,
        objects,
    };
    let references = NumberGroupsBuffer { starts: vec![0, 0, 0, 0, 1, 1].into(), members: vec![0].into() };
    let roots = [1, 3].map(|object| HeapRoot { object: ObjectNumber::new(object), kind: RootKind::Handle, number: 0 });
    let roots = HeapRoots::new(5, roots.to_vec(), &progress).expect("the objects are there");
    let distances = RootDistances::work_out(&references.as_groups(), &roots, &progress).expect("nobody cancels").into();
    let holders = references.as_groups().reversed(5, &progress).expect("nobody cancels");
    (objects, KeptLinks { references, holders, roots, pinned: ObjectSet::default(), static_fields: Vec::new(), distances, unknown_address_count: 0 })
}

/// Returns a heap as one from a dump is. The strings 0 and 1 have the same text; handles hold the string 1 and the object 3, which refers to the string 0 by
/// its field `Next`. Nothing holds the string 2 and the object 4. Three bytes were missing in the dump.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
pub(crate) fn heap_with_contents() -> KeptHeap {
    let progress = AnalysisProgress::default();
    let (objects, links) = objects_and_links();
    let objects = objects.with_contents(None, (told_contents().contents(), 3), &links, &progress).expect("nobody cancels");
    let tree = KeptTree::work_out(&objects, &links, &progress).expect("nobody cancels");
    KeptHeap { objects: Arc::new(objects), links: Some(Arc::new(links)), tree: Some(Arc::new(tree)) }
}
