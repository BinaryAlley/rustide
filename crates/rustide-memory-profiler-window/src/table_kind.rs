//! The [`TableKind`] and [`TableColumn`] types.

use rustide_heap_snapshot::ObjectChange;
use rustide_theme::ThemeMetrics;
use rustide_user_interface::{ColumnSorting, ColumnWidth, ListColumn, SortDirection};

/// What the rows of a table are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum TableKind {
    /// The running programs (MEMPROF-011).
    Programs,
    /// The types of a set (MEMPROF-050).
    Types,
    /// The objects of a set (MEMPROF-055).
    Objects,
    /// The types of two snapshots (MEMPROF-041).
    Comparison,
    /// The types of two snapshots with the objects that survived, are new and are dead (MEMPROF-043).
    ComparedObjects,
    /// The parts of the heap (MEMPROF-077).
    Generations,
    /// What an object refers to (MEMPROF-081).
    RefersTo,
    /// What refers to an object (MEMPROF-082).
    ReferredToBy,
    /// One path to a root (MEMPROF-083).
    PathSteps,
    /// All paths to the roots, merged (MEMPROF-083).
    MergedPaths,
    /// What each object holds alone (MEMPROF-070).
    Dominators,
    /// Objects that are held in the same way (MEMPROF-075).
    Similar,
}

/// A column of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableColumn {
    /// The name of a program, a type or a part of the heap.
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
    /// How many objects they retain.
    RetainedObjects,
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
    /// How many objects are in both snapshots.
    SurvivingObjects,
    /// How many are only in the newer one.
    NewObjects,
    /// How many are only in the older one.
    DeadObjects,
    /// How many bytes the objects have that are in both.
    SurvivingBytes,
    /// How many those have that are only in the newer one.
    NewBytes,
    /// How many those have that are only in the older one.
    DeadBytes,
    /// How many bytes a part of the heap has.
    TotalBytes,
    /// How much of them objects have.
    ShareUsed,
    /// How many bytes that is.
    UsedBytes,
    /// Into how many pieces the free memory is split.
    FreePieces,
    /// How large the largest of them is.
    LargestFreePiece,
    /// The field that refers to an object.
    Field,
    /// How many references there are to it.
    References,
    /// How many roots are reached through an object.
    Roots,
}

impl TableKind {
    /// Every kind.
    pub(crate) const ALL: [Self; 12] = [
        Self::Programs,
        Self::Types,
        Self::Objects,
        Self::Comparison,
        Self::ComparedObjects,
        Self::Generations,
        Self::RefersTo,
        Self::ReferredToBy,
        Self::PathSteps,
        Self::MergedPaths,
        Self::Dominators,
        Self::Similar,
    ];

    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Programs => "programs",
            Self::Types => "types",
            Self::Objects => "objects",
            Self::Comparison => "comparison",
            Self::ComparedObjects => "compared-objects",
            Self::Generations => "generations",
            Self::RefersTo => "refers-to",
            Self::ReferredToBy => "referred-to-by",
            Self::PathSteps => "paths",
            Self::MergedPaths => "merged-paths",
            Self::Dominators => "dominators",
            Self::Similar => "similar-retention",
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
            Self::ComparedObjects => &[
                TableColumn::Name,
                TableColumn::SurvivingObjects,
                TableColumn::NewObjects,
                TableColumn::DeadObjects,
                TableColumn::ObjectsDifference,
                TableColumn::SurvivingBytes,
                TableColumn::NewBytes,
                TableColumn::DeadBytes,
                TableColumn::BytesDifference,
            ],
            Self::Generations => &[
                TableColumn::Name,
                TableColumn::TotalBytes,
                TableColumn::ShareUsed,
                TableColumn::Objects,
                TableColumn::UsedBytes,
                TableColumn::FreePieces,
                TableColumn::LargestFreePiece,
            ],
            Self::RefersTo | Self::ReferredToBy => {
                &[TableColumn::Name, TableColumn::Field, TableColumn::Address, TableColumn::References, TableColumn::Bytes, TableColumn::RetainedBytes]
            }
            Self::PathSteps => &[TableColumn::Name, TableColumn::Field, TableColumn::Address, TableColumn::Bytes],
            Self::MergedPaths => &[TableColumn::Name, TableColumn::Roots, TableColumn::Bytes],
            Self::Dominators => &[TableColumn::Name, TableColumn::RetainedBytes, TableColumn::RetainedObjects],
            Self::Similar => &[TableColumn::Name, TableColumn::Objects, TableColumn::Bytes],
        }
    }

    /// Returns the column called `id`, if the table has it.
    pub(crate) fn column(self, id: &str) -> Option<TableColumn> {
        self.columns().iter().copied().find(|column| column.id() == id)
    }

    /// Returns whether the user can sort the rows. Those of a path and the parts of the heap have an order of their own.
    pub(crate) const fn is_sortable(self) -> bool {
        !matches!(self, Self::Generations | Self::PathSteps)
    }

    /// Returns what the table is sorted by until the user sorts it.
    pub(crate) const fn first_sorting(self) -> ColumnSorting {
        let (column, direction) = match self {
            Self::Programs | Self::Generations | Self::PathSteps => (TableColumn::Name, SortDirection::Up),
            Self::Similar => (TableColumn::Bytes, SortDirection::Down),
            Self::Types | Self::Objects | Self::RefersTo | Self::ReferredToBy | Self::Dominators => (TableColumn::RetainedBytes, SortDirection::Down),
            Self::Comparison | Self::ComparedObjects => (TableColumn::BytesDifference, SortDirection::Down),
            Self::MergedPaths => (TableColumn::Roots, SortDirection::Down),
        };
        ColumnSorting { column: column.id(), direction }
    }

    /// Returns what stands over `column`.
    pub(crate) fn heading(self, column: TableColumn) -> &'static str {
        if column != TableColumn::Name {
            return column.heading();
        }
        match self {
            Self::Programs => column.heading(),
            Self::Generations => "Generation",
            Self::Types
            | Self::Objects
            | Self::Comparison
            | Self::ComparedObjects
            | Self::RefersTo
            | Self::ReferredToBy
            | Self::PathSteps
            | Self::MergedPaths
            | Self::Dominators
            | Self::Similar => "Type",
        }
    }

    /// Returns the columns for a list, as wide as `metrics` say.
    pub(crate) fn list_columns(self, metrics: &ThemeMetrics) -> Vec<ListColumn> {
        let list_column = |column: &TableColumn| ListColumn {
            id: column.id(),
            heading: self.heading(*column),
            width: if *column == TableColumn::Name {
                ColumnWidth::Rest
            } else if *column == TableColumn::Start {
                ColumnWidth::Fixed(metrics.memory_profiler_time_column_width)
            } else {
                ColumnWidth::Fixed(metrics.memory_profiler_number_column_width)
            },
            has_tooltip: *column == TableColumn::Name,
        };
        self.columns().iter().map(list_column).collect()
    }
}

impl TableColumn {
    /// Returns which objects of a comparison a column counts, and whether it counts their bytes (MEMPROF-043).
    pub(crate) fn compared_set(self) -> Option<(ObjectChange, bool)> {
        const COLUMNS: [(TableColumn, ObjectChange, bool); 6] = [
            (TableColumn::SurvivingObjects, ObjectChange::Surviving, false),
            (TableColumn::NewObjects, ObjectChange::New, false),
            (TableColumn::DeadObjects, ObjectChange::Dead, false),
            (TableColumn::SurvivingBytes, ObjectChange::Surviving, true),
            (TableColumn::NewBytes, ObjectChange::New, true),
            (TableColumn::DeadBytes, ObjectChange::Dead, true),
        ];
        COLUMNS.iter().find(|(column, ..)| *column == self).map(|(_, change, is_bytes)| (*change, *is_bytes))
    }

    /// Returns whether its numbers are bytes, which a person reads in the unit that fits (MEMPROF-008).
    pub(crate) const fn is_size(self) -> bool {
        matches!(
            self,
            Self::Bytes
                | Self::RetainedBytes
                | Self::BytesBefore
                | Self::BytesAfter
                | Self::BytesDifference
                | Self::SurvivingBytes
                | Self::NewBytes
                | Self::DeadBytes
                | Self::TotalBytes
                | Self::UsedBytes
                | Self::LargestFreePiece
        )
    }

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
            Self::RetainedObjects => "retained-objects",
            Self::ObjectsBefore => "objects-before",
            Self::ObjectsAfter => "objects-after",
            Self::ObjectsDifference => "objects-difference",
            Self::BytesBefore => "bytes-before",
            Self::BytesAfter => "bytes-after",
            Self::BytesDifference => "bytes-difference",
            Self::SurvivingObjects => "surviving-objects",
            Self::NewObjects => "new-objects",
            Self::DeadObjects => "dead-objects",
            Self::SurvivingBytes => "surviving-bytes",
            Self::NewBytes => "new-bytes",
            Self::DeadBytes => "dead-bytes",
            Self::TotalBytes => "total-bytes",
            Self::ShareUsed => "share-used",
            Self::UsedBytes => "used-bytes",
            Self::FreePieces => "free-pieces",
            Self::LargestFreePiece => "largest-free-piece",
            Self::Field => "field",
            Self::References => "references",
            Self::Roots => "roots",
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
            Self::RetainedObjects => "Retained Objects",
            Self::ObjectsBefore => "Objects before",
            Self::ObjectsAfter => "Objects after",
            Self::ObjectsDifference => "Objects difference",
            Self::BytesBefore => "Bytes before",
            Self::BytesAfter => "Bytes after",
            Self::BytesDifference => "Bytes difference",
            Self::SurvivingObjects => "Surviving objects",
            Self::NewObjects => "New objects",
            Self::DeadObjects => "Dead objects",
            Self::SurvivingBytes => "Surviving bytes",
            Self::NewBytes => "New bytes",
            Self::DeadBytes => "Dead bytes",
            Self::TotalBytes => "Total Bytes",
            Self::ShareUsed => "Share Used",
            Self::UsedBytes => "Used Bytes",
            Self::FreePieces => "Free Pieces",
            Self::LargestFreePiece => "Largest Free",
            Self::Field => "Field",
            Self::References => "References",
            Self::Roots => "Roots",
        }
    }
}
