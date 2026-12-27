//! The [`EmbeddedPart`] type.

use gpui::{App, Context, FocusHandle};
use rustide_user_interface::{DocumentView as _, DocumentVisibility};

use crate::{ComparisonDocument, EditorView, EmbeddedBox, EmbeddedEditor, EmbeddedStrip};

/// What stands between the lines of an editor: one of the two decorations of PEEK-018.
#[derive(Debug)]
pub(crate) enum EmbeddedPart {
    /// Another editor.
    Editor(EmbeddedEditor),
    /// What a feature draws itself.
    Box(EmbeddedBox),
}

impl EmbeddedPart {
    /// Returns how high it is with its strip, in pixels.
    pub(crate) const fn height(&self) -> f32 {
        match self {
            Self::Editor(embedded) => embedded.height,
            Self::Box(embedded) => embedded.height,
        }
    }

    /// Makes it `height` pixels high with its strip.
    pub(crate) const fn set_height(&mut self, height: f32) {
        match self {
            Self::Editor(embedded) => embedded.height = height,
            Self::Box(embedded) => embedded.height = height,
        }
    }

    /// Returns the strip above it.
    pub(crate) const fn strip(&self) -> Option<&EmbeddedStrip> {
        match self {
            Self::Editor(embedded) => embedded.strip.as_ref(),
            Self::Box(embedded) => embedded.strip.as_ref(),
        }
    }

    /// Returns what gets the focus with the keyboard.
    pub(crate) fn focus_handle(&self, app: &App) -> FocusHandle {
        match self {
            Self::Editor(embedded) => embedded.editor.read(app).focus_handle.clone(),
            Self::Box(embedded) => embedded.focus_handle.clone(),
        }
    }

    /// Returns the editor, when it is one.
    pub(crate) const fn as_editor(&self) -> Option<&EmbeddedEditor> {
        match self {
            Self::Editor(embedded) => Some(embedded),
            Self::Box(_) => None,
        }
    }

    /// Returns the box, when it is one.
    pub(crate) const fn as_box(&self) -> Option<&EmbeddedBox> {
        match self {
            Self::Editor(_) => None,
            Self::Box(embedded) => Some(embedded),
        }
    }

    /// Tells an editor, or the editors of a comparison, whether they are on screen; any other box is drawn or not and has nothing to be told.
    pub(crate) fn set_visibility(&self, visibility: DocumentVisibility, context: &mut Context<'_, EditorView>) {
        match self {
            Self::Editor(embedded) => embedded.editor.update(context, |view, view_context| view.set_visibility(visibility, view_context)),
            Self::Box(embedded) => {
                if let Ok(comparison) = embedded.view.clone().downcast::<ComparisonDocument>() {
                    comparison.update(context, |view, view_context| view.set_visibility(visibility, view_context));
                }
            }
        }
    }
}
