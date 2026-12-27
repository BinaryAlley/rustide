//! The [`FakeRepositoryReader`] type.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_channel::{Receiver, Sender};
use parking_lot::Mutex;
use rustide_text::{EncodingDetection, LineEnding, TextEncoding};
use rustide_workspace::TextFile;

use crate::{
    AnnotatedLines, AnnotationRequest, BranchListing, CommitFile, CommittedVersion, GitConfiguration, GitMessage, HistoryCommit, RepositoryPath,
    RepositoryReader, RepositoryReading, RunningAnnotationRead, RunningBranchRead, RunningRead, StoredText,
};

/// The text each committed file answers with, by commit and path.
type CommittedAnswers = HashMap<(String, Vec<u8>), Option<String>>;

/// What each committed file is told to be, by commit and path, for those of which more than the text counts.
type VersionAnswers = HashMap<(String, Vec<u8>), CommittedVersion>;

/// Whether a file is the same as a committed one, by commit and path.
type SameAnswers = HashMap<(String, Vec<u8>), bool>;

/// The files each commit answers with, by commit, or what Git said.
type CommitFileAnswers = HashMap<String, Result<Vec<CommitFile>, GitMessage>>;

/// A repository reader whose reads the test ends: a read runs until the test answers it, and nothing is read from disk.
#[derive(Debug, Clone)]
pub struct FakeRepositoryReader {
    /// Where started reads go.
    started: Sender<FakeRead>,
    /// The reads that were started and that the test has not taken yet.
    reads: Receiver<FakeRead>,
    /// Where started branch reads go.
    branch_started: Sender<FakeBranchRead>,
    /// The branch reads that were started and that the test has not taken yet.
    branch_reads: Receiver<FakeBranchRead>,
    /// The committed files that were asked for, as the top folder, the commit and the path.
    committed_reads: Arc<Mutex<Vec<(PathBuf, String, RepositoryPath)>>>,
    /// The text each committed file answers with, by commit and path; a missing entry has none.
    committed_answers: Arc<Mutex<CommittedAnswers>>,
    /// What committed files are told to be, by commit and path; a missing entry is told by its text.
    version_answers: Arc<Mutex<VersionAnswers>>,
    /// The most bytes that a version was wanted with, for each read of one.
    version_limits: Arc<Mutex<Vec<usize>>>,
    /// Whether the files are the same as committed ones, by commit and path; a missing entry cannot be told.
    same_answers: Arc<Mutex<SameAnswers>>,
    /// The commits whose files were asked for, as the top folder and the commit.
    commit_file_reads: Arc<Mutex<Vec<(PathBuf, String)>>>,
    /// The files each commit answers with, or what Git said; a missing entry is a failure that says nothing was answered.
    commit_file_answers: Arc<Mutex<CommitFileAnswers>>,
    /// The commits that can be found.
    commits: Arc<Mutex<Vec<HistoryCommit>>>,
    /// Where started reads of who changed the lines of a file go.
    annotation_started: Sender<FakeAnnotationRead>,
    /// Those that the test has not taken yet.
    annotation_reads: Receiver<FakeAnnotationRead>,
}

impl Default for FakeRepositoryReader {
    fn default() -> Self {
        let (started, reads) = async_channel::unbounded();
        let (branch_started, branch_reads) = async_channel::unbounded();
        let (annotation_started, annotation_reads) = async_channel::unbounded();
        Self {
            annotation_started,
            annotation_reads,
            started,
            reads,
            branch_started,
            branch_reads,
            committed_reads: Arc::new(Mutex::new(Vec::new())),
            committed_answers: Arc::new(Mutex::new(HashMap::new())),
            version_answers: Arc::new(Mutex::new(HashMap::new())),
            version_limits: Arc::new(Mutex::new(Vec::new())),
            same_answers: Arc::new(Mutex::new(HashMap::new())),
            commit_file_reads: Arc::new(Mutex::new(Vec::new())),
            commit_file_answers: Arc::new(Mutex::new(HashMap::new())),
            commits: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl FakeRepositoryReader {
    /// Returns the next read that was started, or `None` when none was since the last call.
    pub fn next_read(&self) -> Option<FakeRead> {
        self.reads.try_recv().ok()
    }

    /// Returns the next branch read that was started, or `None` when none was since the last call.
    pub fn next_branch_read(&self) -> Option<FakeBranchRead> {
        self.branch_reads.try_recv().ok()
    }

    /// Returns the next read of who changed the lines of a file, or `None` when none was started since the last call.
    pub fn next_annotation_read(&self) -> Option<FakeAnnotationRead> {
        self.annotation_reads.try_recv().ok()
    }

    /// Makes every read of the file `path` in `commit` answer with `text`, or with no version when `None`.
    pub fn answer_committed_file(&self, commit: &str, path: &str, text: Option<&str>) {
        self.committed_answers.lock().insert((commit.to_owned(), path.as_bytes().to_vec()), text.map(str::to_owned));
    }

    /// Makes every read of what the file `path` is in `commit` answer with `version`. Reading only its text is answered as before.
    pub fn answer_committed_version(&self, commit: &str, path: &str, version: CommittedVersion) {
        self.version_answers.lock().insert((commit.to_owned(), path.as_bytes().to_vec()), version);
    }

    /// Makes every question whether the file on the disk is the same as the file `path` in `commit` answer with `is_same`.
    pub fn answer_same_as_committed(&self, commit: &str, path: &str, is_same: bool) {
        self.same_answers.lock().insert((commit.to_owned(), path.as_bytes().to_vec()), is_same);
    }

    /// Returns the most bytes that a version was wanted with, for each read of one, in order.
    pub fn committed_version_limits(&self) -> Vec<usize> {
        self.version_limits.lock().clone()
    }

    /// Returns the reads of committed files that were asked for, in order: the top folder, the commit and the path.
    pub fn committed_file_reads(&self) -> Vec<(PathBuf, String, RepositoryPath)> {
        self.committed_reads.lock().clone()
    }

    /// Makes every read of the files of `commit` answer with `files`.
    pub fn answer_commit_files(&self, commit: &str, files: Vec<CommitFile>) {
        self.commit_file_answers.lock().insert(commit.to_owned(), Ok(files));
    }

    /// Lets `commit` be found by the beginning of its id.
    pub fn add_commit(&self, commit: HistoryCommit) {
        self.commits.lock().push(commit);
    }

    /// Makes every read of the files of `commit` fail with `message`.
    pub fn fail_commit_files(&self, commit: &str, message: &str) {
        self.commit_file_answers.lock().insert(commit.to_owned(), Err(GitMessage::from_output(message.as_bytes())));
    }

    /// Returns the reads of the files of commits that were asked for, in order: the top folder and the commit.
    pub fn commit_file_reads(&self) -> Vec<(PathBuf, String)> {
        self.commit_file_reads.lock().clone()
    }
}

impl RepositoryReader for FakeRepositoryReader {
    fn start_read(&self, folder: &Path) -> RunningRead {
        let (sender, result) = async_channel::bounded(1);
        // The receiver is kept above, so this cannot fail.
        let _is_sent = self.started.try_send(FakeRead { folder: folder.to_owned(), sender }).is_ok();
        RunningRead { result, guard: None }
    }

    fn start_branch_read(&self, top_folder: &Path) -> RunningBranchRead {
        let (sender, result) = async_channel::bounded(1);
        let _is_sent = self.branch_started.try_send(FakeBranchRead { top_folder: top_folder.to_owned(), sender }).is_ok();
        RunningBranchRead { result, guard: None }
    }

    fn read_stored_text(
        &self,
        top_folder: &Path,
        commit: &str,
        path: &RepositoryPath,
        _detection: EncodingDetection,
        _limit: usize,
    ) -> Result<StoredText, String> {
        let text = self.read_committed_file(top_folder, commit, path);
        text.map(|stored| StoredText { path: path.clone(), text: stored }).ok_or_else(|| "The last commit does not have this file.".to_owned())
    }

    fn start_annotation_read(&self, _top_folder: &Path, request: AnnotationRequest) -> RunningAnnotationRead {
        let (sender, found) = async_channel::unbounded();
        let _is_sent = self.annotation_started.try_send(FakeAnnotationRead { request, found: sender }).is_ok();
        RunningAnnotationRead { found, guard: None }
    }

    fn read_committed_file(&self, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Option<String> {
        self.committed_reads.lock().push((top_folder.to_owned(), commit.to_owned(), path.clone()));
        self.committed_answers.lock().get(&(commit.to_owned(), path.as_bytes().to_vec())).cloned().flatten()
    }

    fn read_committed_version(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, _detection: EncodingDetection, limit: usize) -> CommittedVersion {
        self.version_limits.lock().push(limit);
        let text = self.read_committed_file(top_folder, commit, path);
        let answer = self.version_answers.lock().get(&(commit.to_owned(), path.as_bytes().to_vec())).cloned();
        answer.or_else(|| text.map(version_of_text)).unwrap_or(CommittedVersion::NotThere)
    }

    fn is_same_as_committed(&self, _top_folder: &Path, commit: &str, path: &RepositoryPath, _file: &Path) -> Option<bool> {
        self.same_answers.lock().get(&(commit.to_owned(), path.as_bytes().to_vec())).copied()
    }

    fn are_same_versions(&self, _top_folder: &Path, (commit, path): (&str, &RepositoryPath), _other: (&str, &RepositoryPath)) -> Option<bool> {
        self.same_answers.lock().get(&(commit.to_owned(), path.as_bytes().to_vec())).copied()
    }

    fn read_version_id(&self, _top_folder: &Path, commit: &str, path: &RepositoryPath) -> Result<Option<String>, GitMessage> {
        // What a version is told to be stands for its id, so that another answer is another version.
        let key = (commit.to_owned(), path.as_bytes().to_vec());
        let told = self.version_answers.lock().get(&key).cloned();
        let version = told.or_else(|| self.committed_answers.lock().get(&key).cloned().flatten().map(version_of_text));
        Ok(version.map(|answer| format!("{answer:?}")))
    }

    fn find_commit(&self, _top_folder: &Path, id: &str) -> Result<HistoryCommit, String> {
        self.commits.lock().iter().find(|commit| commit.id.starts_with(id)).cloned().ok_or_else(|| format!("There is no commit \"{id}\"."))
    }

    fn read_commit_files(&self, top_folder: &Path, commit: &str) -> Result<Vec<CommitFile>, GitMessage> {
        self.commit_file_reads.lock().push((top_folder.to_owned(), commit.to_owned()));
        self.commit_file_answers
            .lock()
            .get(commit)
            .cloned()
            .unwrap_or_else(|| Err(GitMessage::from_output(b"The files of this commit were not answered in the test.")))
    }

    fn read_configuration(&self, _top_folder: &Path) -> Result<GitConfiguration, String> {
        Ok(GitConfiguration::default())
    }
}

/// A read that runs until it is answered. Dropping it without an answer is a read that could not finish.
#[derive(Debug)]
pub struct FakeRead {
    /// The folder whose repository is read.
    folder: PathBuf,
    /// Where the answer goes.
    sender: Sender<RepositoryReading>,
}

impl FakeRead {
    /// Returns the folder whose repository is read.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Ends the read with `reading`, and returns whether anybody still wanted it.
    pub fn answer(self, reading: RepositoryReading) -> bool {
        self.sender.try_send(reading).is_ok()
    }

    /// Returns whether whoever started the read does not want its result any more.
    pub fn is_unwanted(&self) -> bool {
        self.sender.is_closed()
    }
}

/// A branch read that runs until it is answered. Dropping it without an answer is a branch read that could not finish.
#[derive(Debug)]
pub struct FakeBranchRead {
    /// The top folder of the repository whose branches are read.
    top_folder: PathBuf,
    /// Where the answer goes.
    sender: Sender<BranchListing>,
}

impl FakeBranchRead {
    /// Returns the top folder of the repository whose branches are read.
    pub fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Ends the read with `listing`, and returns whether anybody still wanted it.
    pub fn answer(self, listing: BranchListing) -> bool {
        self.sender.try_send(listing).is_ok()
    }

    /// Returns whether whoever started the read does not want its result any more.
    pub fn is_unwanted(&self) -> bool {
        self.sender.is_closed()
    }
}

/// A read of who changed the lines of a file that tells what the test says and ends when it is dropped.
#[derive(Debug)]
pub struct FakeAnnotationRead {
    /// What is asked.
    pub request: AnnotationRequest,
    /// Where the lines go.
    pub found: Sender<Result<AnnotatedLines, String>>,
}

impl FakeAnnotationRead {
    /// Tells `lines`, or why Git cannot, and returns whether anybody still wanted it.
    pub fn tell(&self, lines: Result<AnnotatedLines, String>) -> bool {
        self.found.try_send(lines).is_ok()
    }

    /// Returns whether whoever started the read does not want its result any more.
    pub fn is_unwanted(&self) -> bool {
        self.found.is_closed()
    }
}

/// Returns what a reader tells of a version that holds `text` in UTF-8 and whose date is not known.
fn version_of_text(text: String) -> CommittedVersion {
    let (size, line_ending) = (u64::try_from(text.len()).unwrap_or(u64::MAX), LineEnding::detect(&text));
    CommittedVersion::Text { file: TextFile { text, encoding: TextEncoding::Utf8, line_ending }, size, date: None }
}
