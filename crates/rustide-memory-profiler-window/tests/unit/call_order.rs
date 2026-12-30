//! Unit tests for [`CallOrder`].

use std::time::Duration;

use rustide_heap_snapshot::{AllocationFilter, AllocationRecord, AllocationTree, AnalysisProgress, CompiledMethod, SampledAllocation};

use crate::call_order::CallOrder;

/// Returns the merged calls of a program in which a first method calls a second one, and that calls each of two others.
pub(crate) fn calls() -> AllocationTree {
    let mut record = AllocationRecord::default();
    record.take_module(1, "Shop");
    for (key, name) in [(1, "First"), (2, "Second"), (3, "Third"), (4, "Fourth")] {
        record.take_method(&CompiledMethod { key, module_key: 1, start: key * 0x1000, length: 0x100, type_name: "Shop.Program", namespace: "Shop", name });
    }
    record.take_type(10, "Shop.Order");
    for (calls, bytes) in [(&[0x3000, 0x2000, 0x1000][..], 20), (&[0x4000, 0x2000, 0x1000][..], 10)] {
        record.take_sample(&SampledAllocation { time: Duration::ZERO, type_key: 10, thread_id: 1, calls, bytes });
    }
    let progress = AnalysisProgress::default();
    let selection = record.select(Duration::ZERO, Duration::from_secs(1), &progress).expect("nothing is wrong");
    selection.merged_calls(&AllocationFilter::default(), &progress).expect("nothing is wrong")
}

/// Returns the levels of the rows in view.
fn levels(order: &CallOrder) -> Vec<usize> {
    order.shown().iter().map(|(_, level)| *level).collect()
}

/// Covers MEMPROF-092: a single uppermost row is open, and so is what is below it up to the first place with a choice.
#[test]
fn new_when_there_is_one_way_should_open_it_up_to_the_first_choice() {
    // Arrange
    let tree = calls();

    // Act
    let order = CallOrder::new(&tree);

    // Assert
    assert_eq!(levels(&order), [0, 1, 2, 2]);
    assert!(order.shown().iter().enumerate().all(|(position, (number, _))| order.position(*number) == Some(position)));
    assert_eq!(order.parent_at(3), order.shown().get(1).map(|(number, _)| *number));
    assert_eq!(order.parent_at(0), None);
}

/// Covers MEMPROF-092: a closed row takes all rows below it out of view, opening it again brings them back, and a row without any below it does neither.
#[test]
fn toggled_when_a_row_is_closed_and_opened_should_hide_and_show_the_rows_below_it() {
    // Arrange
    let tree = calls();
    let order = CallOrder::new(&tree);
    let numbers: Vec<u32> = order.shown().iter().map(|(number, _)| *number).collect();
    let (first, last) = (numbers.first().copied().unwrap_or_default(), numbers.last().copied().unwrap_or_default());

    // Act
    let closed = order.toggled(&tree, first).expect("rows are below it");
    let opened = closed.toggled(&tree, first).expect("rows are below it");

    // Assert
    assert_eq!((levels(&closed), closed.is_open(first), closed.position(last)), (vec![0], false, None));
    assert_eq!(opened, order);
    assert_eq!((order.toggled(&tree, last), order.toggled(&tree, u32::MAX)), (None, None));
}
