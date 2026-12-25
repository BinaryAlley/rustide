//! Integration tests for [`ObjectNumbering`].

use rustide_heap_snapshot::{
    AnalysisProgress, ArrivedReferences, DominatorTreeBuffer, HeapObjects, HeapRoot, HeapRoots, HoldingPaths, NumberGroupsBuffer, ObjectColumn, ObjectNumber,
    ObjectNumbering, ObjectSet, ObjectSizesBuffer, RootDistances, RootKind, SortDirection, TypeTotal,
};

#[test]
fn references_when_a_program_leaks_should_lead_from_the_type_that_retains_most_to_the_root() {
    // Arrange
    // A static field holds a cache (type 0), which holds two orders (type 1), each with a text (type 2). They arrive with the addresses mixed up.
    let progress = AnalysisProgress::default();
    let numbering = ObjectNumbering::new(&[500, 100, 400, 200, 300], &progress).expect("each address is there once");
    let arrived = ArrivedReferences { counts: &[2, 1, 1, 0, 0], targets: &[100, 400, 200, 300], pairs: &[] };

    // Act
    let references = numbering.references(&arrived, &progress).expect("the counts fit to the targets").references;

    // Assert
    let types = numbering.in_order(&[0, 1, 1, 2, 2], &progress).expect("there is a type for each object");
    let sizes = ObjectSizesBuffer::new(&numbering.in_order(&[40, 24, 24, 5_000, 6_000], &progress).expect("there is a size for each object"), &progress);
    let sizes = sizes.expect("the sizes are allowed");
    let objects = HeapObjects::new(numbering.addresses(), &types, sizes.as_sizes(), 3, &progress).expect("the arrays fit together");
    let cache = numbering.object_at(500).expect("the cache is there");
    let roots = HeapRoots::new(5, vec![HeapRoot { object: cache, kind: RootKind::StaticField, number: 0 }], &progress).expect("the cache is there");
    let holders = references.as_groups().reversed(5, &progress).expect("nobody cancels");
    let tree = DominatorTreeBuffer::work_out(&references.as_groups(), &holders.as_groups(), &roots, &sizes.as_sizes(), &progress).expect("the arrays fit");
    let totals = TypeTotal::of_all(&objects, &progress).expect("nobody cancels");
    assert_eq!(totals.iter().map(|total| (total.object_count, total.bytes)).collect::<Vec<_>>(), [(1, 40), (2, 48), (2, 11_000)]);
    assert_eq!(tree.as_tree().retained_by_type(&objects, &progress), Ok(vec![11_088, 11_048, 11_000]));

    let by_type = NumberGroupsBuffer::by_key(&types, 3, &progress).expect("the types are there");
    let texts = ObjectSet::from_range(by_type.as_groups().members_of(2));
    let sorted = ObjectColumn::RetainedSize(tree.as_tree()).sort(&texts, &objects, SortDirection::Descending, &progress).expect("nobody cancels");
    assert_eq!(sorted.iter().map(|text| objects.address_of(*text)).collect::<Vec<_>>(), [Some(300), Some(200)]);

    let distances = RootDistances::work_out(&references.as_groups(), &roots, &progress).expect("nobody cancels");
    let distances = RootDistances::new(&distances, 5, &progress).expect("they were worked out");
    let largest: ObjectNumber = sorted[0];
    let paths = HoldingPaths::find(largest, &holders.as_groups(), &roots, &tree.as_tree(), &distances, &progress).expect("nobody cancels");
    assert_eq!(paths.shared.iter().map(|object| objects.address_of(*object)).collect::<Vec<_>>(), [Some(300), Some(400), Some(500)]);
    assert_eq!((paths.ways, paths.has_more), (vec![vec![]], false));
}
