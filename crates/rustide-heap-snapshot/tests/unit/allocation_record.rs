//! Unit tests for [`AllocationRecord`].

use std::time::Duration;

use crate::{
    AllocationFilter, AllocationGrouping, AllocationLimit, AllocationRecord, AnalysisProgress, CompiledMethod, SampledAllocation,
    allocation_record::AllocationRecordLimits,
};

/// Limits that no test here reaches by accident.
const WIDE: AllocationRecordLimits = AllocationRecordLimits { samples: 100, places: 100, types: 100, methods: 100 };

/// Returns a sample of 10 bytes of the type `type_key` at the second `second`.
fn sample(second: u64, type_key: u64, calls: &[u64]) -> SampledAllocation<'_> {
    SampledAllocation { time: Duration::from_secs(second), type_key, thread_id: 1, calls, bytes: 10 }
}

/// Returns the method with the number `key`, whose code begins at `start`.
const fn method(key: u64, start: u64) -> CompiledMethod<'static> {
    CompiledMethod { key, module_key: 1, start, length: 0x10, type_name: "Shop.Cart", namespace: "Shop", name: "Add" }
}

/// Returns how many bytes `record` has from `start` seconds on and before `end` seconds.
fn bytes_between(record: &AllocationRecord, start: u64, end: u64) -> u64 {
    let progress = AnalysisProgress::default();
    let selection = record.select(Duration::from_secs(start), Duration::from_secs(end), &progress).expect("nothing is wrong");
    selection.total(&AllocationFilter::default(), &progress).expect("nothing is wrong").bytes
}

/// Covers MEMPROF-097: at each limit the record says which one it was, and keeps what it has.
#[test]
fn limit_when_there_is_too_much_should_say_of_what_and_keep_the_rest() {
    let cases = [
        (AllocationLimit::Samples, AllocationRecordLimits { samples: 1, ..WIDE }),
        (AllocationLimit::Places, AllocationRecordLimits { places: 2, ..WIDE }),
        (AllocationLimit::Types, AllocationRecordLimits { types: 1, ..WIDE }),
        (AllocationLimit::Methods, AllocationRecordLimits { methods: 1, ..WIDE }),
    ];

    for (limit, limits) in cases {
        // Arrange
        let mut record = AllocationRecord::with_limits(limits);
        record.take_type(1, "Shop.Order");
        record.take_sample(&sample(1, 1, &[0x1000]));
        record.take_method(&method(1, 0x1000));
        let before = record.limit();

        // Act
        record.take_method(&method(2, 0x2000));
        record.take_sample(&sample(2, 2, &[0x2000]));
        record.take_sample(&sample(3, 1, &[0x1000]));

        // Assert
        assert_eq!((before, record.limit()), (None, Some(limit)));
        assert_eq!(record.sample_count(), 1, "limit: {limit:?}");
        assert_eq!(bytes_between(&record, 0, 10), 10, "limit: {limit:?}");
        assert!(!record.has_unknown_methods(), "nobody is asked for names any more: {limit:?}");
        assert!(!limit.to_string().is_empty());
    }
}

/// Covers MEMPROF-090: a stretch has what was allocated from its start on and before its end.
#[test]
fn select_when_a_stretch_is_asked_for_should_have_only_what_is_in_it() {
    // Arrange
    let mut record = AllocationRecord::default();
    for second in [3, 1, 2, 4] {
        record.take_sample(&sample(second, 1, &[]));
    }

    // Act
    let bytes = [(1, 3), (0, 100), (5, 9), (3, 1)].map(|(start, end)| bytes_between(&record, start, end));

    // Assert
    assert_eq!(bytes, [20, 40, 0, 0]);
}

/// Covers MEMPROF-091: taking back empties the present recording and not the ones before.
#[test]
fn take_back_when_there_was_a_recording_before_should_keep_that() {
    // Arrange
    let mut record = AllocationRecord::default();
    record.begin_recording();
    record.take_sample(&sample(1, 1, &[]));
    record.begin_recording();
    record.take_sample(&sample(2, 1, &[]));

    // Act
    record.take_back();

    // Assert
    assert_eq!(record.sample_count(), 1);
    assert_eq!(bytes_between(&record, 1, 2), 10);
}

/// Covers MEMPROF-098: each compiled form of a method is the same method, and calls without a name are waited for.
#[test]
fn take_method_when_it_is_compiled_again_should_stay_one_method() {
    // Arrange
    let mut record = AllocationRecord::default();
    record.take_sample(&sample(1, 1, &[0x1000]));
    record.take_sample(&sample(1, 1, &[0x2000]));
    let was_unknown = record.has_unknown_methods();

    // Act
    record.take_method(&method(1, 0x1000));
    record.take_method(&method(1, 0x2000));
    let progress = AnalysisProgress::default();
    let selection = record.select(Duration::ZERO, Duration::MAX, &progress).expect("nothing is wrong");
    let rows = selection.rows(AllocationGrouping::Method, &AllocationFilter::default(), &progress).expect("nothing is wrong");

    // Assert
    assert!(was_unknown && !record.has_unknown_methods());
    assert_eq!(rows.iter().map(|row| (selection.name(row.subject), row.estimate.bytes)).collect::<Vec<_>>(), [("Shop.Cart.Add", 20)]);
}

/// Covers MEMPROF-097: when the runtime gives the number of a type to another one, both keep their names.
#[test]
fn take_type_when_its_number_is_used_again_should_be_another_type() {
    // Arrange
    let mut record = AllocationRecord::default();

    // Act
    for name in ["Shop.Order", "Shop.Order", "Shop.Cart"] {
        record.take_type(1, name);
        record.take_sample(&sample(1, 1, &[]));
    }
    let progress = AnalysisProgress::default();
    let selection = record.select(Duration::ZERO, Duration::MAX, &progress).expect("nothing is wrong");
    let rows = selection.rows(AllocationGrouping::Type, &AllocationFilter::default(), &progress).expect("nothing is wrong");

    // Assert
    let named = rows.iter().map(|row| (selection.name(row.subject), row.estimate.sample_count)).collect::<Vec<_>>();
    assert_eq!(named, [("Shop.Order", 2), ("Shop.Cart", 1)]);
}
