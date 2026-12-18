//! The C# language's registration with the text editor.

use std::{path::Path, sync::Arc};

use gpui::App;
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_syntax::SyntaxError;

use crate::CSharpClassifier;

/// The file extensions of C# files.
const CSHARP_EXTENSIONS: [&str; 2] = ["cs", "csx"];

/// Registers C# with the text editor: files ending in `.cs` or `.csx`, in any case, are colored by the
/// [`crate::CSharpClassifier`].
///
/// # Errors
///
/// Returns a [`SyntaxError`] when the C# classifier cannot be built.
pub fn register_csharp(app: &mut App) -> Result<(), SyntaxError> {
    let classifier = CSharpClassifier::new()?;
    register_language(
        app,
        LanguageSupport {
            can_handle: is_csharp_file,
            structure_provider: None,
            line_comment: None,
            classifier: Some(Arc::new(classifier)),
            semantic_classifier: None,
        },
    );
    Ok(())
}

/// Returns whether the file at `path` is a C# file.
fn is_csharp_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| CSHARP_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(extension)))
}

#[cfg(test)]
#[path = "../tests/unit/csharp_language.rs"]
mod tests;
