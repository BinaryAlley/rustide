//! The language extension point: [`register_language`], and the lookup of what a file's language provides.

use std::{fmt, path::Path, sync::Arc};

use gpui::{App, Global};
use rustide_editor::StructureProvider;
use rustide_language::LanguageService;
use rustide_syntax::Classifier;

/// The file extensions of languages written with braces, which the brace structure provider serves until a language
/// service gives exact regions.
const BRACE_LANGUAGE_EXTENSIONS: [&str; 20] =
    ["cs", "csx", "rs", "c", "h", "cc", "cpp", "cxx", "hpp", "hxx", "java", "js", "jsx", "ts", "tsx", "json", "css", "scss", "go", "swift"];

/// The brace languages without `//` line comments.
const WITHOUT_LINE_COMMENTS: [&str; 2] = ["json", "css"];

/// What a language gives the text editor for the files it serves.
#[derive(Clone)]
pub struct LanguageSupport {
    /// Returns whether the language serves a file.
    pub can_handle: fn(&Path) -> bool,
    /// Finds the regions of a file's text, for the outlining glyphs and the structure guides; `None` leaves them to
    /// another registration.
    pub structure_provider: Option<Arc<dyn StructureProvider>>,
    /// The marker that starts a line comment, for the comment commands (EDITOR-110); `None` leaves it to another
    /// registration.
    pub line_comment: Option<&'static str>,
    /// Tells what each piece of a file's text is, for coloring it; `None` leaves it to another registration, and a file
    /// no registration classifies is drawn in the plain text color.
    pub classifier: Option<Arc<dyn Classifier>>,
    /// Tells what each piece of a file's text means, from a language service, for the second pass of coloring; `None`
    /// leaves it to another registration, and a file without one keeps the syntax pass's colors.
    pub language_service: Option<Arc<dyn LanguageService>>,
}

impl fmt::Debug for LanguageSupport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("LanguageSupport").field("line_comment", &self.line_comment).finish_non_exhaustive()
    }
}

/// The registered languages, in the order they were registered.
#[derive(Debug, Default)]
struct Languages(Vec<LanguageSupport>);

impl Global for Languages {}

/// Registers what a language gives the text editor. This is the whole language extension point.
///
/// A language service registers its languages here. When a text editor opens a file, each part of [`LanguageSupport`]
/// comes from the last registration whose `can_handle` accepts the path and that provides that part, so a later
/// registration can replace one part and leave the others. The editor calls [`StructureProvider::regions`] on a
/// background thread, a short while after the text last changed, with a snapshot of the text; the regions it returns
/// are moved through the edits made since, so a provider may take its time. A provider must not keep the snapshot.
///
/// For coloring, the editor asks the [`Classifier`] for a document classifier when it opens the file, and hands it each
/// new version of the text on a background thread, one call at a time, soon after the text changes; until an answer
/// comes, the text keeps the colors it had, moved along with the edits. An answer for a text that has changed since is
/// moved to the current text (AGENTS.md rule 25). A file without a classifier is drawn in the plain text color.
///
/// For the semantic pass, the editor opens a document with the [`LanguageService`] when it opens the file, gives it
/// every new version of the text in order, and drops it when the file closes. The editor has the whole text classified,
/// one request at a time, each for a range of the version last given: once the text has been still for a short while,
/// it asks for the lines in view, then, as each answer comes, for the rest of the text in pieces of bounded size; each
/// range starts and ends at the start or the end of a line. An edit starts this over for the new text. While the text
/// is still being classified, scrolling to text neither classified nor asked about drops the request under way, which
/// cancels it, and asks for the lines then in view after the same short while; once the whole text is classified,
/// scrolling asks nothing. An answer's spans color over the syntax pass's, after being moved to the current text; the
/// lines an edit touches lose their semantic colors until the next answer. A failed request leaves the colors as they
/// are and stops the classification of that text until the text changes or the view shows text outside the failed
/// range.
pub fn register_language(app: &mut App, language: LanguageSupport) {
    app.default_global::<Languages>().0.push(language);
}

/// Returns the structure provider for the file at `path`: the last registered one that serves it.
pub(crate) fn structure_provider_for(app: &App, path: &Path) -> Option<Arc<dyn StructureProvider>> {
    let languages = app.try_global::<Languages>()?;
    languages.0.iter().rev().filter(|language| (language.can_handle)(path)).find_map(|language| language.structure_provider.as_ref().map(Arc::clone))
}

/// Returns the classifier for the file at `path`: the last registered one that serves it.
pub(crate) fn classifier_for(app: &App, path: &Path) -> Option<Arc<dyn Classifier>> {
    let languages = app.try_global::<Languages>()?;
    languages.0.iter().rev().filter(|language| (language.can_handle)(path)).find_map(|language| language.classifier.as_ref().map(Arc::clone))
}

/// Returns the language service for the file at `path`: the last registered one that serves it.
pub(crate) fn language_service_for(app: &App, path: &Path) -> Option<Arc<dyn LanguageService>> {
    let languages = app.try_global::<Languages>()?;
    languages.0.iter().rev().filter(|language| (language.can_handle)(path)).find_map(|language| language.language_service.as_ref().map(Arc::clone))
}

/// Returns the line comment marker for the file at `path`: the last registered one that serves it.
pub(crate) fn line_comment_for(app: &App, path: &Path) -> Option<&'static str> {
    let languages = app.try_global::<Languages>()?;
    languages.0.iter().rev().filter(|language| (language.can_handle)(path)).find_map(|language| language.line_comment)
}

/// Returns whether the file at `path` is in a language written with braces.
pub(crate) fn is_brace_language(path: &Path) -> bool {
    has_extension_in(path, &BRACE_LANGUAGE_EXTENSIONS)
}

/// Returns whether the file at `path` is in a brace language whose line comments start with `//`.
pub(crate) fn has_slash_line_comments(path: &Path) -> bool {
    is_brace_language(path) && !has_extension_in(path, &WITHOUT_LINE_COMMENTS)
}

/// Returns whether the extension of `path` is one of `extensions`, in any case.
fn has_extension_in(path: &Path, extensions: &[&str]) -> bool {
    path.extension().and_then(|extension| extension.to_str()).is_some_and(|extension| extensions.iter().any(|known| known.eq_ignore_ascii_case(extension)))
}

#[cfg(test)]
#[path = "../tests/unit/language_support.rs"]
mod tests;
