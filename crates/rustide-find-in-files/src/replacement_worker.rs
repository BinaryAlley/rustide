//! The part of a replacement that runs on threads of its own: it reads the files, works out their new texts and writes the closed ones.

use std::{
    collections::HashSet,
    future::ready,
    iter::Enumerate,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_channel::Sender;
use gpui::{BackgroundExecutor, Priority, Task};
use parking_lot::Mutex;
use regex::Regex;
use rustide_platform::PathDestination;
use rustide_text_search::{PatternReplacement, ReplacementText, TextPattern};
use rustide_user_interface::{ChangedFile, FileHold};
use rustide_workspace::{FileChange, KnownText, SolutionSaves};

use crate::{
    file_text::FileText,
    file_to_search::{FileToSearch, TextSource},
    files_to_search::{FilesToSearch, OrderedFiles},
    matching_lines::MatchingLines,
    path_key::PathKey,
    replaced_files::UnwrittenFile,
    replaced_text::ReplacedText,
    search_access::SearchAccess,
    search_run::{SharedSearch, worker_count},
    searched_file::{FoundFile, SearchedFile, UnreadFile},
};

/// What all threads of a replacement share.
#[derive(Debug)]
pub(crate) struct ReplacementWork {
    /// What it shares with whoever shows the results.
    pub(crate) shared: Arc<SharedSearch>,
    /// What is looked for.
    pub(crate) pattern: TextPattern,
    /// What takes its place.
    pub(crate) new_text: ReplacementText,
    /// Which files may be read and changed.
    pub(crate) access: Arc<SearchAccess>,
    /// How files are written.
    pub(crate) saves: SolutionSaves,
    /// Tells that there are results to take.
    pub(crate) changes: Sender<()>,
    /// Whether files may be written that are not open.
    pub(crate) may_write_closed_files: bool,
    /// The files that were open when the replacement began, by where their paths lead.
    pub(crate) open_files: HashSet<PathKey>,
    /// The files that some thread has taken already, by where their paths lead, so that each is changed once whatever paths lead to it.
    pub(crate) taken_files: Mutex<HashSet<PathKey>>,
    /// The files that are open and are changed in the editor at the end.
    pub(crate) documents: Mutex<Vec<FileToReplace>>,
    /// The files that were written, by their positions.
    pub(crate) written_files: Mutex<Vec<(usize, ChangedFile)>>,
}

/// A file that a replacement has taken.
#[derive(Debug, Clone)]
pub(crate) struct FileToReplace {
    /// Its position among the others.
    pub(crate) position: usize,
    /// Its place among the others.
    key: PathKey,
    /// Its path.
    path: PathBuf,
    /// Where that leads.
    destination: PathDestination,
}

/// A wish to write a closed file.
#[derive(Debug)]
pub(crate) struct WriteRequest {
    /// The path that leads to the file without links.
    pub(crate) path: PathBuf,
    /// Receives whether it can be written.
    pub(crate) answer: Sender<WriteAnswer>,
}

/// Whether a file can be written, as only the user interface thread knows it.
#[derive(Debug)]
pub(crate) enum WriteAnswer {
    /// It can, and no editor reads it for as long as this value lives.
    Held(FileHold),
    /// It is open by now.
    Open,
}

/// One of the threads, or rather what it needs.
struct ReplacementWorker {
    /// What it shares with the others.
    work: Arc<ReplacementWork>,
    /// The files, each with its position, of which every thread takes the next one.
    files: Arc<Mutex<Enumerate<OrderedFiles>>>,
    /// What is looked for and what takes its place. Each thread has its own, because they would get into each other's way with one.
    texts: (Regex, PatternReplacement),
    /// Asks whether files can be written.
    requests: Sender<WriteRequest>,
}

/// A new text for a closed file, with what the file has to hold still.
struct NewFile {
    /// What the file held when it was read.
    before: KnownText,
    /// What becomes of it.
    replaced: ReplacedText,
}

impl FileToReplace {
    /// Returns the path that leads to the file without links, as far as somebody could find it out.
    pub(crate) fn real_path(&self) -> &Path {
        self.destination.path().unwrap_or(&self.path)
    }

    /// Returns what the results show of the file after `count` matches in it were replaced, which gave `lines`. `first_edit` is the number of the first edit
    /// that is not in these, or `None` when that is every edit since the replacement began.
    pub(crate) fn replaced(&self, count: u64, lines: MatchingLines, first_edit: Option<u64>) -> SearchedFile {
        let matching_line_count = lines.count;
        let has_results = !lines.results.is_empty();
        let found = FoundFile { key: self.key.clone(), path: self.path.clone(), destination: self.destination.clone(), first_edit, lines };
        SearchedFile::Replaced { replacement_count: count, matching_line_count, found: has_results.then(|| Box::new(found)) }
    }

    /// Returns that the file is left as it is for `reason`, a sentence.
    pub(crate) fn unwritten(&self, reason: impl Into<String>) -> SearchedFile {
        SearchedFile::Unwritten(UnwrittenFile { path: self.path.clone(), reason: reason.into() })
    }
}

impl ReplacementWork {
    /// Takes note of what became of the file at `position`.
    pub(crate) fn add(&self, position: usize, file: SearchedFile) {
        self.shared.add(position, file, &self.changes);
    }

    /// Returns whether lines of the file at `position` can be among those that are kept.
    pub(crate) fn should_keep_results_at(&self, position: usize) -> bool {
        self.shared.progress.lock().can_keep_results_at(position)
    }

    /// Replaces in the closed file `file`, which `hold` keeps from being read by an editor.
    pub(crate) fn replace_held(&self, file: &FileToReplace, texts: &(Regex, PatternReplacement), hold: FileHold) {
        if let Some(new_file) = self.read(file, texts) {
            self.write(file, new_file, hold);
        }
    }

    /// Takes `file` for this replacement. Returns `None`, after having taken note of why, when it may not be read or another path has led to it before.
    fn take(&self, position: usize, file: FileToSearch) -> Option<FileToReplace> {
        let FileToSearch { key, path, source } = file;
        let followed = match source {
            TextSource::Closed(reason) => Err(reason),
            TextSource::Disk | TextSource::Document(_) | TextSource::Part(..) | TextSource::ToolWindow { .. } => {
                self.access.follow(&path).map(|known| known.unwrap_or_else(|| PathDestination::of(&path)))
            }
        };
        let destination = match followed {
            Ok(destination) => destination,
            Err(reason) => {
                self.add(position, SearchedFile::Unread(UnreadFile { path, reason }));
                return None;
            }
        };
        let taken = FileToReplace { position, key, path, destination };
        if self.taken_files.lock().insert(PathKey::new(taken.real_path())) {
            Some(taken)
        } else {
            self.add(position, SearchedFile::LeftOut);
            None
        }
    }

    /// Reads the closed file `file` and works out its new text. Returns `None` when there is nothing to write, after having taken note of why, or when the
    /// replacement is stopped.
    fn read(&self, file: &FileToReplace, (pattern, replacement): &(Regex, PatternReplacement)) -> Option<NewFile> {
        let text = match FileText::read(file.real_path(), self.access.detection()) {
            FileText::Text(text) => text,
            FileText::Binary => {
                self.add(file.position, SearchedFile::LeftOut);
                return None;
            }
            FileText::Unread(reason) => {
                self.add(file.position, SearchedFile::Unread(UnreadFile { path: file.path.clone(), reason }));
                return None;
            }
        };
        let should_keep_results = self.should_keep_results_at(file.position);
        let without_change = match ReplacedText::new(&text, (pattern, replacement), should_keep_results, &self.shared.is_stopped)? {
            Ok(replaced) if replaced.count == 0 => SearchedFile::Searched { matching_line_count: 0, found: None },
            // The new texts are the old ones, so there is nothing to write and nothing to take back.
            Ok(replaced) if replaced.text == text => file.replaced(replaced.count, replaced.lines, self.first_edit_of(file)),
            Ok(replaced) => return Some(NewFile { before: KnownText::of(&text), replaced }),
            Err(reason) => file.unwritten(reason),
        };
        self.add(file.position, without_change);
        None
    }

    /// Writes `new_file` into `file`, which `hold` keeps from being read by an editor, unless the replacement is stopped or the file has changed since it was
    /// read.
    fn write(&self, file: &FileToReplace, new_file: NewFile, hold: FileHold) {
        if self.shared.is_stopped() {
            return;
        }
        let NewFile { before, replaced } = new_file;
        let ReplacedText { change, text, count, lines } = replaced;
        // For an agent the path still has to lead where it was allowed to go.
        let is_still_there = self.access.follow(&file.path).is_ok_and(|followed| followed.is_none_or(|known| known == file.destination));
        let outcome = if is_still_there {
            self.saves.change(file.real_path(), &[FileChange { expected: &before, edits: change.edits() }]).map_err(|error| format!("{}.", error.reason()))
        } else {
            Err("Its path leads elsewhere by now.".to_owned())
        };
        let written = match outcome {
            Ok(()) => {
                let changed = ChangedFile::on_disk(file.path.clone(), file.destination.clone(), change, (before, KnownText::of(&text)));
                self.written_files.lock().push((file.position, changed));
                file.replaced(count, lines, self.first_edit_of(file))
            }
            Err(reason) => file.unwritten(reason),
        };
        self.add(file.position, written);
        drop(hold);
    }

    /// Returns the number of the first edit that is not in the text of the closed file `file`, if it was edited since the replacement began. An editor had it
    /// then, and has saved it or thrown its edits away.
    fn first_edit_of(&self, file: &FileToReplace) -> Option<u64> {
        self.shared.edited_files.get(&file.key).map(|known| known.first_edit)
    }
}

impl ReplacementWorker {
    /// Replaces in one file after the other until there is none left or the replacement is stopped.
    async fn replace_in_files(self, executor: BackgroundExecutor) {
        while let Some((position, file)) = self.next_file() {
            self.replace_in_file(position, file).await;
            // Waiting for a task that does nothing lets other work in the background have its turn.
            executor.spawn_with_priority(Priority::Low, ready(())).await;
        }
    }

    /// Returns the next file that nobody has taken yet, with its position, unless the replacement is stopped.
    fn next_file(&self) -> Option<(usize, FileToSearch)> {
        if self.work.shared.is_stopped() { None } else { self.files.lock().next() }
    }

    /// Replaces in `file`, the one at `position`, or leaves it for the end when it is open.
    async fn replace_in_file(&self, position: usize, file: FileToSearch) {
        let Some(taken) = self.work.take(position, file) else { return };
        // Where no closed file may be written, the end decides about the files that were closed meanwhile.
        if !self.work.may_write_closed_files || self.work.open_files.contains(&PathKey::new(taken.real_path())) {
            self.work.documents.lock().push(taken);
            return;
        }
        let Some(new_file) = self.work.read(&taken, &self.texts) else { return };
        let (answer, answered) = async_channel::bounded(1);
        let request = WriteRequest { path: taken.real_path().to_path_buf(), answer };
        // There is no answer when the replacement is stopped.
        if self.requests.send(request).await.is_err() {
            return;
        }
        match answered.recv().await {
            Ok(WriteAnswer::Held(hold)) => self.work.write(&taken, new_file, hold),
            Ok(WriteAnswer::Open) => self.work.documents.lock().push(taken),
            Err(_) => {}
        }
    }
}

/// Makes everything ready, starts the threads, which replace in `files`, and waits until they have ended. They ask with `requests` before they write a file.
/// Returns what is looked for and what takes its place.
///
/// # Errors
///
/// Returns why the replacement could not begin. Then nothing was changed.
pub(crate) async fn replace_in_closed_files(
    work: Arc<ReplacementWork>,
    files: FilesToSearch,
    requests: Sender<WriteRequest>,
    executor: BackgroundExecutor,
) -> Result<(Regex, PatternReplacement), String> {
    let pattern = work.pattern.compile()?;
    let replacement = work.new_text.for_pattern(&pattern);
    work.access.prepare();
    files.check(&work.access)?;
    let ordered_files = Arc::new(Mutex::new(files.into_ordered(&work.shared.is_stopped).enumerate()));
    let workers: Vec<Task<()>> = (0..worker_count(&executor))
        .map(|_| {
            let worker = ReplacementWorker {
                work: Arc::clone(&work),
                files: Arc::clone(&ordered_files),
                texts: (pattern.clone(), replacement.clone()),
                requests: requests.clone(),
            };
            executor.spawn_with_priority(Priority::Low, worker.replace_in_files(executor.clone()))
        })
        .collect();
    drop(requests);
    for worker in workers {
        worker.await;
    }
    Ok((pattern, replacement))
}
