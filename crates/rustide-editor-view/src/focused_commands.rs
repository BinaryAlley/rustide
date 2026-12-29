//! The editing commands that act on what has the keyboard focus, a text field or a document (MENUBAR-030).

use gpui::{App, Entity};
use rustide_commands::CommandId;
use rustide_user_interface::{EditTarget, TextField};

use crate::{
    EditorView,
    editor_commands::{CaretAction, EditAction, EditorAction, editor_in_use, previewed_code, target_editor, text_with_notes},
    embedded_editor::editor_with_keyboard,
};

/// An editor command that acts on a text field while one has the focus, and that a tool window answers with a command of its own, or not at all, while the
/// focus is elsewhere in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FocusedAction {
    /// Edit > Cut.
    Cut,
    /// Edit > Copy.
    Copy,
    /// Edit > Paste.
    Paste,
    /// Edit > Duplicate, which a text field does not have.
    Duplicate,
    /// Edit > Delete.
    Delete,
    /// Edit > Select All.
    SelectAll,
}

/// Returns whether the user works in the text of a document that can be changed there, and not in a text field, a tool window or the dialog that previews
/// changes. A command that puts something at the caret of a document without naming it is enabled then (MENUBAR-063).
pub(crate) fn is_document_in_use(app: &App) -> bool {
    matches!(EditTarget::current(app), Some(EditTarget::Document(_))) && matches!(previewed_code(app), Ok(None)) && target_editor(None, app).is_ok()
}

impl FocusedAction {
    /// Returns the focused action `action` is, or `None` when it always acts on the active document.
    pub(crate) const fn of(action: EditorAction) -> Option<Self> {
        match action {
            EditorAction::Edit(EditAction::Cut) => Some(Self::Cut),
            EditorAction::Edit(EditAction::Copy) => Some(Self::Copy),
            EditorAction::Edit(EditAction::Paste) => Some(Self::Paste),
            EditorAction::Edit(EditAction::Duplicate) => Some(Self::Duplicate),
            EditorAction::Edit(EditAction::DeleteForward) => Some(Self::Delete),
            EditorAction::Caret(CaretAction::SelectAll) => Some(Self::SelectAll),
            EditorAction::Caret(_) | EditorAction::Edit(_) | EditorAction::Outlining(_) | EditorAction::View(_) => None,
        }
    }

    /// Returns the editor with notes beside its lines that such an action would run on now, if it is one.
    pub(crate) fn text_with_notes(app: &App) -> Option<Entity<EditorView>> {
        let Some(EditTarget::Document(entry)) = EditTarget::current(app) else { return None };
        text_with_notes(&entry, app)
    }

    /// Returns the name of the icon menus show for it (THEMEDARK-144).
    pub(crate) const fn icon(self) -> &'static str {
        match self {
            Self::Cut => "cut",
            Self::Copy | Self::Duplicate => "copy",
            Self::Paste => "paste",
            Self::Delete => "remove",
            Self::SelectAll => "select-all",
        }
    }

    /// Returns whether it, the command `id`, can do something where the user works right now. An agent that may not read the text field there learns only when
    /// it runs the command that it cannot, and never whether anything is selected (DEBUGRUN-082).
    pub(crate) fn is_enabled(self, id: CommandId, app: &App) -> bool {
        if let Ok(Some(_)) = previewed_code(app) {
            return matches!(self, Self::Copy | Self::SelectAll);
        }
        let is_ready = match EditTarget::current(app) {
            Some(EditTarget::TextField(field)) => {
                let field = field.read(app);
                match self {
                    _ if !field.is_enabled() => false,
                    Self::Cut | Self::Copy | Self::Delete if field.check_reading(app).is_err() => true,
                    Self::Cut | Self::Copy => !field.selection().is_empty(),
                    Self::Delete => field.can_delete_forward(),
                    Self::Paste | Self::SelectAll => true,
                    Self::Duplicate => false,
                }
            }
            Some(EditTarget::Document(entry)) => editor_in_use(&entry, app).is_ok(),
            // What can be pasted in a tool window is for its command to say.
            Some(EditTarget::ToolWindow(commands)) => return commands.is_enabled(id, app),
            Some(EditTarget::ToolWindowHistory(_)) | None => false,
        };
        is_ready && (self != Self::Paste || app.read_from_clipboard().and_then(|item| item.text()).is_some())
    }

    /// Runs it on `field`.
    ///
    /// # Errors
    ///
    /// Returns why it does nothing: a text field has no such command, it is disabled, or the text is kept from the agent that runs it.
    fn run_on_field(self, field: &Entity<TextField>, app: &mut App) -> Result<(), String> {
        field.update(app, |focused, context| match self {
            Self::Cut => focused.cut_selection(context),
            Self::Copy => focused.copy_selection(context),
            Self::Paste => focused.change_by_command(TextField::paste_clipboard, context),
            Self::Delete => focused.change_by_command(TextField::delete_forward, context),
            Self::SelectAll => {
                focused.select_all(context);
                Ok(())
            }
            Self::Duplicate => Err("A text field has no lines to duplicate.".to_owned()),
        })
    }

    /// Runs it, the command `id`, on the text field or in the tool window that has the focus, or returns the editor it is to run on.
    ///
    /// # Errors
    ///
    /// Returns why it does nothing: nothing it could change has the focus.
    pub(crate) fn run_or_editor(self, id: CommandId, app: &mut App) -> Result<Option<Entity<EditorView>>, String> {
        if let Some(code) = previewed_code(app)? {
            return Ok(Some(code));
        }
        match EditTarget::current(app) {
            Some(EditTarget::TextField(field)) => self.run_on_field(&field, app).map(|()| None),
            Some(EditTarget::Document(entry)) => editor_in_use(&entry, app).and_then(|editor| editor_with_keyboard(editor, app)).map(Some),
            Some(EditTarget::ToolWindow(commands)) => commands.run(id, app).map(|()| None),
            Some(EditTarget::ToolWindowHistory(_)) | None => Err("No document and no text field has the keyboard focus.".to_owned()),
        }
    }
}
