//! The Git feature's change marks: the ranges of added, changed and deleted lines that the editor asks for, compared with each file's version in the last
//! commit (GITLINK-030 to GITLINK-034).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, Subscription};
use parking_lot::Mutex;
use rustide_text::{EncodingDetection, TextSnapshot, TextVersion};
use rustide_user_interface::{ChangeMarkProvider, ChangeMarks, ChangeMarksReading, MAXIMUM_CHANGE_MARK_BYTES, SettingsRegistry, SystemEncoding, line_changes};

use crate::{
    GitService, RepositoryPath, RepositoryReader,
    reading_guard::{LookedUp, ReadingGuard},
    repository_snapshot::document_path_in,
    repository_state::RepositoryState,
};

/// The repository and the commit whose version of each file the marks compare the text with.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommittedSource {
    /// The repository's top folder.
    top_folder: PathBuf,
    /// The commit that is checked out, whose version is the last commit's.
    commit: String,
}

/// The most committed texts kept in all, so that a long session does not hold unbounded memory (GITLINK-032).
const MAXIMUM_COMMITTED_TEXTS: usize = 64;

/// The most bytes of committed texts kept in all, so that a long session does not hold unbounded memory (GITLINK-032).
const MAXIMUM_COMMITTED_TEXT_BYTES: usize = 16 * 1024 * 1024;

/// The repository, commit and path that a committed text belongs to.
type CommittedTextKey = (PathBuf, String, RepositoryPath);

/// One committed text kept, and when it was last asked for.
#[derive(Debug)]
struct CommittedTextEntry {
    /// The committed text, or `None` when the file has no version there or Git could not read it.
    text: Option<Arc<TextSnapshot>>,
    /// When the text was last asked for; a greater number is more recent.
    last_used: u64,
}

/// What a lookup of a kept committed text found (GITLINK-032).
#[derive(Debug, Clone)]
enum CommittedTextLookup {
    /// Nothing is kept for the repository, commit and path.
    NotKept,
    /// The file has no committed version there or Git could not read it.
    Missing,
    /// The committed text that is kept.
    Text(Arc<TextSnapshot>),
}

/// The committed texts read so far, dropping the least recently used ones beyond the limits (GITLINK-032).
#[derive(Debug, Default)]
struct CommittedTexts {
    /// The committed texts by repository, commit and path.
    entries: HashMap<CommittedTextKey, CommittedTextEntry>,
    /// How many bytes the texts kept take together.
    bytes: usize,
    /// How often a text was asked for, to order the entries by when they were last used.
    ticks: u64,
    /// How the encodings of the files are found, by which all of the texts were read (ENCODING-020).
    detection: EncodingDetection,
}

impl CommittedTexts {
    /// Takes `detection` as the way to find encodings from now on. Returns whether it is another one, which drops every text.
    fn follow_detection(&mut self, detection: EncodingDetection) -> bool {
        let is_change = self.detection != detection;
        if is_change {
            *self = Self { detection, ..Self::default() };
        }
        is_change
    }

    /// Returns what is kept for `key`, marking it as used now.
    fn get(&mut self, key: &CommittedTextKey) -> CommittedTextLookup {
        self.ticks = self.ticks.saturating_add(1);
        let tick = self.ticks;
        let Some(entry) = self.entries.get_mut(key) else { return CommittedTextLookup::NotKept };
        entry.last_used = tick;
        match &entry.text {
            Some(text) => CommittedTextLookup::Text(Arc::clone(text)),
            None => CommittedTextLookup::Missing,
        }
    }

    /// Keeps `text` for `key`, marking it as used now, and drops the least recently used texts beyond the limits.
    fn insert(&mut self, key: CommittedTextKey, text: Option<Arc<TextSnapshot>>) {
        self.ticks = self.ticks.saturating_add(1);
        let tick = self.ticks;
        let bytes = text_bytes(text.as_deref());
        if let Some(previous) = self.entries.insert(key, CommittedTextEntry { text, last_used: tick }) {
            self.bytes = self.bytes.saturating_sub(text_bytes(previous.text.as_deref()));
        }
        self.bytes = self.bytes.saturating_add(bytes);
        while self.entries.len() > 1 && (self.entries.len() > MAXIMUM_COMMITTED_TEXTS || self.bytes > MAXIMUM_COMMITTED_TEXT_BYTES) {
            self.drop_least_recently_used();
        }
    }

    /// Drops the text that was asked for least recently.
    fn drop_least_recently_used(&mut self) {
        let oldest = self.entries.iter().min_by_key(|(_, entry)| entry.last_used).map(|(key, _)| key.clone());
        if let Some(key) = oldest
            && let Some(dropped) = self.entries.remove(&key)
        {
            self.bytes = self.bytes.saturating_sub(text_bytes(dropped.text.as_deref()));
        }
    }
}

/// Returns how many bytes `text`, a kept committed text, takes.
fn text_bytes(text: Option<&TextSnapshot>) -> usize {
    text.map_or(0, |snapshot| snapshot.length().get())
}

/// What the provider knows: the repository and commit it compares with, and the committed texts read so far (GITLINK-032).
#[derive(Debug, Default)]
struct ProviderState {
    /// The repository and commit to compare with, or `None` while there is no usable repository with a commit.
    source: Mutex<Option<CommittedSource>>,
    /// The committed texts read so far.
    texts: Mutex<CommittedTexts>,
    /// Since when a text was not read because Rustide waits for a person, as [`ReadingGuard::release_count`] was then (GITBASE-103).
    withheld: Mutex<Option<u64>>,
}

impl ProviderState {
    /// Returns whether a text was not read that `guard` may let be read now, and forgets that.
    fn take_released(&self, guard: &ReadingGuard) -> bool {
        self.withheld.lock().take_if(|count| *count != guard.release_count()).is_some()
    }
}

/// The change mark provider of the Git feature (GITLINK-030, GITLINK-031).
#[derive(Debug)]
struct GitChangeMarkProvider {
    /// The repository, commit and texts.
    state: Arc<ProviderState>,
    /// What reads committed files.
    reader: Arc<dyn RepositoryReader>,
    /// What tells whether Rustide may read them by itself.
    guard: Arc<ReadingGuard>,
    /// Keeps the watcher of the Git service alive while the provider is registered.
    _watcher: Entity<ChangeMarksWatcher>,
}

impl GitChangeMarkProvider {
    /// Returns the committed text of `path` in `source`, read once for each repository, commit and path. While Rustide waits for a person, nothing is read, and
    /// nothing is kept about that (GITBASE-103).
    fn committed_text(&self, source: &CommittedSource, path: &RepositoryPath) -> Option<Arc<TextSnapshot>> {
        let key = (source.top_folder.clone(), source.commit.clone(), path.clone());
        let detection = {
            let mut texts = self.state.texts.lock();
            match texts.get(&key) {
                CommittedTextLookup::NotKept => {}
                CommittedTextLookup::Missing => return None,
                CommittedTextLookup::Text(text) => return Some(text),
            }
            texts.detection
        };
        if self.guard.has_to_look() {
            let release_count = self.guard.release_count();
            if matches!(self.guard.look_up(&source.top_folder), LookedUp::Waits) {
                *self.state.withheld.lock() = Some(release_count);
                return None;
            }
        }
        let read = self.reader.read_committed_file_as(&source.top_folder, &source.commit, path, detection);
        let text = read.filter(|text| text.len() <= MAXIMUM_CHANGE_MARK_BYTES);
        let snapshot = text.map(|text| Arc::new(TextSnapshot::new(&text, TextVersion::default())));
        let mut texts = self.state.texts.lock();
        // When the user chose otherwise while it was read, the editors ask again.
        if texts.detection == detection {
            texts.insert(key, snapshot.clone());
        }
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

/// Follows the Git service and the settings, and tells the editors whenever the repository, the commit that the marks compare with or the way to find the
/// encoding of its files changes (GITLINK-002, ENCODING-020).
#[derive(Debug)]
struct ChangeMarksWatcher {
    /// Follow the service and the settings while the watcher is alive.
    _subscriptions: [Subscription; 2],
}

impl ChangeMarksWatcher {
    /// Creates a watcher of `service`, which takes the source it has now and is told whenever the service changes.
    fn new(service: &Entity<GitService>, state: &Arc<ProviderState>, guard: &Arc<ReadingGuard>, context: &mut Context<'_, Self>) -> Self {
        let (watched, watched_guard) = (Arc::clone(state), Arc::clone(guard));
        let subscription = context.observe(service, move |_, changed_service: Entity<GitService>, context: &mut Context<'_, Self>| {
            let is_changed = {
                let git_service = changed_service.read(context);
                update_source(git_service.state(), &watched)
            };
            if watched.take_released(&watched_guard) || is_changed {
                ChangeMarks::mark_changed(context);
            }
        });
        let (read, read_guard) = (Arc::clone(state), Arc::clone(guard));
        let settings = context.observe_global::<SettingsRegistry>(move |_, context| {
            let is_other_detection = read.texts.lock().follow_detection(SystemEncoding::detection(context));
            if read.take_released(&read_guard) || is_other_detection {
                ChangeMarks::mark_changed(context);
            }
        });
        Self { _subscriptions: [subscription, settings] }
    }
}

/// Registers the Git feature's change marks provider for `service`, which reads committed files with `reader` when `guard` lets it (GITLINK-030, GITBASE-103).
/// The provider lives as long as Rustide runs; a later provider replaces it.
pub(crate) fn register(app: &mut App, service: &Entity<GitService>, reader: Arc<dyn RepositoryReader>, guard: Arc<ReadingGuard>) {
    let state = Arc::new(ProviderState::default());
    update_source(service.read(app).state(), &state);
    state.texts.lock().follow_detection(SystemEncoding::detection(app));
    let watcher = app.new(|context| ChangeMarksWatcher::new(service, &state, &guard, context));
    let provider = Arc::new(GitChangeMarkProvider { state, reader, guard, _watcher: watcher });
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

#[cfg(test)]
#[path = "../tests/unit/change_marks.rs"]
mod tests;
