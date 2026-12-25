//! The [`TableKind`] and [`TableColumn`] types.

use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnSorting, ColumnWidth, ListColumn, SortDirection};

/// What the rows of a table are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TableKind {
    /// The running programs (MEMPROF-011).
    Programs,
    /// The types of a snapshot (MEMPROF-050).
    Types,
    /// The objects of a type (MEMPROF-055).
    Objects,
    /// The types of two snapshots (MEMPROF-041).
    Comparison,
}

/// A column of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableColumn {
    /// The name of a program or a type.
    Name,
    /// The number of a process.
    Process,
    /// When a program was started.
    Start,
    /// The address of an object.
    Address,
    /// How many objects there are.
    Objects,
    /// How many bytes they have.
    Bytes,
    /// How many bytes they retain.
    RetainedBytes,
    /// How many objects the older snapshot has.
    ObjectsBefore,
    /// How many objects the newer one has.
    ObjectsAfter,
    /// By how many they differ.
    ObjectsDifference,
    /// How many bytes the objects of the older snapshot have.
    BytesBefore,
    /// How many those of the newer one have.
    BytesAfter,
    /// By how many they differ.
    BytesDifference,
}

impl TableKind {
    /// Every kind.
    pub(crate) const ALL: [Self; 4] = [Self::Programs, Self::Types, Self::Objects, Self::Comparison];

    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Programs => "programs",
            Self::Types => "types",
            Self::Objects => "objects",
            Self::Comparison => "comparison",
        }
    }

    /// Returns the columns from left to right.
    pub(crate) const fn columns(self) -> &'static [TableColumn] {
        match self {
            Self::Programs => &[TableColumn::Name, TableColumn::Process, TableColumn::Start],
            Self::Types => &[TableColumn::Name, TableColumn::Objects, TableColumn::Bytes, TableColumn::RetainedBytes],
            Self::Objects => &[TableColumn::Name, TableColumn::Address, TableColumn::Bytes, TableColumn::RetainedBytes],
            Self::Comparison => &[
                TableColumn::Name,
                TableColumn::ObjectsBefore,
                TableColumn::ObjectsAfter,
                TableColumn::ObjectsDifference,
                TableColumn::BytesBefore,
                TableColumn::BytesAfter,
                TableColumn::BytesDifference,
            ],
        }
    }

    /// Returns the column called `id`, if the table has it.
    pub(crate) fn column(self, id: &str) -> Option<TableColumn> {
        self.columns().iter().copied().find(|column| column.id() == id)
    }

    /// Returns what the table is sorted by until the user sorts it.
    pub(crate) const fn first_sorting(self) -> ColumnSorting {
        let (column, direction) = match self {
            Self::Programs => (TableColumn::Name, SortDirection::Up),
            Self::Types | Self::Objects => (TableColumn::RetainedBytes, SortDirection::Down),
            Self::Comparison => (TableColumn::BytesDifference, SortDirection::Down),
        };
        ColumnSorting { column: column.id(), direction }
    }

    /// Returns the columns for a list, as wide as `metrics` say.
    pub(crate) fn list_columns(self, metrics: &ThemeMetrics) -> Vec<ListColumn> {
        let list_column = |column: &TableColumn| ListColumn {
            id: column.id(),
            heading: if *column == TableColumn::Name && self != Self::Programs { "Type" } else { column.heading() },
            width: match column {
                TableColumn::Name => ColumnWidth::Rest,
                TableColumn::Start => ColumnWidth::Fixed(metrics.memory_profiler_time_column_width),
                TableColumn::Process
                | TableColumn::Address
                | TableColumn::Objects
                | TableColumn::Bytes
                | TableColumn::RetainedBytes
                | TableColumn::ObjectsBefore
                | TableColumn::ObjectsAfter
                | TableColumn::ObjectsDifference
                | TableColumn::BytesBefore
                | TableColumn::BytesAfter
                | TableColumn::BytesDifference => ColumnWidth::Fixed(metrics.memory_profiler_number_column_width),
            },
            has_tooltip: *column == TableColumn::Name,
        };
        self.columns().iter().map(list_column).collect()
    }
}

impl TableColumn {
    /// Returns what commands and states call it.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Process => "process",
            Self::Start => "start",
            Self::Address => "address",
            Self::Objects => "objects",
            Self::Bytes => "bytes",
            Self::RetainedBytes => "retained-bytes",
            Self::ObjectsBefore => "objects-before",
            Self::ObjectsAfter => "objects-after",
            Self::ObjectsDifference => "objects-difference",
            Self::BytesBefore => "bytes-before",
            Self::BytesAfter => "bytes-after",
            Self::BytesDifference => "bytes-difference",
        }
    }

    /// Returns what stands over it.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Process => "Process",
            Self::Start => "Started",
            Self::Address => "Address",
            Self::Objects => "Objects",
            Self::Bytes => "Bytes",
            Self::RetainedBytes => "Retained Bytes",
            Self::ObjectsBefore => "Objects before",
            Self::ObjectsAfter => "Objects after",
            Self::ObjectsDifference => "Objects difference",
            Self::BytesBefore => "Bytes before",
            Self::BytesAfter => "Bytes after",
            Self::BytesDifference => "Bytes difference",
        }
    }
}
