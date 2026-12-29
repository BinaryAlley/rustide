//! The [`TableMenu`] type, and the rows of the menu at Take Snapshot.

use rustide_commands::{MenuCommandRow, MenuItem};

use crate::{
    row_filter::TypeKind,
    shown_table::ShownTable,
    snapshot_commands::{TAKE_SNAPSHOT, TAKE_SNAPSHOT_WITH_CONTENTS},
    table_kind::TableKind,
    type_groups::TypeGrouping,
    view_commands::{FILTER_KIND, FILTER_SOLUTION_TYPES, FILTER_VALUE_TYPES, GROUP_BY_ASSEMBLY, GROUP_BY_INTERFACE, GROUP_TYPES},
};

/// What the row Take Snapshot with Contents says about it (MEMPROF-106).
pub(crate) const CONTENTS_DESCRIPTION: &str = "Take a snapshot with the texts and values of all objects, which can be passwords and the data of people. They are in the file of the snapshot. The program stands still while its whole memory is written, which takes longer than for a snapshot without them.";

/// A menu that hangs from a button and is opened by a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TableMenu {
    /// How the types are grouped (MEMPROF-061).
    Grouping,
    /// Which kinds of types are left out (MEMPROF-062).
    Kinds,
    /// With what a snapshot is taken (MEMPROF-106). It hangs from the bar of the session and not from a table.
    Taking,
}

/// Returns the rows of [`TableMenu::Taking`].
pub(crate) fn taking_rows() -> Vec<MenuItem> {
    let with_contents = MenuCommandRow::new(TAKE_SNAPSHOT_WITH_CONTENTS).with_label("Take Snapshot with Contents (Texts and Values)");
    vec![
        MenuItem::CommandRow(MenuCommandRow::new(TAKE_SNAPSHOT).with_label("Take Snapshot")),
        MenuItem::CommandRow(with_contents.with_tooltip(CONTENTS_DESCRIPTION.to_owned())),
    ]
}

impl TableMenu {
    /// Returns what the state calls it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Grouping => "grouping",
            Self::Kinds => "kinds",
            Self::Taking => "taking",
        }
    }

    /// Returns whether a table of `kind` has it.
    pub(crate) const fn is_of(self, kind: TableKind) -> bool {
        match self {
            Self::Grouping => matches!(kind, TableKind::Types),
            Self::Kinds => matches!(kind, TableKind::Types | TableKind::Comparison | TableKind::ComparedObjects),
            Self::Taking => false,
        }
    }

    /// Returns its rows, with check marks for how `table` is now.
    pub(crate) fn rows(self, table: &ShownTable) -> Vec<MenuItem> {
        match self {
            Self::Grouping => {
                let row = |grouping: TypeGrouping, label: &'static str| {
                    let row = MenuCommandRow::new(GROUP_TYPES).with_argument("grouping", grouping.name()).with_label(label);
                    MenuItem::CommandRow(row.with_check_mark(table.grouping() == Some(grouping)))
                };
                vec![
                    row(TypeGrouping::PlainList, "Plain List"),
                    row(TypeGrouping::Namespace, "Namespace"),
                    MenuItem::Command(GROUP_BY_ASSEMBLY),
                    MenuItem::Command(GROUP_BY_INTERFACE),
                ]
            }
            Self::Kinds => {
                let rows = TypeKind::ALL.into_iter().flat_map(|kind| kind.labels().map(|(mode, label)| (kind, mode, label)));
                let rows = rows.map(|(kind, mode, label)| {
                    let row = MenuCommandRow::new(FILTER_KIND).with_argument("kind", kind.name()).with_argument("mode", mode.name());
                    MenuItem::CommandRow(row.with_label(label).with_check_mark(table.kind_mode(kind) == Some(mode)))
                });
                rows.chain([MenuItem::Separator, MenuItem::Command(FILTER_VALUE_TYPES), MenuItem::Command(FILTER_SOLUTION_TYPES)]).collect()
            }
            Self::Taking => taking_rows(),
        }
    }
}
