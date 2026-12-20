//! The [`SearchRun`] type.

use std::{
    future::ready,
    iter::Enumerate,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use async_channel::{Receiver, Sender};
use gpui::{BackgroundExecutor, Priority, Task};
use parking_lot::Mutex;
use regex::Regex;
use rustide_text_search::TextPattern;

use crate::{
    edited_files::{EditedFile, EditedFiles},
    file_to_search::FileToSearch,
    files_to_search::{FilesToSearch, OrderedFiles},
    path_key::PathKey,
    replaced_files::ReplacedFiles,
    search_access::SearchAccess,
    search_progress::{SearchBatch, SearchProgress},
    searched_file::SearchedFile,
};

/// The most files that are searched at the same time, however many processors there are. More threads would wait for the same disk.
const MAXIMUM_WORKER_COUNT: usize = 8;

/// A search for every match, on threads of its own (FINDFILES-020). Dropping it ends the search, at the latest with the files that are being read at that
/// moment.
#[derive(Debug)]
pub(crate) struct SearchRun {
    /// What the threads share.
    shared: Arc<SharedSearch>,
    /// Receives a signal when there are results to take, and ends when there will be no more.
    news: Receiver<()>,
    /// Ends with the threads, with why the search could not begin, if it could not.
    working: Option<Task<Result<(), String>>>,
}

/// What the threads of a search share.
#[derive(Debug, Default)]
pub(crate) struct SharedSearch {
    /// Whether the threads are to stop.
    pub(crate) is_stopped: Arc<AtomicBool>,
    /// What they have found.
    pub(crate) progress: Mutex<SearchProgress>,
    /// The files that were edited meanwhile.
    pub(crate) edited_files: EditedFiles,
}

/// One of the threads of a search, or rather what it needs.
struct SearchWorker {
    /// What it shares with the others.
    shared: Arc<SharedSearch>,
    /// The files, each with its position, of which every thread takes the next one.
    files: Arc<Mutex<Enumerate<OrderedFiles>>>,
    /// What is looked for. Each thread has its own, because they would get into each other's way with one.
    pattern: Regex,
    /// Which files may be read.
    access: Arc<SearchAccess>,
    /// Tells that there are results to take.
    changes: Sender<()>,
}

impl SearchRun {
    /// Starts looking for `pattern` in `files`, as far as `access` allows.
    pub(crate) fn start(pattern: TextPattern, files: FilesToSearch, access: Arc<SearchAccess>, executor: &BackgroundExecutor) -> Self {
        // It holds one signal, so further ones add nothing until that one is taken.
        let (changes, news) = async_channel::bounded(1);
        let shared = Arc::<SharedSearch>::default();
        let working = executor.spawn(work(Arc::clone(&shared), pattern, files, access, changes, executor.clone()));
        Self::new(shared, news, working)
    }

    /// Creates the search, or the replacement, whose threads share `shared`, send a signal to `news` when there are results to take, and end with `working`.
    pub(crate) const fn new(shared: Arc<SharedSearch>, news: Receiver<()>, working: Task<Result<(), String>>) -> Self {
        Self { shared, news, working: Some(working) }
    }

    /// Returns what receives a signal when there are results to take. It is closed once the search has ended.
    pub(crate) fn news(&self) -> Receiver<()> {
        self.news.clone()
    }

    /// Takes what was found since the last time. It costs the same however much that is.
    pub(crate) fn take(&self) -> SearchBatch {
        self.shared.progress.lock().take()
    }

    /// Takes what was replaced since the last time.
    pub(crate) fn take_replaced(&self) -> ReplacedFiles {
        self.shared.progress.lock().take_replaced()
    }

    /// Returns whether somebody has ended the search.
    pub(crate) fn is_stopped(&self) -> bool {
        self.shared.is_stopped()
    }

    /// Takes note of what the file with the key `key` is now, because it was edited.
    pub(crate) fn set_edited(&self, key: &PathKey, file: EditedFile) {
        self.shared.edited_files.set(key, file);
    }

    /// Ends the search. Files that are being read at this moment are still read.
    pub(crate) fn stop(&self) {
        self.shared.is_stopped.store(true, Ordering::Relaxed);
    }

    /// Ends the search and returns the last results: those that were not taken yet, also the ones that waited for a file before them (FINDFILES-021).
    pub(crate) fn stop_and_take(&self) -> SearchBatch {
        self.stop();
        let mut progress = self.shared.progress.lock();
        progress.hand_out_the_rest();
        progress.take()
    }

    /// Returns what ends with the search, with why it could not begin if it could not. Only the first call gets it.
    pub(crate) const fn take_ending(&mut self) -> Option<Task<Result<(), String>>> {
        self.working.take()
    }
}

impl SharedSearch {
    /// Returns whether the threads are to stop.
    pub(crate) fn is_stopped(&self) -> bool {
        self.is_stopped.load(Ordering::Relaxed)
    }

    /// Takes note of what was found out about the file at `position`, and tells `changes` when there are results to take.
    pub(crate) fn add(&self, position: usize, file: SearchedFile, changes: &Sender<()>) {
        let has_news = {
            let mut progress = self.progress.lock();
            progress.add(position, file);
            progress.has_news()
        };
        if has_news {
            // The channel stays open while the search goes on, so it only fails because a signal is waiting already.
            let _is_waiting: bool = changes.try_send(()).is_err();
        }
    }
}

impl Drop for SearchRun {
    fn drop(&mut self) {
        self.stop();
    }
}

impl SearchWorker {
    /// Searches one file after the other until there is none left or the search is stopped.
    async fn search_files(self, executor: BackgroundExecutor) {
        while let Some((position, file)) = self.next_file() {
            let should_keep_results = self.shared.progress.lock().can_keep_results_at(position);
            let Some(searched) =
                SearchedFile::search(file, &self.pattern, (&self.access, &self.shared.edited_files), should_keep_results, &self.shared.is_stopped)
            else {
                return;
            };
            self.shared.add(position, searched, &self.changes);
            // Waiting for a task that does nothing lets other work in the background have its turn.
            executor.spawn_with_priority(Priority::Low, ready(())).await;
        }
    }

    /// Returns the next file that nobody has taken yet, with its position, unless the search is stopped.
    fn next_file(&self) -> Option<(usize, FileToSearch)> {
        if self.shared.is_stopped() {
            return None;
        }
        self.files.lock().next()
    }
}

/// Returns how many files are searched at the same time: half as many as there are processors, so that typing and everything else goes on beside it.
pub(crate) fn worker_count(executor: &BackgroundExecutor) -> usize {
    executor.num_cpus().div_euclid(2).clamp(1, MAXIMUM_WORKER_COUNT)
}

/// Makes everything ready, starts the threads and waits until they have ended.
async fn work(
    shared: Arc<SharedSearch>,
    pattern: TextPattern,
    files: FilesToSearch,
    access: Arc<SearchAccess>,
    changes: Sender<()>,
    executor: BackgroundExecutor,
) -> Result<(), String> {
    let ready_pattern = pattern.compile()?;
    access.prepare();
    files.check(&access)?;
    let files = Arc::new(Mutex::new(files.into_ordered(&shared.is_stopped).enumerate()));
    let workers: Vec<Task<()>> = (0..worker_count(&executor))
        .map(|_| {
            let worker = SearchWorker {
                shared: Arc::clone(&shared),
                files: Arc::clone(&files),
                pattern: ready_pattern.clone(),
                access: Arc::clone(&access),
                changes: changes.clone(),
            };
            executor.spawn_with_priority(Priority::Low, worker.search_files(executor.clone()))
        })
        .collect();
    for worker in workers {
        worker.await;
    }
    Ok(())
}

#[cfg(test)]
#[path = "../tests/unit/search_run.rs"]
mod tests;
