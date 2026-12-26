//! Compare with Unmodified: Git reads a file's version in the last commit and hands it to the editor, which shows it beside the file (GITLINK-010 to
//! GITLINK-013, COMPARE-070).

use std::{path::PathBuf, rc::Rc};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, WeakEntity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandOrigin, CommandParameter, ParameterKind};
use rustide_editor_view::ComparisonWithFile;
use rustide_text::{EncodingDetection, TextEncoding};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, SettingsRegistry, SystemEncoding, active_document};
use rustide_workspace::TextFile;

use crate::{
    ChangeKind, GitService, RepositoryPath,
    changes_commands::{COMPARE_WITH_UNMODIFIED, TOGGLE_OPEN_AS_DEFAULT_ACTION},
    changes_rows::absolute_os_path,
    changes_window::short_id,
    git_settings::OPEN_FILE_AS_DEFAULT_ACTION,
    reading_guard::LookedUp,
    repository_snapshot::document_path_in,
};

/// The input of the command.
const PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "path",
    description: "The absolute path of the file; the file of the active document when left out.",
    kind: ParameterKind::Path,
    is_required: false,
}];

/// What is compared, worked out on the UI thread and read in the background.
struct WantedComparison {
    /// The repository's top folder.
    top_folder: PathBuf,
    /// The last commit.
    commit: String,
    /// The file.
    file: PathBuf,
    /// The path of the file in that commit, which differs when it was renamed since.
    committed_place: RepositoryPath,
    /// That path on this computer.
    committed_path: PathBuf,
    /// How the encoding of the file is found.
    detection: EncodingDetection,
}

/// Registers Compare with Unmodified, which acts with `service`, and the command that chooses between it and opening as the default action (GITCHANGES-080).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_compare_with_unmodified(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let compared = service.downgrade();
    let command = Command::new(COMPARE_WITH_UNMODIFIED, "Compare with Unmodified...").with_icon("compare").with_parameters(PARAMETERS);
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
        if matches!(CommandDispatcher::origin(run_app), CommandOrigin::Agent(_)) {
            return Err("Comparisons are not available to agents yet.".to_owned());
        }
        let known = compared.upgrade().ok_or_else(|| "The Git feature has ended.".to_owned())?;
        known.update(run_app, |git, context| git.compare_with_unmodified(arguments.get("path"), context))
    });
    CommandDispatcher::register(app, command, Some(run))?;
    let toggle = Rc::new(|_: &CommandArguments, toggle_app: &mut App| {
        let opens_files = SettingsRegistry::get(toggle_app, &OPEN_FILE_AS_DEFAULT_ACTION);
        SettingsRegistry::set(toggle_app, &OPEN_FILE_AS_DEFAULT_ACTION, !opens_files);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_OPEN_AS_DEFAULT_ACTION, "Open File as Default Action"), Some(toggle))
}

impl GitService {
    /// Shows the version of the last commit of the file at `path`, or of that of the active document, beside the file, once it is read. What goes wrong then
    /// is said in the message bar.
    ///
    /// # Errors
    ///
    /// Returns why nothing is compared: there is no usable repository or no commit, or the path names no file that can be compared.
    fn compare_with_unmodified(&mut self, path: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let wanted = self.wanted_comparison(path, context).inspect_err(|message| self.show_information(message.clone(), context))?;
        let (reader, guard) = (self.repository_reader(), self.reading_guard());
        let reading = context.background_spawn(async move {
            if guard.has_to_look() && matches!(guard.look_up(&wanted.top_folder), LookedUp::Waits) {
                return (wanted, Err("Git reads nothing until you go on in this repository."));
            }
            let text = reader.read_committed_file_as(&wanted.top_folder, &wanted.commit, &wanted.committed_place, wanted.detection);
            (wanted, text.ok_or("The last commit has no text of this file that can be compared."))
        });
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let (compared, text) = reading.await;
                let shown = text.map_err(str::to_owned).and_then(|earlier_text| task_context.update(|app| compared.into_comparison(earlier_text).open(app)));
                let Err(message) = shown else { return };
                if let Err(error) = service.update(task_context, |git, update_context| git.show_information(message, update_context)) {
                    tracing::debug!(%error, "Git ended before a comparison opened");
                }
            })
            .detach();
        Ok(())
    }

    /// Returns what [`Self::compare_with_unmodified`] compares.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be compared, in a sentence.
    fn wanted_comparison(&self, path: Option<&str>, app: &App) -> Result<WantedComparison, String> {
        let snapshot = self.state().usable_snapshot()?;
        let place = if let Some(text) = path {
            snapshot.named_place(text)?
        } else {
            let entry = active_document(app).filter(DocumentEntry::is_file_document).ok_or_else(|| "No file is open.".to_owned())?;
            document_path_in(&snapshot.top_folder, entry.path())
        };
        let place = place.ok_or_else(|| "This is not a file of the repository.".to_owned())?;
        let name = place.to_shown_text();
        let commit = snapshot.commit.clone().ok_or_else(|| "The repository has no commit to compare with yet.".to_owned())?;
        let changed = snapshot.files.iter().filter(|file| file.path == place);
        if changed.clone().any(|file| file.kind == ChangeKind::Deleted) {
            return Err(format!("{name} is deleted, so there is nothing to compare its unmodified version with yet."));
        }
        let committed_place = changed.clone().find_map(|file| file.old_path.clone()).unwrap_or_else(|| place.clone());
        let on_this_computer =
            |of: &RepositoryPath| absolute_os_path(&snapshot.top_folder, of).ok_or_else(|| format!("{name} cannot be opened on this computer."));
        Ok(WantedComparison {
            top_folder: snapshot.top_folder.clone(),
            commit,
            file: on_this_computer(&place)?,
            committed_path: on_this_computer(&committed_place)?,
            committed_place,
            detection: SystemEncoding::detection(app),
        })
    }
}

impl WantedComparison {
    /// Returns the comparison for the editor, with `earlier_text` as the text of the last commit.
    fn into_comparison(self, earlier_text: String) -> ComparisonWithFile {
        ComparisonWithFile {
            file: self.file,
            earlier_path: self.committed_path,
            earlier_version: short_id(&self.commit).into(),
            earlier_text: TextFile { text: earlier_text, encoding: TextEncoding::Utf8, line_ending: None },
            version: "Working tree".into(),
        }
    }
}
