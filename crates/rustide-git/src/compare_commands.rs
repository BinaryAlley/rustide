//! Compare with Unmodified: Git reads a file's version in the last commit and hands it to the editor, which shows it beside the file (GITLINK-010 to
//! GITLINK-013, COMPARE-070).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Task, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandOrigin, CommandParameter, ParameterKind};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile};
use rustide_text::{EncodingDetection, TextEncoding};
use rustide_user_interface::{CommandDispatcher, DocumentEntry, FileAccess, SettingsRegistry, SystemEncoding, active_document};
use rustide_workspace::TextFile;

use crate::{
    ChangeKind, CommittedVersion, GitService, RepositoryPath,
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

/// The version of a text that does not exist, as the comparison names it (COMPARE-064).
const MISSING_VERSION: &str = "Does not exist";

/// What the tab of a comparison with the last commit is kept as, whichever commit that is (COMPARE-051).
const LAST_COMMIT: &str = "the last commit";

/// A comparison with the last commit that was opened.
#[derive(Debug)]
pub(crate) struct OpenComparison {
    /// The view, which ends when its tab is closed.
    view: WeakEntity<ComparisonDocument>,
    /// The file.
    file: PathBuf,
    /// The commit whose version it shows, or is about to show.
    commit: String,
}

/// Which of the two versions of a file exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ExistingVersions {
    /// Both.
    Both,
    /// The file is new.
    Present,
    /// The file was deleted.
    Committed,
}

/// What is compared, worked out on the UI thread and read in the background.
struct WantedComparison {
    /// Which versions there are.
    existing: ExistingVersions,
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
    let command = Command::new(COMPARE_WITH_UNMODIFIED, "Compare with Unmodified...")
        .with_icon("compare")
        .with_parameters(PARAMETERS)
        .with_agent_access(AgentAccess::Harmless);
    let run = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| {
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
    /// is said in the message bar. For an agent the file and the path that it had in the commit must both be in its folders (COMPARE-105): their names decide
    /// here, and where they lead is looked up before Git reads anything.
    ///
    /// # Errors
    ///
    /// Returns why nothing is compared: there is no usable repository or no commit, the path names no file that can be compared, or an agent may not use it.
    fn compare_with_unmodified(&mut self, path: Option<&str>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (origin, access) = (CommandDispatcher::origin(context), FileAccess::now(context));
        if let Some(named) = path.map(Path::new).filter(|named| named.is_absolute()) {
            // First, so that nothing else is said about a file outside (MCPOPTIONS-062).
            access.check(named, None)?;
        }
        let wanted = self.wanted_comparison(path, context).inspect_err(|message| {
            if !matches!(origin, CommandOrigin::Agent(_)) {
                self.show_information(message.clone(), context);
            }
        })?;
        access.check(&wanted.file, None)?;
        access.check(&wanted.committed_path, None)?;
        let reading = self.read_committed(wanted, access, context);
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let (compared, text) = reading.await;
                let (file, commit) = (compared.file.clone(), compared.commit.clone());
                let shown = text.and_then(|earlier_text| {
                    task_context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| compared.open(earlier_text, origin_app)))
                });
                let followed = service.update(task_context, |git, update_context| match shown {
                    Ok(view) => git.follow_comparison(OpenComparison { view, file, commit }, update_context),
                    Err(message) => git.show_information(message, update_context),
                });
                if let Err(error) = followed {
                    tracing::debug!(%error, "Git ended before a comparison opened");
                }
            })
            .detach();
        Ok(())
    }

    /// Reads the version of the last commit that `wanted` names in the background: an empty text for a file that is new, or why there is none. `access` is that
    /// of whoever wants it, for whom both paths are followed first.
    fn read_committed(&self, wanted: WantedComparison, access: FileAccess, context: &Context<'_, Self>) -> Task<(WantedComparison, Result<TextFile, String>)> {
        let (reader, guard) = (self.repository_reader(), self.reading_guard());
        context.background_spawn(async move {
            if let Err(refusal) = access.check_on_disk(&wanted.file).and_then(|()| access.check_on_disk(&wanted.committed_path)) {
                return (wanted, Err(refusal));
            }
            if wanted.existing == ExistingVersions::Present {
                return (wanted, Ok(TextFile { text: String::new(), encoding: TextEncoding::Utf8, line_ending: None }));
            }
            if guard.has_to_look() && matches!(guard.look_up(&wanted.top_folder), LookedUp::Waits) {
                return (wanted, Err("Git reads nothing until you go on in this repository.".to_owned()));
            }
            let version = reader.read_committed_version(&wanted.top_folder, &wanted.commit, &wanted.committed_place, wanted.detection);
            (wanted, text_to_compare(version))
        })
    }

    /// Lets `opened` follow the last commit from now on, also when that is another one already.
    fn follow_comparison(&mut self, opened: OpenComparison, context: &mut Context<'_, Self>) {
        self.open_comparisons.retain(|known| known.view != opened.view && known.view.upgrade().is_some());
        self.open_comparisons.push(opened);
        self.follow_last_commit(context);
    }

    /// Reads the version of the last commit again for every open comparison that shows that of another one (COMPARE-051). One whose version cannot be read
    /// keeps the version it has, whose name says from which commit it is.
    pub(crate) fn follow_last_commit(&mut self, context: &mut Context<'_, Self>) {
        let Some(commit) = self.state().snapshot().and_then(|snapshot| snapshot.commit.clone()) else { return };
        self.open_comparisons.retain(|known| known.view.upgrade().is_some());
        let mut outdated = Vec::new();
        for known in self.open_comparisons.iter_mut().filter(|known| known.commit != commit) {
            known.commit.clone_from(&commit);
            outdated.push((known.view.clone(), known.file.clone()));
        }
        for (view, file) in outdated {
            let Ok(wanted) = self.wanted_comparison(file.to_str(), context) else { continue };
            // This goes on with what is open, whoever has opened it. Agents are told of it by the paths as they are then.
            let reading = self.read_committed(wanted, FileAccess::of(context, CommandOrigin::Rustide), context);
            context
                .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                    let (compared, text) = reading.await;
                    let taken = service.update(task_context, |git, update_context| git.take_version(&view, compared, text, update_context));
                    if let Err(error) = taken {
                        tracing::debug!(%error, "Git ended before a comparison was brought up to date");
                    }
                })
                .detach();
        }
    }

    /// Shows `text`, the version of `compared`, in `view`, unless there is yet another commit since.
    fn take_version(
        &mut self,
        view: &WeakEntity<ComparisonDocument>,
        compared: WantedComparison,
        text: Result<TextFile, String>,
        context: &mut Context<'_, Self>,
    ) {
        if !self.open_comparisons.iter().any(|known| known.view == *view && known.commit == compared.commit) {
            return;
        }
        match text {
            Ok(earlier_text) => {
                let comparison = compared.into_comparison(earlier_text);
                if let Err(error) = view.update(context, |shown, view_context| shown.take_earlier_version(comparison, view_context)) {
                    tracing::debug!(%error, "the comparison was closed before it was brought up to date");
                }
            }
            Err(message) => self.show_information(message, context),
        }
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
        let is_any = |kind: ChangeKind| changed.clone().any(|file| file.kind == kind);
        // A file that was deleted and is there again has both versions.
        let existing = match (is_any(ChangeKind::Added), is_any(ChangeKind::Deleted)) {
            (true, false) => ExistingVersions::Present,
            (false, true) => ExistingVersions::Committed,
            (true, true) | (false, false) => ExistingVersions::Both,
        };
        let committed_place = changed.clone().find_map(|file| file.old_path.clone()).unwrap_or_else(|| place.clone());
        let on_this_computer =
            |of: &RepositoryPath| absolute_os_path(&snapshot.top_folder, of).ok_or_else(|| format!("{name} cannot be opened on this computer."));
        Ok(WantedComparison {
            existing,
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
    /// Shows the comparison with `earlier_text` in its tab.
    ///
    /// # Errors
    ///
    /// Returns why the editor opened none.
    fn open(self, earlier_text: TextFile, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        let is_deleted = self.existing == ExistingVersions::Committed;
        let comparison = self.into_comparison(earlier_text);
        if is_deleted { comparison.open_deleted(LAST_COMMIT, app) } else { comparison.open_kept_as(LAST_COMMIT, app) }
    }

    /// Returns the comparison for the editor, with `earlier_text` as the text of the last commit.
    fn into_comparison(self, earlier_text: TextFile) -> ComparisonWithFile {
        let (earlier, present) = match self.existing {
            ExistingVersions::Both => (short_id(&self.commit).into(), "Working tree".into()),
            ExistingVersions::Present => (MISSING_VERSION.into(), "Working tree".into()),
            ExistingVersions::Committed => (short_id(&self.commit).into(), MISSING_VERSION.into()),
        };
        ComparisonWithFile { file: self.file, earlier_path: self.committed_path, earlier_version: earlier, earlier_text: earlier_text.into(), version: present }
    }
}

/// Returns the text of `version`, or that there is none. The sentence goes to the message bar, which agents can read, so it says no more than that
/// (GITLINK-027, COMPARE-105).
fn text_to_compare(version: CommittedVersion) -> Result<TextFile, String> {
    match version {
        CommittedVersion::Text { file, .. } => return Ok(file),
        CommittedVersion::Unreadable { message } => tracing::warn!(reason = message.reason(), "the committed version of a file cannot be read"),
        CommittedVersion::NotText { .. } | CommittedVersion::TooLarge { .. } | CommittedVersion::NotThere => {}
    }
    Err("The last commit has no text of this file that can be compared.".to_owned())
}
