//! Unit tests for what the list of a document shows of a table.

use crate::{
    numbers::{exact_size_text, size_text},
    table_cells::value_text,
    table_kind::TableColumn,
    table_rows::CellValue,
};

/// Covers MEMPROF-008: only the columns of bytes have units, also for differences, and what is not known has none.
#[test]
fn value_text_when_columns_differ_should_write_only_bytes_as_sizes() {
    // Arrange
    let cases = [
        ("bytes", TableColumn::Bytes, CellValue::Number(Some(200_056)), ["195.4 KB", "200,056 bytes"]),
        ("retained bytes", TableColumn::RetainedBytes, CellValue::Number(Some(92)), ["92 bytes", "92 bytes"]),
        ("bytes that are not known", TableColumn::RetainedBytes, CellValue::Number(None), ["…", "…"]),
        ("more bytes", TableColumn::BytesDifference, CellValue::Difference(2_048), ["+2.0 KB", "+2,048 bytes"]),
        ("fewer bytes", TableColumn::BytesDifference, CellValue::Difference(-2_048), ["-2.0 KB", "-2,048 bytes"]),
        ("a number of objects", TableColumn::ObjectsBefore, CellValue::Number(Some(200_056)), ["200,056", "200,056"]),
        ("a share", TableColumn::Bytes, CellValue::Share(125), ["12.5 %", "12.5 %"]),
    ];

    for (case, column, value, expected) in cases {
        // Act
        let texts = [value_text(&value, column, size_text), value_text(&value, column, exact_size_text)];

        // Assert
        assert_eq!(texts, expected, "case: {case}");
    }
}
