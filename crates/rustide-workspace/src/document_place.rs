//! The [`DocumentPlace`] type.

use rustide_text::{ByteOffset, LineIndex, TextPosition};
use serde_json::{Value, json};

use crate::PlacedSelection;

/// How many carets of a document are remembered (SOLSTATE-032).
const CARET_LIMIT: usize = 100;

/// The field with the selections.
const SELECTIONS: &str = "selections";
/// The field that says which of them is the main one.
const MAIN: &str = "main";
/// The field with the first line in view.
const FIRST_LINE: &str = "firstLine";
/// The field with the first column in view.
const FIRST_COLUMN: &str = "firstColumn";

/// Where the user is in a document (SOLSTATE-021). It is about lines and columns, so that it can be put into another text as near as that allows: every
/// number can be past the end of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentPlace {
    /// The carets with their selections, in the order of the text. There is at least one.
    pub selections: Vec<PlacedSelection>,
    /// Which of them is the main one.
    pub main: usize,
    /// The first line in view.
    pub first_line: LineIndex,
    /// How many columns the view is scrolled right.
    pub first_column: usize,
}

impl DocumentPlace {
    /// Returns the place as it is remembered. Of very many carets only the main one is.
    pub(crate) fn to_json(&self) -> Value {
        let is_whole = self.selections.len() <= CARET_LIMIT;
        let (kept, main) = if is_whole { (self.selections.as_slice(), self.main) } else { (self.selections.get(self.main..=self.main).unwrap_or_default(), 0) };
        let ends = |selection: &PlacedSelection| [selection.anchor, selection.head].map(|end| [end.line.get(), end.offset_in_line.get()]).concat();
        json!({
            SELECTIONS: kept.iter().map(ends).collect::<Vec<_>>(),
            MAIN: main,
            FIRST_LINE: self.first_line.get(),
            FIRST_COLUMN: self.first_column,
        })
    }

    /// Returns the place that `value` holds, or `None` when that makes no sense.
    pub(crate) fn from_json(value: &Value) -> Option<Self> {
        let listed = value.get(SELECTIONS)?.as_array().filter(|listed| listed.len() <= CARET_LIMIT)?;
        let selections = listed.iter().map(selection_from_json).collect::<Option<Vec<_>>>()?;
        let main = number(value.get(MAIN)?).filter(|main| *main < selections.len())?;
        Some(Self { selections, main, first_line: LineIndex::new(number(value.get(FIRST_LINE)?)?), first_column: number(value.get(FIRST_COLUMN)?)? })
    }
}

/// Returns the selection whose ends `value` lists, each as a line and the bytes before it on that line.
fn selection_from_json(value: &Value) -> Option<PlacedSelection> {
    let [anchor_line, anchor_bytes, head_line, head_bytes] = value.as_array()?.as_slice() else { return None };
    let position = |line: &Value, bytes: &Value| Some(TextPosition::new(LineIndex::new(number(line)?), ByteOffset::new(number(bytes)?)));
    Some(PlacedSelection { anchor: position(anchor_line, anchor_bytes)?, head: position(head_line, head_bytes)? })
}

/// Returns the whole number that `value` is, if it is one from 0.
fn number(value: &Value) -> Option<usize> {
    value.as_u64().and_then(|number| usize::try_from(number).ok())
}
