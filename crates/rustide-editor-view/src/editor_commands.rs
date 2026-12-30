//! The text editor's commands (EDITOR-049 to EDITOR-078, EDITOR-096 to EDITOR-114): one table, each row a command
//! with its shortcut and the action it runs on the target editor.

use std::{path::Path, rc::Rc};

use gpui::{App, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_editor::EditorModel;
use rustide_user_interface::{
    CommandDispatcher, CommandEnablement, CommandHandler, DocumentEntry, MaybeStartingCommandHandler, READ_THE_CLIPBOARD, active_document, open_document,
};

use crate::{
    AGENT_OPERATION_NOTE, ComparisonDocument, EditorView,
    compared_editor::ComparedRole,
    comparison_access::{ViewFinder, after_look},
    embedded_editor::editor_with_keyboard,
    focused_commands::FocusedAction,
    previewed_changes::PreviewedChanges,
};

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

impl EditorAction {
    /// Returns whether it is there to change the text.
    pub(crate) const fn changes_text(self) -> bool {
        match self {
            Self::Edit(EditAction::Copy) | Self::Caret(_) | Self::Outlining(_) | Self::View(_) => false,
            Self::Edit(_) => true,
        }
    }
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
    /// Adds a caret selecting from the argument `anchor` to `head`, or removes the caret there (EDITOR-096).
    AddSelection,
    /// Makes the primary selection go from the argument `anchor` to `head`, keeping the other carets.
    SetPrimarySelection,
    /// Adds a selection at the next occurrence of the selected text (EDITOR-097).
    InsertNextMatching,
    /// Moves the newest selection to the next occurrence (EDITOR-098).
    SkipNextMatching,
    /// Selects every occurrence of the selected text (EDITOR-099).
    InsertAllMatching,
    /// Extends the column carets (EDITOR-103).
    Column(CaretTarget),
    /// Selects the rectangle between the arguments' lines and columns, a caret on each line (EDITOR-104).
    ColumnRectangle,
    /// Moves each caret to the other end of its selection (EDITOR-112).
    SwapAnchor,
    /// Moves to the matching bracket (EDITOR-113).
    GoToBrace,
    /// Selects up to the matching bracket.
    GoToBraceExtend,
    /// Grows the selection to the next unit (EDITOR-108).
    ExpandSelection,
    /// Steps the selection back.
    ContractSelection,
    /// Grows the selection to the braced block around it.
    ExpandToBlock,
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
    /// Cuts (EDITOR-070, EDITOR-071).
    Cut,
    /// Copies.
    Copy,
    /// Pastes.
    Paste,
    /// Pastes the text of the clipboard history that the argument `entry` names (MENUBAR-062).
    PasteFromHistory,
    /// Inserts the argument `text` as typing does (EDITOR-064).
    InsertText,
    /// Switches between inserting and overwriting (OVERWRITE-001).
    ToggleOverwriteMode,
    /// Moves the selected lines up (EDITOR-105).
    MoveLinesUp,
    /// Moves the selected lines down.
    MoveLinesDown,
    /// Duplicates the line or the selection (EDITOR-106).
    Duplicate,
    /// Opens a line above (EDITOR-107).
    OpenLineAbove,
    /// Opens a line below.
    OpenLineBelow,
    /// Makes the selection upper case (EDITOR-109).
    Uppercase,
    /// Makes the selection lower case.
    Lowercase,
    /// Comments the selected lines (EDITOR-110).
    Comment,
    /// Uncomments the selected lines.
    Uncomment,
    /// Comments or uncomments the selected lines.
    ToggleComment,
    /// Swaps the caret's line with the next (EDITOR-111).
    TransposeLines,
    /// Swaps the caret's word with the next.
    TransposeWords,
    /// Deletes the spaces and tabs around the caret (EDITOR-114).
    DeleteHorizontalWhiteSpace,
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
    /// Zooms to the argument `percent`, a whole number from 20 to 400 with or without a percent sign (EDITOR-042).
    SetZoom,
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

/// The input of `editor.set-zoom`.
const ZOOM_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "percent",
        description: "The zoom, a whole number of percent from 20 to 400, such as 150 or 150%.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// The input of `editor.select-column-rectangle`.
const COLUMN_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter { name: "anchorLine", description: "The 1-based line where the rectangle starts.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "anchorColumn", description: "The 1-based column where the rectangle starts.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "headLine", description: "The 1-based line of the rectangle's moving corner.", kind: ParameterKind::Text, is_required: true },
    CommandParameter { name: "headColumn", description: "The 1-based column of the rectangle's moving corner.", kind: ParameterKind::Text, is_required: true },
];

/// The input of `editor.toggle-outlining-at-line`.
const LINE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter { name: "line", description: "The 1-based number of the line whose glyph to click.", kind: ParameterKind::Text, is_required: true },
];

/// Every editor command: identifier, label, shortcut text and action.
pub(crate) const EDITOR_COMMANDS: [(&str, &str, Option<&str>, EditorAction); 94] = [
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
    ("editor.set-zoom", "Set Zoom", None, EditorAction::View(ViewAction::SetZoom)),
    ("editor.insert-text", "Insert Text", None, EditorAction::Edit(EditAction::InsertText)),
    ("edit.toggle-overwrite-mode", "Toggle Overwrite Mode", Some("Ins"), EditorAction::Edit(EditAction::ToggleOverwriteMode)),
    ("editor.set-selection", "Set Selection", None, EditorAction::Caret(CaretAction::SetSelection)),
    ("edit.insert-caret", "Add Caret", None, EditorAction::Caret(CaretAction::AddSelection)),
    ("editor.set-primary-selection", "Set Primary Selection", None, EditorAction::Caret(CaretAction::SetPrimarySelection)),
    ("edit.insert-next-matching-caret", "Insert Next Matching Caret", Some("Shift+Alt+."), EditorAction::Caret(CaretAction::InsertNextMatching)),
    ("edit.skip-next-matching-caret", "Skip Next Matching Caret", Some("Ctrl+Shift+Alt+."), EditorAction::Caret(CaretAction::SkipNextMatching)),
    ("edit.insert-carets-at-all-matching", "Insert Carets at All Matching", Some("Shift+Alt+;"), EditorAction::Caret(CaretAction::InsertAllMatching)),
    ("editor.column-extend-up", "Column Extend Up", Some("Shift+Alt+Up Arrow"), EditorAction::Caret(CaretAction::Column(CaretTarget::Up))),
    ("editor.column-extend-down", "Column Extend Down", Some("Shift+Alt+Down Arrow"), EditorAction::Caret(CaretAction::Column(CaretTarget::Down))),
    ("editor.column-extend-left", "Column Extend Left", Some("Shift+Alt+Left Arrow"), EditorAction::Caret(CaretAction::Column(CaretTarget::Left))),
    ("editor.column-extend-right", "Column Extend Right", Some("Shift+Alt+Right Arrow"), EditorAction::Caret(CaretAction::Column(CaretTarget::Right))),
    (
        "editor.column-extend-word-left",
        "Column Extend to Previous Word",
        Some("Ctrl+Shift+Alt+Left Arrow"),
        EditorAction::Caret(CaretAction::Column(CaretTarget::WordLeft)),
    ),
    (
        "editor.column-extend-word-right",
        "Column Extend to Next Word",
        Some("Ctrl+Shift+Alt+Right Arrow"),
        EditorAction::Caret(CaretAction::Column(CaretTarget::WordRight)),
    ),
    (
        "editor.column-extend-line-start",
        "Column Extend to Line Start",
        Some("Shift+Alt+Home"),
        EditorAction::Caret(CaretAction::Column(CaretTarget::LineStart)),
    ),
    ("editor.column-extend-line-end", "Column Extend to Line End", Some("Shift+Alt+End"), EditorAction::Caret(CaretAction::Column(CaretTarget::LineEnd))),
    ("editor.select-column-rectangle", "Select Column Rectangle", None, EditorAction::Caret(CaretAction::ColumnRectangle)),
    ("edit.swap-anchor", "Swap Anchor", Some("Ctrl+K, Ctrl+A"), EditorAction::Caret(CaretAction::SwapAnchor)),
    ("edit.go-to-brace", "Go to Brace", Some("Ctrl+]"), EditorAction::Caret(CaretAction::GoToBrace)),
    ("edit.go-to-brace-extend", "Go to Brace Extend", Some("Ctrl+Shift+]"), EditorAction::Caret(CaretAction::GoToBraceExtend)),
    ("edit.expand-selection", "Expand Selection", Some("Shift+Alt+="), EditorAction::Caret(CaretAction::ExpandSelection)),
    ("edit.contract-selection", "Contract Selection", Some("Shift+Alt+-"), EditorAction::Caret(CaretAction::ContractSelection)),
    ("edit.expand-selection-to-containing-block", "Expand Selection to Containing Block", Some("Shift+Alt+]"), EditorAction::Caret(CaretAction::ExpandToBlock)),
    ("edit.move-selected-lines-up", "Move Selected Lines Up", Some("Alt+Up Arrow"), EditorAction::Edit(EditAction::MoveLinesUp)),
    ("edit.move-selected-lines-down", "Move Selected Lines Down", Some("Alt+Down Arrow"), EditorAction::Edit(EditAction::MoveLinesDown)),
    ("edit.duplicate", "Duplicate", Some("Ctrl+E, V"), EditorAction::Edit(EditAction::Duplicate)),
    ("edit.line-open-above", "Line Open Above", Some("Ctrl+Enter"), EditorAction::Edit(EditAction::OpenLineAbove)),
    ("edit.line-open-below", "Line Open Below", Some("Ctrl+Shift+Enter"), EditorAction::Edit(EditAction::OpenLineBelow)),
    ("edit.make-uppercase", "Make Uppercase", Some("Ctrl+Shift+U"), EditorAction::Edit(EditAction::Uppercase)),
    ("edit.make-lowercase", "Make Lowercase", Some("Ctrl+U"), EditorAction::Edit(EditAction::Lowercase)),
    ("edit.comment-selection", "Comment Selection", Some("Ctrl+K, Ctrl+C"), EditorAction::Edit(EditAction::Comment)),
    ("edit.uncomment-selection", "Uncomment Selection", Some("Ctrl+K, Ctrl+U"), EditorAction::Edit(EditAction::Uncomment)),
    ("edit.toggle-line-comment", "Toggle Line Comment", Some("Ctrl+/"), EditorAction::Edit(EditAction::ToggleComment)),
    ("edit.line-transpose", "Line Transpose", Some("Shift+Alt+T"), EditorAction::Edit(EditAction::TransposeLines)),
    ("edit.word-transpose", "Word Transpose", Some("Ctrl+Shift+T"), EditorAction::Edit(EditAction::TransposeWords)),
    (
        "edit.delete-horizontal-white-space",
        "Delete Horizontal White Space",
        Some("Ctrl+K, Ctrl+\\"),
        EditorAction::Edit(EditAction::DeleteHorizontalWhiteSpace),
    ),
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

/// Says whether a command applies to the text of the active document, or to `None` when there is none.
type TextCondition = fn(Option<&EditorModel>) -> bool;

/// The commands that need more than a text document, and when they are enabled (MENUBAR-031).
const ENABLED_WHEN: [(&str, TextCondition); 2] = [
    ("edit.skip-next-matching-caret", |model| model.is_some_and(|text| !text.selections().is_single())),
    ("edit.contract-selection", |model| model.is_some_and(EditorModel::can_contract_selection)),
];

/// The commands whose menu rows come and go, and when they are visible (MENUBAR-031). Hide Selection is the shell's until it is implemented.
const VISIBLE_WHEN: [(&str, TextCondition); 3] = [
    ("edit.hide-selection", |model| model.is_some_and(|text| text.selections().all().any(|selection| !selection.is_empty()))),
    ("edit.stop-outlining", |model| model.is_none_or(|text| text.settings().should_show_outlining)),
    ("edit.start-automatic-outlining", |model| model.is_some_and(|text| !text.settings().should_show_outlining)),
];

/// Returns every editor command.
pub(crate) fn editor_commands() -> Vec<(Command, Option<EditorAction>)> {
    let mut commands: Vec<(Command, Option<EditorAction>)> = EDITOR_COMMANDS
        .iter()
        .map(|(id, label, shortcut, action)| {
            let parameters = match action {
                EditorAction::Edit(EditAction::InsertText) => INSERT_TEXT_PARAMETERS,
                EditorAction::Caret(CaretAction::SetSelection | CaretAction::AddSelection | CaretAction::SetPrimarySelection) => SET_SELECTION_PARAMETERS,
                EditorAction::Caret(CaretAction::ColumnRectangle) => COLUMN_PARAMETERS,
                EditorAction::View(ViewAction::SetZoom) => ZOOM_PARAMETERS,
                EditorAction::Caret(_) | EditorAction::Edit(_) | EditorAction::Outlining(_) | EditorAction::View(_) => PATH_PARAMETERS,
            };
            let mut command = Command::new(CommandId::new(id), label).with_parameters(parameters).with_shortcut_context(KEY_CONTEXT);
            if let Some(shortcut) = shortcut {
                command = command.with_shortcut(shortcut);
            }
            if let Some(focused) = FocusedAction::of(*action) {
                command = command.with_icon(focused.icon());
            }
            if *action == EditorAction::Edit(EditAction::Paste) {
                command = command.with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_THE_CLIPBOARD)]));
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

/// Registers every editor command with its handler, when it is enabled (MENUBAR-030) and when menus list it.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_editor_commands(app: &mut App) -> Result<(), CommandError> {
    for (command, action) in editor_commands() {
        let id = command.id;
        if let Some(action) = action {
            let enablement: CommandEnablement = match FocusedAction::of(action) {
                Some(focused) => Rc::new(move |enabled_app| focused.is_enabled(id, enabled_app)),
                None => Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok()),
            };
            CommandDispatcher::set_enablement(app, id, enablement);
        }
        match action {
            Some(handled) => CommandDispatcher::register_maybe_starting(app, command.with_result_note(AGENT_OPERATION_NOTE), handler_for(id, handled))?,
            None => CommandDispatcher::register(app, command, None)?,
        }
    }
    for (id, condition) in ENABLED_WHEN {
        CommandDispatcher::set_enablement(app, CommandId::new(id), Rc::new(move |enabled_app| holds_for_active_text(condition, enabled_app)));
    }
    for (id, condition) in VISIBLE_WHEN {
        CommandDispatcher::set_visibility(app, CommandId::new(id), Rc::new(move |visible_app| holds_for_active_text(condition, visible_app)));
    }
    Ok(())
}

/// Returns what `condition` says about the text of the active document.
fn holds_for_active_text(condition: TextCondition, app: &App) -> bool {
    let editor = target_editor(None, app).ok();
    condition(editor.as_ref().and_then(|view| view.read(app).model()))
}

/// Returns the handler of the command `id`, which runs `action` on the target editor. When no document is named, a focused action goes to the text field or the
/// tool window in use instead.
fn handler_for(id: CommandId, action: EditorAction) -> MaybeStartingCommandHandler {
    let find: ViewFinder<EditorView> = if FocusedAction::of(action).is_some() { FocusedAction::text_with_notes } else { active_text_with_notes };
    let check = move |editor: &EditorView, app: &App| if action.changes_text() { editor.check_access(app) } else { Ok(()) };
    after_look_at_notes(find, check, move |arguments, app| {
        let path = arguments.get("path");
        let editor = match FocusedAction::of(action).filter(|_| path.is_none()) {
            Some(focused) => match focused.run_or_editor(id, app)? {
                Some(editor) => editor,
                None => return Ok(()),
            },
            None => target_editor(path, app)?,
        };
        editor.update(app, |view, context| {
            if let EditorAction::Caret(CaretAction::SetSelection | CaretAction::AddSelection | CaretAction::SetPrimarySelection) = action {
                view.open_regions_around(arguments);
            }
            view.run_action(action, arguments, context)
        })
    })
}

/// Returns the handler of a command that does `act` with the editor that has the keyboard, or with that of the argument `path`. When `find` finds a text with
/// notes beside its lines, an agent acts on it only after a look at the disk, and `check` says at once what can be said without one ([`after_look`]).
pub(crate) fn after_look_at_notes(
    find: ViewFinder<EditorView>,
    check: impl Fn(&EditorView, &App) -> Result<(), String> + 'static,
    act: impl Fn(&CommandArguments, &mut App) -> Result<(), String> + 'static,
) -> MaybeStartingCommandHandler {
    let act: CommandHandler = Rc::new(act);
    let named = Rc::clone(&act);
    let check_now = move |_: &CommandArguments, app: &App| {
        find(app).map_or(Ok(()), |editor| {
            let view = editor.read(app);
            view.check_text_may_be_taken(app)?;
            check(view, app)
        })
    };
    let looking = after_look(find, check_now, move |arguments, app| act(arguments, app));
    Rc::new(move |arguments, app| if arguments.get("path").is_some() { named(arguments, app).map(|()| None) } else { looking(arguments, app) })
}

/// Returns the editor of the active tab when it has notes beside its lines.
pub(crate) fn active_text_with_notes(app: &App) -> Option<Entity<EditorView>> {
    text_with_notes(&active_document(app)?, app)
}

/// Returns the editor that `entry`, a tab of a feature, holds: one with notes beside its lines, or the part of the tab that has the keyboard.
pub(crate) fn text_with_notes(entry: &DocumentEntry, app: &App) -> Option<Entity<EditorView>> {
    let is_held = |editor: &Entity<EditorView>| editor.read(app).embedding.compared_role().is_some_and(ComparedRole::is_held_by_feature);
    entry.main_view(app).downcast::<EditorView>().ok().filter(is_held)
}

/// Returns the editor of the open document at `path`, or the part of the active document that has the keyboard when `path` is `None`, or why there is
/// none.
pub(crate) fn target_editor(path: Option<&str>, app: &App) -> Result<Entity<EditorView>, String> {
    if path.is_none()
        && let Some(code) = previewed_code(app)?
    {
        return Ok(code);
    }
    let editor = document_editor(path, app)?;
    // A command that names no document acts on the part of the active one that has the keyboard (PEEK-013).
    if path.is_none() { editor_with_keyboard(editor, app) } else { Ok(editor) }
}

/// Returns the editor in the dialog Preview Changes while that has the keyboard, which then takes the place of the active document (QUICKACT-011).
///
/// # Errors
///
/// Returns that its text is closed to the agent that wants it.
pub(crate) fn previewed_code(app: &App) -> Result<Option<Entity<EditorView>>, String> {
    let code = PreviewedChanges::code_with_keyboard(app);
    if let Some(editor) = &code {
        editor.read(app).check_text_may_be_taken(app)?;
    }
    Ok(code)
}

/// Returns the editor of the open document at `path`, or of the active document when `path` is `None`, or why there is none. It is never an editor
/// embedded in that one.
pub(crate) fn document_editor(path: Option<&str>, app: &App) -> Result<Entity<EditorView>, String> {
    match path {
        Some(path) => editor_of(&open_document(app, Path::new(path)).ok_or_else(|| format!("{path} is not open."))?),
        None => editor_in_use(&active_document(app).ok_or_else(|| "No document is open.".to_owned())?, app),
    }
}

/// Returns the text editor that a command acts on which names no document, while `entry` is the active one: its editor, or the side of a comparison that has
/// the keyboard (COMPARE-046).
///
/// # Errors
///
/// Returns why there is none: another editor shows the document, or the earlier text of a comparison has the keyboard, which is closed to the agent that wants
/// this (COMPARE-105). The text at the right is the document, whose own rules hold wherever it is shown.
pub(crate) fn editor_in_use(entry: &DocumentEntry, app: &App) -> Result<Entity<EditorView>, String> {
    let Ok(comparison) = entry.main_view(app).downcast::<ComparisonDocument>() else {
        // A tab of a feature can hold an editor of its own, whose text is closed to an agent that may not use the file (GITLINK-041).
        if let Some(editor) = text_with_notes(entry, app) {
            editor.read(app).check_text_may_be_taken(app)?;
            return Ok(editor);
        }
        return editor_of(entry);
    };
    comparison.read(app).side_in_use(app)
}

/// Returns the text editor that shows the document `entry`.
///
/// # Errors
///
/// Returns why there is none: another editor shows it.
pub fn editor_of(entry: &DocumentEntry) -> Result<Entity<EditorView>, String> {
    entry.view().clone().downcast::<EditorView>().map_err(|_| format!("{} is not open in the text editor.", entry.path().display()))
}

#[cfg(test)]
#[path = "../tests/unit/editor_commands.rs"]
mod tests;
