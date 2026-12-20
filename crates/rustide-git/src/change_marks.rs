//! The Git feature's change marks: the ranges of added, changed and deleted lines that the editor asks for, compared with each file's version in the last
//! commit (GITLINK-030 to GITLINK-034).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use parking_lot::Mutex;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::{ChangeMarkProvider, ChangeMarks, ChangeMarksReading, MAXIMUM_CHANGE_MARK_BYTES, line_changes};

use crate::{GitService, RepositoryPath, RepositoryReader, repository_snapshot::document_path_in, repository_state::RepositoryState};

/// The repository and the commit whose version of each file the marks compare the text with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommittedSource {
    /// The repository's top folder.
    top_folder: PathBuf,
    /// The commit that is checked out, whose version is the last commit's.
    commit: String,
}

/// The committed text of each file, by repository, commit and path; `None` when it has no version there or Git could not read it.
type CommittedTexts = HashMap<(PathBuf, String, RepositoryPath), Option<Arc<TextSnapshot>>>;

/// What the provider knows: the repository and commit it compares with, and the committed texts read so far (GITLINK-032).
#[derive(Debug, Default)]
struct ProviderState {
    /// The repository and commit to compare with, or `None` while there is no usable repository with a commit.
    source: Mutex<Option<CommittedSource>>,
    /// The committed texts read so far.
    texts: Mutex<CommittedTexts>,
}

/// The change mark provider of the Git feature (GITLINK-030, GITLINK-031).
#[derive(Debug)]
struct GitChangeMarkProvider {
    /// The repository, commit and texts.
    state: Arc<ProviderState>,
    /// What reads committed files.
    reader: Arc<dyn RepositoryReader>,
    /// Keeps the watcher of the Git service alive while the provider is registered.
    _watcher: Entity<ChangeMarksWatcher>,
}

impl GitChangeMarkProvider {
    /// Returns the committed text of `path` in `source`, read once for each repository, commit and path.
    fn committed_text(&self, source: &CommittedSource, path: &RepositoryPath) -> Option<Arc<TextSnapshot>> {
        let key = (source.top_folder.clone(), source.commit.clone(), path.clone());
        let mut texts = self.state.texts.lock();
        if let Some(known) = texts.get(&key) {
            return known.clone();
        }
        let text = self.reader.read_committed_file(&source.top_folder, &source.commit, path).filter(|text| text.len() <= MAXIMUM_CHANGE_MARK_BYTES);
        let snapshot = text.map(|text| Arc::new(TextSnapshot::new(&text, TextVersion::default())));
        texts.insert(key, snapshot.clone());
        snapshot
    }
}

impl ChangeMarkProvider for GitChangeMarkProvider {
    fn change_marks(&self, path: &Path, snapshot: &TextSnapshot) -> ChangeMarksReading {
        if snapshot.length().get() > MAXIMUM_CHANGE_MARK_BYTES {
            return ChangeMarksReading::NoCommittedVersion;
        }
        let Some(source) = self.state.source.lock().clone() else { return ChangeMarksReading::NoCommittedVersion };
        let Some(repository_path) = document_path_in(&source.top_folder, path) else { return ChangeMarksReading::NoCommittedVersion };
        let Some(committed) = self.committed_text(&source, &repository_path) else { return ChangeMarksReading::NoCommittedVersion };
        let changes = line_changes(&committed, snapshot);
        ChangeMarksReading::Marks { version: snapshot.version(), changes }
    }
}

/// Follows the Git service and tells the editors whenever the repository or the commit that the marks compare with changes (GITLINK-002).
#[derive(Debug)]
struct ChangeMarksWatcher {
    /// Follows the service while the watcher is alive.
    _subscription: Subscription,
}

impl ChangeMarksWatcher {
    /// Creates a watcher of `service`, which takes the source it has now and is told whenever the service changes.
    fn new(service: &Entity<GitService>, state: &Arc<ProviderState>, context: &mut Context<'_, Self>) -> Self {
        let watched = Arc::clone(state);
        let subscription = context.observe(service, move |_, changed_service: Entity<GitService>, context: &mut Context<'_, Self>| {
            let is_changed = {
                let git_service = changed_service.read(context);
                update_source(git_service.state(), &watched)
            };
            if is_changed {
                ChangeMarks::mark_changed(context);
            }
        });
        Self { _subscription: subscription }
    }
}

/// Registers the Git feature's change marks provider for `service`, which reads committed files with `reader` (GITLINK-030). The provider lives as long as
/// Rustide runs; a later provider replaces it.
pub(crate) fn register(app: &mut App, service: &Entity<GitService>, reader: Arc<dyn RepositoryReader>) {
    let state = Arc::new(ProviderState::default());
    update_source(service.read(app).state(), &state);
    let watcher = app.new(|context| ChangeMarksWatcher::new(service, &state, context));
    let provider = Arc::new(GitChangeMarkProvider { state, reader, _watcher: watcher });
    let provider: Arc<dyn ChangeMarkProvider> = provider;
    ChangeMarks::register_provider(app, provider);
}

/// Takes the repository and commit that `state` has into `provider`, and returns whether that is another one than before.
fn update_source(state: &RepositoryState, provider: &ProviderState) -> bool {
    let source = state.snapshot().and_then(|snapshot| {
        let commit = snapshot.commit.clone()?;
        Some(CommittedSource { top_folder: snapshot.top_folder.clone(), commit })
    });
    let mut known = provider.source.lock();
    if *known == source {
        false
    } else {
        *known = source;
        true
    }
}
