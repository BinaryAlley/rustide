//! What the shared list with columns shows of the rows of each detail tab (CONTAINERS-040 to CONTAINERS-046).

use gpui::SharedString;
use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, ColumnListContent, ColumnListLook, ColumnWidth, ListCell, ListColumn, Setting};

use crate::{detail_rows::DetailRows, detail_tab::DetailTab};

/// How the user arranged the columns of all tables (CONTAINERS-046).
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "containers.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the tables in the Containers window: their order and the widths of those that were dragged.",
};

/// The columns with the commands that arrange them as the mouse does (CONTAINERS-046, LISTCOL-011). The tables are those of [`DetailTab::columns`]: the first
/// one is that of Environment and of Labels.
pub(crate) const ARRANGED_COLUMNS: ArrangedColumns = ArrangedColumns {
    move_command: (CommandId::new("containers.move-column"), "Move Containers Column"),
    width_command: (CommandId::new("containers.set-column-width"), "Set Width of Containers Column"),
    setting: COLUMNS_SETTING,
    tables: &[
        &["name", "value"],
        &["containerPort", "hostPort", "hostIpAddress", "portType"],
        &["type", "source", "destination", "permissions", "driver"],
        &["number", "createdBy", "size"],
    ],
    is_first_fixed: false,
};

/// The one column of a tab that shows lines of text.
const TEXT_COLUMN: &str = "text";

/// Returns what the list shows of the rows of `tab`, and how: a table with the tab's columns in the widths of `metrics`, or lines of text in the font of the
/// editor for a tab without columns (CONTAINERS-044, CONTAINERS-080).
pub(crate) fn detail_content(tab: DetailTab, metrics: &ThemeMetrics) -> (ColumnListContent<DetailRows>, ColumnListLook) {
    let widths: &[ColumnWidth] = match tab {
        DetailTab::Environment | DetailTab::Labels => &[ColumnWidth::Fixed(metrics.containers_name_column_width), ColumnWidth::Rest],
        DetailTab::Ports => {
            let width = ColumnWidth::Fixed(metrics.containers_port_column_width);
            &[width, width, width, ColumnWidth::Rest]
        }
        DetailTab::Volumes => &[
            ColumnWidth::Fixed(metrics.containers_volume_type_column_width),
            ColumnWidth::Fixed(metrics.containers_volume_path_column_width),
            ColumnWidth::Fixed(metrics.containers_volume_path_column_width),
            ColumnWidth::Fixed(metrics.containers_volume_permissions_column_width),
            ColumnWidth::Rest,
        ],
        DetailTab::Layers => &[
            ColumnWidth::Fixed(metrics.containers_layer_number_column_width),
            ColumnWidth::Rest,
            ColumnWidth::Fixed(metrics.containers_layer_size_column_width),
        ],
        DetailTab::Files | DetailTab::Logs | DetailTab::Details => &[],
    };
    if widths.is_empty() {
        let columns = vec![ListColumn { id: TEXT_COLUMN, heading: "", width: ColumnWidth::Rest, has_tooltip: false }];
        return (ColumnListContent { columns, cells: line_cells, full_text }, ColumnListLook::Text);
    }
    let columns = tab.columns().iter().zip(widths).map(|((id, heading), width)| ListColumn { id, heading, width: *width, has_tooltip: true }).collect();
    (ColumnListContent { columns, cells: table_cells, full_text }, ColumnListLook::Table)
}

/// Returns the cells of the row at `position` of a table.
fn table_cells(rows: &DetailRows, position: usize) -> Vec<ListCell> {
    rows.cells(position).iter().map(|cell| ListCell::text(cell)).collect()
}

/// Returns the one cell of the row at `position` of a tab that shows lines of text.
fn line_cells(rows: &DetailRows, position: usize) -> Vec<ListCell> {
    rows.cells(position).first().map(|line| ListCell::long_text(line)).into_iter().collect()
}

/// Returns the whole text of the cell in the column `column` of the row at `position`, for its tooltip (CONTAINERS-046).
fn full_text(rows: &DetailRows, position: usize, column: &'static str) -> Option<SharedString> {
    let index = rows.tab().columns().iter().position(|(id, _)| *id == column)?;
    rows.cells(position).get(index).map(SharedString::from)
}
