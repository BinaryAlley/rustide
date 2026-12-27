//! Compare with Unmodified: Git reads a file's version in the last commit and hands it to the editor, which shows it beside the file (GITLINK-010 to
//! GITLINK-013, COMPARE-070).

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
};

use gpui::{App, AppContext as _, AsyncApp, Context, Entity, Task, WeakEntity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandOrigin, CommandParameter, ParameterKind};
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile, EarlierText, MAXIMUM_COMPARED_BYTES, SameVersionCheck, VersionReading, VersionWithoutText};
use rustide_text::EncodingDetection;
use rustide_user_interface::{CommandDispatcher, DocumentEntry, FileAccess, SettingsRegistry, SystemEncoding, active_document};
use rustide_workspace::TabWords;

use crate::{
    ChangeKind, ChangeSection, CommittedVersion, GitService, IndexStage, RepositoryPath, RepositoryReader,
    changes_commands::{COMPARE_WITH_UNMODIFIED, TOGGLE_OPEN_AS_DEFAULT_ACTION},
    changes_rows::absolute_os_path,
    changes_window::{section_named, short_id},
    compared_versions::working_tree,
    git_settings::OPEN_FILE_AS_DEFAULT_ACTION,
    index_comparison::{IndexComparison, shows_no_file},
    reading_guard::{LookedUp, ReadingGuard},
    repository_snapshot::document_path_in,
    returning_tabs::KeptComparison,
};

/// The input of the command.
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "path",
        description: "The absolute path of the file; the file of the active document when left out.",
        kind: ParameterKind::Path,
        is_required: false,
    },
    CommandParameter {
        name: "section",
        description: "The section of the Git Changes window that the file is in, staged or changes; the last commit is compared with the file when left out.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// The version of a text that does not exist, as the comparison names it (COMPARE-064).
pub(crate) const MISSING_VERSION: &str = "Does not exist";

/// What the message bar says when the last commit has no text to compare. Agents can read it, so it says no more than that (GITLINK-027, COMPARE-105).
pub(crate) const NO_COMMITTED_TEXT: &str = "The last commit has no text of this file that can be compared.";

/// What is said when the staged version has no text to compare, with the same limits.
pub(crate) const NO_STAGED_TEXT: &str = "The staged version has no text that can be compared.";

/// Why a version that a commit has is not shown when it is no file (COMPARE-073).
const NO_FILE: &str = "Git has no text of this file, as for a repository inside this one.";

/// What the tab of a comparison with the last commit is kept as, whichever commit that is (COMPARE-051).
pub(crate) const LAST_COMMIT: &str = "the last commit";

/// A comparison with the last commit that was opened.
#[derive(Debug)]
pub(crate) struct OpenComparison {
    /// The view, which ends when its tab is closed.
    view: WeakEntity<ComparisonDocument>,
    /// The file.
    file: PathBuf,
    /// The top folder of the repository that the file is in, as it was found with the last reading (GITBASE-104).
    pub(crate) top_folder: PathBuf,
    /// The commit whose version it shows, or is about to show.
    commit: String,
}

/// Which of the two versions of a file exist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExistingVersions {
    /// Both.
    Both,
    /// The file is new.
    Present,
    /// The file was deleted.
    Committed,
}

/// Why a file is not compared whose name this computer cannot have. The status bar and the message bar say it, which agents read, so it names no file
/// (COMPARE-105).
pub(crate) const NOT_ON_THIS_COMPUTER: &str = "The file cannot be opened on this computer.";

/// What is compared, worked out on the UI thread and read in the background.
#[derive(Clone)]
pub(crate) struct WantedComparison {
    /// Which versions there are.
    pub(crate) existing: ExistingVersions,
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The last commit.
    pub(crate) commit: String,
    /// The file.
    pub(crate) file: PathBuf,
    /// The path of the file in that commit, which differs when it was renamed since.
    pub(crate) committed_place: RepositoryPath,
    /// That path on this computer.
    committed_path: PathBuf,
    /// How the encoding of the file is found.
    pub(crate) detection: EncodingDetection,
}

/// Reads the version of a file in a commit for a comparison, as often as that wants it.
#[derive(Clone)]
pub(crate) struct CommittedReading {
    /// What reads it.
    pub(crate) reader: Arc<dyn RepositoryReader>,
    /// What decides whether Git may read in the repository.
    pub(crate) guard: Arc<ReadingGuard>,
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The commit.
    pub(crate) commit: String,
    /// The path of the file in it.
    pub(crate) place: RepositoryPath,
    /// How the encoding of the file is found.
    pub(crate) detection: EncodingDetection,
    /// The commit and the path in it of the version that it is compared with, or `None` when that is the file on the disk.
    pub(crate) compared_with: Option<(String, RepositoryPath)>,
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
        let section = arguments.get("section").map(section_named).transpose()?;
        known.update(run_app, |git, context| git.compare_with_unmodified(arguments.get("path"), section, context))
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
    /// here, and where they lead is looked up before Git reads anything. From a `section` of the Git Changes window, the staged version has part in it
    /// (COMPARE-071).
    ///
    /// # Errors
    ///
    /// Returns why nothing is compared: there is no usable repository or no commit, the path names no file that can be compared, or an agent may not use it.
    fn compare_with_unmodified(&mut self, path: Option<&str>, section: Option<ChangeSection>, context: &mut Context<'_, Self>) -> Result<(), String> {
        let (origin, access) = (CommandDispatcher::origin(context), FileAccess::now(context));
        check_file_first(path, &access, context)?;
        let found = self.wanted_comparison(path, context).and_then(|(place, wanted)| Ok((self.index_comparison(section, &place)?, place, wanted)));
        let (in_index, place, wanted) = found.inspect_err(|message| {
            if !matches!(origin, CommandOrigin::Agent(_)) {
                self.show_information(message.clone(), context);
            }
        })?;
        access.check(&wanted.file, None)?;
        if let Some(kind) = in_index {
            return self.compare_in_index(kind, &place, context);
        }
        access.check(&wanted.committed_path, None)?;
        let showing = self.show_with_last_commit(wanted, access, context);
        Self::tell_in_bar(showing, context);
        Ok(())
    }

    /// Reads the version of the last commit that `wanted` names, shows it beside the file for whoever this happens for, who has `access`, and follows the last
    /// commit from then on. The task ends with why nothing is shown when that is so. Dropping it gives that up.
    fn show_with_last_commit(&self, wanted: WantedComparison, access: FileAccess, context: &Context<'_, Self>) -> Task<Result<(), String>> {
        let origin = CommandDispatcher::origin(context);
        let reading = self.read_committed(wanted, access, context);
        context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let (compared, text) = reading.await;
            let (file, top_folder, commit) = (compared.file.clone(), compared.top_folder.clone(), compared.commit.clone());
            let earlier_text = text?;
            let view = task_context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| compared.open(earlier_text, origin_app)))?;
            let opened = OpenComparison { view, file, top_folder, commit };
            if let Err(error) = service.update(task_context, |git, update_context| git.follow_comparison(opened, update_context)) {
                tracing::debug!(%error, "Git ended before a comparison opened");
            }
            Ok(())
        })
    }

    /// Says in the message bar why `showing` showed nothing, when that is so.
    pub(crate) fn tell_in_bar(showing: Task<Result<(), String>>, context: &Context<'_, Self>) {
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let Err(message) = showing.await else { return };
                if let Err(error) = service.update(task_context, |git, update_context| git.show_information(message, update_context)) {
                    tracing::debug!(%error, "Git ended before a comparison opened");
                }
            })
            .detach();
    }

    /// Shows the file at `file` compared as `kept` says once more, when the tab comes back with its solution (COMPARE-016). The task ends with why nothing is
    /// shown when that is so.
    ///
    /// # Errors
    ///
    /// Returns why there is nothing to compare.
    pub(crate) fn compare_again(&self, kept: &KeptComparison, file: &Path, context: &Context<'_, Self>) -> Result<Task<Result<(), String>>, String> {
        let path = file.to_str().ok_or_else(|| NOT_ON_THIS_COMPUTER.to_owned())?;
        let kind = match kept {
            KeptComparison::LastCommit => {
                let (_, wanted) = self.wanted_comparison(Some(path), context)?;
                return Ok(self.show_with_last_commit(wanted, FileAccess::now(context), context));
            }
            KeptComparison::Previous(commit) => return self.show_with_previous((path, Some(commit)), None, None, context),
            KeptComparison::Staged => IndexComparison::CommitWithStaged,
            KeptComparison::NotStaged => IndexComparison::NotStagedYet,
        };
        let place = self.state().usable_snapshot()?.named_place(path)?.ok_or_else(|| "This is not a file of the repository.".to_owned())?;
        self.show_in_index(kind, &place, context)
    }

    /// Reads the version of the last commit that `wanted` names in the background, or why there is nothing to compare. `access` is that
    /// of whoever wants it, for whom both paths are followed first.
    pub(crate) fn read_committed(
        &self,
        wanted: WantedComparison,
        access: FileAccess,
        context: &Context<'_, Self>,
    ) -> Task<(WantedComparison, Result<EarlierText, String>)> {
        let committed = CommittedReading {
            reader: self.repository_reader(),
            guard: self.reading_guard(),
            top_folder: wanted.top_folder.clone(),
            commit: wanted.commit.clone(),
            place: wanted.committed_place.clone(),
            detection: wanted.detection,
            compared_with: None,
        };
        context.background_spawn(async move {
            if let Err(refusal) = access.check_on_disk(&wanted.file).and_then(|()| access.check_on_disk(&wanted.committed_path)) {
                return (wanted, Err(refusal));
            }
            if wanted.existing == ExistingVersions::Present {
                return (wanted, Ok(EarlierText::Missing));
            }
            let text = committed.read();
            (wanted, text)
        })
    }

    /// Lets `opened` follow the last commit from now on, also when that is another one already.
    pub(crate) fn follow_comparison(&mut self, opened: OpenComparison, context: &mut Context<'_, Self>) {
        self.open_comparisons.retain(|known| known.view != opened.view && known.view.upgrade().is_some());
        let view = opened.view.clone();
        self.open_comparisons.push(opened);
        self.offer_difference_actions(&view, context);
        self.follow_last_commit(context);
    }

    /// Reads the version of the last commit again for every open comparison that shows that of another one, or a deleted file that is there again
    /// (COMPARE-051). One whose version cannot be read keeps the version it has, whose name says from which commit it is, and so does one of a file in another
    /// repository than the one that is shown (GITBASE-104).
    pub(crate) fn follow_last_commit(&mut self, context: &mut Context<'_, Self>) {
        let Some((top_folder, commit)) = self.state().snapshot().and_then(|shown| Some((shown.top_folder.clone(), shown.commit.clone()?))) else { return };
        self.follow_annotations(&commit, context);
        self.open_comparisons.retain(|known| known.view.upgrade().is_some());
        let mut outdated = Vec::new();
        let is_outdated = |known: &OpenComparison| {
            let is_back = || shows_no_file(&known.view, context) && !self.is_deleted_now(&known.file);
            self.follows_shown_repository(&known.top_folder, &known.file) && (known.commit != commit || is_back())
        };
        let are_outdated: Vec<bool> = self.open_comparisons.iter().map(is_outdated).collect();
        for (known, _) in self.open_comparisons.iter_mut().zip(are_outdated).filter(|(_, is_followed)| *is_followed) {
            known.commit.clone_from(&commit);
            known.top_folder.clone_from(&top_folder);
            outdated.push((known.view.clone(), known.file.clone()));
        }
        for (view, file) in outdated {
            let Ok((_, wanted)) = self.wanted_comparison(file.to_str(), context) else { continue };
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

    /// Shows `text`, the version of `compared`, in `view`, unless there is yet another commit since. A version without a text does not take the place of a
    /// text (GITLINK-027).
    fn take_version(
        &mut self,
        view: &WeakEntity<ComparisonDocument>,
        compared: WantedComparison,
        text: Result<EarlierText, String>,
        context: &mut Context<'_, Self>,
    ) {
        if !self.open_comparisons.iter().any(|known| known.view == *view && known.commit == compared.commit) {
            return;
        }
        if shows_no_file(view, context) && compared.existing != ExistingVersions::Committed {
            match text {
                Ok(earlier_text) => self.show_committed_file_again(view, compared, earlier_text, context),
                Err(message) => self.show_information(message, context),
            }
            return;
        }
        let shows_text = view.upgrade().is_some_and(|shown| shown.read(context).shows_earlier_text());
        let is_kept = |found: &EarlierText| shows_text && matches!(found, EarlierText::NotShown(_) | EarlierText::Unreadable { .. });
        match text {
            Ok(earlier_text) if is_kept(&earlier_text) => self.show_information(NO_COMMITTED_TEXT.to_owned(), context),
            Ok(earlier_text) => {
                let comparison = compared.into_comparison(earlier_text);
                if let Err(error) = view.update(context, |shown, view_context| shown.take_earlier_version(comparison, view_context)) {
                    tracing::debug!(%error, "the comparison was closed before it was brought up to date");
                }
            }
            Err(message) => self.show_information(message, context),
        }
    }

    /// Shows `compared` with `earlier_text` in the place of `view`, whose file is there again, and follows the last commit in the new view.
    fn show_committed_file_again(
        &mut self,
        view: &WeakEntity<ComparisonDocument>,
        compared: WantedComparison,
        earlier_text: EarlierText,
        context: &mut Context<'_, Self>,
    ) {
        let top_folder = compared.top_folder.clone();
        let comparison = (compared.into_comparison(earlier_text), LAST_COMMIT);
        let Some(again) = Self::show_file_again(view, comparison, (KeptComparison::LastCommit, &top_folder), context) else { return };
        for known in self.open_comparisons.iter_mut().filter(|known| known.view == *view) {
            known.view = again.clone();
        }
        self.offer_difference_actions(&again, context);
    }

    /// Returns what [`Self::compare_with_unmodified`] compares, with the path of the file in the repository.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be compared, in a sentence.
    pub(crate) fn wanted_comparison(&self, path: Option<&str>, app: &App) -> Result<(RepositoryPath, WantedComparison), String> {
        let snapshot = self.state().usable_snapshot()?;
        let place = if let Some(text) = path {
            snapshot.named_place(text)?
        } else {
            let entry = active_document(app).filter(DocumentEntry::is_file_document).ok_or_else(|| "No file is open.".to_owned())?;
            document_path_in(&snapshot.top_folder, entry.path())
        };
        let place = place.ok_or_else(|| "This is not a file of the repository.".to_owned())?;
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
        let on_this_computer = |of: &RepositoryPath| absolute_os_path(&snapshot.top_folder, of).ok_or_else(|| NOT_ON_THIS_COMPUTER.to_owned());
        let wanted = WantedComparison {
            existing,
            top_folder: snapshot.top_folder.clone(),
            commit,
            file: on_this_computer(&place)?,
            committed_path: on_this_computer(&committed_place)?,
            committed_place,
            detection: SystemEncoding::detection(app),
        };
        Ok((place, wanted))
    }
}

impl WantedComparison {
    /// Returns whether the last commit has the file and the file is there.
    pub(crate) fn has_both_versions(&self) -> bool {
        self.existing == ExistingVersions::Both
    }

    /// Returns the file and the path that it has in the last commit, on this computer.
    pub(crate) fn paths(&self) -> [&Path; 2] {
        [&self.file, &self.committed_path]
    }

    /// Returns what follows the last commit once `view` shows this.
    pub(crate) fn opened_in(&self, view: WeakEntity<ComparisonDocument>) -> OpenComparison {
        OpenComparison { view, file: self.file.clone(), top_folder: self.top_folder.clone(), commit: self.commit.clone() }
    }

    /// Shows the comparison with `earlier_text` in its tab.
    ///
    /// # Errors
    ///
    /// Returns why the editor opened none.
    fn open(self, earlier_text: EarlierText, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        let is_deleted = self.existing == ExistingVersions::Committed;
        let words = self.words();
        let comparison = self.into_comparison(earlier_text);
        let view = if is_deleted { comparison.open_deleted(LAST_COMMIT, app) } else { comparison.open_kept_as(LAST_COMMIT, app) }?;
        remember_as(&view, words, app);
        Ok(view)
    }

    /// Returns the words by which its tab comes back with the solution (COMPARE-016).
    pub(crate) fn words(&self) -> TabWords {
        KeptComparison::LastCommit.to_words(&self.top_folder, &self.file, self.existing == ExistingVersions::Committed)
    }

    /// Returns the comparison for the editor, with `earlier_text` as what the last commit has.
    pub(crate) fn into_comparison(self, earlier_text: EarlierText) -> ComparisonWithFile {
        let (earlier, present) = match self.existing {
            ExistingVersions::Both => (short_id(&self.commit).into(), working_tree()),
            ExistingVersions::Present => (MISSING_VERSION.into(), working_tree()),
            ExistingVersions::Committed => (short_id(&self.commit).into(), MISSING_VERSION.into()),
        };
        ComparisonWithFile { file: self.file, earlier_path: self.committed_path, earlier_version: earlier, earlier_text, version: present }
    }
}

impl OpenComparison {
    /// Returns the comparison.
    pub(crate) const fn view(&self) -> &WeakEntity<ComparisonDocument> {
        &self.view
    }

    /// Returns whether `view` shows it.
    pub(crate) fn is_in(&self, view: &WeakEntity<ComparisonDocument>) -> bool {
        self.view == *view
    }
}

impl CommittedReading {
    /// Reads the version. Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns that the commit has no such file, or that Git may not read. The sentence goes to the message bar, which agents can read, so it says no more than
    /// that (GITLINK-027, COMPARE-105).
    fn read(&self) -> Result<EarlierText, String> {
        may_read(&self.guard, &self.top_folder)?;
        let without_text =
            |reason: String, size, date| Ok(EarlierText::NotShown(VersionWithoutText { reason: reason.into(), size, date, check: self.same_version_check() }));
        match self.reader.read_committed_version(&self.top_folder, &self.commit, &self.place, self.detection, MAXIMUM_COMPARED_BYTES) {
            CommittedVersion::Text { file, .. } => Ok(file.into()),
            // The other version is shown beside it, so this is no reason to open nothing.
            CommittedVersion::NotThere if self.compared_with.is_some() => without_text(NO_FILE.to_owned(), None, None),
            CommittedVersion::NotText { reason, size, date } => without_text(VersionWithoutText::reason_of_no_text(&reason.to_string()), Some(size), date),
            CommittedVersion::TooLarge { size, date } => without_text(VersionWithoutText::TOO_LARGE.to_owned(), size, date),
            CommittedVersion::NotThere if IndexStage::from_name(&self.commit).is_some() => Err(NO_STAGED_TEXT.to_owned()),
            CommittedVersion::NotThere => Err(NO_COMMITTED_TEXT.to_owned()),
            CommittedVersion::Unreadable { message } => Ok(self.unreadable(format!("Git cannot read this version: {}", message.reason()))),
        }
    }

    /// Returns what finds out by the ids that Git has whether what the version is compared with is the same.
    fn same_version_check(&self) -> SameVersionCheck {
        let (read, reader) = (self.clone(), Arc::clone(&self.reader));
        SameVersionCheck::new(move |file| match &read.compared_with {
            Some((commit, place)) => reader.are_same_versions(&read.top_folder, (&read.commit, &read.place), (commit, place)),
            None => reader.is_same_as_committed(&read.top_folder, &read.commit, &read.place, file),
        })
    }

    /// Returns that the version cannot be read for `reason`, with the way to try it again.
    fn unreadable(&self, reason: String) -> EarlierText {
        let again = self.clone();
        EarlierText::Unreadable { reason: reason.into(), reading: VersionReading::new(move || again.read_or_tell()) }
    }

    /// Reads the version as [`Self::read`] does, and tells what that returns as an error in the place of the text.
    pub(crate) fn read_or_tell(&self) -> EarlierText {
        self.read().unwrap_or_else(|message| self.unreadable(message))
    }
}

/// Lets the comparison `view` come back from `words` with its solution (COMPARE-016).
pub(crate) fn remember_as(view: &WeakEntity<ComparisonDocument>, words: TabWords, app: &mut App) {
    if let Err(error) = view.update(app, |comparison, _| comparison.remember_as(words)) {
        tracing::debug!(%error, "a comparison closed as it was opened");
    }
}

/// Checks by its name whether `access` allows the file at `path`, or that of the active document without one. This comes first, so that nothing else is said
/// about a file outside (MCPOPTIONS-062).
///
/// # Errors
///
/// Returns the sentence that an agent gets.
pub(crate) fn check_file_first(path: Option<&str>, access: &FileAccess, app: &App) -> Result<(), String> {
    let of_document = || active_document(app).filter(DocumentEntry::is_file_document).map(|entry| entry.path().to_path_buf());
    let named = path.map(PathBuf::from).or_else(of_document).filter(|file| file.is_absolute());
    named.map_or(Ok(()), |file| access.check(&file, None))
}

/// Finds out whether Git may read the repository at `top_folder` now. This reads the disk, so it belongs on a background thread.
///
/// # Errors
///
/// Returns that a person has to go on first.
pub(crate) fn may_read(guard: &ReadingGuard, top_folder: &Path) -> Result<(), String> {
    if guard.has_to_look() && matches!(guard.look_up(top_folder), LookedUp::Waits) {
        return Err("Git reads nothing until you go on in this repository.".to_owned());
    }
    Ok(())
}
