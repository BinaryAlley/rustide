//! Unit tests for [`ShownTable`].

use std::{collections::BTreeMap, sync::Arc};

use gpui::TestAppContext;
use rustide_heap_snapshot::HeapSnapshotError;
use rustide_workspace::{MemoryQueryError, ProfiledProgram};

use crate::{shown_table::ShownTable, table_content::TableContent};

/// Covers MEMPROF-125 and MEMPROF-130: rows that got no memory do not look as if they were still being worked out.
#[test]
fn fail_when_the_memory_for_the_rows_is_refused_should_say_so_until_there_are_some() {
    // Arrange
    let context = TestAppContext::single();
    let program = ProfiledProgram { process_id: 3, name: "Shop".to_owned(), start: None };
    let mut table = ShownTable::new(TableContent::Programs(Arc::new(BTreeMap::from([(3, program)]))));
    let error = MemoryQueryError::from(HeapSnapshotError::OutOfMemory { bytes: 12 });
    let waiting = table.message().map(str::to_owned);

    // Act
    context.update(|app| table.fail(&error, 1, app));
    let failed = table.message().map(str::to_owned);
    let rows = table.request().arrange().expect("nobody cancels");
    context.update(|app| table.finish(rows, 2, app));

    // Assert
    assert!(failed.as_ref().is_some_and(|text| text.contains("12")) && failed != waiting, "{failed:?}");
    assert_eq!((table.message(), table.is_arranging()), (None, false));
}
