//! What the list of the tab Events shows (DIAGTOOLS-070 to DIAGTOOLS-072).

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{CellTone, ColumnListContent, ColumnWidth, ListCell, ListColumn};

use crate::{event_column::EventColumn, event_rows::EventRows};

/// The link below the selected event.
const LINK: &str = "Go to Source Code";

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn event_list_content(metrics: &ThemeMetrics) -> ColumnListContent<EventRows> {
    let list_column = |column: EventColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: ColumnWidth::Fixed(match column {
            EventColumn::Mark => metrics.diagnostic_mark_column_width,
            EventColumn::Event => metrics.diagnostic_event_column_width,
            EventColumn::Time => metrics.diagnostic_time_column_width,
            EventColumn::Duration => metrics.diagnostic_duration_column_width,
            EventColumn::Thread => metrics.diagnostic_thread_column_width,
        }),
        has_tooltip: true,
    };
    ColumnListContent {
        columns: EventColumn::ALL.map(list_column).to_vec(),
        cells: |rows, position| EventColumn::ALL.map(|column| cell(rows, position, column)).to_vec(),
        full_text: |rows, position, id| {
            let column = EventColumn::ALL.into_iter().find(|column| column.id() == id)?;
            let event = rows.event(position).filter(|_| !rows.is_link(position))?;
            Some(event.text(column).into())
        },
    }
}

/// Returns the cell of the row at `position` in `column`.
fn cell(rows: &EventRows, position: usize, column: EventColumn) -> ListCell {
    let Some(event) = rows.event(position) else { return ListCell::text("") };
    match (column, rows.is_link(position)) {
        (EventColumn::Event, true) => ListCell::text(LINK).with_tone(CellTone::Link),
        (EventColumn::Event, false) => ListCell::text(&event.title()).with_bold_beginning(event.kind().label().len()),
        (EventColumn::Mark, false) if rows.is_present(position) => ListCell::icon("next-statement", "The program is paused here"),
        (EventColumn::Time | EventColumn::Duration | EventColumn::Thread, false) => ListCell::text(&event.text(column)),
        (EventColumn::Mark | EventColumn::Time | EventColumn::Duration | EventColumn::Thread, _) => ListCell::text(""),
    }
}

#[cfg(test)]
#[path = "../tests/unit/event_list.rs"]
mod tests;
