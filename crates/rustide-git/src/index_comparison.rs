//! Comparisons in which a version from Git's index has part, and how they follow the index (COMPARE-051, COMPARE-071, COMPARE-076).

use std::path::{Path, PathBuf};

use gpui::{App, AppContext as _, AsyncApp, Context, Task, WeakEntity};
use rustide_commands::CommandOrigin;
use rustide_editor_view::{ComparisonDocument, ComparisonWithFile, EarlierText, VersionName};
use rustide_user_interface::{CommandDispatcher, FileAccess, SystemEncoding};

use crate::{
    ChangeKind, ChangeSection, ChangedFile, GitService, IndexStage, RepositoryPath, RepositorySnapshot,
    changes_rows::absolute_os_path,
    changes_window::short_id,
    compare_commands::{NO_COMMITTED_TEXT, NO_STAGED_TEXT, NOT_ON_THIS_COMPUTER, remember_as},
    compare_conflict::ConflictSides,
    compared_versions::{AskedComparison, ReadComparison, ReadVersions, ShownVersions, WantedRight, WantedVersion, WantedVersions},
    difference_commands::ComparedStages,
    returning_tabs::KeptComparison,
};

/// What the tab of a comparison with the staged version is kept as, whichever that is (COMPARE-051).
pub(crate) const STAGED_VERSION: &str = "the staged version";

/// What the tab of a comparison from the section Changes is kept as, whichever version is at its left.
pub(crate) const NOT_STAGED_YET: &str = "what is not staged yet";

/// Which versions of a file that Git's index has part in are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndexComparison {
    /// The last commit with the staged version.
    CommitWithStaged,
    /// What is not staged yet: the staged version with the file, or the last commit with it while nothing of the file is staged.
    NotStagedYet,
    /// Two versions of a file in conflict.
    Conflict(ConflictSides),
}

/// An open comparison that follows the index.
#[derive(Debug)]
pub(crate) struct FollowedComparison {
    /// The view, which ends when its tab is closed.
    view: WeakEntity<ComparisonDocument>,
    /// Which versions are compared.
    kind: IndexComparison,
    /// The top folder of the repository that they are from.
    top_folder: PathBuf,
    /// The path of the file in it.
    place: RepositoryPath,
    /// The versions that it shows.
    shown: ShownVersions,
    /// How often the versions were looked at, so that only the last look counts.
    look_count: u64,
}

/// A look at the versions of an open comparison that is to be started.
struct StartedLook {
    /// The view.
    view: WeakEntity<ComparisonDocument>,
    /// The number of the look.
    number: u64,
    /// What is compared now.
    wanted: WantedVersions,
    /// The versions that it shows.
    shown: ShownVersions,
}

impl FollowedComparison {
    /// Returns the comparison.
    pub(crate) const fn view(&self) -> &WeakEntity<ComparisonDocument> {
        &self.view
    }

    /// Returns whether `view` shows it.
    pub(crate) fn is_in(&self, view: &WeakEntity<ComparisonDocument>) -> bool {
        self.view == *view
    }

    /// Returns the top folder of the repository that it belongs to.
    pub(crate) fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Returns which versions it has, when its differences can be staged or unstaged.
    pub(crate) const fn stages(&self) -> Option<ComparedStages> {
        match self.kind {
            IndexComparison::CommitWithStaged => Some(ComparedStages::CommitWithStaged),
            IndexComparison::NotStagedYet => Some(ComparedStages::WithFile),
            IndexComparison::Conflict(_) => None,
        }
    }

    /// Returns whether a difference goes away from it when it is staged.
    pub(crate) fn loses_what_is_staged(&self) -> bool {
        self.kind == IndexComparison::NotStagedYet
    }
}

impl IndexComparison {
    /// Returns what the versions are now, by `snapshot`, for the file at `place`.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be compared, in a sentence.
    fn wanted(self, place: &RepositoryPath, snapshot: &RepositorySnapshot, app: &App) -> Result<WantedVersions, String> {
        let on_this_computer = |of: &RepositoryPath| absolute_os_path(&snapshot.top_folder, of).ok_or_else(|| NOT_ON_THIS_COMPUTER.to_owned());
        let path = on_this_computer(place)?;
        let in_stage =
            |stage: IndexStage, name: VersionName| WantedVersion { revision: Some(stage.name().to_owned()), place: place.clone(), path: path.clone(), name };
        let staged = in_stage(IndexStage::Staged, VersionName::new("Index", "staged"));
        // The file can have had another name in the last commit, which the change in `section` tells.
        let in_last_commit = |section: ChangeSection| {
            let commit = snapshot.commit.clone().ok_or_else(|| "The repository has no commit to compare with yet.".to_owned())?;
            let earlier_place = change_in(snapshot, section, place).and_then(|file| file.old_path.clone()).unwrap_or_else(|| place.clone());
            let earlier_path = on_this_computer(&earlier_place)?;
            Ok::<_, String>(WantedVersion { name: short_id(&commit).into(), revision: Some(commit), place: earlier_place, path: earlier_path })
        };
        let (left, right, kept_as) = match self {
            Self::CommitWithStaged => (in_last_commit(ChangeSection::Staged)?, WantedRight::Version(staged), STAGED_VERSION),
            Self::NotStagedYet => {
                let is_staged = change_in(snapshot, ChangeSection::Staged, place).is_some();
                let left = if is_staged {
                    staged
                } else {
                    // Without a staged change the index has what the last commit has, which the state names (COMPARE-012, COMPARE-101).
                    let committed = in_last_commit(ChangeSection::Changes)?;
                    WantedVersion { name: VersionName::new("Index", committed.name.shown().clone()), ..committed }
                };
                let is_deleted = is_deleted_in(snapshot, place);
                (left, if is_deleted { WantedRight::DeletedFile(path) } else { WantedRight::File(path) }, NOT_STAGED_YET)
            }
            Self::Conflict(sides) => {
                change_in(snapshot, ChangeSection::Unmerged, place).ok_or_else(|| "This file is not in conflict.".to_owned())?;
                let [left, right] = sides.versions(snapshot.ongoing_operation.as_ref()).map(|(stage, name)| in_stage(stage, name));
                (left, WantedRight::Version(right), sides.kept_as())
            }
        };
        let (top_folder, detection) = (snapshot.top_folder.clone(), SystemEncoding::detection(app));
        Ok(WantedVersions { top_folder, left, right, detection, kept_as: kept_as.to_owned(), commit: None })
    }
}

impl GitService {
    /// Returns which versions are compared for the file at `place` in `section` of the Git Changes window, or `None` when it is the last commit with the file
    /// (COMPARE-071).
    ///
    /// # Errors
    ///
    /// Returns in a sentence that the section has nothing to compare in this way.
    pub(crate) fn index_comparison(&self, section: Option<ChangeSection>, place: &RepositoryPath) -> Result<Option<IndexComparison>, String> {
        let is_staged = change_in(self.state().usable_snapshot()?, ChangeSection::Staged, place).is_some();
        match section {
            Some(ChangeSection::Staged) if is_staged => Ok(Some(IndexComparison::CommitWithStaged)),
            Some(ChangeSection::Staged) => Err("This file has no staged changes.".to_owned()),
            Some(ChangeSection::Changes) => Ok(Some(IndexComparison::NotStagedYet)),
            Some(ChangeSection::Unmerged) => Err("The versions of a file in conflict are compared with the commands for conflicts.".to_owned()),
            None => Ok(None),
        }
    }

    /// Shows the versions of the file at `place` that `kind` stands for, once they are read, and follows them from then on. What goes wrong then is said in
    /// the message bar.
    ///
    /// # Errors
    ///
    /// Returns why nothing is compared, or that an agent may not use one of the paths.
    pub(crate) fn compare_in_index(&self, kind: IndexComparison, place: &RepositoryPath, context: &Context<'_, Self>) -> Result<(), String> {
        Self::tell_in_bar(self.show_in_index(kind, place, context)?, context);
        Ok(())
    }

    /// Shows the versions as [`Self::compare_in_index`] does. The task ends with why nothing is shown when that is so.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::compare_in_index`] returns.
    pub(crate) fn show_in_index(&self, kind: IndexComparison, place: &RepositoryPath, context: &Context<'_, Self>) -> Result<Task<Result<(), String>>, String> {
        let wanted = kind.wanted(place, self.state().usable_snapshot()?, context)?;
        wanted.check(&FileAccess::now(context))?;
        let (top_folder, file) = (wanted.top_folder.clone(), wanted.right.path().to_path_buf());
        let asked = AskedComparison { top_folder, file, in_index: Some((kind, place.clone())), line: None };
        Ok(self.show_versions(asked, move |_| Ok(wanted), context))
    }

    /// Returns whether the file at `path` is deleted now, as far as the repository was read.
    pub(crate) fn is_deleted_now(&self, path: &Path) -> bool {
        let is_deleted = |snapshot: &RepositorySnapshot| {
            let place = path.to_str().and_then(|text| snapshot.named_place(text).ok().flatten());
            place.is_some_and(|known| is_deleted_in(snapshot, &known))
        };
        self.state().snapshot().is_some_and(is_deleted)
    }

    /// Lets the comparison `view` of the file at `place` in the repository at `top_folder` follow the index from now on, also when a version is another one
    /// already.
    pub(crate) fn follow_comparison_in_index(
        &mut self,
        view: WeakEntity<ComparisonDocument>,
        (kind, place): (IndexComparison, RepositoryPath),
        (top_folder, shown): (PathBuf, ShownVersions),
        context: &mut Context<'_, Self>,
    ) {
        self.followed_comparisons.retain(|known| known.view != view);
        let followed = view.clone();
        self.followed_comparisons.push(FollowedComparison { view, kind, top_folder, place, shown, look_count: 0 });
        self.offer_difference_actions(&followed, context);
        self.follow_index(context);
    }

    /// Looks in the background whether the versions of each open comparison in which the index has part are others now, and shows these (COMPARE-051). The list
    /// of changed files does not tell that, because a file can be staged twice.
    pub(crate) fn follow_index(&mut self, context: &mut Context<'_, Self>) {
        self.followed_comparisons.retain(|known| known.view.upgrade().is_some());
        for look in self.looks_to_start(context) {
            let StartedLook { view, number, wanted, shown } = look;
            let reader = self.versions_reader();
            // This goes on with what is open, whoever has opened it. Agents are told of it by the paths as they are then.
            let access = FileAccess::of(context, CommandOrigin::Rustide);
            let reading = context.background_spawn(async move { reader.read_others(&wanted, &access, &shown) });
            context
                .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                    let read = reading.await.inspect_err(|reason| tracing::debug!(reason, "the versions of a comparison could not be looked at"));
                    let Ok(Some(versions)) = read else { return };
                    let taken = service.update(task_context, |git, update_context| git.take_versions(&view, number, versions, update_context));
                    if let Err(error) = taken {
                        tracing::debug!(%error, "Git ended before a comparison was brought up to date");
                    }
                })
                .detach();
        }
    }

    /// Shows `comparison`, kept as its name says, in the place of `view`, whose file did not exist and is there again, and lets the tab come back as `kept` in
    /// the repository at the folder (COMPARE-051, COMPARE-064). Returns the new view, or `None` when there is none.
    pub(crate) fn show_file_again(
        view: &WeakEntity<ComparisonDocument>,
        (comparison, name): (ComparisonWithFile, &str),
        (kept, top_folder): (KeptComparison, &Path),
        context: &mut Context<'_, Self>,
    ) -> Option<WeakEntity<ComparisonDocument>> {
        let words = kept.to_words(top_folder, &comparison.file, false);
        // This goes on with what is open, whoever has opened it.
        let shown = CommandDispatcher::run_for(context, CommandOrigin::Rustide, |app| comparison.open_in_place_of(view, name, app));
        let again = shown.inspect_err(|reason| tracing::debug!(reason, "a file that is there again is not shown")).ok()?;
        remember_as(&again, words, context);
        Some(again)
    }

    /// Returns the looks at the versions of open comparisons of the repository that is open, each of which replaces the one before. One of which the state does
    /// not tell the versions any more keeps those that it shows.
    fn looks_to_start(&mut self, app: &App) -> Vec<StartedLook> {
        let Ok(snapshot) = self.state().usable_snapshot().cloned() else { return Vec::new() };
        let of_this_repository = self.followed_comparisons.iter_mut().filter(|known| known.top_folder == snapshot.top_folder);
        of_this_repository
            .filter_map(|known| {
                let wanted = known.kind.wanted(&known.place, &snapshot, app).ok()?;
                known.look_count = known.look_count.saturating_add(1);
                Some(StartedLook { view: known.view.clone(), number: known.look_count, wanted, shown: known.shown.clone() })
            })
            .collect()
    }

    /// Shows `versions`, which the look `number` found, in `view`, unless there was a later look. Beside the file a version without a text does not take the
    /// place of a text (GITLINK-027).
    fn take_versions(&mut self, view: &WeakEntity<ComparisonDocument>, number: u64, versions: ReadVersions, context: &mut Context<'_, Self>) {
        let Some(known) = self.followed_comparisons.iter_mut().find(|known| known.view == *view && known.look_count == number) else { return };
        known.shown = versions.shown;
        // This look is the last one, so the state is the one that it was started with.
        let is_staged = self.state.snapshot().is_some_and(|snapshot| change_in(snapshot, ChangeSection::Staged, &known.place).is_some());
        let taken = match versions.comparison {
            ReadComparison::Both(comparison) => view.update(context, |shown, view_context| shown.take_versions(comparison, view_context)),
            ReadComparison::WithFile(comparison) if shows_no_file(view, context) => {
                let (place, top_folder) = (known.place.clone(), known.top_folder.clone());
                let is_in_place = Self::show_file_again(view, (comparison, NOT_STAGED_YET), (KeptComparison::NotStaged, &top_folder), context);
                if let Some(again) = is_in_place {
                    let shown = self.followed_comparisons.iter_mut().find(|followed| followed.view == *view && followed.place == place);
                    if let Some(followed) = shown {
                        followed.view = again.clone();
                    }
                    self.offer_difference_actions(&again, context);
                }
                return;
            }
            ReadComparison::WithFile(comparison) | ReadComparison::WithDeletedFile(comparison) if keeps_text(view, &comparison, context) => {
                self.show_information(if is_staged { NO_STAGED_TEXT } else { NO_COMMITTED_TEXT }, context);
                Ok(())
            }
            ReadComparison::WithFile(comparison) | ReadComparison::WithDeletedFile(comparison) => {
                view.update(context, |shown, view_context| shown.take_earlier_version(comparison, view_context))
            }
        };
        if let Err(error) = taken {
            tracing::debug!(%error, "the comparison was closed before it was brought up to date");
        }
    }
}

/// Returns whether `view` shows at its right that the file does not exist.
pub(crate) fn shows_no_file(view: &WeakEntity<ComparisonDocument>, app: &App) -> bool {
    view.upgrade().is_some_and(|shown| !shown.read(app).has_document())
}

/// Returns whether the file at `place` is deleted by `snapshot`: nothing is there, whether that is staged or not.
fn is_deleted_in(snapshot: &RepositorySnapshot, place: &RepositoryPath) -> bool {
    let change = change_in(snapshot, ChangeSection::Changes, place).or_else(|| change_in(snapshot, ChangeSection::Staged, place));
    change.is_some_and(|file| file.kind == ChangeKind::Deleted)
}

/// Returns whether `view` keeps the text at its left, because `comparison` has none there.
fn keeps_text(view: &WeakEntity<ComparisonDocument>, comparison: &ComparisonWithFile, app: &App) -> bool {
    let has_none = matches!(comparison.earlier_text, EarlierText::NotShown(_) | EarlierText::Unreadable { .. });
    has_none && view.upgrade().is_some_and(|shown| shown.read(app).shows_earlier_text())
}

/// Returns the change of the file at `place` that `snapshot` has in `section`, if there is one.
fn change_in<'snapshot>(snapshot: &'snapshot RepositorySnapshot, section: ChangeSection, place: &RepositoryPath) -> Option<&'snapshot ChangedFile> {
    snapshot.files.iter().find(|file| file.section == section && file.path == *place)
}
