//! Comparisons of versions that Git keeps: the staged one (COMPARE-071) and that of a commit (COMPARE-072). Git reads them, and the editor shows them.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, AsyncApp, Context, SharedString, Task, WeakEntity};
use rustide_editor_view::{ComparedVersion, ComparisonDocument, ComparisonOfVersions, ComparisonWithFile, EarlierText, VersionName};
use rustide_text::{EncodingDetection, LineIndex};
use rustide_user_interface::{CommandDispatcher, FileAccess};
use rustide_workspace::TabWords;

use crate::{
    GitService, RepositoryPath, RepositoryReader,
    compare_commands::{CommittedReading, MISSING_VERSION, may_read, remember_as},
    index_comparison::IndexComparison,
    reading_guard::ReadingGuard,
    returning_tabs::KeptComparison,
};

/// Which comparison is asked for, as far as that is known before Git is asked.
pub(crate) struct AskedComparison {
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// The file, whose path is followed before Git is asked about it (COMPARE-105).
    pub(crate) file: PathBuf,
    /// What the comparison follows in the index, with the path of the file in the repository, or `None` when its versions never change.
    pub(crate) in_index: Option<(IndexComparison, RepositoryPath)>,
    /// The line of the right version at which the caret is put, or `None` for the first difference (COMPARE-089).
    pub(crate) line: Option<LineIndex>,
}

impl AskedComparison {
    /// Returns the words of the tab that shows `wanted` for this, or `None` when it does not come back with its solution (COMPARE-016).
    fn words(&self, wanted: &WantedVersions) -> Option<TabWords> {
        let kept = match &self.in_index {
            Some((kind, _)) => KeptComparison::of_index(*kind)?,
            None => KeptComparison::Previous(wanted.kept_as.clone()),
        };
        Some(kept.to_words(&self.top_folder, &self.file, matches!(wanted.right, WantedRight::DeletedFile(_))))
    }
}

/// A version that Git keeps, as it is to be read.
#[derive(Debug, Clone)]
pub(crate) struct WantedVersion {
    /// The commit, or the name of an [`crate::IndexStage`]. `None` stands for no version at all, such as the one before the first commit.
    pub(crate) revision: Option<String>,
    /// The path that the file has in it.
    pub(crate) place: RepositoryPath,
    /// That path on this computer.
    pub(crate) path: PathBuf,
    /// What the version is called when it exists.
    pub(crate) name: VersionName,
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

/// Which version Git has under a name.
#[derive(Debug, Clone, PartialEq, Eq)]
enum VersionId {
    /// None.
    Missing,
    /// The one with this id.
    Known(String),
    /// Git could not tell that, or the file on the disk is meant.
    Unknown,
}

/// The versions that a comparison shows, by which it is found out whether they are others later (COMPARE-051).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShownVersions {
    /// Which versions they are, the left one first.
    ids: [VersionId; 2],
    /// What they are called.
    names: [VersionName; 2],
    /// The path that the file has in the left one.
    left_path: PathBuf,
}

/// What was read, with what tells later whether it is still so.
pub(crate) struct ReadVersions {
    /// Which versions were read.
    pub(crate) shown: ShownVersions,
    /// The versions.
    pub(crate) comparison: ReadComparison,
}

/// A comparison as the editor takes it.
pub(crate) enum ReadComparison {
    /// Two versions that Git keeps.
    Both(ComparisonOfVersions),
    /// A version that Git keeps, with the file.
    WithFile(ComparisonWithFile),
    /// A version that Git keeps, with the file that was deleted.
    WithDeletedFile(ComparisonWithFile),
}

/// Reads versions on a background thread.
#[derive(Clone)]
pub(crate) struct VersionsReader {
    /// What reads them.
    reader: Arc<dyn RepositoryReader>,
    /// What decides whether Git may read in the repository.
    guard: Arc<ReadingGuard>,
}

/// Returns what the file on the disk is called (COMPARE-012, COMPARE-101).
pub(crate) fn working_tree() -> VersionName {
    VersionName::new("Working tree", "workingTree")
}

impl WantedRight {
    /// Returns the path of the file at the right.
    pub(crate) fn path(&self) -> &Path {
        match self {
            Self::Version(version) => &version.path,
            Self::File(path) | Self::DeletedFile(path) => path,
        }
    }

    /// Returns what the version at the right is called when it exists.
    fn name(&self) -> VersionName {
        match self {
            Self::Version(version) => version.name.clone(),
            Self::File(_) => working_tree(),
            Self::DeletedFile(_) => MISSING_VERSION.into(),
        }
    }
}

impl WantedVersions {
    /// Checks both paths, by their names and without asking the disk (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns why `access` does not allow one of them, as the sentence that the agent gets.
    pub(crate) fn check(&self, access: &FileAccess) -> Result<(), String> {
        access.check(self.right.path(), None)?;
        access.check(&self.left.path, None)
    }
}

impl VersionsReader {
    /// Reads the versions of the file at `file`, in the repository at `top_folder`, that `find` returns, for whoever has `access`. The path is followed before
    /// `find` asks Git (COMPARE-105). Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns what `find` returns, that `access` does not allow a path, or that Git may not read.
    pub(crate) fn find_and_read(
        &self,
        (top_folder, file): (&Path, &Path),
        find: impl FnOnce(&dyn RepositoryReader) -> Result<WantedVersions, String>,
        access: &FileAccess,
    ) -> Result<(WantedVersions, ReadVersions), String> {
        access.check_on_disk(file)?;
        may_read(&self.guard, top_folder)?;
        let wanted = find(&*self.reader)?;
        let read = self.read(&wanted, access)?;
        Ok((wanted, read))
    }

    /// Reads what `wanted` names for whoever has `access`. Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check`] returns.
    fn read(&self, wanted: &WantedVersions, access: &FileAccess) -> Result<ReadVersions, String> {
        self.check(wanted, access)?;
        let shown = self.look_at(wanted);
        let comparison = self.comparison(wanted, &shown.ids);
        Ok(ReadVersions { shown, comparison })
    }

    /// Reads what `wanted` names as [`Self::read`] does, or returns `None` when the versions are still those of `known`.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::check`] returns.
    pub(crate) fn read_others(&self, wanted: &WantedVersions, access: &FileAccess, known: &ShownVersions) -> Result<Option<ReadVersions>, String> {
        self.check(wanted, access)?;
        let shown = self.look_at(wanted);
        if shown == *known {
            return Ok(None);
        }
        let comparison = self.comparison(wanted, &shown.ids);
        Ok(Some(ReadVersions { shown, comparison }))
    }

    /// Checks whether the versions of `wanted` may be read for whoever has `access`. Both paths are followed for that (COMPARE-105).
    ///
    /// # Errors
    ///
    /// Returns that `access` does not allow one of the paths, or that Git may not read. Agents can read the sentence, so it names nothing.
    fn check(&self, wanted: &WantedVersions, access: &FileAccess) -> Result<(), String> {
        wanted.check(access)?;
        access.check_on_disk(wanted.right.path())?;
        access.check_on_disk(&wanted.left.path)?;
        may_read(&self.guard, &wanted.top_folder)
    }

    /// Returns which versions `wanted` names now. This comes before the texts, so a version that changes in between counts as another one at the next look.
    fn look_at(&self, wanted: &WantedVersions) -> ShownVersions {
        let right_id = if let WantedRight::Version(right) = &wanted.right { self.id_of(wanted, right) } else { VersionId::Unknown };
        let ids = [self.id_of(wanted, &wanted.left), right_id];
        ShownVersions { ids, names: [wanted.left.name.clone(), wanted.right.name()], left_path: wanted.left.path.clone() }
    }

    /// Returns which version Git has where `version` of `wanted` is.
    fn id_of(&self, wanted: &WantedVersions, version: &WantedVersion) -> VersionId {
        let Some(revision) = &version.revision else { return VersionId::Missing };
        match self.reader.read_version_id(&wanted.top_folder, revision, &version.place) {
            Ok(Some(id)) => VersionId::Known(id),
            Ok(None) => VersionId::Missing,
            Err(said) => {
                // Reading the version fails too, and tells why.
                tracing::debug!(reason = said.reason(), "the id of a version could not be read");
                VersionId::Unknown
            }
        }
    }

    /// Reads the versions of `wanted`, which have the ids `left_id` and `right_id`.
    fn comparison(&self, wanted: &WantedVersions, [left_id, right_id]: &[VersionId; 2]) -> ReadComparison {
        let left = |other: Option<&WantedVersion>| self.version(wanted, (&wanted.left, left_id), other);
        let with_file = |file: &Path| {
            let ComparedVersion { path, version, text } = left(None);
            ComparisonWithFile { file: file.to_path_buf(), earlier_path: path, earlier_version: version, earlier_text: text, version: wanted.right.name() }
        };
        match &wanted.right {
            WantedRight::Version(right) => {
                ReadComparison::Both(ComparisonOfVersions { left: left(Some(right)), right: self.version(wanted, (right, right_id), Some(&wanted.left)) })
            }
            WantedRight::File(file) => ReadComparison::WithFile(with_file(file)),
            WantedRight::DeletedFile(file) => ReadComparison::WithDeletedFile(with_file(file)),
        }
    }

    /// Reads `version` of `wanted`, which has `id` and is compared with `other`, or with the file when that is `None`.
    fn version(&self, wanted: &WantedVersions, (version, id): (&WantedVersion, &VersionId), other: Option<&WantedVersion>) -> ComparedVersion {
        let Some(commit) = version.revision.clone().filter(|_| *id != VersionId::Missing) else {
            let missing = VersionName::from(MISSING_VERSION);
            let name = if version.name.is_told_at_left() { missing.told_at_left() } else { missing };
            return ComparedVersion { path: version.path.clone(), version: name, text: EarlierText::Missing };
        };
        let reading = CommittedReading {
            reader: Arc::clone(&self.reader),
            guard: Arc::clone(&self.guard),
            top_folder: wanted.top_folder.clone(),
            commit,
            place: version.place.clone(),
            detection: wanted.detection,
            compared_with: other.map(|known| (known.revision.clone().unwrap_or_default(), known.place.clone())),
        };
        ComparedVersion { path: version.path.clone(), version: version.name.clone(), text: reading.read_or_tell() }
    }
}

impl ReadComparison {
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
    /// Returns what reads versions in the background.
    pub(crate) fn versions_reader(&self) -> VersionsReader {
        VersionsReader { reader: self.repository_reader(), guard: self.reading_guard() }
    }

    /// Reads the versions of `asked` that `find` returns in the background, and shows them on behalf of whoever this happens for. `find` may ask Git, because
    /// the path of the file was followed before (COMPARE-105). The task ends with why nothing is shown when that is so. Dropping it gives that up.
    pub(crate) fn show_versions(
        &self,
        asked: AskedComparison,
        find: impl FnOnce(&dyn RepositoryReader) -> Result<WantedVersions, String> + Send + 'static,
        context: &Context<'_, Self>,
    ) -> Task<Result<(), String>> {
        let (top_folder, file) = (asked.top_folder.clone(), asked.file.clone());
        let (origin, access, reader) = (CommandDispatcher::origin(context), FileAccess::now(context), self.versions_reader());
        let reading = context.background_spawn(async move { reader.find_and_read((&top_folder, &file), find, &access) });
        context.spawn(async move |service: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let (wanted, ReadVersions { shown, comparison }) = reading.await?;
            let view = task_context.update(|app| {
                let view = CommandDispatcher::run_for(app, origin, |origin_app| comparison.open(&wanted, origin_app))?;
                if let Some(words) = asked.words(&wanted) {
                    remember_as(&view, words, app);
                }
                if let Some(line) = asked.line
                    && let Err(error) = view.update(app, |shown_view, view_context| shown_view.go_to_line(line, view_context))
                {
                    tracing::debug!(%error, "a comparison was closed before its line was shown");
                }
                Ok::<_, String>(view)
            })?;
            let Some(compared) = asked.in_index else { return Ok(()) };
            let versions = (wanted.top_folder, shown);
            let followed = service.update(task_context, |git, update_context| git.follow_comparison_in_index(view, compared, versions, update_context));
            if let Err(error) = followed {
                tracing::debug!(%error, "Git ended before a comparison opened");
            }
            Ok(())
        })
    }
}
