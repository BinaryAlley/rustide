//! What the tests for replacing share: the names of the commands and of the parts of the box, and a document whose box is ready to replace.
//!
//! The names are those of QUICKFIND-025. The debug selectors of the parts are named here, as those of the rest of the box are in [`crate::find_box`].

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::quick_find_shell::QuickFindShell;

/// Opens the box with the row for the new text (QUICKFIND-001).
pub(crate) const QUICK_REPLACE: &str = "edit.quick-replace";

/// Replaces the selected match and goes to the next one (QUICKFIND-020).
pub(crate) const REPLACE_NEXT: &str = "quick-find.replace-next";

/// Replaces every match (QUICKFIND-021).
pub(crate) const REPLACE_ALL: &str = "quick-find.replace-all";

/// Opens Replace in Files with what is in the box (QUICKFIND-055).
pub(crate) const REPLACE_IN_FILES: &str = "quick-find.replace-in-files";

/// Takes back the last step of the active document, or of what has the focus.
pub(crate) const UNDO: &str = "edit.undo";

/// Makes the step again that was taken back last.
pub(crate) const REDO: &str = "edit.redo";

/// The box for the new text, with the arrow of its list.
pub(crate) const NEW_TEXT: &str = "quick-find-new-text";

/// The arrow that opens the list of earlier new texts.
pub(crate) const NEW_TEXT_LIST_BUTTON: &str = "quick-find-new-text-list-button";

/// The open list of earlier new texts.
pub(crate) const NEW_TEXT_LIST: &str = "quick-find-new-text-list";

/// The heading "Search options" in that list.
pub(crate) const NEW_TEXT_LIST_HEADING: &str = "quick-find-new-text-list-heading";

/// The entry "Replace In Files..." at its end.
pub(crate) const REPLACE_IN_FILES_ROW: &str = "quick-find.replace-in-files-row";

/// The button Replace Next.
pub(crate) const REPLACE_NEXT_BUTTON: &str = "quick-find.replace-next-button";

/// The button Replace All.
pub(crate) const REPLACE_ALL_BUTTON: &str = "quick-find.replace-all-button";

/// The button of the option Preserve case.
pub(crate) const PRESERVE_CASE_BUTTON: &str = "quick-find-option-preserveCase";

/// Returns a shell with a document that holds `contents`, the caret at its start, and a box that is ready to replace `text` by `new_text`.
///
/// # Errors
///
/// Returns why the shell could not be set up.
pub(crate) fn ready_to_replace(contents: &str, (text, new_text): (&str, &str)) -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", contents)?;
    open_to_replace(&shell, (text, new_text));
    Ok(shell)
}

/// Opens the box over the active document of `shell` and makes it ready to replace `text` by `new_text`.
///
/// # Panics
///
/// Panics when there is no such box, which makes the test fail.
pub(crate) fn open_to_replace(shell: &QuickFindShell, (text, new_text): (&str, &str)) {
    let opened = shell.run(QUICK_REPLACE, &[]);
    assert_eq!(opened, CommandOutcome::Completed, "the box does not open");
    shell.choose("text", text);
    shell.choose("newText", new_text);
}

/// Puts the focus into the active document, because Undo acts on the text with the focus, and returns the names of the steps that Undo can take back there,
/// the latest first.
pub(crate) fn undo_steps(shell: &QuickFindShell) -> Vec<String> {
    shell.focus_document();
    let steps = shell.state("shell.undo-steps").get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    steps.iter().filter_map(|step| step.get("name")?.as_str().map(str::to_owned)).collect()
}

/// Returns whether the active document has changes that are not saved.
pub(crate) fn is_unsaved(shell: &QuickFindShell) -> bool {
    let documents = shell.state("shell.documents");
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let active = all.iter().find(|document| document.get("path") == documents.get("active"));
    active.and_then(|document| document.get("isDirty")) == Some(&json!(true))
}
