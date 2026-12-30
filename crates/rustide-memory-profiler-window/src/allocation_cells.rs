//! What the lists of the allocations show in their columns (MEMPROF-091, MEMPROF-092, MEMPROF-095).

use rustide_heap_snapshot::{AllocationEstimate, AllocationPart};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{CellTone, ColumnListContent, ColumnWidth, ListCell, ListColumn, ListRows as _, group_digits};

use crate::{
    allocation_question::AllocationView,
    allocation_table::{AllocationRowValues, AllocationTable},
    numbers::{exact_size_text, size_text},
};

/// The column with the names.
const NAME: &str = "name";

/// The columns with the numbers.
const NUMBERS: [&str; 3] = ["bytes", "own", "collected"];

/// Returns the cells of the row at a position.
type RowCells = fn(&AllocationTable, usize) -> Vec<ListCell>;

/// Returns the columns of the answer to `view`, whose parts are of the `kind`, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn allocation_content(view: AllocationView, kind: AllocationPart, metrics: &ThemeMetrics) -> ColumnListContent<AllocationTable> {
    let number = |id, heading| ListColumn { id, heading, width: ColumnWidth::Fixed(metrics.memory_profiler_number_column_width), has_tooltip: false };
    let name = |heading| ListColumn { id: NAME, heading, width: ColumnWidth::Rest, has_tooltip: true };
    let [bytes, own, collected] = NUMBERS;
    let (columns, cells): (Vec<ListColumn>, RowCells) = match view {
        AllocationView::Types => (vec![name("Type"), number(bytes, "Bytes")], |table, position| row_cells(table, position, false)),
        AllocationView::Methods => (vec![name("Method"), number(bytes, "Bytes")], |table, position| row_cells(table, position, false)),
        AllocationView::Parts => {
            let heading = match kind {
                AllocationPart::Type => "Type of the Method",
                AllocationPart::Namespace => "Namespace",
                AllocationPart::Assembly => "Assembly",
            };
            (vec![name(heading), number(bytes, "Bytes")], |table, position| row_cells(table, position, false))
        }
        AllocationView::Calls | AllocationView::MergedCalls | AllocationView::Callers => {
            (vec![name("Method"), number(bytes, "Total Bytes"), number(own, "Own Bytes")], |table, position| row_cells(table, position, true))
        }
        AllocationView::Collected => {
            (vec![name("Type"), number(bytes, "Allocated"), number(collected, "Collected")], |table, position| row_cells(table, position, true))
        }
    };
    ColumnListContent { columns, cells, full_text: |table, position, id| if id == NAME { row_name(table, position).map(Into::into) } else { None } }
}

/// Returns the name of the row at `position`.
fn row_name(table: &AllocationTable, position: usize) -> Option<String> {
    let values = table.values(table.key_at(position)?)?;
    Some(table.name_of(&values))
}

/// Returns the cells of the row at `position`, with a second number when it `has_second` one.
fn row_cells(table: &AllocationTable, position: usize, has_second: bool) -> Vec<ListCell> {
    let Some(values) = table.key_at(position).and_then(|number| table.values(number)) else { return Vec::new() };
    let is_taken_out = table.is_taken_out(values.subject);
    let name = table.name_of(&values);
    let name = ListCell::text(&if is_taken_out { format!("{name} (taken out)") } else { name });
    let name = match table.tree_place(position) {
        Some((level, expansion)) => name.at_level(level).in_tree(expansion),
        None => name,
    };
    let second = has_second.then(|| second_cell(&values));
    let cells = [Some(name), Some(estimate_cell(values.total)), second].into_iter().flatten();
    cells.map(|cell| if is_taken_out { cell.with_tone(CellTone::Faded) } else { cell }).collect()
}

/// Returns the cell of the last column: what a method allocated itself, or what was collected of a type.
fn second_cell(values: &AllocationRowValues) -> ListCell {
    match (values.own, values.collected_bytes) {
        (Some(own), _) if own.sample_count > 0 => estimate_cell(own),
        // What was collected comes from the estimate too.
        (None, Some(bytes)) => {
            let sign = if values.total.is_rough() { "~" } else { "" };
            let text = format!("{sign}{}", size_text(bytes));
            ListCell::text(&text).aligned_right().explained(format!("About {}", exact_size_text(bytes)))
        }
        (Some(_), _) | (None, None) => ListCell::text(""),
    }
}

/// Returns the cell with `estimate`.
fn estimate_cell(estimate: AllocationEstimate) -> ListCell {
    ListCell::text(&estimate_text(estimate)).aligned_right().explained(estimate_explanation(estimate))
}

/// Returns `estimate` as a person reads it, with a sign before it when it is rough (MEMPROF-091).
pub(crate) fn estimate_text(estimate: AllocationEstimate) -> String {
    let sign = if estimate.is_rough() { "~" } else { "" };
    format!("{sign}{}", size_text(estimate.bytes))
}

/// Returns what the tooltip of `estimate` says: the exact number, and from how many samples it comes.
pub(crate) fn estimate_explanation(estimate: AllocationEstimate) -> String {
    let noun = if estimate.sample_count == 1 { "sample" } else { "samples" };
    let rough = if estimate.is_rough() { ", so this is rough" } else { "" };
    format!("About {}, from {} {noun}{rough}", exact_size_text(estimate.bytes), group_digits(&estimate.sample_count.to_string()))
}

#[cfg(test)]
#[path = "../tests/unit/allocation_cells.rs"]
mod tests;
