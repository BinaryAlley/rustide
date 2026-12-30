//! The C# language's registration with the text editor.

use std::{path::Path, sync::Arc};

use gpui::App;
use rustide_editor::{BracketPair, OpeningBraceStyle};
use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{LanguageService, NewFilePlace};
use rustide_syntax::SyntaxError;
use rustide_user_interface::{ExpressionReaders, LanguageHost, LanguageKnowledge, SettingsRegistry};
use rustide_workspace::LanguageHostClient;

use crate::{
    CSharpClassifier, CSharpLanguageService,
    automatic_formatting::{AutomaticFormatting, register_automatic_formatting},
    csharp_expression_reader::CSharpExpressionReader,
    csharp_indentation::CSharpIndentationProvider,
    csharp_new_file::csharp_new_file,
    csharp_structure::CSharpStructureProvider,
    embedded_coloring::{COLORIZE_JSON_STRINGS, COLORIZE_REGULAR_EXPRESSIONS, EmbeddedColoring},
    namespace_declarations::NAMESPACE_DECLARATIONS,
    using_order::{SEPARATE_USING_GROUPS, SORT_SYSTEM_USINGS_FIRST, UsingOrder},
};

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
/// `{` on a line of its own (EDITOR-127). A new file ending in `.cs` gets its namespace and a type named after it (FILEOP-026), in the form that the setting
/// `csharp.namespace-declarations` chooses. Its declarations are the blocks that a search can be limited to (QUICKFIND-038).
/// With a language host, the settings `csharp.colorize-regular-expressions` and `csharp.colorize-json-strings` choose which languages inside of strings are
/// colored (SYNTAX-091), and the settings on the page Text Editor > C# > Code Style > Formatting > General of the options window what is formatted while the
/// user types (FORMAT-010). The settings `csharp.sort-system-usings-first` and `csharp.separate-using-groups` choose the order of using directives
/// (USINGS-022). It also reads what the user types for the debugger while a C# program is paused (EXPREAD-001).
///
/// # Errors
///
/// Returns a [`SyntaxError`] when the C# classifier cannot be built.
pub fn register_csharp(app: &mut App) -> Result<(), SyntaxError> {
    let classifier = CSharpClassifier::new()?;
    if let Err(name) = SettingsRegistry::register(app, &NAMESPACE_DECLARATIONS) {
        tracing::debug!(name, "C# is registered again");
    }
    let language_host = LanguageHost::client(app);
    if let Some(host) = language_host.clone() {
        ExpressionReaders::register(app, Arc::new(CSharpExpressionReader::new(host)));
    }
    let language_service = language_host.map(|host| language_service(host, app));
    register_language(
        app,
        LanguageSupport {
            can_handle: is_csharp_file,
            structure_provider: Some(Arc::new(CSharpStructureProvider)),
            line_comment: None,
            classifier: Some(Arc::new(classifier)),
            language_service,
            indentation_provider: Some(Arc::new(CSharpIndentationProvider::default())),
            bracket_pairs: Some(CSHARP_BRACKET_PAIRS),
            opening_brace_style: Some(OpeningBraceStyle::OwnLine),
            new_file_contents: None,
        },
    );
    register_language(
        app,
        LanguageSupport {
            can_handle: is_csharp_source_file,
            structure_provider: None,
            line_comment: None,
            classifier: None,
            language_service: None,
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: Some(new_file_contents),
        },
    );
    Ok(())
}

/// Returns the language service over `host`, which colors regular expressions and JSON in strings as the settings say that are registered with it. When these
/// change, the language service says something else about the same text, so all colors are asked for anew (SYNTAX-091).
/// What it formats without being asked follows its own settings, which are registered here too, with their page of the options window, and so does the
/// order of using directives.
fn language_service(host: LanguageHostClient, app: &mut App) -> Arc<dyn LanguageService> {
    for setting in [&COLORIZE_REGULAR_EXPRESSIONS, &COLORIZE_JSON_STRINGS, &SORT_SYSTEM_USINGS_FIRST, &SEPARATE_USING_GROUPS] {
        if let Err(name) = SettingsRegistry::register(app, setting) {
            tracing::debug!(name, "the C# language service is created again");
        }
    }
    if let Err(error) = register_automatic_formatting(app) {
        tracing::debug!(%error, "the C# language service is created again");
    }
    let (coloring, formatting) = (Arc::new(EmbeddedColoring::default()), Arc::new(AutomaticFormatting::default()));
    let using_order = Arc::new(UsingOrder::default());
    using_order.follow_settings(app);
    coloring.follow_settings(app);
    formatting.follow_settings(app);
    let (followed, followed_formatting, followed_order) = (Arc::clone(&coloring), Arc::clone(&formatting), Arc::clone(&using_order));
    app.observe_global::<SettingsRegistry>(move |settings_app| {
        followed_formatting.follow_settings(settings_app);
        followed_order.follow_settings(settings_app);
        if followed.follow_settings(settings_app) {
            LanguageKnowledge::mark_changed(settings_app);
        }
    })
    .detach();
    Arc::new(CSharpLanguageService::with_settings(host, coloring, formatting, using_order))
}

/// Returns what is in a new C# file at `place`, as the user's settings say.
fn new_file_contents(place: &NewFilePlace, app: &App) -> String {
    csharp_new_file(place, SettingsRegistry::get(app, &NAMESPACE_DECLARATIONS))
}

/// Returns whether the file at `path` is one that belongs to a project, and not a script, which has no namespace.
fn is_csharp_source_file(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("cs"))
}

/// Returns whether the file at `path` is a C# file.
pub(crate) fn is_csharp_file(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| CSHARP_EXTENSIONS.iter().any(|known| known.eq_ignore_ascii_case(extension)))
}

#[cfg(test)]
#[path = "../tests/unit/csharp_language.rs"]
mod tests;
