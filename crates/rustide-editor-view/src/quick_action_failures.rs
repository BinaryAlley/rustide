//! What is said when a quick action, or the list of them, fails (QUICKACT-030): the reason can name a file, which an agent reads only when it may use it.

use gpui::{AppContext as _, AsyncApp};
use rustide_language::LanguageServiceError;
use rustide_platform::PathDestination;
use rustide_user_interface::{FileChangesError, TextByReader};

/// Returns the beginning of what is said about the action called `title` that fails, without the reason.
pub(crate) fn not_applied(title: &str) -> String {
    format!("\"{title}\" cannot be applied")
}

/// Returns `beginning` with `error` of the language service as the reason. Nobody knows which files its words name, so no agent reads them.
pub(crate) fn service_failure(beginning: &str, error: &LanguageServiceError) -> TextByReader {
    let text = TextByReader::new(format!("{beginning}: {error}."));
    match error {
        LanguageServiceError::Outdated => text,
        LanguageServiceError::Unavailable { .. } => text.or_for_agents(format!("{beginning}: the language service is not available.")),
        LanguageServiceError::Failed { .. } => text.or_for_agents(format!("{beginning}: the language service could not answer.")),
    }
}

/// Returns what is said about the action called `title` whose changes were not made because of `error`. Where the path of a file in the way leads is looked up
/// in the background, since an agent may be told its name only when it may use the file there too.
pub(crate) async fn change_failure(title: &str, error: FileChangesError, context: &AsyncApp) -> TextByReader {
    let beginning = not_applied(title);
    let text = TextByReader::new(format!("{beginning}: {error}."));
    match error {
        FileChangesError::Refused { refusal } => TextByReader::new(refusal),
        FileChangesError::TooManyToOpen { count } => TextByReader::new(format!("This would open {count} files. Choose a smaller scope.")),
        // Quick actions write no files, but it names those that a change has left.
        FileChangesError::NotPutBack { .. } => text.or_for_agents(format!("{beginning}, and some files could not be put back.")),
        // It can name any file of an answer that is wrong as a whole.
        FileChangesError::Unusable(_) => text.or_for_agents(format!("{beginning}: the answer of the language service cannot be used.")),
        FileChangesError::File { path, .. } => {
            let followed = path.clone();
            let destination = context.background_spawn(async move { PathDestination::of(&followed) }).await;
            let without_name = format!("{beginning}: a file stands in the way.");
            text.or_without(vec![path], without_name.clone()).or_without_place(destination, without_name)
        }
        FileChangesError::NoDocumentWell | FileChangesError::GivenUp => text,
    }
}
