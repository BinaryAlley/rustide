//! The [`TaskScan`] type: one look through files for tasks, which runs on a background thread (TASKLIST-020 to TASKLIST-024).

use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::SystemTime,
};

use rustide_editor::StructureProvider;
use rustide_editor_view::StructureProviders;
use rustide_platform::PathDestination;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_user_interface::FileAccess;
use rustide_workspace::{NodeKind, SolutionTree, TextFile};

use crate::{
    task_file::{FileKey, TaskFile, TaskProject},
    task_list::{Task, TaskList},
    token_finder::{FoundTask, TokenFinder},
};

/// The largest file that is read: 64 MiB. A larger one counts as one that cannot be read (TASKLIST-014).
const LARGEST_FILE: u64 = 64 * 1024 * 1024;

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
    pub(crate) source: TaskSource,
    /// Whether the solution holds the file. One that it does not hold is listed only while it is open (TASKLIST-010).
    is_of_solution: bool,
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
    /// The files that were left out because an agent that asked for the list may not use them (TASKLIST-064).
    left_out: HashSet<FileKey>,
}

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
    /// What the look before this one found, so that only what changed is looked through again (TASKLIST-024).
    pub(crate) known: Arc<FileRecords>,
    /// What finds the tasks in a text.
    pub(crate) finder: Arc<TokenFinder>,
    /// The languages, which say where the comments of a text are (TASKLIST-010).
    pub(crate) providers: StructureProviders,
    /// What each agent may use for which the list is, when only agents have asked; empty once a person has (TASKLIST-064).
    pub(crate) agents: Vec<FileAccess>,
    /// The id of the next new task.
    pub(crate) ids: Arc<AtomicU64>,
}

/// A file that a look goes through.
#[derive(Debug)]
struct WantedFile {
    /// The file.
    file: Arc<TaskFile>,
    /// Whether the solution holds it.
    is_of_solution: bool,
}

impl FileStamp {
    /// Returns the stamp of the file at `path` as it is now, or `None` when there is no file. This asks the disk.
    fn of(path: &Path) -> Option<Self> {
        let file = fs::metadata(path).ok().filter(fs::Metadata::is_file)?;
        Some(Self { length: file.len(), changed: file.modified().ok() })
    }
}

impl FileRecords {
    /// Returns the list of all tasks of the files, in the order of TASKLIST-030.
    pub(crate) fn list(&self) -> TaskList {
        let mut with_tasks: Vec<&FileRecord> = self.files.values().filter(|record| !record.tasks.is_empty()).collect();
        with_tasks.sort_by(|one, other| one.file.order().cmp(&other.file.order()));
        let tasks = with_tasks
            .into_iter()
            .flat_map(|record| record.tasks.iter().map(|(id, found)| Task { id: *id, file: Arc::clone(&record.file), found: found.clone() }));
        TaskList::new(tasks, self.files.values().filter(|record| record.is_unread).count(), self.left_out.len())
    }
}

impl TaskScan {
    /// Looks through the files and returns what is known of them now. It reads the disk and parses, so it is work for the background (TASKLIST-020).
    pub(crate) fn run(self) -> FileRecords {
        let agents: Vec<(&FileAccess, FileAccess)> = self.agents.iter().map(|access| (access, access.with_followed_folders())).collect();
        let is_allowed = |path: &Path| {
            // The name alone has to allow it first, since asking the disk for a path on another computer would tell that computer about it.
            agents.iter().all(|(named, _)| named.check(path, None).is_ok()) && {
                let destination = (!agents.is_empty()).then(|| PathDestination::of(path));
                agents.iter().all(|(_, followed)| followed.check(path, destination.as_ref()).is_ok())
            }
        };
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
            let Some(provider) = self.providers.of(&file.path) else { continue };
            if !is_allowed(&file.path) {
                records.files.remove(&file.key);
                records.left_out.insert(file.key.clone());
                continue;
            }
            records.left_out.remove(&file.key);
            let known = self.known.files.get(&file.key);
            let record = match texts.get(&file.key) {
                Some(text) => self.document_record(Arc::clone(&file), text, known, provider.as_ref()),
                None => self.disk_record(Arc::clone(&file), known, provider.as_ref()),
            };
            records.files.insert(file.key.clone(), FileRecord { is_of_solution, ..record });
        }
        records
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
            let is_of_solution = known.is_some_and(|record| record.is_of_solution);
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

    /// Returns what is known of `file` after a look at the open document with `text`. `known` is what was known before.
    fn document_record(&self, file: Arc<TaskFile>, text: &TextSnapshot, known: Option<&FileRecord>, provider: &dyn StructureProvider) -> FileRecord {
        let source = TaskSource::Document(text.version());
        if let Some(same) = self.unchanged(known, source) {
            return FileRecord { file, ..same.clone() };
        }
        let found = if self.finder.may_have_tasks(&text.to_text()) { self.finder.tasks_in(text, provider) } else { Vec::new() };
        FileRecord { file, source, is_of_solution: false, generation: self.finder.generation(), tasks: self.with_ids(found, known), is_unread: false }
    }

    /// Returns what is known of `file` after a look at the disk, where it is read only if it changed since `known` was (TASKLIST-022).
    fn disk_record(&self, file: Arc<TaskFile>, known: Option<&FileRecord>, provider: &dyn StructureProvider) -> FileRecord {
        let stamp = FileStamp::of(&file.path);
        let source = TaskSource::Disk(stamp);
        if let Some(same) = self.unchanged(known, source).filter(|_| stamp.is_some()) {
            return FileRecord { file, ..same.clone() };
        }
        let read = stamp.filter(|now| now.length <= LARGEST_FILE).and_then(|_| TextFile::read(&file.path).ok());
        let found = read
            .as_ref()
            .filter(|text_file| self.finder.may_have_tasks(&text_file.text))
            .map_or_else(Vec::new, |text_file| self.finder.tasks_in(&TextSnapshot::new(&text_file.text, TextVersion::default()), provider));
        let tasks = self.with_ids(found, known);
        FileRecord { file, source, is_of_solution: false, generation: self.finder.generation(), tasks, is_unread: read.is_none() }
    }

    /// Returns `known` if it was found in `source` with the tokens of now, so that nothing has to be looked through again.
    fn unchanged<'known>(&self, known: Option<&'known FileRecord>, source: TaskSource) -> Option<&'known FileRecord> {
        known.filter(|record| record.source == source && record.generation == self.finder.generation())
    }

    /// Returns the tasks `found` in a file, each with its id: the one of the task that said the same in `known`, in their order, or a new one
    /// (TASKLIST-061).
    fn with_ids(&self, found: Vec<FoundTask>, known: Option<&FileRecord>) -> Arc<[(u64, FoundTask)]> {
        let mut earlier: HashMap<&str, VecDeque<u64>> = HashMap::new();
        for (id, task) in known.into_iter().flat_map(|record| record.tasks.iter()) {
            earlier.entry(&task.description).or_default().push_back(*id);
        }
        let mut id_of = |task: &FoundTask| {
            let kept = earlier.get_mut(&*task.description).and_then(VecDeque::pop_front);
            kept.unwrap_or_else(|| self.ids.fetch_add(1, Ordering::Relaxed))
        };
        found.into_iter().map(|task| (id_of(&task), task)).collect()
    }
}

#[cfg(test)]
#[path = "../tests/unit/task_scan.rs"]
mod tests;
