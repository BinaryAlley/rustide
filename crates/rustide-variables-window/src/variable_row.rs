//! The [`VariableRow`] type and what tells rows apart.

use std::{borrow::Cow, sync::Arc};

use rustide_debug_adapter::DebuggedVariable;
use rustide_text::turns_direction;
use rustide_workspace::characters_in_one_line;

use crate::{hexadecimal::in_hexadecimal, node_numbers::NodeId, variable_column::VariableColumn, watch::WatchMark};

/// What tells a row apart from every other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum VariableRowKey {
    /// The row of this variable or member.
    Variable(NodeId),
    /// The row below the members of this value that stands for those which are not fetched yet.
    More(NodeId),
    /// The row below this value that says what is with its members.
    Note(NodeId),
    /// The last row, which says that the frame has more variables than are listed.
    FrameNote,
    /// The empty last row of a window with watches, in which another one is typed (VARIABLES-080).
    Empty,
}

/// What commands and states call [`VariableRowKey::FrameNote`].
const FRAME_NOTE: &str = "frame-note";

/// What commands and states call [`VariableRowKey::Empty`].
const EMPTY: &str = "new";

/// What the empty row says.
pub(crate) const ADD_ITEM: &str = "Add item to watch";

/// What a row shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RowContent {
    /// A variable or a member, as the debugger told it.
    Variable(Arc<DebuggedVariable>),
    /// A sentence in place of members.
    Sentence(String),
}

/// A row of a window with variables.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct VariableRow {
    /// What tells it apart.
    pub(crate) key: VariableRowKey,
    /// How many values it is inside of.
    pub(crate) level: usize,
    /// What it shows.
    pub(crate) content: RowContent,
    /// Whether that is a member of a value, and not a variable.
    pub(crate) is_member: bool,
    /// Whether the value is another one than at the pause before (VARIABLES-006).
    pub(crate) is_changed: bool,
    /// Whether it is from an earlier pause, or the program runs (VARIABLES-007, VARIABLES-062).
    pub(crate) is_dimmed: bool,
    /// Whether it is open; `None` when there is nothing inside.
    pub(crate) is_expanded: Option<bool>,
    /// What the row of a watch shows beyond that; `None` for every other row.
    pub(crate) watch: Option<WatchMark>,
}

impl VariableRowKey {
    /// Returns the row that a command calls `text`, as [`Self::to_text`] writes it.
    pub(crate) fn from_text(text: &str) -> Option<Self> {
        if text == FRAME_NOTE {
            return Some(Self::FrameNote);
        }
        if text == EMPTY {
            return Some(Self::Empty);
        }
        match text.split_once('-') {
            None => NodeId::from_text(text).map(Self::Variable),
            Some((id, "more")) => NodeId::from_text(id).map(Self::More),
            Some((id, "note")) => NodeId::from_text(id).map(Self::Note),
            Some(_) => None,
        }
    }

    /// Returns what commands and states call the row.
    pub(crate) fn to_text(self) -> String {
        match self {
            Self::Variable(id) => id.to_text(),
            Self::More(id) => format!("{}-more", id.to_text()),
            Self::Note(id) => format!("{}-note", id.to_text()),
            Self::FrameNote => FRAME_NOTE.to_owned(),
            Self::Empty => EMPTY.to_owned(),
        }
    }
}

impl VariableRow {
    /// Returns the row below the value `owner` that says `sentence`, with the key that `key` makes of the value.
    pub(crate) const fn sentence(key: VariableRowKey, level: usize, sentence: String) -> Self {
        Self { key, level, content: RowContent::Sentence(sentence), is_member: false, is_changed: false, is_dimmed: false, is_expanded: None, watch: None }
    }

    /// Returns the whole expression that names what the row shows, if the debugger tells one.
    pub(crate) fn expression(&self) -> Option<&str> {
        match &self.content {
            RowContent::Variable(variable) => Some(variable.evaluate_name.as_str()).filter(|name| !name.is_empty()),
            RowContent::Sentence(_) => None,
        }
    }

    /// Returns whether there is something to do when the user opens or closes the row: it has something inside, or stands for further members.
    pub(crate) const fn can_be_opened(&self) -> bool {
        self.is_expanded.is_some() || matches!(self.key, VariableRowKey::More(_))
    }

    /// Returns the first `count` characters of the row in `column` as the windows and the states show them: in one line, and names and types without the marks
    /// that turn the direction of writing, with which a program could make them look like others (VARIABLES-067).
    pub(crate) fn shown_text(&self, column: VariableColumn, is_hexadecimal: bool, count: usize) -> String {
        let keeps_direction_marks = column == VariableColumn::Value;
        let text = self.text(column, is_hexadecimal);
        characters_in_one_line(&text).filter(|character| keeps_direction_marks || !turns_direction(*character)).take(count).collect()
    }

    /// Returns the whole text of the row in `column` as the debugger told it, with whole numbers in hexadecimal if `is_hexadecimal` says so (VARIABLES-066).
    pub(crate) fn text(&self, column: VariableColumn, is_hexadecimal: bool) -> Cow<'_, str> {
        match (&self.content, column) {
            (RowContent::Variable(variable), VariableColumn::Name) => Cow::Borrowed(&variable.name),
            (RowContent::Variable(variable), VariableColumn::Value) => {
                let converted = if is_hexadecimal { in_hexadecimal(&variable.value, &variable.type_name) } else { None };
                converted.map_or(Cow::Borrowed(variable.value.as_str()), Cow::Owned)
            }
            (RowContent::Variable(variable), VariableColumn::Type) => Cow::Borrowed(&variable.type_name),
            (RowContent::Sentence(sentence), VariableColumn::Name) => Cow::Borrowed(sentence),
            (RowContent::Sentence(_), VariableColumn::Value | VariableColumn::Type) => Cow::Borrowed(""),
        }
    }
}
