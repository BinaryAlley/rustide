//! The language extension point: [`register_language`], and the lookup of what a file's language provides.

use std::{fmt, path::Path, sync::Arc};

use gpui::{App, Global};
use rustide_editor::{BracketPair, IndentationProvider, OpeningBraceStyle, StructureProvider};
use rustide_language::{LanguageService, NewFilePlace};
use rustide_syntax::Classifier;

use crate::structure_providers::LanguageStructure;

/// The file extensions of languages written with braces, which the brace structure provider serves until a language
/// service gives exact regions.
const BRACE_LANGUAGE_EXTENSIONS: [&str; 20] =
    ["cs", "csx", "rs", "c", "h", "cc", "cpp", "cxx", "hpp", "hxx", "java", "js", "jsx", "ts", "tsx", "json", "css", "scss", "go", "swift"];

/// What a new JSON file holds.
const NEW_JSON_FILE: &str = "{\n}\n";

/// What a new XML file holds.
const NEW_XML_FILE: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n";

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
    /// Decides how deep each line of a file must be indented, for the caret on an empty line and for Enter
    /// (EDITOR-129); `None` leaves it to another registration, and a file without one indents a line like the nearest
    /// line above it with text.
    pub indentation_provider: Option<Arc<dyn IndentationProvider>>,
    /// The brackets and quotes whose closers typing inserts in a file (EDITOR-124); `None` leaves them to another
    /// registration, and a file without them gets no automatic closing.
    pub bracket_pairs: Option<&'static [BracketPair]>,
    /// Where Enter between braces puts the `{` in a file (EDITOR-127); `None` leaves it to another registration, and a
    /// file without one keeps the `{` at the end of its line.
    pub opening_brace_style: Option<OpeningBraceStyle>,
    /// Returns what is in a new file at a place, as the user's settings say, with `\n` at the end of each line (FILEOP-027); `None` leaves it to another
    /// registration, and a file without one is empty.
    pub new_file_contents: Option<fn(&NewFilePlace, &App) -> String>,
}

impl fmt::Debug for LanguageSupport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LanguageSupport")
            .field("line_comment", &self.line_comment)
            .field("indentation_provider", &self.indentation_provider)
            .field("bracket_pairs", &self.bracket_pairs)
            .field("opening_brace_style", &self.opening_brace_style)
            .finish_non_exhaustive()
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
/// scrolling asks nothing. An answer's spans color over the syntax pass's, after being moved to the current text; /// names keep their semantic colors while
/// they are edited, until the next answer, unless the syntax pass finds that an edit made something else of them, such as a comment (SYNTAX-004). When
/// the language services know something else than before ([`rustide_user_interface::LanguageKnowledge`]), the editor asks
/// for the whole text again while the old colors stay, at once when the document is on screen and otherwise when it is
/// shown. A failed request leaves the colors as they are. Its range is asked for again after a pause while the document is
/// on screen, and after several failures in a row only once the text, that knowledge or the language
/// service's run ([`rustide_language::LanguageDocument::service_run`]) is another one (SYNTAX-083).
///
/// For indentation, the editor asks the [`IndentationProvider`] on the user interface thread, with the current
/// snapshot, how deep a line must be indented: each time a single caret is placed on a line that is empty or holds
/// white space shorter than that, by a click, Up or Down, Home or End, and for every line Enter makes. The provider must
/// answer at once, reading only the snapshot (AGENTS.md rule 24); the editor writes no white space until the user
/// types there (EDITOR-130, EDITOR-131). Without a provider, a line is indented like the nearest line above it with text.
///
/// For automatic closing, the editor takes the [`BracketPair`]s when it opens the file. Typing an opening character
/// with an empty selection inserts its closer too, unless text that is not white space or a closing character follows
/// the caret, a quote follows a letter or digit, or the syntax classifications put the caret inside a comment, a string
/// or inactive code. The closer inserted is stepped over when typed, Backspace between the two characters deletes both,
/// and, with a `{` `}` pair, Enter between those braces opens a block (EDITOR-124 to EDITOR-128). Typing an opening
/// character over a selection puts the pair around it. The [`OpeningBraceStyle`], taken when the file opens, decides
/// whether Enter between braces also moves a `{` that follows other text to a line of its own.
///
/// For a new file, [`new_file_contents_for`] calls [`LanguageSupport::new_file_contents`] once on the user interface thread, before the file exists, so the
/// function must answer at once from what it gets. `can_handle` is asked with the file's name alone.
pub fn register_language(app: &mut App, language: LanguageSupport) {
    app.default_global::<Languages>().0.push(language);
}

/// Returns what is in a new file at `place`, with `\n` at the end of each line: what the last registered language says that serves the file and has contents
/// for new files, and nothing when there is none.
pub fn new_file_contents_for(app: &App, place: &NewFilePlace) -> String {
    let path = Path::new(&place.file_name);
    let languages = app.try_global::<Languages>();
    let contents =
        languages.and_then(|languages| languages.0.iter().rev().filter(|language| (language.can_handle)(path)).find_map(|language| language.new_file_contents));
    contents.map_or_default(|contents| contents(place, app))
}

/// Returns whether the file at `path` is one that [`data_file_contents`] has contents for.
pub(crate) fn is_data_file(path: &Path) -> bool {
    has_extension_in(path, &["json", "xml", "config"])
}

/// Returns what is in a new file at `place` of one of the formats for data that belong to no language of their own (FILEOP-026).
pub(crate) fn data_file_contents(place: &NewFilePlace, _: &App) -> String {
    let contents = if has_extension_in(Path::new(&place.file_name), &["json"]) { NEW_JSON_FILE } else { NEW_XML_FILE };
    contents.to_owned()
}

/// Returns the structure provider of each registered language that has one, in the order they were registered.
pub(crate) fn registered_structure_providers(app: &App) -> Vec<LanguageStructure> {
    let languages = app.try_global::<Languages>().map_or_default(|languages| languages.0.as_slice());
    let structure =
        |language: &LanguageSupport| Some(LanguageStructure { can_handle: language.can_handle, provider: Arc::clone(language.structure_provider.as_ref()?) });
    languages.iter().filter_map(structure).collect()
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

/// Returns the indentation provider for the file at `path`: the last registered one that serves it.
pub(crate) fn indentation_provider_for(app: &App, path: &Path) -> Option<Arc<dyn IndentationProvider>> {
    let languages = app.try_global::<Languages>()?;
    languages.0.iter().rev().filter(|language| (language.can_handle)(path)).find_map(|language| language.indentation_provider.as_ref().map(Arc::clone))
}

/// Returns the bracket pairs for the file at `path`: the last registered ones that serve it.
pub(crate) fn bracket_pairs_for(app: &App, path: &Path) -> Option<&'static [BracketPair]> {
    let languages = app.try_global::<Languages>()?;
    languages.0.iter().rev().filter(|language| (language.can_handle)(path)).find_map(|language| language.bracket_pairs)
}

/// Returns the opening brace style for the file at `path`: the last registered one that serves it.
pub(crate) fn opening_brace_style_for(app: &App, path: &Path) -> Option<OpeningBraceStyle> {
    let languages = app.try_global::<Languages>()?;
    languages.0.iter().rev().filter(|language| (language.can_handle)(path)).find_map(|language| language.opening_brace_style)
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
