//! The [`TaskScan`] type: one look through files for tasks, which runs on a background thread (TASKLIST-020 to TASKLIST-024).

use std::{
    collections::{HashMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::SystemTime,
};

use parking_lot::Mutex;
use rustide_editor::StructureProvider;
use rustide_editor_view::StructureProviders;
use rustide_platform::PathDestination;
use rustide_text::{EncodingDetection, TextSnapshot, TextVersion};
use rustide_user_interface::{FileAccess, FileKey};
use rustide_workspace::{NodeKind, SolutionTree, TextFile};

use crate::{
    task_file::{TaskFile, TaskProject},
    task_list::{Task, TaskList, TaskLists},
    task_token::TaskPriority,
    token_finder::{FoundTask, TokenFinder},
};

/// The largest file that is read: 64 MiB. A larger one counts as one that cannot be read (TASKLIST-014).
const LARGEST_FILE: u64 = 64 * 1024 * 1024;

/// The id of the first task of a file that is not open to agents. The tasks of the files that are open to them never get that many ids.
const FIRST_OTHER_ID: u64 = 1 << 52;

/// What gives each new task its id (TASKLIST-061). The tasks of the files open to agents are numbered apart from the others, so that the ids which
/// automation gives do not count the other tasks (TASKLIST-064).
#[derive(Debug, Default)]
pub(crate) struct TaskIds {
    /// How many tasks of files open to agents have got an id.
    given: AtomicU64,
    /// How many of the other tasks have.
    others: AtomicU64,
}

/// What tells whether a file on the disk is as it was when it was read: its size and the time of its last change (TASKLIST-022).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FileStamp {
    /// Its size in bytes.
    length: u64,
    /// When it was changed last, if the disk says.
    changed: Option<SystemTime>,
}

/// What the tasks of a file were found in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TaskSource {
    /// The file on the disk as it was then, or `None` when there was no such file.
    Disk(Option<FileStamp>),
    /// The text of the open document at this version (TASKLIST-021).
    Document(TextVersion),
}

/// What is known of a file that was looked through.
#[derive(Debug, Clone)]
pub(crate) struct FileRecord {
    /// The file.
    pub(crate) file: Arc<TaskFile>,
    /// What its tasks were found in.
    source: TaskSource,
    /// The number of the first edit that is not in that text (TASKLIST-021).
    pub(crate) first_edit: u64,
    /// Whether the solution holds the file. One that it does not hold is listed only while it is open (TASKLIST-010).
    is_of_solution: bool,
    /// Whether the file was open to agents when it was looked at, so that automation gives its tasks (TASKLIST-064).
    pub(crate) is_open_to_agents: bool,
    /// Which tokens it was looked through with ([`TokenFinder::generation`]).
    generation: u64,
    /// Its tasks in the order of the text, each with its id.
    tasks: Arc<[(u64, FoundTask)]>,
    /// Whether it could not be read as text.
    is_unread: bool,
}

/// What is known of every file that was looked through.
#[derive(Debug, Clone, Default)]
pub(crate) struct FileRecords {
    /// The files.
    pub(crate) files: HashMap<FileKey, FileRecord>,
    /// The files that were not read, because they are not open to agents and only agents had asked for the list (TASKLIST-064), each with whether the
    /// solution holds it.
    left_out: HashMap<FileKey, bool>,
}

/// The files that looks have finished since the last look that came to its end, so that the next one need not look through them again when these are
/// stopped (TASKLIST-025). Looks share it: one that is being stopped may still add the file that it is at.
#[derive(Debug, Default)]
pub(crate) struct FinishedFiles(Mutex<HashMap<FileKey, FileRecord>>);

/// A document that is open.
#[derive(Debug, Clone)]
pub(crate) struct OpenDocument {
    /// Its file.
    pub(crate) path: PathBuf,
    /// Its text as it is now, or `None` while it has none, such as while its file is being read.
    pub(crate) text: Option<TextSnapshot>,
}

/// Which files a look goes through.
#[derive(Debug, Clone)]
pub(crate) enum ScannedFiles {
    /// The files of the solution with this tree, if one is open, and the open documents. Files on the disk are read when they changed (TASKLIST-022).
    Everything(Option<Arc<SolutionTree>>),
    /// These files only, which are documents that were opened, edited or closed (TASKLIST-021, TASKLIST-022). What is known of the other files stays.
    Files(Vec<PathBuf>),
}

/// One look through files for tasks. Everything it needs was taken on the user interface thread, and [`Self::run`] does the work on another one.
#[derive(Debug)]
pub(crate) struct TaskScan {
    /// Which files it goes through.
    pub(crate) files: ScannedFiles,
    /// The open documents.
    pub(crate) documents: Vec<OpenDocument>,
    /// The number that the next edit of a document gets, so the first one that is not in the texts of these documents (TASKLIST-021).
    pub(crate) first_edit: u64,
    /// What the look before this one found, so that only what changed is looked through again (TASKLIST-024).
    pub(crate) known: Arc<FileRecords>,
    /// What finds the tasks in a text.
    pub(crate) finder: Arc<TokenFinder>,
    /// How the encodings of the files on the disk are found (ENCODING-020). Another way comes with a finder of another generation.
    pub(crate) detection: EncodingDetection,
    /// The languages, which say where the comments of a text are (TASKLIST-010).
    pub(crate) providers: StructureProviders,
    /// What an agent may use that was given no folders of its own. The files that it may use are the ones open to agents (TASKLIST-064).
    pub(crate) agents: FileAccess,
    /// Whether the files that are not open to agents are read too, as they are once a person has asked for the list.
    pub(crate) reads_everything: bool,
    /// What gives the new tasks their ids.
    pub(crate) ids: Arc<TaskIds>,
    /// Whether it is to stop before the next file, because nobody wants what it finds any more (TASKLIST-025).
    pub(crate) is_stopped: Arc<AtomicBool>,
    /// What stopped looks had finished, to which this one adds.
    pub(crate) finished: Arc<FinishedFiles>,
}

/// A file that a look goes through.
#[derive(Debug)]
struct WantedFile {
    /// The file.
    file: Arc<TaskFile>,
    /// Whether the solution holds it.
    is_of_solution: bool,
}

/// A file that is looked at now.
#[derive(Debug, Clone, Copy)]
struct LookedFile<'scan> {
    /// The file.
    file: &'scan Arc<TaskFile>,
    /// Where its path leads, when the file there is open to agents.
    open_place: Option<&'scan PathDestination>,
    /// What was known of it before, if it was on the same side then: open to agents or not.
    known: Option<&'scan FileRecord>,
}

impl FinishedFiles {
    /// Returns what a look has found in the file `key`, if one has finished it.
    fn get(&self, key: &FileKey) -> Option<FileRecord> {
        self.0.lock().get(key).cloned()
    }

    /// Takes note of `record`, which a look has just found.
    fn add(&self, record: FileRecord) {
        self.0.lock().insert(record.file.key.clone(), record);
    }
}

impl TaskIds {
    /// Returns the id of a new task of a file that is open to agents, or of another file unless `is_open_to_agents`.
    fn next(&self, is_open_to_agents: bool) -> u64 {
        if is_open_to_agents {
            self.given.fetch_add(1, Ordering::Relaxed).saturating_add(1)
        } else {
            self.others.fetch_add(1, Ordering::Relaxed).saturating_add(FIRST_OTHER_ID)
        }
    }
}

impl FileStamp {
    /// Returns the stamp of the file at `path` as it is now, or `None` when there is no file. This asks the disk.
    fn of(path: &Path) -> Option<Self> {
        let file = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
        Some(Self { length: file.len(), changed: file.modified().ok() })
    }
}

impl LookedFile<'_> {
    /// Returns the path to read the file at. For a file open to agents that is the place which was checked, so that a link changed meanwhile leads nowhere
    /// else (TASKLIST-064).
    fn path_to_read(&self) -> &Path {
        self.open_place.and_then(PathDestination::path).unwrap_or(&self.file.path)
    }
}

impl FileRecords {
    /// Returns the tasks of the files, in the order of TASKLIST-030: all of them for a person's window, and those that automation gives (TASKLIST-064).
    pub(crate) fn lists(&self) -> TaskLists {
        let others = self.files.values().filter(|record| !record.is_open_to_agents).count();
        let files_left_out = self.left_out.len().saturating_add(others);
        let everything = Arc::new(self.list_of(|_| true, files_left_out));
        let given = if others == 0 { Arc::clone(&everything) } else { Arc::new(self.list_of(|record| record.is_open_to_agents, files_left_out)) };
        TaskLists { everything, given }
    }

    /// Returns whether the lists of these records are those of the records `before`, which differ from these only in the files at `paths`. It looks at
    /// those files alone.
    pub(crate) fn lists_as(&self, before: &Self, paths: &[PathBuf]) -> bool {
        paths.iter().map(|path| FileKey::of(path)).all(|key| {
            let listed = |records: &Self| {
                let of_file = records.files.get(&key).map(|record| (record.is_open_to_agents, record.is_unread, Arc::clone(&record.tasks)));
                (of_file, records.left_out.contains_key(&key))
            };
            listed(self) == listed(before)
        })
    }

    /// Returns the list of the tasks of the files that `is_listed` holds for, which says that `files_left_out` files are not open to agents.
    fn list_of(&self, is_listed: impl Fn(&FileRecord) -> bool, files_left_out: usize) -> TaskList {
        let listed = || self.files.values().filter(|record| is_listed(record));
        let mut with_tasks: Vec<&FileRecord> = listed().filter(|record| !record.tasks.is_empty()).collect();
        with_tasks.sort_by(|one, other| one.file.order().cmp(&other.file.order()));
        let files = &with_tasks;
        // The priority comes before everything else.
        let tasks = TaskPriority::IN_ORDER.into_iter().flat_map(|priority| {
            files.iter().flat_map(move |record| {
                let of_priority = record.tasks.iter().filter(move |(_, found)| found.priority == priority);
                of_priority.map(|(id, found)| Task { id: *id, file: Arc::clone(&record.file), found: found.clone() })
            })
        });
        TaskList::new(tasks, listed().filter(|record| record.is_unread).count(), files_left_out)
    }
}

impl TaskScan {
    /// Looks through the files and returns what is known of them now, or `None` when it was stopped before the last one (TASKLIST-025). It reads the disk and
    /// parses, so it is work for the background (TASKLIST-020).
    pub(crate) fn run(self) -> Option<FileRecords> {
        // Where the folders lead is the same for every file, and following them for each would take most of the time.
        let followed = self.agents.with_followed_folders();
        let texts: HashMap<FileKey, &TextSnapshot> =
            self.documents.iter().filter_map(|document| Some((FileKey::of(&document.path), document.text.as_ref()?))).collect();
        let (mut records, wanted) = match &self.files {
            ScannedFiles::Everything(tree) => (FileRecords::default(), self.all_files(tree.as_deref())),
            ScannedFiles::Files(paths) => {
                let mut kept = FileRecords::clone(&self.known);
                let wanted = self.named_files(paths, &mut kept);
                (kept, wanted)
            }
        };
        for WantedFile { file, is_of_solution } in wanted {
            if self.is_stopped.load(Ordering::Relaxed) {
                return None;
            }
            let Some(provider) = self.providers.of(&file.path) else { continue };
            let open_place = self.open_place(&file.path, &followed);
            if open_place.is_none() && !self.reads_everything {
                records.files.remove(&file.key);
                records.left_out.insert(file.key.clone(), is_of_solution);
                continue;
            }
            records.left_out.remove(&file.key);
            let known = self.known.files.get(&file.key).filter(|record| record.is_open_to_agents == open_place.is_some());
            let looked = LookedFile { file: &file, open_place: open_place.as_ref(), known };
            let record = match texts.get(&file.key) {
                Some(text) => self.document_record(looked, text, provider.as_ref()),
                None => self.disk_record(looked, provider.as_ref()),
            };
            records.files.insert(file.key.clone(), FileRecord { is_of_solution, first_edit: self.first_edit, ..record });
        }
        Some(records)
    }

    /// Returns where `path` leads when the file there is open to agents, and `None` when it is not (TASKLIST-064). `followed` is what agents may use, with
    /// its folders where their names lead now.
    ///
    /// The order is what makes it safe: the name alone has to allow it first, since asking the disk for a path on another computer would tell that computer
    /// about it. Then links are followed, and only where they lead counts.
    fn open_place(&self, path: &Path, followed: &FileAccess) -> Option<PathDestination> {
        self.agents.check(path, None).ok()?;
        let destination = PathDestination::of(path);
        followed.check(path, Some(&destination)).ok()?;
        Some(destination)
    }

    /// Returns the files of the solution with `tree` and the open documents, those whose language says where its comments are, each once. A file of several
    /// projects belongs to the first of them by name (TASKLIST-012).
    fn all_files(&self, tree: Option<&SolutionTree>) -> Vec<WantedFile> {
        let mut files: HashMap<FileKey, WantedFile> = HashMap::new();
        let mut waiting: Vec<_> = tree.map(|known| (known.root(), None::<Arc<TaskProject>>)).into_iter().collect();
        while let Some((node_id, around)) = waiting.pop() {
            let Some(node) = tree.and_then(|known| known.node(node_id)) else { continue };
            let own = node.path().filter(|_| matches!(node.kind(), NodeKind::Project(_))).map(|path| Arc::new(TaskProject::new(node.text(), path)));
            let project = own.or(around);
            if let Some(path) = node.path().filter(|path| matches!(node.kind(), NodeKind::File(_)) && self.providers.of(path).is_some()) {
                let file = TaskFile::new(path, project.clone());
                let is_first = files.get(&file.key).is_none_or(|other| file.order() < other.file.order());
                if is_first {
                    files.insert(file.key.clone(), WantedFile { file: Arc::new(file), is_of_solution: true });
                }
            }
            waiting.extend(node.children().iter().map(|child| (*child, project.clone())));
        }
        for document in self.documents.iter().filter(|document| self.providers.of(&document.path).is_some()) {
            let loose = || WantedFile { file: Arc::new(TaskFile::new(&document.path, None)), is_of_solution: false };
            files.entry(FileKey::of(&document.path)).or_insert_with(loose);
        }
        files.into_values().collect()
    }

    /// Returns those of the files at `paths` that are looked through: an open document that has a text, and a file of the solution that is not open, which
    /// is read from the disk again. What `records` know of a file that is neither open nor of the solution goes (TASKLIST-010).
    fn named_files(&self, paths: &[PathBuf], records: &mut FileRecords) -> Vec<WantedFile> {
        let open: HashMap<FileKey, &OpenDocument> = self.documents.iter().map(|document| (FileKey::of(&document.path), document)).collect();
        let mut wanted: HashMap<FileKey, WantedFile> = HashMap::new();
        for path in paths {
            let key = FileKey::of(path);
            let known = self.known.files.get(&key);
            let is_of_solution = known.map_or_else(|| self.known.left_out.get(&key).copied().unwrap_or(false), |record| record.is_of_solution);
            let file = || known.map_or_else(|| Arc::new(TaskFile::new(path, None)), |record| Arc::clone(&record.file));
            match open.get(&key) {
                Some(document) if document.text.is_some() => {
                    wanted.insert(key, WantedFile { file: file(), is_of_solution });
                }
                // Its text is on its way, and it is looked through once it is there.
                Some(_) => {}
                None if is_of_solution => {
                    wanted.insert(key, WantedFile { file: file(), is_of_solution });
                }
                None => {
                    records.files.remove(&key);
                    records.left_out.remove(&key);
                }
            }
        }
        wanted.into_values().collect()
    }

    /// Returns what is known of the file `looked` after a look at its open document with `text`, in which `provider` says where the comments are.
    fn document_record(&self, looked: LookedFile<'_>, text: &TextSnapshot, provider: &dyn StructureProvider) -> FileRecord {
        let source = TaskSource::Document(text.version());
        if let Some(same) = self.unchanged(looked, source) {
            return FileRecord { file: Arc::clone(looked.file), ..same };
        }
        let found = if self.finder.may_have_tasks(&text.to_text()) { self.finder.tasks_in(text, provider) } else { Vec::new() };
        self.record(looked, source, Some(found))
    }

    /// Returns what is known of the file `looked` after a look at the disk, where it is read only if it changed since it was read last (TASKLIST-022).
    /// `provider` says where the comments of its text are.
    fn disk_record(&self, looked: LookedFile<'_>, provider: &dyn StructureProvider) -> FileRecord {
        let path = looked.path_to_read();
        let stamp = FileStamp::of(path);
        let source = TaskSource::Disk(stamp);
        if let Some(same) = self.unchanged(looked, source).filter(|_| stamp.is_some()) {
            return FileRecord { file: Arc::clone(looked.file), ..same };
        }
        let read = stamp.filter(|now| now.length <= LARGEST_FILE).and_then(|_| TextFile::read_as(path, self.detection).ok());
        let found = read.map(|text_file| {
            if self.finder.may_have_tasks(&text_file.text) {
                self.finder.tasks_in(&TextSnapshot::new(&text_file.text, TextVersion::default()), provider)
            } else {
                Vec::new()
            }
        });
        self.record(looked, source, found)
    }

    /// Returns what is known of the file `looked` now that the tasks `found` were found in `source`, or that it could not be read, with `None`. Whether the
    /// solution holds the file is for the caller to say. The next look finds the record too, should this one be stopped.
    fn record(&self, looked: LookedFile<'_>, source: TaskSource, found: Option<Vec<FoundTask>>) -> FileRecord {
        let is_open_to_agents = looked.open_place.is_some();
        let is_unread = found.is_none();
        let tasks = self.with_ids(found.unwrap_or_default(), looked.known, is_open_to_agents);
        let record = FileRecord {
            file: Arc::clone(looked.file),
            source,
            first_edit: self.first_edit,
            is_of_solution: false,
            is_open_to_agents,
            generation: self.finder.generation(),
            tasks,
            is_unread,
        };
        self.finished.add(record.clone());
        record
    }

    /// Returns what is known of the file `looked`, or what a stopped look had found in it, if that was found in `source` with the tokens of now, so that
    /// nothing has to be looked through again. What was found while the file was on the other side, open to agents or not, does not count.
    fn unchanged(&self, looked: LookedFile<'_>, source: TaskSource) -> Option<FileRecord> {
        let is_same = |record: &FileRecord| record.source == source && record.generation == self.finder.generation();
        let is_on_the_same_side = |record: &FileRecord| record.is_open_to_agents == looked.open_place.is_some();
        let of_a_stopped_look = || self.finished.get(&looked.file.key).filter(|record| is_same(record) && is_on_the_same_side(record));
        looked.known.filter(|record| is_same(record)).cloned().or_else(of_a_stopped_look)
    }

    /// Returns the tasks `found` in a file, each with its id: the one of the task that said the same in `known`, in their order, or a new one
    /// (TASKLIST-061), which is one for a file open to agents if `is_open_to_agents` says so.
    fn with_ids(&self, found: Vec<FoundTask>, known: Option<&FileRecord>, is_open_to_agents: bool) -> Arc<[(u64, FoundTask)]> {
        let mut earlier: HashMap<&str, VecDeque<u64>> = HashMap::new();
        for (id, task) in known.into_iter().flat_map(|record| record.tasks.iter()) {
            earlier.entry(&task.description).or_default().push_back(*id);
        }
        let mut id_of = |task: &FoundTask| {
            let kept = earlier.get_mut(&*task.description).and_then(VecDeque::pop_front);
            kept.unwrap_or_else(|| self.ids.next(is_open_to_agents))
        };
        found.into_iter().map(|task| (id_of(&task), task)).collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/task_scan.rs"]
mod tests;
