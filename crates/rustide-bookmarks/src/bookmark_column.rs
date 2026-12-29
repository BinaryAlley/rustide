//! The [`BookmarkColumn`] type: a column of the Bookmarks window, how the user arranged them, and what stands in them (BOOKMARK-042).

use rustide_commands::CommandId;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, ColumnListContent, ColumnWidth, ListCell, ListColumn, RowExpansion, Setting};

use crate::bookmark_rows::{BookmarkRow, BookmarkRows};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "bookmarks-window.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Bookmarks window: the hidden and the shown ones, their order, and the widths of those that were dragged.",
};

/// The ids of every column, left to right as the list has them before the user moves one.
const COLUMN_IDS: &[&str] = &[BookmarkColumn::Name.id(), BookmarkColumn::File.id(), BookmarkColumn::Line.id()];

/// A column of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum BookmarkColumn {
    /// The tree with the check boxes: the name of a bookmark or a folder. It is always first.
    Name,
    /// The path of the file.
    File,
    /// The line.
    Line,
}

impl BookmarkColumn {
    /// Every column, as in [`COLUMN_IDS`].
    pub(crate) const ALL: [Self; 3] = [Self::Name, Self::File, Self::Line];

    /// Returns what commands, states and the setting call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::File => "file",
            Self::Line => "line",
        }
    }

    /// Returns what stands over the column.
    const fn heading(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::File => "File",
            Self::Line => "Line",
        }
    }
}

/// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const fn arranged_columns() -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new("bookmarks.move-column"), "Move Bookmarks Column"),
        width_command: (CommandId::new("bookmarks.set-column-width"), "Set Width of Bookmarks Column"),
        setting: COLUMNS_SETTING,
        tables: &[COLUMN_IDS],
        is_first_fixed: true,
    }
}

/// Returns the columns, as wide as `metrics` say, and what the list shows in them.
pub(crate) fn bookmarks_content(metrics: &ThemeMetrics) -> ColumnListContent<BookmarkRows> {
    let list_column = |column: BookmarkColumn| ListColumn {
        id: column.id(),
        heading: column.heading(),
        width: ColumnWidth::Fixed(match column {
            BookmarkColumn::Name => metrics.bookmarks_name_width,
            BookmarkColumn::File => metrics.bookmarks_file_width,
            BookmarkColumn::Line => metrics.bookmarks_line_width,
        }),
        has_tooltip: true,
    };
    ColumnListContent {
        columns: BookmarkColumn::ALL.map(list_column).to_vec(),
        cells: |rows, position| rows.row(position).map_or_default(|row| BookmarkColumn::ALL.map(|column| cell(row, column)).to_vec()),
        full_text: |rows, position, id| {
            let column = BookmarkColumn::ALL.into_iter().find(|column| column.id() == id)?;
            Some(rows.row(position)?.text(column).into())
        },
    }
}

/// Returns the cell of `row` in `column`.
fn cell(row: &BookmarkRow, column: BookmarkColumn) -> ListCell {
    let shown = ListCell::text(&row.text(column));
    if column != BookmarkColumn::Name {
        return shown;
    }
    let (expansion, icon) = match row {
        BookmarkRow::Bookmark { bookmark, .. } if bookmark.is_enabled => (RowExpansion::None, "bookmark"),
        BookmarkRow::Bookmark { .. } => (RowExpansion::None, "bookmark-disabled"),
        BookmarkRow::Folder { is_open: true, .. } => (RowExpansion::Expanded, "folder-open"),
        BookmarkRow::Folder { is_open: false, .. } => (RowExpansion::Collapsed, "folder-closed"),
    };
    shown.in_tree(expansion).at_level(row.level()).with_check(row.check()).with_leading_icon(icon)
}
