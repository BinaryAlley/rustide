//! Unit tests for [`AllocationSelection`] and [`AllocationTree`].

use std::time::Duration;

use proptest::{collection, prelude::*};

use crate::{
    AllocationCaller, AllocationEstimate, AllocationFilter, AllocationGrouping, AllocationPart, AllocationRecord, AllocationSelection, AllocationSubject,
    AllocationTree, AnalysisProgress, CompiledMethod, HeapSnapshotError, SampledAllocation,
};

/// Where the code of `Shop.Program.Main` is.
const MAIN: u64 = 0x1000;
/// Where the code of `Shop.Cart.Add` is.
const ADD: u64 = 0x2000;
/// Where the code of `Text.Writer.Write` is, which is in another assembly.
const WRITE: u64 = 0x3000;
/// An address in the code of a method that nobody has named.
const NOWHERE: u64 = 0x9000;

/// Returns what was allocated by three methods in two threads. Of each allocation the innermost call comes first.
fn shop() -> AllocationSelection {
    let mut record = AllocationRecord::default();
    record.take_module(1, "Shop");
    record.take_module(2, "Text");
    for (key, module_key, start, type_name, namespace, name) in
        [(1, 1, MAIN, "Shop.Program", "Shop", "Main"), (2, 1, ADD, "Shop.Cart", "Shop", "Add"), (3, 2, WRITE, "Text.Writer", "Text", "Write")]
    {
        record.take_method(&CompiledMethod { key, module_key, start, length: 0x100, type_name, namespace, name });
    }
    record.take_type(10, "Shop.Order");
    record.take_type(20, "string");
    let samples: [(u64, u64, &[u64], u64); 6] = [
        (1, 10, &[ADD, MAIN], 100),
        // Another address in the same method.
        (1, 10, &[ADD + 8, MAIN], 50),
        (2, 20, &[WRITE, ADD, MAIN], 30),
        (2, 20, &[WRITE, MAIN], 7),
        (2, 20, &[NOWHERE, MAIN], 2),
        (2, 20, &[], 1),
    ];
    for (thread_id, type_key, calls, bytes) in samples {
        record.take_sample(&SampledAllocation { time: Duration::ZERO, type_key, thread_id, calls, bytes });
    }
    record.select(Duration::ZERO, Duration::from_secs(1), &AnalysisProgress::default()).expect("nothing is wrong")
}

/// Returns the names and bytes of the rows of `selection` as `grouping` and `filter` say.
fn rows<'names>(selection: &'names AllocationSelection, grouping: AllocationGrouping, filter: &AllocationFilter) -> Vec<(&'names str, u64)> {
    let rows = selection.rows(grouping, filter, &AnalysisProgress::default()).expect("nothing is wrong");
    rows.into_iter().map(|row| (selection.name(row.subject), row.estimate.bytes)).collect()
}

/// Returns the row called `name` of `selection` as something to ask about.
fn subject(selection: &AllocationSelection, grouping: AllocationGrouping, name: &str) -> AllocationSubject {
    let rows = selection.rows(grouping, &AllocationFilter::default(), &AnalysisProgress::default()).expect("nothing is wrong");
    rows.iter().map(|row| row.subject).find(|subject| selection.name(*subject) == name).expect("it was allocated")
}

/// Returns the filter for only what is about `subject`.
fn only(subject: AllocationSubject) -> AllocationFilter {
    AllocationFilter { of: Some(subject), without: Vec::new() }
}

/// Returns each row of `tree` in one line: as many dots as there are rows above it, who has called, and its total and own bytes.
fn drawn(selection: &AllocationSelection, tree: &AllocationTree) -> Vec<String> {
    let mut waiting: Vec<(usize, usize)> = tree.roots().rev().map(|place| (place, 0)).collect();
    let mut lines = Vec::new();
    while let Some((place, depth)) = waiting.pop() {
        let row = &tree.rows()[place];
        let caller = match row.caller {
            AllocationCaller::Thread(number) => format!("thread {number}"),
            AllocationCaller::Method(number) => selection.name(AllocationSubject::Method(number)).to_owned(),
        };
        lines.push(format!("{}{caller} {} {}", ".".repeat(depth), row.total.bytes, row.own.bytes));
        waiting.extend(row.children.clone().rev().map(|child| (child, depth + 1)));
    }
    lines
}

/// Covers MEMPROF-092: the types, the methods that allocated and their parts, each with the largest first.
#[test]
fn rows_when_things_are_put_together_should_add_up_and_be_sorted() {
    // Arrange
    let selection = shop();
    let all = AllocationFilter::default();

    // Act
    let types = rows(&selection, AllocationGrouping::Type, &all);
    let methods = rows(&selection, AllocationGrouping::Method, &all);
    let [by_type, by_namespace, by_assembly] =
        [AllocationPart::Type, AllocationPart::Namespace, AllocationPart::Assembly].map(|kind| rows(&selection, AllocationGrouping::Part(kind), &all));

    // Assert
    assert_eq!(types, [("Shop.Order", 150), ("string", 40)]);
    assert_eq!(methods, [("Shop.Cart.Add", 150), ("Text.Writer.Write", 37), ("unknown method", 3)], "Main has allocated nothing itself");
    assert_eq!(by_type, [("Shop.Cart", 150), ("Text.Writer", 37), ("unknown", 3)]);
    assert_eq!(by_namespace, [("Shop", 150), ("Text", 37), ("unknown", 3)]);
    assert_eq!(by_assembly, by_namespace);
}

/// Covers MEMPROF-092: what one method has allocated, and all without the parts that were taken out.
#[test]
fn rows_when_a_filter_is_there_should_count_only_what_it_lets_through() {
    // Arrange
    let selection = shop();
    let write = subject(&selection, AllocationGrouping::Method, "Text.Writer.Write");
    let shop_part = subject(&selection, AllocationGrouping::Part(AllocationPart::Assembly), "Shop");
    let without_shop = AllocationFilter { of: None, without: vec![shop_part] };

    // Act
    let of_method = rows(&selection, AllocationGrouping::Type, &only(write));
    let without_part = rows(&selection, AllocationGrouping::Type, &without_shop);
    let totals = [AllocationFilter::default(), only(shop_part), without_shop]
        .map(|filter| selection.total(&filter, &AnalysisProgress::default()).expect("nothing is wrong"));

    // Assert
    assert_eq!(of_method, [("string", 37)]);
    assert_eq!(without_part, [("string", 40)]);
    let expected = [(190, 6), (150, 2), (40, 4)].map(|(bytes, sample_count)| AllocationEstimate { bytes, sample_count });
    assert_eq!(totals, expected);
}

/// Covers MEMPROF-092: the calls from the start of each thread downwards have total and own bytes, and what was allocated at a place can be asked for.
#[test]
fn calls_when_threads_allocate_should_go_from_them_downwards() {
    // Arrange
    let selection = shop();
    let progress = AnalysisProgress::default();

    // Act
    let tree = selection.calls(&AllocationFilter::default(), &progress).expect("nothing is wrong");
    let place = tree.rows().iter().find(|row| row.own.bytes == 150).and_then(|row| row.place).expect("a place has a number");

    // Assert
    let expected = [
        "thread 1 150 0",
        ".Shop.Program.Main 150 0",
        "..Shop.Cart.Add 150 150",
        "thread 2 40 1",
        ".Shop.Program.Main 39 0",
        "..Shop.Cart.Add 30 0",
        "...Text.Writer.Write 30 30",
        "..Text.Writer.Write 7 7",
        "..unknown method 2 2",
    ];
    assert_eq!(drawn(&selection, &tree), expected);
    assert_eq!(rows(&selection, AllocationGrouping::Type, &only(AllocationSubject::Place(place))), [("Shop.Order", 150)]);
    assert!(!tree.is_cut());
}

/// Covers MEMPROF-092: the merged calls have no threads, and only what leads to the part.
#[test]
fn merged_calls_when_several_threads_call_the_same_should_put_them_together() {
    // Arrange
    let selection = shop();
    let progress = AnalysisProgress::default();
    let text_part = subject(&selection, AllocationGrouping::Part(AllocationPart::Namespace), "Text");

    // Act
    let all = selection.merged_calls(&AllocationFilter::default(), &progress).expect("nothing is wrong");
    let of_part = selection.merged_calls(&only(text_part), &progress).expect("nothing is wrong");

    // Assert
    let expected = [
        "Shop.Program.Main 189 0",
        ".Shop.Cart.Add 180 150",
        "..Text.Writer.Write 30 30",
        ".Text.Writer.Write 7 7",
        ".unknown method 2 2",
        "unknown method 1 1",
    ];
    assert_eq!(drawn(&selection, &all), expected);
    assert_eq!(drawn(&selection, &of_part), ["Shop.Program.Main 37 0", ".Shop.Cart.Add 30 0", "..Text.Writer.Write 30 30", ".Text.Writer.Write 7 7"]);
}

/// Covers MEMPROF-092: the callers of a type begin with the methods that allocated it.
#[test]
fn callers_when_a_type_is_asked_for_should_begin_with_what_allocated_it() {
    // Arrange
    let selection = shop();
    let text = subject(&selection, AllocationGrouping::Type, "string");

    // Act
    let tree = selection.callers(&only(text), &AnalysisProgress::default()).expect("nothing is wrong");

    // Assert
    let expected = [
        "Text.Writer.Write 37 37",
        ".Shop.Cart.Add 30 0",
        "..Shop.Program.Main 30 0",
        ".Shop.Program.Main 7 0",
        "unknown method 3 3",
        ".Shop.Program.Main 2 0",
    ];
    assert_eq!(drawn(&selection, &tree), expected);
}

/// Covers MEMPROF-095: collected is what was allocated less the new objects, and never less than nothing.
#[test]
fn collected_when_objects_are_still_there_should_be_the_rest() {
    // Arrange
    let selection = shop();

    // Act
    let rows = selection.collected(|key| if key == 10 { 40 } else { 1_000 }, &AnalysisProgress::default()).expect("nothing is wrong");

    // Assert
    let named = rows.iter().map(|row| (selection.name(row.subject), row.allocated.bytes, row.collected_bytes)).collect::<Vec<_>>();
    assert_eq!(named, [("Shop.Order", 150, 110), ("string", 40, 0)]);
}

/// Covers MEMPROF-091: an estimate from fewer than 10 samples is rough.
#[test]
fn is_rough_when_samples_are_few_should_hold_below_ten() {
    // Act
    let rough = [0, 9, 10, 11].map(|sample_count| AllocationEstimate { bytes: 1, sample_count }.is_rough());

    // Assert
    assert_eq!(rough, [true, true, false, false]);
}

/// Covers MEMPROF-099: every question ends when it is canceled.
#[test]
fn rows_when_canceled_should_end() {
    // Arrange
    let selection = shop();
    let (progress, all) = (AnalysisProgress::default(), AllocationFilter::default());
    progress.cancel();

    // Act
    let ends = [
        selection.rows(AllocationGrouping::Type, &all, &progress).err(),
        selection.calls(&all, &progress).err(),
        selection.merged_calls(&all, &progress).err(),
        selection.callers(&all, &progress).err(),
        selection.collected(|_| 0, &progress).err(),
        AllocationRecord::default().select(Duration::ZERO, Duration::MAX, &progress).err(),
    ];

    // Assert
    assert!(ends.iter().all(|end| *end == Some(HeapSnapshotError::Canceled)), "{ends:?}");
}

/// Covers MEMPROF-099: a number that is not of the selection is known as such, and has no name.
#[test]
fn contains_when_a_number_is_foreign_should_not_hold() {
    // Arrange
    let selection = shop();
    let foreign =
        [AllocationSubject::Type(99), AllocationSubject::Method(99), AllocationSubject::Part(AllocationPart::Assembly, 99), AllocationSubject::Place(u32::MAX)];

    // Act
    let found = foreign.map(|subject| (selection.contains(subject), selection.name(subject)));

    // Assert
    assert_eq!(found, [(false, ""); 4]);
    assert!(selection.contains(AllocationSubject::Type(1)));
}

proptest! {
    /// Covers MEMPROF-092: whatever was allocated, each view has all of it, and each row of a tree has what is below it and its own.
    #[test]
    fn rows_when_anything_was_allocated_should_always_add_up(
        samples in collection::vec((0_u64..3, 0_u64..4, collection::vec(0_u64..5, 0..6), 1_u64..1_000), 0..60),
    ) {
        // Arrange
        let mut record = AllocationRecord::default();
        for (key, name) in (1..).zip(["A", "B", "C"]) {
            let start = key * 0x100;
            record.take_method(&CompiledMethod { key, module_key: 1, start, length: 0x100, type_name: "Type", namespace: "", name });
        }
        for (thread_id, type_key, calls, bytes) in &samples {
            let calls: Vec<u64> = calls.iter().map(|call| call * 0x100 + bytes % 7).collect();
            record.take_sample(&SampledAllocation { time: Duration::ZERO, type_key: *type_key, thread_id: *thread_id, calls: &calls, bytes: *bytes });
        }
        let expected = AllocationEstimate { bytes: samples.iter().map(|sample| sample.3).sum(), sample_count: samples.iter().map(|_| 1).sum() };
        let (progress, all) = (AnalysisProgress::default(), AllocationFilter::default());

        // Act
        let selection = record.select(Duration::ZERO, Duration::MAX, &progress).expect("nothing is wrong");
        let trees = [selection.calls(&all, &progress), selection.merged_calls(&all, &progress), selection.callers(&all, &progress)];

        // Assert
        let sum = |estimates: &mut dyn Iterator<Item = AllocationEstimate>| estimates.fold(AllocationEstimate::default(), |mut sum, next| { sum += next; sum });
        for grouping in [AllocationGrouping::Type, AllocationGrouping::Method, AllocationGrouping::Part(AllocationPart::Namespace)] {
            let rows = selection.rows(grouping, &all, &progress).expect("nothing is wrong");
            prop_assert_eq!(sum(&mut rows.iter().map(|row| row.estimate)), expected);
        }
        for (tree, goes_down) in trees.into_iter().zip([true, true, false]) {
            let tree = tree.expect("nothing is wrong");
            prop_assert_eq!(sum(&mut tree.rows()[tree.roots()].iter().map(|row| row.total)), expected);
            for row in tree.rows() {
                let mut below = sum(&mut tree.rows()[row.children.clone()].iter().map(|child| child.total));
                if goes_down {
                    below += row.own;
                    prop_assert_eq!(below, row.total);
                } else {
                    prop_assert!(below.bytes <= row.total.bytes);
                }
            }
        }
    }
}
