//! The [`ErrorColumn`] type: a column of the Error List (ERRORLIST-003), and how the user arranged them (ERRORLIST-017).

use std::borrow::Cow;

use rustide_workspace::{EntryPlace, ListedEntry, Severity};

use crate::{ColumnArrangement, Setting, SortValue};

/// How the user arranged the columns (ERRORLIST-018).
pub const ERROR_COLUMNS_SETTING: Setting<ColumnArrangement> = Setting {
    name: "error-list.columns",
    default: ColumnArrangement::DEFAULT,
    description: "The columns of the Error List: which are shown, their order and the widths of those that were dragged.",
};

/// A column of the Error List (ERRORLIST-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorColumn {
    /// The glyph of the severity.
    Severity,
    /// The code of the message.
    Code,
    /// The message.
    Description,
    /// The name of the project.
    Project,
    /// The file with its folder.
    Path,
    /// The file's name without its folder.
    File,
    /// The line.
    Line,
    /// The place in the line.
    Column,
    /// Whose entry it is, such as the build's.
    Source,
    /// The program or task that the entry comes from.
    Tool,
}

impl ErrorColumn {
    /// Every column, left to right as the list has them before the user moves one, as in [`Self::IDS`].
    pub const ALL: [Self; 10] =
        [Self::Severity, Self::Code, Self::Description, Self::Project, Self::Path, Self::File, Self::Line, Self::Column, Self::Source, Self::Tool];
    /// The columns whose values can be hidden one by one, left to right (ERRORLIST-020), as in [`Self::FILTERED_IDS`].
    pub(crate) const FILTERED: [Self; 4] = [Self::Code, Self::Project, Self::File, Self::Tool];
    /// The ids of the columns whose values can be hidden one by one, left to right (ERRORLIST-020).
    pub const FILTERED_IDS: &'static [&'static str] = &[Self::Code.id(), Self::Project.id(), Self::File.id(), Self::Tool.id()];
    /// The ids of the columns that are hidden until the user shows them (ERRORLIST-018).
    pub const HIDDEN_AT_FIRST: &'static [&'static str] = &[Self::Path.id(), Self::Column.id(), Self::Source.id(), Self::Tool.id()];
    /// The ids of every column, left to right as the list has them before the user moves one.
    pub const IDS: &'static [&'static str] = &[
        Self::Severity.id(),
        Self::Code.id(),
        Self::Description.id(),
        Self::Project.id(),
        Self::Path.id(),
        Self::File.id(),
        Self::Line.id(),
        Self::Column.id(),
        Self::Source.id(),
        Self::Tool.id(),
    ];

    /// Returns the column that commands, states and the settings call `id`, if there is one.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|column| column.id() == id)
    }

    /// Returns the column that a command calls `id`.
    ///
    /// # Errors
    ///
    /// Returns that there is no such column, with the ids of those that there are.
    pub fn from_argument(id: &str) -> Result<Self, String> {
        Self::from_id(id).ok_or_else(|| format!("There is no column called \"{id}\". There are: {}.", Self::IDS.join(", ")))
    }

    /// Returns what commands, states and the settings call the column.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Severity => "severity",
            Self::Code => "code",
            Self::Description => "description",
            Self::Project => "project",
            Self::Path => "path",
            Self::File => "file",
            Self::Line => "line",
            Self::Column => "column",
            Self::Source => "source",
            Self::Tool => "tool",
        }
    }

    /// Returns what the menu and copied rows call the column.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Severity => "Severity",
            Self::Code => "Code",
            Self::Description => "Description",
            Self::Project => "Project",
            Self::Path => "Path",
            Self::File => "File",
            Self::Line => "Line",
            Self::Column => "Column",
            Self::Source => "Source",
            Self::Tool => "Tool",
        }
    }

    /// Returns what stands over the column. The severity has a glyph in each row and nothing over them.
    pub const fn heading(self) -> &'static str {
        match self {
            Self::Severity => "",
            Self::Code | Self::Description | Self::Project | Self::Path | Self::File | Self::Line | Self::Column | Self::Source | Self::Tool => self.label(),
        }
    }

    /// Returns the columns that `arrangement` shows, left to right in its order (LISTCOL-002).
    pub fn shown(arrangement: &ColumnArrangement) -> Vec<Self> {
        let ordered = arrangement.order_of(Self::IDS).into_iter().filter_map(|position| Self::ALL.get(position).copied());
        ordered.filter(|column| !column.is_hidden(arrangement)).collect()
    }

    /// Returns whether `arrangement` hides the column (ERRORLIST-018).
    pub fn is_hidden(self, arrangement: &ColumnArrangement) -> bool {
        if Self::HIDDEN_AT_FIRST.contains(&self.id()) { arrangement.is_still_hidden(self.id()) } else { arrangement.is_hidden(self.id()) }
    }

    /// Returns `arrangement` with the column hidden if it is shown, and shown if it is hidden.
    pub fn toggled_in(self, arrangement: ColumnArrangement) -> ColumnArrangement {
        if Self::HIDDEN_AT_FIRST.contains(&self.id()) { arrangement.with_toggled_of_hidden(self.id()) } else { arrangement.with_toggled(self.id()) }
    }

    /// Returns what `listed` has in the column. What it does not have is empty.
    pub fn text(self, listed: &ListedEntry) -> Cow<'_, str> {
        let entry = &listed.entry;
        let place = entry.place.as_ref();
        match self {
            Self::Severity => Cow::Borrowed(severity_label(entry.severity)),
            Self::Code => Cow::Borrowed(entry.code.as_deref().unwrap_or_default()),
            Self::Description => Cow::Borrowed(&entry.description),
            Self::Project => Cow::Borrowed(entry.project.as_ref().map_or("", |project| project.name.as_str())),
            Self::Path => place.map_or(Cow::Borrowed(""), |known| known.path.to_string_lossy()),
            Self::File => place.map_or(Cow::Borrowed(""), file_name),
            Self::Line => number_text(line_of(listed)),
            Self::Column => number_text(column_of(listed)),
            Self::Source => Cow::Borrowed(listed.source),
            Self::Tool => Cow::Borrowed(entry.tool.as_deref().unwrap_or_default()),
        }
    }

    /// Returns what `listed` is sorted by in the column (ERRORLIST-016): the severity from errors to messages, the line as a number, the others as their texts.
    pub(crate) fn sort_value(self, listed: &ListedEntry) -> SortValue<'_> {
        match self {
            Self::Severity => SortValue::Number(match listed.entry.severity {
                Severity::Error => 0,
                Severity::Warning => 1,
                Severity::Message => 2,
            }),
            Self::Line => SortValue::Number(line_of(listed).map_or(0, u64::from)),
            Self::Column => SortValue::Number(column_of(listed).map_or(0, u64::from)),
            Self::Code | Self::Description | Self::Project | Self::Path | Self::File | Self::Source | Self::Tool => SortValue::Text(match self.text(listed) {
                Cow::Borrowed(text) => text,
                // Only a name that is no Unicode has to be written anew, and those come first.
                Cow::Owned(_) => "",
            }),
        }
    }
}

/// Returns every field of `listed` with its text, for a copy of all that is known of it (ERRORLIST-045): the columns, with the full path in place of the file's
/// name. `description` is what is told of the message.
pub(crate) fn all_fields(listed: &ListedEntry, description: &str) -> Vec<String> {
    let field = |column: ErrorColumn| if column == ErrorColumn::Description { description.to_owned() } else { column.text(listed).into_owned() };
    // The path ends in the file's name.
    ErrorColumn::ALL.into_iter().filter(|column| *column != ErrorColumn::File).map(field).collect()
}

/// Returns `number` as text, which is empty when there is none.
fn number_text(number: Option<u32>) -> Cow<'static, str> {
    number.map_or(Cow::Borrowed(""), |known| Cow::Owned(known.to_string()))
}

/// Returns what a person calls `severity`.
const fn severity_label(severity: Severity) -> &'static str {
    match severity {
        Severity::Error => "Error",
        Severity::Warning => "Warning",
        Severity::Message => "Message",
    }
}

/// Returns the name of the file at `place` without its folder, or the whole path when it does not end in a name.
fn file_name(place: &EntryPlace) -> Cow<'_, str> {
    place.path.file_name().map_or_else(|| place.path.to_string_lossy(), |name| name.to_string_lossy())
}

/// Returns the place in its line that `listed` names.
fn column_of(listed: &ListedEntry) -> Option<u32> {
    listed.entry.place.as_ref()?.start?.column
}

/// Returns the line that `listed` names.
fn line_of(listed: &ListedEntry) -> Option<u32> {
    Some(listed.entry.place.as_ref()?.start?.line)
}
