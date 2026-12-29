//! Unit tests for [`read_snapshot`] and the [`WrittenSnapshot`] that it reads.

use std::{
    borrow::Cow,
    fs,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use rustide_heap_snapshot::{
    AnalysisProgress, HeapGeneration, HeapObjectsBuffer, HeapRoot, HeapRoots, HeapStretch, HeapStretches, NumberGroupsBuffer, ObjectAddresses, ObjectNumber,
    ObjectSet, ObjectSizesBuffer, RootDistances, RootKind, TypeNumber, TypeTotal,
};
use rustide_process_diagnostics::RuntimeTypeId;
use tempfile::TempDir;

use super::read_snapshot;
use crate::{
    HeapSet, HeapStaticField, HeapType, KeptHeap, MemorySnapshotError, SnapshotFileError,
    fixtures::heap_with_contents,
    kept_heap::{KeptLinks, KeptObjects, KeptTree},
    snapshot_budget::SnapshotBudget,
    snapshot_description::{MAXIMUM_NAME_LENGTH, SnapshotDescription},
    snapshot_file::SnapshotFile,
    snapshot_part_kind::PartKind,
    written_snapshot::WrittenSnapshot,
};

/// Returns a heap whose first object, which a static field holds, refers to the second, and that to a third one with more than four gigabytes.
fn small_heap() -> KeptHeap {
    let progress = AnalysisProgress::default();
    let budget = Arc::new(SnapshotBudget::new(100, 100));
    let kind = |number: u64, name: Option<&str>| HeapType {
        id: RuntimeTypeId::new(number << 40),
        name: name.map(str::to_owned),
        is_array: number == 2,
        is_delegate: false,
        has_finalizer: number == 1,
    };
    let types = vec![kind(1, Some("Shop.Order")), kind(2, Some("Shop.Größe[]")), kind(3, None)];
    let sizes = ObjectSizesBuffer::new(&[24, 40, 5_000_000_000], &progress).expect("the sizes are usual");
    let addresses = Arc::new(ObjectAddresses::new(vec![0x1000, 0x2000, 0x3000]));
    let objects = HeapObjectsBuffer::new(addresses, vec![0, 1, 0], sizes, 3, &progress).expect("the objects fit together");
    let by_type = NumberGroupsBuffer::by_key(objects.types(), 3, &progress).expect("each type is there");
    let totals = TypeTotal::of_all(&objects.as_objects(), &progress).expect("nobody cancels");
    let total = TypeTotal::sum(&totals);
    let stretches = HeapStretches::new(vec![HeapStretch { start: 0x1000, length: 0x4000, generation: HeapGeneration::Large }]);
    let reservation = Arc::new(budget.reserve(3, 2).expect("there is room"));
    let kept = KeptObjects { objects, types, totals, total, by_type, heap_bytes: 0x4000, stretches, reservation, contents: None };
    let references = NumberGroupsBuffer { starts: vec![0, 1, 2, 2].into(), members: vec![1, 2].into() };
    let root = HeapRoot { object: ObjectNumber::new(0), kind: RootKind::StaticField, number: 0 };
    let roots = HeapRoots::new(3, vec![root], &progress).expect("the object is there");
    let distances = RootDistances::work_out(&references.as_groups(), &roots, &progress).expect("nobody cancels").into();
    let holders = references.as_groups().reversed(3, &progress).expect("nobody cancels");
    let pinned = ObjectSet::of_chosen(3, [Ok(ObjectNumber::new(1))].into_iter()).expect("the object is there");
    let static_fields = vec![HeapStaticField { name: "current".to_owned(), type_number: Some(TypeNumber::new(1)) }];
    let links = KeptLinks { references, holders, roots, pinned, static_fields, distances, unknown_address_count: 7 };
    let tree = KeptTree::work_out(&kept, &links, &progress).expect("nobody cancels");
    KeptHeap { objects: Arc::new(kept), links: Some(Arc::new(links)), tree: Some(Arc::new(tree)) }
}

/// Returns what a person sees of the small heap.
fn description() -> SnapshotDescription {
    SnapshotDescription {
        name: "Snapshot 1".to_owned(),
        program: "Shop".to_owned(),
        process_id: 42,
        program_start: Some(1_000),
        taken_at: 2_000,
        process_bytes: None,
        standstill: Some(12),
    }
}

/// Returns the file of the small heap after `change` has changed its parts, with checksums that are right.
fn file_with(change: impl FnOnce(&mut Vec<(PartKind, Cow<'_, [u8]>)>)) -> Vec<u8> {
    let heap = small_heap();
    let mut written = WrittenSnapshot::new(&heap, &description()).expect("the heap is linked");
    change(&mut written.parts);
    let append = |output: &mut Vec<u8>, bytes: &[u8]| {
        output.extend_from_slice(bytes);
        Ok(())
    };
    written.write(|_| Ok(Vec::new()), append, &AnalysisProgress::default()).expect("nobody cancels")
}

/// Returns the file of the small heap in which the part `kind` is `content`.
fn file_with_part(kind: PartKind, content: &[u8]) -> Vec<u8> {
    file_with(|parts| {
        let part = parts.iter_mut().find(|(other, _)| *other == kind).expect("the part is there");
        part.1 = Cow::Owned(content.to_vec());
    })
}

/// Writes `bytes` to a new file in `folder` and reads the snapshot in it. What was read before may still keep its file open, because it is dropped in the
/// background.
#[expect(clippy::unwrap_in_result, reason = "What fails here is no part of what the tests look at, and a test cannot go on without it.")]
fn read(folder: &Path, bytes: &[u8]) -> Result<(KeptHeap, SnapshotDescription), MemorySnapshotError> {
    static NUMBER: AtomicUsize = AtomicUsize::new(0);
    let path = folder.join(format!("read-{}.rtsnapshot", NUMBER.fetch_add(1, Ordering::Relaxed)));
    fs::write(&path, bytes).expect("the folder can be written");
    let file = Arc::new(SnapshotFile::open(&path)?);
    let budget = Arc::new(SnapshotBudget::new(100, 100));
    read_snapshot(&file, |objects, references| budget.reserve(objects, references).map(Arc::new), &AnalysisProgress::default())
}

/// Covers MEMPROF-120 and MEMPROF-123.
#[test]
fn read_snapshot_when_the_file_is_sound_should_give_the_same_heap() {
    // Arrange
    let (folder, heap) = (TempDir::new().expect("there are temporary folders"), small_heap());

    // Act
    let (read_heap, told) = read(folder.path(), &file_with(|_| {})).expect("the file is sound");

    // Assert
    assert_eq!(told, description());
    assert_eq!((read_heap.types(), read_heap.type_totals(), read_heap.total()), (heap.types(), heap.type_totals(), heap.total()));
    assert_eq!((read_heap.type_retained_sizes(), read_heap.held_bytes()), (heap.type_retained_sizes(), heap.held_bytes()));
    assert_eq!((read_heap.heap_bytes(), read_heap.unknown_address_count()), (0x4000, Some(7)));
    for object in (0..3).map(ObjectNumber::new) {
        assert_eq!((read_heap.address_of(object), read_heap.size_of(object)), (heap.address_of(object), heap.size_of(object)));
        assert_eq!((read_heap.roots_of(object), read_heap.retained_size_of(object)), (heap.roots_of(object), heap.retained_size_of(object)));
    }
    let (links, expected) = (read_heap.links.as_ref().expect("they are in the file"), heap.links.as_ref().expect("they were made"));
    assert_eq!((&links.references, &links.holders, &links.static_fields), (&expected.references, &expected.holders, &expected.static_fields));
}

/// Covers MEMPROF-125: a snapshot without retained sizes can be kept too.
#[test]
fn read_snapshot_when_there_are_no_dominators_should_give_a_heap_without_them() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let bytes = file_with(|parts| parts.retain(|(kind, _)| *kind < PartKind::Dominators));

    // Act
    let (heap, _) = read(folder.path(), &bytes).expect("the file is sound");

    // Assert
    assert_eq!(heap.held_bytes(), None);
    assert!(heap.links.is_some());
}

/// Covers MEMPROF-124: each part is refused when it contradicts the others, although its checksum is right.
#[test]
fn read_snapshot_when_a_part_contradicts_the_others_should_refuse_the_file() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let numbers = |values: &[u32]| values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<u8>>();
    let large_numbers = |values: &[u64]| values.iter().flat_map(|value| value.to_le_bytes()).collect::<Vec<u8>>();
    let cases = [
        (PartKind::Description, b"{}".to_vec()),
        (PartKind::Description, vec![b' '; 200_000]),
        (PartKind::Figures, large_numbers(&[1])),
        (PartKind::Figures, large_numbers(&[1, u64::MAX, 1])),
        // A name that is longer than all names together, and names that nobody has.
        (PartKind::Types, numbers(&[0, 1, u32::MAX, 1, 0, 2, 0, 0, 0, 3, 0, 0])),
        (PartKind::Types, numbers(&[0, 1, 1, 1, 0, 2, 0, 0, 0, 3, 0, 0])),
        (PartKind::TypeNames, vec![0xFF; 24]),
        // Addresses that do not rise, and fewer than there are objects.
        (PartKind::Addresses, large_numbers(&[0x1000, 0x1000, 0x3000])),
        (PartKind::Addresses, large_numbers(&[0x1000, 0x2000])),
        (PartKind::ObjectTypes, numbers(&[0, 9, 0])),
        (PartKind::Sizes, numbers(&[24])),
        (PartKind::LargeObjects, numbers(&[9])),
        (PartKind::LargeSizes, large_numbers(&[u64::MAX])),
        (PartKind::TypeStarts, numbers(&[0, 3, 2, 3])),
        (PartKind::TypeStarts, numbers(&[0, 1, 3, 3])),
        (PartKind::TypeMembers, numbers(&[0, 0, 1])),
        (PartKind::Stretches, large_numbers(&[0, 1, 77])),
        (PartKind::ReferenceStarts, numbers(&[0, 1, 2])),
        (PartKind::ReferenceMembers, numbers(&[1, u32::MAX])),
        // The holders of other references.
        (PartKind::HolderMembers, numbers(&[0, 0])),
        (PartKind::HolderStarts, numbers(&[0, 1, 2, 2])),
        (PartKind::Roots, numbers(&[9, 7, 0])),
        (PartKind::Roots, numbers(&[0, 99, 0])),
        (PartKind::Roots, numbers(&[0, 1, 5])),
        (PartKind::StaticFields, numbers(&[9, 7])),
        (PartKind::StaticFields, numbers(&[1, 900])),
        (PartKind::StaticFieldNames, b"currents".to_vec()),
        (PartKind::Pinned, numbers(&[3])),
        // An object that a root holds is not away from it.
        (PartKind::Distances, numbers(&[1, 2, 3])),
        (PartKind::Distances, numbers(&[0])),
        // Two objects that hold each other.
        (PartKind::Dominators, numbers(&[1, 0, 1])),
        (PartKind::TreeOrder, numbers(&[0, 1, 1])),
        (PartKind::TreeEnds, numbers(&[3, 9, 3])),
        (PartKind::RetainedSizes, large_numbers(&[u64::MAX, 1, 1])),
        (PartKind::TypeRetainedSizes, large_numbers(&[1])),
        (PartKind::TypeRetainedSizes, large_numbers(&[u64::MAX, 0, 0])),
    ];
    for (kind, content) in cases {
        // Act
        let result = read(folder.path(), &file_with_part(kind, &content));

        // Assert
        assert!(result.is_err(), "{} with {content:?}", kind.name());
    }
}

/// Covers MEMPROF-124: whatever number stands anywhere, the file is refused or can be looked at.
#[test]
fn read_snapshot_when_any_number_is_another_should_not_panic() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let heap = small_heap();
    let parts = WrittenSnapshot::new(&heap, &description()).expect("the heap is linked").parts;
    for (kind, bytes) in &parts {
        for place in (0..bytes.len() / 4).map(|place| place * 4) {
            for value in [0, 1, 0x7FFF_FFFF, u32::MAX] {
                let mut changed = bytes.to_vec();
                changed[place..place + 4].copy_from_slice(&u32::to_le_bytes(value));

                // Act
                let result = read(folder.path(), &file_with_part(*kind, &changed));

                // Assert
                if let Ok((read_heap, _)) = result {
                    for object in (0..4).map(ObjectNumber::new) {
                        let paths = read_heap.what_holds(object, &AnalysisProgress::default());
                        assert!(paths.is_ok() || object.get() == 3, "{} at {place}", kind.name());
                    }
                }
            }
        }
    }
}

/// Covers MEMPROF-124.
#[test]
fn read_snapshot_when_a_required_part_is_missing_should_name_it() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    for missing in PartKind::ALL.into_iter().filter(|kind| *kind != PartKind::Dominators) {
        // Act
        let result = read(folder.path(), &file_with(|parts| parts.retain(|(kind, _)| *kind != missing)));

        // Assert
        assert_eq!(result.map(drop), Err(SnapshotFileError::Missing { part: missing.name() }.into()));
    }
}

/// Covers MEMPROF-124: the room of all snapshots together is asked for before anything is read into memory.
#[test]
fn read_snapshot_when_there_is_no_room_for_it_should_refuse_the_file() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let path = folder.path().join("large.rtsnapshot");
    fs::write(&path, file_with(|_| {})).expect("the folder can be written");
    let file = Arc::new(SnapshotFile::open(&path).expect("the file is there"));
    let budget = Arc::new(SnapshotBudget::new(2, 100));

    // Act
    let result = read_snapshot(&file, |objects, references| budget.reserve(objects, references).map(Arc::new), &AnalysisProgress::default());

    // Assert
    assert_eq!(result.map(drop), Err(MemorySnapshotError::TooManyTogether { maximum_objects: 2, maximum_references: 100 }));
}

/// Covers MEMPROF-124 and MEMPROF-148.
#[test]
fn read_snapshot_when_a_name_is_too_long_should_refuse_the_file() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let long = SnapshotDescription { program: "n".repeat(MAXIMUM_NAME_LENGTH + 1), ..description() };
    let content = serde_json::to_vec(&long).expect("it can be written");

    // Act
    let result = read(folder.path(), &file_with_part(PartKind::Description, &content));

    // Assert
    assert_eq!(result.map(drop), Err(SnapshotFileError::NameTooLong { limit: MAXIMUM_NAME_LENGTH }.into()));
}

/// Returns the file of the heap with contents after `change` has changed its parts, with checksums that are right.
fn file_with_contents(change: impl FnOnce(&mut Vec<(PartKind, Cow<'_, [u8]>)>)) -> Vec<u8> {
    let heap = heap_with_contents();
    let mut written = WrittenSnapshot::new(&heap, &description()).expect("the heap is linked");
    change(&mut written.parts);
    let append = |output: &mut Vec<u8>, bytes: &[u8]| {
        output.extend_from_slice(bytes);
        Ok(())
    };
    written.write(|_| Ok(Vec::new()), append, &AnalysisProgress::default()).expect("nobody cancels")
}

/// Covers MEMPROF-084, MEMPROF-105 and MEMPROF-123: a file with contents has its own version, and gives the same texts, values and numbers.
#[test]
fn read_snapshot_when_the_file_has_contents_should_give_the_same_values() {
    // Arrange
    let (folder, heap) = (TempDir::new().expect("there are temporary folders"), heap_with_contents());
    let bytes = file_with_contents(|_| {});

    // Act
    let (read_heap, _) = read(folder.path(), &bytes).expect("the file is sound");

    // Assert
    assert_eq!((bytes[16], file_with(|_| {})[16]), (2, 1));
    assert_eq!((read_heap.type_totals(), read_heap.total(), read_heap.missing_bytes()), (heap.type_totals(), heap.total(), Some(3)));
    for object in (0..5).map(ObjectNumber::new) {
        let values_in = |known: &KeptHeap| {
            let values = known.values_of(object).expect("the object is there");
            (values.text(0..100), values.fields().map(|(field, value)| (field.clone(), value)).collect::<Vec<_>>())
        };
        assert_eq!(values_in(&read_heap), values_in(&heap));
    }
}

/// Covers MEMPROF-124: whatever number stands anywhere in the parts with the contents, the file is refused or its values can be looked at.
#[test]
fn read_snapshot_when_any_number_of_the_contents_is_another_should_not_panic() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    let heap = heap_with_contents();
    let parts = WrittenSnapshot::new(&heap, &description()).expect("the heap is linked").parts;
    for (kind, bytes) in parts.iter().filter(|(kind, _)| PartKind::OF_CONTENTS.contains(kind)) {
        for place in (0..bytes.len() / 4).map(|place| place * 4) {
            for value in [0, 1, 0x7FFF_FFFF, u32::MAX] {
                let file = file_with_contents(|changed| {
                    let part = changed.iter_mut().find(|(other, _)| other == kind).expect("the part is there");
                    part.1.to_mut()[place..place + 4].copy_from_slice(&u32::to_le_bytes(value));
                });

                // Act
                let result = read(folder.path(), &file);

                // Assert
                let Ok((read_heap, _)) = result else { continue };
                for object in (0..5).map(ObjectNumber::new) {
                    let text = read_heap.values_of(object).and_then(|values| values.text(0..u64::MAX));
                    assert!(text.is_none_or(|text| text.len() < 100), "{} at {place}", kind.name());
                }
                assert!(read_heap.equal_strings(&HeapSet::all(), &AnalysisProgress::default()).is_ok(), "{} at {place}", kind.name());
            }
        }
    }
}

/// Covers MEMPROF-124.
#[test]
fn read_snapshot_when_a_part_of_the_contents_is_missing_or_cut_should_refuse_the_file() {
    // Arrange
    let folder = TempDir::new().expect("there are temporary folders");
    for changed in PartKind::OF_CONTENTS {
        for is_missing in [true, false] {
            let file = file_with_contents(|parts| {
                if is_missing {
                    parts.retain(|(kind, _)| *kind != changed);
                } else {
                    let part = parts.iter_mut().find(|(kind, _)| *kind == changed).expect("the part is there");
                    let entry = usize::try_from(changed.entry_length()).expect("entries are short");
                    let length = part.1.len() - entry;
                    part.1.to_mut().truncate(length);
                }
            });

            // Act
            let result = read(folder.path(), &file);

            // Assert
            // Without the bytes themselves it is a snapshot without contents.
            assert_eq!(result.is_err(), !(is_missing && changed == PartKind::Contents), "{} {is_missing}", changed.name());
        }
    }
}
