//! The text document editor: [`register_text_editor`].

use std::{path::Path, rc::Rc, sync::Arc};

use gpui::App;
use rustide_commands::CommandError;
use rustide_editor::BraceStructureProvider;
use rustide_user_interface::{DocumentEditorFactory, DocumentEntry, register_document_editor};

use crate::{
    EditorView, LanguageSupport,
    editor_commands::register_editor_commands,
    language_support::{has_slash_line_comments, is_brace_language},
    register_language,
};

/// The text editor's identifier among the document editors.
pub const TEXT_EDITOR: &str = "text";

/// Registers the text editor: it opens any file, so editors registered later for particular files win over it. Also
/// registers the editor's commands, and the brace structure provider and the `//` line comments for languages written
/// with braces.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when an editor command is already registered.
pub fn register_text_editor(app: &mut App) -> Result<(), CommandError> {
    register_editor_commands(app)?;
    register_language(
        app,
        LanguageSupport {
            can_handle: is_brace_language,
            structure_provider: Some(Arc::new(BraceStructureProvider)),
            line_comment: None,
            classifier: None,
            semantic_classifier: None,
        },
    );
    register_language(
        app,
        LanguageSupport {
            can_handle: has_slash_line_comments,
            structure_provider: None,
            line_comment: Some("//"),
            classifier: None,
            semantic_classifier: None,
        },
    );
    register_document_editor(
        app,
        DocumentEditorFactory {
            id: TEXT_EDITOR,
            can_open: opens_any_file,
            open: Rc::new(|path, open_app| {
                let view = EditorView::open(path, open_app);
                DocumentEntry::new(&view, open_app)
            }),
        },
    );
    Ok(())
}

/// Returns `true`: the text editor opens any file, and says so when a file is not text.
const fn opens_any_file(_: &Path) -> bool {
    true
}
