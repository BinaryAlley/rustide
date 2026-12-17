//! The text editor's commands (EDITOR-049 to EDITOR-078): one table, each row a command with its shortcut and the
//! action it runs on the target editor.

use std::{path::Path, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, active_document, open_document};

use crate::EditorView;

/// The key context of the editor: its commands' shortcuts work only while an editor holds the focus.
pub(crate) const KEY_CONTEXT: &str = "Editor";

/// Where a caret movement goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaretTarget {
    /// One character left (EDITOR-049).
    Left,
    /// One character right.
    Right,
    /// The previous word (EDITOR-051).
    WordLeft,
    /// The next word.
    WordRight,
    /// One row up (EDITOR-049).
    Up,
    /// One row down.
    Down,
    /// One page up (EDITOR-052).
    PageUp,
    /// One page down.
    PageDown,
    /// The line's first character, then its start (EDITOR-050).
    LineStart,
    /// The line's end.
    LineEnd,
    /// The document's start (EDITOR-053).
    DocumentStart,
    /// The document's end.
    DocumentEnd,
    /// The view's top row (EDITOR-054).
    ViewTop,
    /// The view's bottom row.
    ViewBottom,
}

/// What an editor command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorAction {
    /// Moves the caret or changes the selection.
    Caret(CaretAction),
    /// Changes the text or copies it.
    Edit(EditAction),
    /// Collapses or expands regions.
    Outlining(OutliningAction),
    /// Scrolls or zooms the view, leaving the text and the caret alone.
    View(ViewAction),
}

/// A command that moves the caret or changes the selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CaretAction {
    /// Moves the caret, collapsing the selection.
    Move(CaretTarget),
    /// Moves the caret, extending the selection (EDITOR-056).
    Select(CaretTarget),
    /// Selects everything (EDITOR-057).
    SelectAll,
    /// Clears the selection (EDITOR-058).
    ClearSelection,
    /// Selects from the argument `anchor` to `head` (EDITOR-059).
    SetSelection,
}

/// A command that changes the text or copies it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditAction {
    /// Deletes back (EDITOR-065).
    DeleteBackward,
    /// Deletes forward.
    DeleteForward,
    /// Deletes back to the word's start.
    DeleteWordBackward,
    /// Deletes on to the next word.
    DeleteWordForward,
    /// Breaks the line (EDITOR-066).
    NewLine,
    /// Indents (EDITOR-067).
    Indent,
    /// Outdents (EDITOR-068).
    Outdent,
    /// Cuts the caret's lines (EDITOR-072).
    CutLines,
    /// Deletes the caret's lines.
    DeleteLines,
    /// Undoes (EDITOR-069).
    Undo,
    /// Redoes.
    Redo,
    /// Cuts (EDITOR-070, EDITOR-071).
    Cut,
    /// Copies.
    Copy,
    /// Pastes.
    Paste,
    /// Inserts the argument `text` as typing does (EDITOR-064).
    InsertText,
}

/// A command that collapses or expands regions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutliningAction {
    /// Collapses or expands the region at the caret (EDITOR-073).
    ToggleExpansion,
    /// Sets every region alike (EDITOR-074).
    ToggleAll,
    /// Turns outlining off (EDITOR-076).
    Stop,
    /// Turns outlining on.
    Start,
    /// Collapses or expands the region whose glyph is on the argument `line` (EDITOR-014).
    ToggleAtLine,
}

/// A command that scrolls or zooms the view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ViewAction {
    /// Scrolls up a line without moving the caret (EDITOR-040).
    ScrollLineUp,
    /// Scrolls down a line.
    ScrollLineDown,
    /// Zooms in a step (EDITOR-078).
    ZoomIn,
    /// Zooms out a step.
    ZoomOut,
    /// Zooms to a level in percent (EDITOR-042).
    Zoom(u16),
}

/// The input every editor command takes: which document, the active one by default.
const PATH_PARAMETER: CommandParameter = CommandParameter {
    name: "path",
    description: "The path of an open text document, as the state shell.documents lists it; the active document when left out.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// The input of the commands that take only the document.
const PATH_PARAMETERS: &[CommandParameter] = &[PATH_PARAMETER];

/// The input of `editor.insert-text`.
const INSERT_TEXT_PARAMETERS: &[CommandParameter] =
    &[PATH_PARAMETER, CommandParameter { name: "text", description: "The text to type at the caret.", kind: ParameterKind::Text, is_required: true }];

/// The input of `editor.set-selection`.
const SET_SELECTION_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter { name: "anchor", description: "Where the selection starts, as a byte offset in the text.", kind: ParameterKind::Text, is_required: true },
    CommandParameter {
        name: "head",
        description: "Where the caret goes, as a byte offset in the text; the anchor when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of `editor.toggle-outlining-at-line`.
const LINE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter { name: "line", description: "The 1-based number of the line whose glyph to click.", kind: ParameterKind::Text, is_required: true },
];

/// Every editor command: identifier, label, shortcut text and action.
pub(crate) const EDITOR_COMMANDS: [(&str, &str, Option<&str>, EditorAction); 61] = [
    ("editor.caret-left", "Move Left", Some("Left Arrow"), EditorAction::Caret(CaretAction::Move(CaretTarget::Left))),
    ("editor.caret-right", "Move Right", Some("Right Arrow"), EditorAction::Caret(CaretAction::Move(CaretTarget::Right))),
    ("editor.caret-up", "Move Up", Some("Up Arrow"), EditorAction::Caret(CaretAction::Move(CaretTarget::Up))),
    ("editor.caret-down", "Move Down", Some("Down Arrow"), EditorAction::Caret(CaretAction::Move(CaretTarget::Down))),
    ("editor.caret-word-left", "Previous Word", Some("Ctrl+Left Arrow"), EditorAction::Caret(CaretAction::Move(CaretTarget::WordLeft))),
    ("editor.caret-word-right", "Next Word", Some("Ctrl+Right Arrow"), EditorAction::Caret(CaretAction::Move(CaretTarget::WordRight))),
    ("editor.caret-page-up", "Page Up", Some("Page Up"), EditorAction::Caret(CaretAction::Move(CaretTarget::PageUp))),
    ("editor.caret-page-down", "Page Down", Some("Page Down"), EditorAction::Caret(CaretAction::Move(CaretTarget::PageDown))),
    ("editor.caret-line-start", "Line Start", Some("Home"), EditorAction::Caret(CaretAction::Move(CaretTarget::LineStart))),
    ("editor.caret-line-end", "Line End", Some("End"), EditorAction::Caret(CaretAction::Move(CaretTarget::LineEnd))),
    ("editor.caret-document-start", "Document Start", Some("Ctrl+Home"), EditorAction::Caret(CaretAction::Move(CaretTarget::DocumentStart))),
    ("editor.caret-document-end", "Document End", Some("Ctrl+End"), EditorAction::Caret(CaretAction::Move(CaretTarget::DocumentEnd))),
    ("editor.caret-view-top", "View Top", Some("Ctrl+Page Up"), EditorAction::Caret(CaretAction::Move(CaretTarget::ViewTop))),
    ("editor.caret-view-bottom", "View Bottom", Some("Ctrl+Page Down"), EditorAction::Caret(CaretAction::Move(CaretTarget::ViewBottom))),
    ("editor.select-left", "Extend Left", Some("Shift+Left Arrow"), EditorAction::Caret(CaretAction::Select(CaretTarget::Left))),
    ("editor.select-right", "Extend Right", Some("Shift+Right Arrow"), EditorAction::Caret(CaretAction::Select(CaretTarget::Right))),
    ("editor.select-up", "Extend Up", Some("Shift+Up Arrow"), EditorAction::Caret(CaretAction::Select(CaretTarget::Up))),
    ("editor.select-down", "Extend Down", Some("Shift+Down Arrow"), EditorAction::Caret(CaretAction::Select(CaretTarget::Down))),
    ("editor.select-word-left", "Extend to Previous Word", Some("Ctrl+Shift+Left Arrow"), EditorAction::Caret(CaretAction::Select(CaretTarget::WordLeft))),
    ("editor.select-word-right", "Extend to Next Word", Some("Ctrl+Shift+Right Arrow"), EditorAction::Caret(CaretAction::Select(CaretTarget::WordRight))),
    ("editor.select-page-up", "Extend Page Up", Some("Shift+Page Up"), EditorAction::Caret(CaretAction::Select(CaretTarget::PageUp))),
    ("editor.select-page-down", "Extend Page Down", Some("Shift+Page Down"), EditorAction::Caret(CaretAction::Select(CaretTarget::PageDown))),
    ("editor.select-line-start", "Extend to Line Start", Some("Shift+Home"), EditorAction::Caret(CaretAction::Select(CaretTarget::LineStart))),
    ("editor.select-line-end", "Extend to Line End", Some("Shift+End"), EditorAction::Caret(CaretAction::Select(CaretTarget::LineEnd))),
    ("editor.select-document-start", "Extend to Document Start", Some("Ctrl+Shift+Home"), EditorAction::Caret(CaretAction::Select(CaretTarget::DocumentStart))),
    ("editor.select-document-end", "Extend to Document End", Some("Ctrl+Shift+End"), EditorAction::Caret(CaretAction::Select(CaretTarget::DocumentEnd))),
    ("editor.select-view-top", "Extend to View Top", Some("Ctrl+Shift+Page Up"), EditorAction::Caret(CaretAction::Select(CaretTarget::ViewTop))),
    ("editor.select-view-bottom", "Extend to View Bottom", Some("Ctrl+Shift+Page Down"), EditorAction::Caret(CaretAction::Select(CaretTarget::ViewBottom))),
    ("edit.select-all", "Select All", Some("Ctrl+A"), EditorAction::Caret(CaretAction::SelectAll)),
    ("editor.clear-selection", "Clear Selection", Some("Esc"), EditorAction::Caret(CaretAction::ClearSelection)),
    ("editor.delete-backward", "Delete Backward", Some("Backspace"), EditorAction::Edit(EditAction::DeleteBackward)),
    ("edit.delete", "Delete", Some("Del"), EditorAction::Edit(EditAction::DeleteForward)),
    ("editor.delete-word-backward", "Delete Word Backward", Some("Ctrl+Backspace"), EditorAction::Edit(EditAction::DeleteWordBackward)),
    ("editor.delete-word-forward", "Delete Word Forward", Some("Ctrl+Del"), EditorAction::Edit(EditAction::DeleteWordForward)),
    ("editor.new-line", "New Line", Some("Enter"), EditorAction::Edit(EditAction::NewLine)),
    ("editor.indent", "Indent", Some("Tab"), EditorAction::Edit(EditAction::Indent)),
    ("editor.outdent", "Outdent", Some("Shift+Tab"), EditorAction::Edit(EditAction::Outdent)),
    ("edit.line-cut", "Line Cut", Some("Ctrl+L"), EditorAction::Edit(EditAction::CutLines)),
    ("edit.line-delete", "Line Delete", Some("Ctrl+Shift+L"), EditorAction::Edit(EditAction::DeleteLines)),
    ("edit.undo", "Undo", Some("Ctrl+Z"), EditorAction::Edit(EditAction::Undo)),
    ("edit.redo", "Redo", Some("Ctrl+Y"), EditorAction::Edit(EditAction::Redo)),
    ("edit.cut", "Cut", Some("Ctrl+X"), EditorAction::Edit(EditAction::Cut)),
    ("edit.copy", "Copy", Some("Ctrl+C"), EditorAction::Edit(EditAction::Copy)),
    ("edit.paste", "Paste", Some("Ctrl+V"), EditorAction::Edit(EditAction::Paste)),
    ("edit.toggle-outlining-expansion", "Toggle Outlining Expansion", Some("Ctrl+M, Ctrl+M"), EditorAction::Outlining(OutliningAction::ToggleExpansion)),
    ("edit.toggle-all-outlining", "Toggle All Outlining", Some("Ctrl+M, Ctrl+L"), EditorAction::Outlining(OutliningAction::ToggleAll)),
    ("edit.stop-outlining", "Stop Outlining", Some("Ctrl+M, Ctrl+P"), EditorAction::Outlining(OutliningAction::Stop)),
    ("edit.start-automatic-outlining", "Start Automatic Outlining", None, EditorAction::Outlining(OutliningAction::Start)),
    ("editor.scroll-line-up", "Scroll Line Up", Some("Ctrl+Up Arrow"), EditorAction::View(ViewAction::ScrollLineUp)),
    ("editor.scroll-line-down", "Scroll Line Down", Some("Ctrl+Down Arrow"), EditorAction::View(ViewAction::ScrollLineDown)),
    ("view.zoom-in", "Zoom In", Some("Ctrl+Shift+."), EditorAction::View(ViewAction::ZoomIn)),
    ("view.zoom-out", "Zoom Out", Some("Ctrl+Shift+,"), EditorAction::View(ViewAction::ZoomOut)),
    ("editor.zoom-20", "20 %", None, EditorAction::View(ViewAction::Zoom(20))),
    ("editor.zoom-50", "50 %", None, EditorAction::View(ViewAction::Zoom(50))),
    ("editor.zoom-70", "70 %", None, EditorAction::View(ViewAction::Zoom(70))),
    ("editor.zoom-100", "100 %", None, EditorAction::View(ViewAction::Zoom(100))),
    ("editor.zoom-150", "150 %", None, EditorAction::View(ViewAction::Zoom(150))),
    ("editor.zoom-200", "200 %", None, EditorAction::View(ViewAction::Zoom(200))),
    ("editor.zoom-400", "400 %", None, EditorAction::View(ViewAction::Zoom(400))),
    ("editor.insert-text", "Insert Text", None, EditorAction::Edit(EditAction::InsertText)),
    ("editor.set-selection", "Set Selection", None, EditorAction::Caret(CaretAction::SetSelection)),
];

/// The command that clicks an outlining glyph, kept apart from the table because it takes a line.
pub(crate) const TOGGLE_OUTLINING_AT_LINE: CommandId = CommandId::new("editor.toggle-outlining-at-line");

/// The commands of the zoom list, in order (EDITOR-042).
pub(crate) const ZOOM_PRESET_COMMANDS: [CommandId; 7] = [
    CommandId::new("editor.zoom-20"),
    CommandId::new("editor.zoom-50"),
    CommandId::new("editor.zoom-70"),
    CommandId::new("editor.zoom-100"),
    CommandId::new("editor.zoom-150"),
    CommandId::new("editor.zoom-200"),
    CommandId::new("editor.zoom-400"),
];

/// Collapse to Definitions needs to know which regions are definitions, which only a language service can tell.
const COLLAPSE_TO_DEFINITIONS: CommandId = CommandId::new("edit.collapse-to-definitions");

/// Returns every editor command.
pub(crate) fn editor_commands() -> Vec<(Command, Option<EditorAction>)> {
    let mut commands: Vec<(Command, Option<EditorAction>)> = EDITOR_COMMANDS
        .iter()
        .map(|(id, label, shortcut, action)| {
            let parameters = if *action == EditorAction::Edit(EditAction::InsertText) {
                INSERT_TEXT_PARAMETERS
            } else if *action == EditorAction::Caret(CaretAction::SetSelection) {
                SET_SELECTION_PARAMETERS
            } else {
                PATH_PARAMETERS
            };
            let mut command = Command::new(CommandId::new(id), label).with_parameters(parameters).with_shortcut_context(KEY_CONTEXT);
            if let Some(shortcut) = shortcut {
                command = command.with_shortcut(shortcut);
            }
            (command, Some(*action))
        })
        .collect();
    commands.push((
        Command::new(TOGGLE_OUTLINING_AT_LINE, "Toggle Outlining at Line").with_parameters(LINE_PARAMETERS).with_shortcut_context(KEY_CONTEXT),
        Some(EditorAction::Outlining(OutliningAction::ToggleAtLine)),
    ));
    commands.push((
        Command::new(COLLAPSE_TO_DEFINITIONS, "Collapse to Definitions").with_shortcut("Ctrl+M, Ctrl+O").with_shortcut_context(KEY_CONTEXT).not_implemented(),
        None,
    ));
    commands
}

/// Registers every editor command with its handler.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_editor_commands(app: &mut App) -> Result<(), CommandError> {
    for (command, action) in editor_commands() {
        CommandDispatcher::register(app, command, action.map(handler_for))?;
    }
    Ok(())
}

/// Returns the handler that runs `action` on the target editor.
fn handler_for(action: EditorAction) -> CommandHandler {
    Rc::new(move |arguments, app| {
        let editor = target_editor(arguments.get("path"), app)?;
        editor.update(app, |view, context| view.run_action(action, arguments, context))
    })
}

/// Returns the editor of the open document at `path`, or of the active document when `path` is `None`, or why there
/// is none.
pub(crate) fn target_editor(path: Option<&str>, app: &App) -> Result<Entity<EditorView>, String> {
    let entry = match path {
        Some(path) => open_document(app, Path::new(path)).ok_or_else(|| format!("{path} is not open."))?,
        None => active_document(app).ok_or_else(|| "No document is open.".to_owned())?,
    };
    entry.view().clone().downcast::<EditorView>().map_err(|_| format!("{} is not open in the text editor.", entry.path().display()))
}

#[cfg(test)]
#[path = "../tests/unit/editor_commands.rs"]
mod tests;
