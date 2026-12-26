//! Comparisons of versions that Git keeps: the staged one (COMPARE-071) and that of a commit (COMPARE-072). Git reads them, and the editor shows them.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, AsyncApp, Context, SharedString, WeakEntity};
use rustide_editor_view::{ComparedVersion, ComparisonDocument, ComparisonOfVersions, ComparisonWithFile, EarlierText};
use rustide_text::EncodingDetection;
use rustide_user_interface::{CommandDispatcher, FileAccess, SystemEncoding};

use crate::{
    ChangeKind, ChangeSection, GitService, IndexStage, RepositoryPath, RepositoryReader, RepositorySnapshot,
    changes_rows::absolute_os_path,
    changes_window::short_id,
    compare_commands::{CommittedReading, MISSING_VERSION, may_read},
    reading_guard::ReadingGuard,
};

/// What the staged version is called above the texts (COMPARE-012).
const STAGED: &str = "Staged";

/// What the file on the disk is called above the texts (COMPARE-012).
pub(crate) const WORKING_TREE: &str = "Working tree";

/// Which versions of a file that Git's index has part in are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IndexComparison {
    /// The last commit with the staged version.
    CommitWithStaged,
    /// The staged version with the file.
    StagedWithFile,
}

/// A version that Git keeps, as it is to be read.
#[derive(Debug, Clone)]
pub(crate) struct WantedVersion {
    /// The commit, or the name of an [`IndexStage`]. `None` stands for no version at all, such as the one before the first commit.
    pub(crate) revision: Option<String>,
    /// The path that the file has in it.
    pub(crate) place: RepositoryPath,
    /// That path on this computer.
    pub(crate) path: PathBuf,
    /// What the version is called when it exists.
    pub(crate) name: SharedString,
}

/// What stands at the right.
#[derive(Debug, Clone)]
pub(crate) enum WantedRight {
    /// A version that Git keeps.
    Version(WantedVersion),
    /// The file itself, which can be edited.
    File(PathBuf),
    /// The file itself, which was deleted.
    DeletedFile(PathBuf),
}

/// What is compared, before it is read in the background.
#[derive(Debug, Clone)]
pub(crate) struct WantedVersions {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The version at the left.
    pub(crate) left: WantedVersion,
    /// What stands at the right.
    pub(crate) right: WantedRight,
    /// How the encodings are found.
    pub(crate) detection: EncodingDetection,
    /// What the tab is kept as, whichever versions these are later (COMPARE-051).
    pub(crate) kept_as: String,
    /// The short id of the commit that the right version is of, for the title (COMPARE-011).
    pub(crate) commit: Option<SharedString>,
}

/// What was read for a comparison.
pub(crate) enum ReadVersions {
    /// Two versions that Git keeps.
    Both(ComparisonOfVersions),
    /// A version that Git keeps, with the file.
    WithFile(ComparisonWithFile),
    /// A version that Git keeps, with the file that was deleted.
    WithDeletedFile(ComparisonWithFile),
}

/// Reads versions on a background thread.
#[derive(Clone)]
struct VersionsReader {
    /// What reads them.
    reader: Arc<dyn RepositoryReader>,
    /// What decides whether Git may read in the repository.
    guard: Arc<ReadingGuard>,
}

impl WantedRight {
    /// Returns the path of the file at the right.
    fn path(&self) -> &Path {
        match self {
            Self::Version(version) => &version.path,
            Self::File(path) | Self::DeletedFile(path) => path,
        }
    }
}

impl WantedVersions {
    /// Checks both paths, by their names and without asking the disk (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why `access` does not allow one of them, as the sentence that the agent gets.
    fn check(&self, access: &FileAccess) -> Result<(), String> {
        access.check(self.right.path(), None)?;
        access.check(&self.left.path, None)
    }

    /// Returns what both versions are, with what [`IndexComparison`] stands for in `snapshot`, for the file at `place`.
    ///
    /// # Errors
    ///
    /// Returns why nothing can be compared, in a sentence.
    fn in_index(kind: IndexComparison, place: &RepositoryPath, snapshot: &RepositorySnapshot, app: &App) -> Result<Self, String> {
        let on_this_computer = |of: &RepositoryPath| {
            absolute_os_path(&snapshot.top_folder, of).ok_or_else(|| format!("{} cannot be opened on this computer.", of.to_shown_text()))
        };
        let path = on_this_computer(place)?;
        let of_section = |section: ChangeSection| snapshot.files.iter().find(move |file| file.section == section && file.path == *place);
        let staged = WantedVersion { revision: Some(IndexStage::Staged.name().to_owned()), place: place.clone(), path: path.clone(), name: STAGED.into() };
        let (left, right, kept_as) = match kind {
            IndexComparison::CommitWithStaged => {
                let commit = snapshot.commit.clone().ok_or_else(|| "The repository has no commit to compare with yet.".to_owned())?;
                let earlier_place = of_section(ChangeSection::Staged).and_then(|file| file.old_path.clone()).unwrap_or_else(|| place.clone());
                let earlier_path = on_this_computer(&earlier_place)?;
                let left = WantedVersion { name: short_id(&commit).into(), revision: Some(commit), place: earlier_place, path: earlier_path };
                (left, WantedRight::Version(staged), "the staged version")
            }
            IndexComparison::StagedWithFile => {
                let is_deleted = of_section(ChangeSection::Changes).is_some_and(|file| file.kind == ChangeKind::Deleted);
                let right = if is_deleted { WantedRight::DeletedFile(path) } else { WantedRight::File(path) };
                (staged, right, "the staged version")
            }
        };
        Ok(Self { top_folder: snapshot.top_folder.clone(), left, right, detection: SystemEncoding::detection(app), kept_as: kept_as.to_owned(), commit: None })
    }
}

impl VersionsReader {
    /// Reads what `wanted` names for whoever has `access`. Both paths are followed first (COMPARE-105). Blocks, so it is called on a background thread
    /// (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns that `access` does not allow one of the paths, or that Git may not read. Agents can read the sentence, so it names nothing.
    fn read(&self, wanted: &WantedVersions, access: &FileAccess) -> Result<ReadVersions, String> {
        wanted.check(access)?;
        access.check_on_disk(wanted.right.path())?;
        access.check_on_disk(&wanted.left.path)?;
        may_read(&self.guard, &wanted.top_folder)?;
        let left = |other: Option<&WantedVersion>| self.version(wanted, &wanted.left, other);
        let with_file = |file: &Path, version: SharedString| {
            let ComparedVersion { path, version: earlier_version, text } = left(None);
            ComparisonWithFile { file: file.to_path_buf(), earlier_path: path, earlier_version, earlier_text: text, version }
        };
        Ok(match &wanted.right {
            WantedRight::Version(right) => {
                ReadVersions::Both(ComparisonOfVersions { left: left(Some(right)), right: self.version(wanted, right, Some(&wanted.left)) })
            }
            WantedRight::File(file) => ReadVersions::WithFile(with_file(file, WORKING_TREE.into())),
            WantedRight::DeletedFile(file) => ReadVersions::WithDeletedFile(with_file(file, MISSING_VERSION.into())),
        })
    }

    /// Reads `version` of `wanted`, which is compared with `other`, or with the file when that is `None`. Whether it exists is found out first.
    fn version(&self, wanted: &WantedVersions, version: &WantedVersion, other: Option<&WantedVersion>) -> ComparedVersion {
        let missing = || ComparedVersion { path: version.path.clone(), version: MISSING_VERSION.into(), text: EarlierText::Missing };
        let Some(revision) = &version.revision else { return missing() };
        // Why the id could not be read is told by reading the version, which fails too.
        if matches!(self.reader.read_version_id(&wanted.top_folder, revision, &version.place), Ok(None)) {
            return missing();
        }
        let reading = CommittedReading {
            reader: Arc::clone(&self.reader),
            guard: Arc::clone(&self.guard),
            top_folder: wanted.top_folder.clone(),
            commit: revision.clone(),
            place: version.place.clone(),
            detection: wanted.detection,
            compared_with: other.map(|known| (known.revision.clone().unwrap_or_default(), known.place.clone())),
        };
        ComparedVersion { path: version.path.clone(), version: version.name.clone(), text: reading.read_or_tell() }
    }
}

impl ReadVersions {
    /// Shows the comparison in its tab, which is kept as `wanted` says.
    ///
    /// # Errors
    ///
    /// Returns why the editor opened none.
    fn open(self, wanted: &WantedVersions, app: &mut App) -> Result<WeakEntity<ComparisonDocument>, String> {
        match self {
            Self::Both(comparison) => comparison.open_kept_as(&wanted.kept_as, wanted.commit.as_deref(), app),
            Self::WithFile(comparison) => comparison.open_kept_as(&wanted.kept_as, app),
            Self::WithDeletedFile(comparison) => comparison.open_deleted(&wanted.kept_as, app),
        }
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
        let snapshot = self.state().usable_snapshot()?;
        let is_staged = snapshot.files.iter().any(|file| file.section == ChangeSection::Staged && file.path == *place);
        match section {
            Some(ChangeSection::Staged) if is_staged => Ok(Some(IndexComparison::CommitWithStaged)),
            Some(ChangeSection::Staged) => Err("This file has no staged changes.".to_owned()),
            Some(ChangeSection::Changes) if is_staged => Ok(Some(IndexComparison::StagedWithFile)),
            Some(ChangeSection::Unmerged) => Err("The versions of a file in conflict are compared with the commands for conflicts.".to_owned()),
            Some(ChangeSection::Changes) | None => Ok(None),
        }
    }

    /// Shows the versions of the file at `place` that `kind` stands for, once they are read. What goes wrong then is said in the message bar.
    ///
    /// # Errors
    ///
    /// Returns why nothing is compared, or that an agent may not use one of the paths.
    pub(crate) fn compare_in_index(&self, kind: IndexComparison, place: &RepositoryPath, context: &Context<'_, Self>) -> Result<(), String> {
        let wanted = WantedVersions::in_index(kind, place, self.state().usable_snapshot()?, context)?;
        wanted.check(&FileAccess::now(context))?;
        self.show_versions(wanted.top_folder.clone(), wanted.right.path().to_path_buf(), move |_| Ok(wanted), context);
        Ok(())
    }

    /// Reads the versions of `file` that `find` returns in the background, and shows them on behalf of whoever this happens for. `find` may ask Git in the
    /// repository at `top_folder`, because the path was followed before (COMPARE-105). What goes wrong is said in the message bar.
    pub(crate) fn show_versions(
        &self,
        top_folder: PathBuf,
        file: PathBuf,
        find: impl FnOnce(&dyn RepositoryReader) -> Result<WantedVersions, String> + Send + 'static,
        context: &Context<'_, Self>,
    ) {
        let (origin, access) = (CommandDispatcher::origin(context), FileAccess::now(context));
        let reader = VersionsReader { reader: self.repository_reader(), guard: self.reading_guard() };
        let reading = context.background_spawn(async move {
            access.check_on_disk(&file)?;
            may_read(&reader.guard, &top_folder)?;
            let wanted = find(&*reader.reader)?;
            let read = reader.read(&wanted, &access)?;
            Ok((wanted, read))
        });
        context
            .spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
                let read: Result<(WantedVersions, ReadVersions), String> = reading.await;
                let shown = read.and_then(|(wanted, versions)| {
                    task_context.update(|app| CommandDispatcher::run_for(app, origin, |origin_app| versions.open(&wanted, origin_app)))
                });
                if let Err(message) = shown
                    && let Err(error) = service.update(task_context, |git, update_context| git.show_information(message, update_context))
                {
                    tracing::debug!(%error, "Git ended before a comparison opened");
                }
            })
            .detach();
    }
}
