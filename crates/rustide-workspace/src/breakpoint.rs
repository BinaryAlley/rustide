//! The [`Breakpoint`] type.

use std::{ops::Range, path::PathBuf};

use crate::{BreakpointSettings, DocumentEdit, SourcePosition};

/// A breakpoint as the user has it, whether or not a program is debugged (specs/debugger/breakpoints.md).
///
/// What the user can say of a breakpoint is a field here, and is kept with it by [`crate::BreakpointsFile`]. What only a debugging session knows of it is not
/// here: see [`crate::SessionBreakpoint`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Breakpoint {
    /// The absolute path of the source file, written plainly.
    pub path: PathBuf,
    /// The statement that it stands at, which is never empty. Both ends have a column.
    pub statement: Range<SourcePosition>,
    /// Whether the program pauses there.
    pub is_enabled: bool,
    /// The labels, each once whatever its capitals (BREAKPOINT-069).
    pub labels: Vec<String>,
    /// The name of the group that it is in, if it is in one (BREAKPOINT-066).
    pub group: Option<String>,
    /// What else the user has said of it: conditions, a message, once hit, and the breakpoint that it waits for (BREAKPOINT-080).
    pub settings: BreakpointSettings,
}

impl Breakpoint {
    /// Creates a breakpoint that is on at `statement` of the file at `path`, without labels and settings and outside of any group.
    pub fn new(path: PathBuf, statement: Range<SourcePosition>) -> Self {
        Self { path, statement, is_enabled: true, labels: Vec::new(), group: None, settings: BreakpointSettings::default() }
    }

    /// Returns the line on which the statement begins, counted from one.
    pub const fn line(&self) -> u32 {
        self.statement.start.line
    }

    /// Returns the column at which the statement begins, counted from one in UTF-16 code units.
    pub fn column(&self) -> u32 {
        place_of(self.statement.start).1
    }

    /// Returns where the statement is once `edit` was made of the file, or `None` when it is gone (BREAKPOINT-018). Text put in before it moves it, text put
    /// in inside of it belongs to it, and text put in right behind it does not.
    pub fn statement_after(&self, edit: &DocumentEdit) -> Option<Range<SourcePosition>> {
        let Range { start, end } = self.statement;
        let Range { start: edit_start, end: edit_end } = edit.replaced;
        if place_of(edit_start) >= place_of(end) {
            return Some(start..end);
        }
        let begins_before = place_of(edit_start) < place_of(start);
        let ends_behind = place_of(edit_end) > place_of(end);
        let moved = if place_of(edit_start) <= place_of(start) && place_of(edit_end) >= place_of(end) {
            if begins_before || ends_behind {
                // More than the statement was replaced, up to the whole text when a file is read again. It keeps its place, as far as there is text.
                let is_empty = place_of(edit.new_end) <= place_of(edit_start);
                let kept_end = if is_empty || place_of(edit.new_end) < place_of(end) { edit.new_end } else { end };
                start..kept_end
            } else {
                start..edit.new_end
            }
        } else {
            let is_cut_at_start = begins_before && place_of(edit_end) > place_of(start);
            let is_cut_at_end = ends_behind;
            let is_put_in_inside = place_of(edit_start) == place_of(start) && place_of(edit_end) > place_of(start);
            let new_start = if is_cut_at_start {
                edit.new_end
            } else if is_put_in_inside || place_of(edit_start) > place_of(start) {
                start
            } else {
                edit.map(start)
            };
            new_start..if is_cut_at_end { edit_start } else { edit.map(end) }
        };
        (place_of(moved.start) < place_of(moved.end)).then_some(moved)
    }
}

/// Returns the line and the column of `position`, by which places are compared. Without a column it is the start of the line.
fn place_of(position: SourcePosition) -> (u32, u32) {
    (position.line, position.column.unwrap_or(1).max(1))
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint.rs"]
mod tests;
