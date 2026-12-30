//! The [`ChangeReport`] type.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, Task};
use rustide_commands::ReadingNeeds;
use rustide_host_protocol::{BuildDiagnostic, BuildOutputNotification, BuildSeverity};
use rustide_user_interface::{ErrorListService, ErrorListSource, OutputService, RegistrationError};
use rustide_workspace::{EarlierEntries, EntryProject, ErrorListEntry, FilePlace, OutputEntry, OutputLineKind, OutputMessage, OutputText, Severity};

use crate::packages_permission::ASK_PACKAGE_SOURCES;

/// The name of the output and of the source of errors.
const NAME: &str = "Package Manager";

/// Where changes of packages say what they do (NUGET-031): the output "Package Manager", which an agent reads only with Ask Package Sources because it can
/// name what a person has found, and the Error List.
#[derive(Debug)]
pub(crate) struct ChangeReport {
    /// The output.
    output: OutputText,
    /// The entries of the Error List.
    entries: Arc<ErrorListSource>,
}

impl ChangeReport {
    /// Adds the output and the source of errors to `app`.
    ///
    /// # Errors
    ///
    /// Returns that one of them is there already.
    pub(crate) fn register(app: &mut App) -> Result<Self, RegistrationError> {
        let output = OutputService::register_sensitive(app, NAME, &ASK_PACKAGE_SOURCES).map_err(|name| RegistrationError::DuplicateOutput { name })?;
        let entries = ErrorListService::source(app, NAME).map_err(|name| RegistrationError::DuplicateErrorListSource { name })?;
        Ok(Self { output, entries: Arc::new(entries) })
    }

    /// Shows the output, and writes `text` to it as what now begins. An agent needs `needs` to read the output from now on.
    pub(crate) fn begin(&self, text: String, needs: ReadingNeeds, app: &mut App) {
        OutputService::withhold(app, NAME, needs);
        if !OutputService::choose(app, NAME) {
            tracing::debug!("the output of the package changes is gone");
        }
        self.say(OutputLineKind::BuildMessage, text);
    }

    /// Writes `text` to the output.
    pub(crate) fn say(&self, kind: OutputLineKind, text: String) {
        self.output.append_as(kind, [OutputEntry { text, project_number: None, message: None }]);
    }

    /// Writes what the host has said while it tried a change out. The words of NuGet stay as they are.
    pub(crate) fn forward(&self, said: BuildOutputNotification) {
        if said.omitted_output_count > 0 {
            self.say(OutputLineKind::Warning, format!("{} messages were left out here.", said.omitted_output_count));
        }
        self.output.append(said.outputs.into_iter().map(|output| {
            let message = output.diagnostic.as_ref().map(output_message);
            OutputEntry { text: output.text, project_number: None, message }
        }));
    }

    /// Puts `errors` into the Error List for the project at `project` in place of those of its last change, in the background.
    pub(crate) fn show_errors(&self, project: &Path, errors: Vec<String>, app: &App) -> Task<()> {
        let (entries, path) = (Arc::clone(&self.entries), project.to_path_buf());
        let name = project.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        app.background_executor().spawn(async move {
            entries.begin_run_without_number();
            for description in errors {
                entries.add(ErrorListEntry {
                    severity: Severity::Error,
                    code: None,
                    description,
                    project: Some(EntryProject { path: path.clone(), name: name.clone() }),
                    place: None,
                    tool: None,
                    help_address: None,
                    explanation: None,
                });
            }
            entries.finish_project(&path, EarlierEntries::Remove);
            entries.finish_run();
            entries.publish();
        })
    }
}

/// Returns what the output knows of a text that is `diagnostic`.
fn output_message(diagnostic: &BuildDiagnostic) -> OutputMessage {
    let severity = match diagnostic.severity {
        BuildSeverity::Error => Severity::Error,
        BuildSeverity::Warning => Severity::Warning,
        BuildSeverity::Message => Severity::Message,
    };
    let file = diagnostic.file.as_ref().filter(|file| !file.is_empty()).map(PathBuf::from);
    let place = file.zip(diagnostic.line.filter(|line| *line > 0));
    OutputMessage { severity, place: place.map(|(path, line)| FilePlace { path, line, column: diagnostic.column.filter(|column| *column > 0) }) }
}
