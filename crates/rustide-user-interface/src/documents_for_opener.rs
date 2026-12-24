//! The rule which remembered documents come back for whoever opened the solution (SOLSTATE-027).

use rustide_workspace::RememberedDocument;

/// Returns those of the `remembered` documents that come back, depending on who opened the solution: all of them for a person, and none for an agent, which
/// could read what they hold.
///
/// This is the one place for that rule. It is asked before anything looks at the files, so that an agent does not learn from what happens which of them exist.
/// What is remembered stays as it was after an agent has opened the solution, whatever this returns.
pub(crate) fn documents_for_opener(remembered: Vec<RememberedDocument>, is_opened_by_agent: bool) -> Vec<RememberedDocument> {
    if is_opened_by_agent { Vec::new() } else { remembered }
}
