//! The C# language's registration with the text editor.

use std::{path::Path, sync::Arc};

use gpui::App;
use rustide_editor::{BracketPair, OpeningBraceStyle};
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::LanguageService;
use rustide_syntax::SyntaxError;
use rustide_user_interface::LanguageHost;

use crate::{CSharpClassifier, CSharpLanguageService, csharp_indentation::CSharpIndentationProvider};

/// The file extensions of C# files.
const CSHARP_EXTENSIONS: [&str; 2] = ["cs", "csx"];

/// The brackets and quotes whose closers typing inserts in C# (EDITOR-124).
const CSHARP_BRACKET_PAIRS: &[BracketPair] = &[
    BracketPair { open: '(', close: ')' },
    BracketPair { open: '[', close: ']' },
    BracketPair { open: '{', close: '}' },
    BracketPair { open: '"', close: '"' },
    BracketPair { open: '\'', close: '\'' },
];

/// Registers C# with the text editor: files ending in `.cs` or `.csx`, in any case, are colored by the
/// [`crate::CSharpClassifier`] and, when the shell has set a [`rustide_user_interface::LanguageHost`], by the
/// [`crate::CSharpLanguageService`] over it. Their empty lines are indented by C#'s block and `switch` section rules
/// (EDITOR-129), typing `(`, `[`, `{`, `"` or `'` inserts its closer (EDITOR-124), and Enter between braces puts the
/// `{` on a line of its own (EDITOR-127).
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
            language_service: LanguageHost::client(app).map(|host| -> Arc<dyn LanguageService> { Arc::new(CSharpLanguageService::new(host)) }),
            indentation_provider: Some(Arc::new(CSharpIndentationProvider::default())),
            bracket_pairs: Some(CSHARP_BRACKET_PAIRS),
            opening_brace_style: Some(OpeningBraceStyle::OwnLine),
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
