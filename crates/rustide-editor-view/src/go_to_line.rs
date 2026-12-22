//! Going to a line by its number (specs/editor/go-to-line.md): the commands, and the [`GoToLineForm`] behind the dialog that asks for the number.

use std::rc::Rc;

use gpui::{App, AppContext as _, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_text::LineIndex;
use rustide_user_interface::{CommandDispatcher, ModalDialog, TextSurfaceFocus};
use serde_json::{Value, json};

use crate::{
    EditorView,
    completion_commands::PATH_PARAMETER,
    editor_commands::{document_editor, target_editor},
    editor_navigation::NavigationReport,
    editor_view::PlaceToShow,
    go_to_line_dialog::GoToLineDialog,
};

/// Edit > Go To > Go To Line... (GOTOLINE-001).
const GO_TO_LINE: CommandId = CommandId::new("edit.go-to-line");

/// Puts text in the box of the dialog, as typing does.
pub(crate) const SET_LINE_TO_GO_TO: CommandId = CommandId::new("edit.set-line-to-go-to");

/// OK in the dialog.
pub(crate) const CONFIRM_GO_TO_LINE: CommandId = CommandId::new("edit.confirm-go-to-line");

/// Cancel in the dialog.
pub(crate) const CANCEL_GO_TO_LINE: CommandId = CommandId::new("edit.cancel-go-to-line");

/// The input of [`GO_TO_LINE`] (GOTOLINE-005).
const GO_TO_LINE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "line",
        description: "The number of the line to go to, counted from 1; one beyond the end goes to the last line. Without it a dialog asks for the number.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The input of [`SET_LINE_TO_GO_TO`].
const SET_LINE_PARAMETERS: &[CommandParameter] = &[
    PATH_PARAMETER,
    CommandParameter {
        name: "text",
        description: "What the box then holds; a line number, counted from 1, to go there.",
        kind: ParameterKind::Text,
        is_required: true,
    },
];

/// What a command says that needs the dialog while there is none.
const NO_DIALOG: &str = "The dialog Go To Line is not open.";

/// The dialog of one editor while it is open. Its window draws it, and without a main window it is the whole dialog.
#[derive(Debug)]
pub(crate) struct GoToLineForm {
    /// What the box holds.
    text: String,
    /// The dialog's window, if it has one.
    window: Option<ModalDialog>,
}

impl GoToLineForm {
    /// Returns what the box holds.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Returns whether OK can be pressed (GOTOLINE-003).
    pub(crate) fn can_confirm(&self) -> bool {
        line_number(&self.text).is_some()
    }

    /// Closes the dialog's window, if it has one.
    pub(crate) fn close(self, app: &mut App) {
        if let Some(window) = self.window {
            window.close(app);
        }
    }
}

impl EditorView {
    /// Returns the number of lines of the document, or 0 while it is not open.
    pub(crate) fn line_count(&self) -> usize {
        self.model().map_or(0, |model| model.snapshot().line_count())
    }

    /// Returns the dialog as state.
    pub(crate) fn go_to_line_state(&self) -> Value {
        self.go_to_line.as_ref().map_or(Value::Null, |form| json!({ "text": form.text, "lineCount": self.line_count(), "isOkEnabled": form.can_confirm() }))
    }

    /// Goes to the line whose number is `line`, or opens the dialog that asks for it.
    fn go_to_line_or_ask(&mut self, line: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        if let Some(line) = line {
            return self.go_to_line_number(line, context);
        }
        if let Some(form) = &self.go_to_line {
            if let Some(window) = form.window {
                window.bring_to_front(context);
            }
            return Ok(());
        }
        let caret_line = self.model_mut()?.caret_line();
        self.go_to_line = Some(GoToLineForm { text: caret_line.get().saturating_add(1).to_string(), window: None });
        let window = GoToLineDialog::open(&context.entity(), context);
        if let Some(form) = &mut self.go_to_line {
            form.window = window;
        }
        context.notify();
        Ok(())
    }

    /// Puts `text` in the dialog's box.
    fn set_line_to_go_to(&mut self, text: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.go_to_line.as_mut().ok_or_else(|| NO_DIALOG.to_owned())?;
        text.clone_into(&mut form.text);
        context.notify();
        Ok(())
    }

    /// Goes to the line in the dialog's box and closes the dialog, or fails and leaves it open.
    fn confirm_go_to_line(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let text = self.go_to_line.as_ref().map(|form| form.text.clone()).ok_or_else(|| NO_DIALOG.to_owned())?;
        self.go_to_line_number(&text, context)?;
        self.cancel_go_to_line(context)
    }

    /// Closes the dialog.
    fn cancel_go_to_line(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let form = self.go_to_line.take().ok_or_else(|| NO_DIALOG.to_owned())?;
        form.close(context);
        context.notify();
        Ok(())
    }

    /// Puts the caret at the beginning of the line whose number is `line`, or of the last one, shows it and gives the text the focus (GOTOLINE-004).
    fn go_to_line_number(&mut self, line: &str, context: &mut Context<'_, Self>) -> Result<(), String> {
        let number = line_number(line).ok_or_else(|| format!("\"{line}\" is not a line number. Enter a whole number of 1 or more."))?;
        let snapshot = self.model_mut()?.snapshot();
        let index = LineIndex::new(number.min(snapshot.line_count()).saturating_sub(1));
        let start = snapshot.position_of(snapshot.line_start(index).unwrap_or_default());
        self.go_to_place(start..start, PlaceToShow::CaretInMiddle, NavigationReport::MovementsAndEdits, context);
        self.wanted_focus = Some(TextSurfaceFocus::Text);
        Ok(())
    }
}

/// Registers the commands.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_go_to_line(app: &mut App) -> Result<(), CommandError> {
    let open = Command::new(GO_TO_LINE, "Go To Line...").with_parameters(GO_TO_LINE_PARAMETERS).with_shortcut("Ctrl+G");
    CommandDispatcher::set_enablement(
        app,
        GO_TO_LINE,
        Rc::new(|enabled_app| target_editor(None, enabled_app).is_ok_and(|editor| editor.read(enabled_app).model().is_some())),
    );
    register_for_editor(app, open, |view, arguments, context| view.go_to_line_or_ask(arguments.get("line"), context))?;
    let set_line = Command::new(SET_LINE_TO_GO_TO, "Set Line to Go To").with_parameters(SET_LINE_PARAMETERS);
    register_for_editor(app, set_line, |view, arguments, context| view.set_line_to_go_to(arguments.get("text").unwrap_or_default(), context))?;
    let confirm = Command::new(CONFIRM_GO_TO_LINE, "Confirm Go To Line").with_parameters(&[PATH_PARAMETER]);
    register_for_editor(app, confirm, |view, _, context| view.confirm_go_to_line(context))?;
    let cancel = Command::new(CANCEL_GO_TO_LINE, "Cancel Go To Line").with_parameters(&[PATH_PARAMETER]);
    register_for_editor(app, cancel, |view, _, context| view.cancel_go_to_line(context))
}

/// What a command does with the editor that it is about.
pub(crate) type EditorDeed = fn(&mut EditorView, &CommandArguments, &mut Context<'_, EditorView>) -> Result<(), String>;

/// What finds the editor that a command is about: that of the document at a path, or of the active document without one.
type EditorFinder = fn(Option<&str>, &App) -> Result<Entity<EditorView>, String>;

/// Registers `command`, which does `deed` with the editor that its argument `path` names, or with the part of the active one that has the keyboard.
pub(crate) fn register_for_editor(app: &mut App, command: Command, deed: EditorDeed) -> Result<(), CommandError> {
    register_for(app, command, target_editor, deed)
}

/// Registers `command`, which does `deed` with the editor of the document that its argument `path` names, or of the active one, also while the keyboard
/// is in an editor embedded in it.
pub(crate) fn register_for_document_editor(app: &mut App, command: Command, deed: EditorDeed) -> Result<(), CommandError> {
    register_for(app, command, document_editor, deed)
}

/// Registers `command`, which does `deed` with the editor that `find` returns for its argument `path`.
fn register_for(app: &mut App, command: Command, find: EditorFinder, deed: EditorDeed) -> Result<(), CommandError> {
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        let editor = find(arguments.get("path"), run_app)?;
        run_app.update_entity(&editor, |view, context| deed(view, arguments, context))
    });
    CommandDispatcher::register(app, command, Some(run))
}

/// Returns the line number that `text` is, spaces around it aside, or `None` when it is no whole number of 1 or more. One that is too large to count with is
/// beyond the last line of every document.
fn line_number(text: &str) -> Option<usize> {
    let digits = text.trim();
    let is_number = digits.bytes().all(|byte| byte.is_ascii_digit()) && digits.bytes().any(|byte| byte != b'0');
    is_number.then(|| digits.parse().unwrap_or(usize::MAX))
}
