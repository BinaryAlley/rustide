//! The command that moves the selected text to another place or copies it there (specs/editor/text-drag.md), which dropping dragged text runs too.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_editor::{EditorError, EditorModel, TextTransfer};
use rustide_text::ByteOffset;
use rustide_user_interface::{CommandDispatcher, FileAccess};

use crate::{
    AGENT_OPERATION_NOTE, EditorView,
    editor_commands::{active_text_with_notes, after_look_at_notes, document_editor, target_editor},
    editor_navigation::NavigationReport,
    split_editor::SplitPane,
};

/// Moves the selected text to a place, or copies it there (TEXTDRAG-040).
pub(crate) const MOVE_SELECTION: CommandId = CommandId::new("editor.move-selection");

/// The input of [`MOVE_SELECTION`].
const MOVE_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The path of the open document whose selected text is taken; the text with the keyboard when left out, the peek view included.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "offset",
        description: "Where the text goes, as a byte offset in the text that gets it as it is now.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    CommandParameter {
        name: "toPath",
        description: "The path of another open document that gets the text; the text stays in its document when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "copy",
        description: "true to leave the text where it was too; false, or left out, to move it.",
        kind: ParameterKind::Text,
        is_required: false,
    },
    CommandParameter {
        name: "pane",
        description: "The pane of a split editor that gets the text and the focus: upper or lower. The pane with the focus when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Where dropped text goes, and what becomes of it.
#[derive(Debug, Clone, Copy)]
struct WantedDrop {
    /// The place in the text that gets it.
    place: ByteOffset,
    /// The pane that gets it, when one is named.
    pane: Option<SplitPane>,
    /// Whether it is moved or copied.
    transfer: TextTransfer,
}

/// Registers the command.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_text_drag(app: &mut App) -> Result<(), CommandError> {
    let has_text = |enabled_app: &App| target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).model().is_some());
    CommandDispatcher::set_enablement(app, MOVE_SELECTION, Rc::new(has_text));
    let command = Command::new(MOVE_SELECTION, "Move Selection to Place").with_parameters(MOVE_PARAMETERS);
    CommandDispatcher::register_maybe_starting(
        app,
        command.with_result_note(AGENT_OPERATION_NOTE),
        after_look_at_notes(active_text_with_notes, |_, _| Ok(()), move_selection),
    )
}

/// Runs the command. Everything is checked before anything changes (TEXTDRAG-041).
fn move_selection(arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let source = target_editor(arguments.get("path"), app)?;
    let target = match arguments.get("toPath") {
        Some(path) => document_editor(Some(path), app)?,
        None => source.clone(),
    };
    let transfer = match arguments.get("copy") {
        None | Some("false") => TextTransfer::Move,
        Some("true") => TextTransfer::Copy,
        Some(other) => return Err(format!("The argument copy is true or false, not {other}.")),
    };
    source.read(app).check_selection_to_take(transfer, app)?;
    let view = target.read(app);
    view.check_access(app)?;
    let drop = WantedDrop { place: view.place_argument(arguments)?, pane: view.pane_argument(arguments)?, transfer };
    if source != target {
        return move_between(&source, &target, drop, app);
    }
    if view.model().is_some_and(|model| model.is_in_selection(drop.place, transfer)) {
        return Err("The text cannot be dropped into itself: the place is in the selection.".to_owned());
    }
    target.update(app, |target_view, context| target_view.move_within(drop, context))
}

/// Puts the selected text of `source` into `target`, another text, and takes it out of `source` when it is moved. Each has a step of its own to undo.
fn move_between(source: &Entity<EditorView>, target: &Entity<EditorView>, drop: WantedDrop, app: &mut App) -> Result<(), String> {
    let text = source.read(app).model().map_or_default(|model| model.copy().text);
    target.update(app, |view, context| view.take_drop(drop, context, |model| model.drop_text(&text, &[], drop.place, drop.transfer)))?;
    match drop.transfer {
        TextTransfer::Move => source.update(app, |view, context| view.change_and_follow(context, EditorModel::remove_moved_text)),
        TextTransfer::Copy => Ok(()),
    }
}

impl EditorView {
    /// Checks that text is selected here that may be read and, to be moved, taken out.
    fn check_selection_to_take(&self, transfer: TextTransfer, app: &App) -> Result<(), String> {
        match transfer {
            TextTransfer::Move => self.check_access(app)?,
            TextTransfer::Copy => FileAccess::now(app).check(self.file_path(), self.path_destination())?,
        }
        let is_selected = self.model().is_some_and(|model| model.selections().all().any(|selection| !selection.is_empty()));
        if is_selected { Ok(()) } else { Err(format!("Nothing is selected in {}.", self.file_path().display())) }
    }

    /// Returns the place that the argument `offset` names: the beginning of the character that it is in.
    fn place_argument(&self, arguments: &CommandArguments) -> Result<ByteOffset, String> {
        let text = arguments.get("offset").ok_or_else(|| "The argument offset is missing.".to_owned())?;
        let offset = text.parse::<usize>().map(ByteOffset::new).map_err(|_| format!("The argument offset must be a byte offset, not {text}."))?;
        let model = self.model().ok_or_else(|| format!("{} is not open yet.", self.file_path().display()))?;
        let length = model.snapshot().length();
        if offset > length {
            return Err(format!("The offset {text} is past the end of the text, which is {} bytes long.", length.get()));
        }
        Ok(model.place_to_drop_at(offset))
    }

    /// Returns the pane that the argument `pane` names, if it is there.
    fn pane_argument(&self, arguments: &CommandArguments) -> Result<Option<SplitPane>, String> {
        let Some(name) = arguments.get("pane") else { return Ok(None) };
        let pane = SplitPane::named(name).ok_or_else(|| format!("The pane is upper or lower, not {name}."))?;
        if self.split().is_none() {
            return Err(format!("{} is not split.", self.file_path().display()));
        }
        Ok(Some(pane))
    }

    /// Moves or copies the selected text to another place of this text, in one step to undo.
    fn move_within(&mut self, drop: WantedDrop, context: &mut Context<'_, Self>) -> Result<(), String> {
        // Each pane has its own selections, so what is taken is read before the other pane gets the focus.
        let model = self.model_mut()?;
        let text = model.copy().text;
        let taken = if drop.transfer == TextTransfer::Move { model.selected_ranges() } else { Vec::new() };
        self.take_drop(drop, context, |target| target.drop_text(&text, &taken, drop.place, drop.transfer))
    }

    /// Lets `put` put dropped text in, in the pane that gets it, which has the focus and the keyboard then (TEXTDRAG-021, TEXTDRAG-030).
    fn take_drop(
        &mut self,
        drop: WantedDrop,
        context: &mut Context<'_, Self>,
        put: impl FnOnce(&mut EditorModel) -> Result<(), EditorError>,
    ) -> Result<(), String> {
        if let Some(pane) = drop.pane {
            self.focus_pane(pane, context);
        }
        if self.has_keyboard_inside() {
            self.set_keyboard_inside(false, context);
        }
        self.change_and_follow(context, put)
    }

    /// Lets `change` change the text and brings everything up to date that follows it.
    ///
    /// # Errors
    ///
    /// Returns why the text cannot be changed.
    pub(crate) fn change_and_follow(
        &mut self,
        context: &mut Context<'_, Self>,
        change: impl FnOnce(&mut EditorModel) -> Result<(), EditorError>,
    ) -> Result<(), String> {
        if self.changes_document() {
            return self.change_document(context, |view, document_context| view.change_and_follow(document_context, change));
        }
        let model = self.model_to_change(context)?;
        let version = model.version();
        change(model).map_err(|error| error.to_string())?;
        self.close_completion(context);
        self.follow_action(version, NavigationReport::MovementsAndEdits, None, context);
        Ok(())
    }
}
