//! The editing commands that act on what has the keyboard focus, a text field or a document (MENUBAR-030).

use gpui::{App, Entity};
use rustide_user_interface::{EditTarget, TextField};

use crate::{
    EditorView,
    editor_commands::{CaretAction, EditAction, EditorAction, editor_of},
};

/// An editor command that acts on a text field as well while one has the focus, and on nothing while the focus is elsewhere in a tool window.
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

    /// Returns whether it can do something where the user works right now.
    pub(crate) fn is_enabled(self, app: &App) -> bool {
        let is_ready = match EditTarget::current(app) {
            Some(EditTarget::TextField(field)) => {
                let field = field.read(app);
                match self {
                    Self::Cut | Self::Copy => !field.selection().is_empty(),
                    Self::Delete => !field.text().is_empty(),
                    Self::Paste | Self::SelectAll => true,
                    Self::Duplicate => false,
                }
            }
            Some(EditTarget::Document(entry)) => editor_of(&entry).is_ok(),
            None => false,
        };
        is_ready && (self != Self::Paste || app.read_from_clipboard().and_then(|item| item.text()).is_some())
    }

    /// Runs it on `field`.
    ///
    /// # Errors
    ///
    /// Returns why it does nothing: a text field has no such command.
    fn run_on_field(self, field: &Entity<TextField>, app: &mut App) -> Result<(), String> {
        field.update(app, |focused, context| {
            match self {
                Self::Cut => focused.cut_selection(context),
                Self::Copy => focused.copy_selection(context),
                Self::Paste => focused.paste_clipboard(context),
                Self::Delete => focused.delete_forward(context),
                Self::SelectAll => focused.select_all(context),
                Self::Duplicate => return Err("A text field has no lines to duplicate.".to_owned()),
            }
            Ok(())
        })
    }

    /// Runs it on the text field that has the focus, or returns the editor it is to run on.
    ///
    /// # Errors
    ///
    /// Returns why it does nothing: nothing it could change has the focus.
    pub(crate) fn run_or_editor(self, app: &mut App) -> Result<Option<Entity<EditorView>>, String> {
        match EditTarget::current(app) {
            Some(EditTarget::TextField(field)) => self.run_on_field(&field, app).map(|()| None),
            Some(EditTarget::Document(entry)) => editor_of(&entry).map(Some),
            None => Err("No document and no text field has the keyboard focus.".to_owned()),
        }
    }
}
