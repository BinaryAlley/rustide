//! The [`EventColumn`] type: a column of the tab Events, and how the user arranged them (DIAGTOOLS-070).

use rustide_commands::CommandId;
use rustide_user_interface::{ArrangedColumns, ColumnArrangement, Setting};

/// How the user arranged the columns.
pub(crate) const COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "debug.diagnostic-events-columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the tab Events of the window Diagnostic Tools: their order, and the widths of those that were dragged.",
};

/// The ids of every column, left to right as the list has them before the user moves one.
const COLUMN_IDS: &[&str] = &[EventColumn::Mark.id(), EventColumn::Event.id(), EventColumn::Time.id(), EventColumn::Duration.id(), EventColumn::Thread.id()];

/// A column of the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EventColumn {
    /// The mark of the pause that the program stands at.
    Mark,
    /// The kind of the event and what it is about.
    Event,
    /// When it happened.
    Time,
    /// How long the program ran before it.
    Duration,
    /// Its thread.
    Thread,
}

impl EventColumn {
    /// Every column, as in [`COLUMN_IDS`].
    pub(crate) const ALL: [Self; 5] = [Self::Mark, Self::Event, Self::Time, Self::Duration, Self::Thread];

    /// Returns what commands, states and the settings call the column.
    pub(crate) const fn id(self) -> &'static str {
        match self {
            Self::Mark => "mark",
            Self::Event => "event",
            Self::Time => "time",
            Self::Duration => "duration",
            Self::Thread => "thread",
        }
    }

    /// Returns what stands over the column.
    pub(crate) const fn heading(self) -> &'static str {
        match self {
            Self::Mark => "",
            Self::Event => "Event",
            Self::Time => "Time",
            Self::Duration => "Duration",
            Self::Thread => "Thread",
        }
    }
}

/// Returns the columns with the commands that arrange them as the mouse does (LISTCOL-011).
pub(crate) const fn arranged_columns() -> ArrangedColumns {
    ArrangedColumns {
        move_command: (CommandId::new("diagnostic-tools.move-event-column"), "Move Diagnostic Event Column"),
        width_command: (CommandId::new("diagnostic-tools.set-event-column-width"), "Set Width of Diagnostic Event Column"),
        setting: COLUMNS_SETTING,
        tables: &[COLUMN_IDS],
        is_first_fixed: false,
    }
}
