//! The [`RepositoryReader`] trait.

use std::{fmt, path::Path};

use async_channel::Receiver;
use rustide_text::EncodingDetection;

use crate::{
    AnnotatedLines, AnnotationRequest, BranchListing, CommitFile, CommitSets, CommittedVersion, ComparedCommits, ComparedNames, GitConfiguration, GitMessage,
    HistoryCommit, HistoryReading, HistoryRequest, RefsReading, RepositoryPath, RepositoryReading, StoredText,
};

/// Reads the state of repositories. [`crate::GitProgram`] does it with the installed Git.
pub trait RepositoryReader: fmt::Debug + Send + Sync {
    /// Starts reading the repository that `folder` is in and returns at once. Whoever calls it never has two reads running (GITBASE-013).
    fn start_read(&self, folder: &Path) -> RunningRead;

    /// Starts reading the local and remote branches of the repository whose top folder is `top_folder` (GITBRANCH-072). Whoever calls it never has two
    /// branch reads running at once.
    fn start_branch_read(&self, top_folder: &Path) -> RunningBranchRead;

    /// Starts reading the two commits or branches that `names` names in the repository at `top_folder` and the files in which they differ, and returns at once
    /// (COMPARE-073). Names are looked up first, and one that is not found or could be taken for an option of Git is an error (COMPARE-106). The answer is
    /// that, or what Git said, in a sentence.
    fn start_compared_read(&self, _top_folder: &Path, _names: ComparedNames) -> RunningComparedRead {
        let (sender, result) = async_channel::bounded(1);
        let _is_sent: bool = sender.try_send(Err("This reader cannot compare commits.".to_owned())).is_ok();
        RunningComparedRead { result, guard: None }
    }

    /// Reads the text of the file at `path` in `commit` of the repository at `top_folder`, with the conversions of a checkout, or returns `None` when it
    /// has no version there, Git cannot read it, or it is not text within the size that change marks cover (GITLINK-030, GITLINK-032, GITLINK-034). Where
    /// file names ignore letter case, another spelling of `path` names the committed file too. Blocks, so it is called on a background thread (AGENTS.md
    /// rule 24).
    fn read_committed_file(&self, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Option<String>;

    /// Reads the text of a file as [`RepositoryReader::read_committed_file`] does, in the encoding that `detection` finds (ENCODING-020). A reader that has
    /// texts and no bytes leaves `detection` alone.
    fn read_committed_file_as(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, _detection: EncodingDetection) -> Option<String> {
        self.read_committed_file(top_folder, commit, path)
    }

    /// Reads the version of the file at `path` in `commit` of the repository at `top_folder` and tells what it is, with its size and its date, or why there is
    /// none (GITLINK-027). One with more than `limit` bytes is told as too large. The path is found as [`RepositoryReader::read_committed_file`] finds it. This
    /// asks Git more than reading the text alone does. Blocks, so it is called on a background thread (AGENTS.md rule 24). Whoever tells an agent of the answer
    /// checks first that it may read the file (COMPARE-105).
    fn read_committed_version(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, detection: EncodingDetection, limit: usize) -> CommittedVersion;

    /// Reads the text that Git has stored for the file at `path` in `commit` of the repository at `top_folder`, without the conversions of a checkout, for
    /// which Git can start programs that the repository names (GITLINK-044). The path is found as [`RepositoryReader::read_committed_file`] finds it. Blocks,
    /// so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns in a sentence why there is no text whose lines Git can tell apart: the commit has no such file, it is none or has more than `limit` bytes, or
    /// what Git stores is not what the file holds.
    fn read_stored_text(&self, _top_folder: &Path, _commit: &str, _path: &RepositoryPath, _: EncodingDetection, _limit: usize) -> Result<StoredText, String> {
        Err("This reader has no stored texts.".to_owned())
    }

    /// Starts asking who changed the lines of the version that `request` names last, in the repository at `top_folder`, and returns at once (GITLINK-040,
    /// GITLINK-044). The lines arrive in parts as they are found, the wanted ones first. No program that the repository names is started (GITBASE-097).
    fn start_annotation_read(&self, _top_folder: &Path, _request: AnnotationRequest) -> RunningAnnotationRead {
        let (sender, found) = async_channel::bounded(1);
        let _is_sent: bool = sender.try_send(Err("This reader cannot tell who changed a line.".to_owned())).is_ok();
        RunningAnnotationRead { found, guard: None }
    }

    /// Returns whether the file at `file` in the repository at `top_folder` is the same as the version of `path` in `commit`, which it is when Git would store
    /// both under one id, or `None` when Git cannot tell it (GITLINK-027). Neither is held in memory by Rustide, however large it is. Blocks, so it is called
    /// on a background thread (AGENTS.md rule 24).
    fn is_same_as_committed(&self, top_folder: &Path, commit: &str, path: &RepositoryPath, file: &Path) -> Option<bool>;

    /// Returns whether two versions, each a commit and a path in it, are the same in the repository at `top_folder`, which they are when Git has both under
    /// one id, or `None` when Git cannot tell it (GITLINK-027). The paths are spelled as the commits have them. Blocks, so it is called on a background
    /// thread (AGENTS.md rule 24).
    fn are_same_versions(&self, top_folder: &Path, one: (&str, &RepositoryPath), other: (&str, &RepositoryPath)) -> Option<bool>;

    /// Returns the id under which Git has what `commit` has at `path` in the repository at `top_folder`, or `None` when it has nothing there, for finding out
    /// whether a version is another one now (COMPARE-051). The path is spelled as the commit has it. In place of the commit this,
    /// [`RepositoryReader::read_committed_version`], [`RepositoryReader::is_same_as_committed`] and [`RepositoryReader::are_same_versions`] take the name of
    /// an [`crate::IndexStage`]. Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns what Git said when it could not tell that.
    fn read_version_id(&self, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Result<Option<String>, GitMessage>;

    /// Finds the commit whose id begins with `id` in the repository at `top_folder`, with its parents (COMPARE-072). Nothing else that Git can read as a
    /// commit counts (COMPARE-106). Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns in a sentence that there is none, or what Git said.
    fn find_commit(&self, top_folder: &Path, id: &str) -> Result<HistoryCommit, String>;

    /// Reads the files that the commit or stash `commit` changes in the repository at `top_folder`, with what happened to each (GITHISTORY-091,
    /// GITSTASH-026). Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns what Git wrote when it could not list the files.
    fn read_commit_files(&self, top_folder: &Path, commit: &str) -> Result<Vec<CommitFile>, GitMessage>;

    /// Reads the configuration that counts in the repository at `top_folder`, from all its files, for finding out which programs it has Git run (GITBASE-101,
    /// GITBASE-103). Blocks, so it is called on a background thread (AGENTS.md rule 24).
    ///
    /// # Errors
    ///
    /// Returns what Git said when it could not read it, in a sentence.
    fn read_configuration(&self, top_folder: &Path) -> Result<GitConfiguration, String>;

    /// Returns whether there is no Git on this computer that could be started, so that none runs a program either (GITBASE-103). Blocks, so it is called on a
    /// background thread (AGENTS.md rule 24). A reader that starts no Git misses none.
    fn is_git_missing(&self) -> bool {
        false
    }

    /// Reads the branches and tags of the repository at `top_folder`, blocking, so it is called on a background thread (GITHISTORY-011, GITBRANCH-071).
    ///
    /// # Errors
    ///
    /// Returns what Git said when it could not read them, in a sentence.
    fn read_refs(&self, _top_folder: &Path) -> Result<RefsReading, String> {
        Err("This reader cannot read the branches and tags of a repository.".to_owned())
    }

    /// Reads one page of the history that `request` describes, blocking, so it is called on a background thread (GITHISTORY-037).
    ///
    /// # Errors
    ///
    /// Returns what Git said when it could not read the history, in a sentence.
    fn read_history(&self, _top_folder: &Path, _request: &HistoryRequest) -> Result<HistoryReading, String> {
        Err("This reader cannot read the history of a repository.".to_owned())
    }

    /// Reads which commits the references `refs` have that no branch of the server has, and which commits the server has that they do not,
    /// blocking (GITHISTORY-032).
    ///
    /// # Errors
    ///
    /// Returns what Git said when it could not read them, in a sentence.
    fn read_commit_sets(&self, _top_folder: &Path, _refs: &[String]) -> Result<CommitSets, String> {
        Err("This reader cannot read which commits the server has.".to_owned())
    }

    /// Counts the commits that `descendant` has and `ancestor` does not, blocking (GITHISTORY-061).
    ///
    /// # Errors
    ///
    /// Returns what Git said when it could not count them, in a sentence.
    fn count_commits_between(&self, _top_folder: &Path, _ancestor: &str, _descendant: &str) -> Result<u64, String> {
        Ok(0)
    }

    /// Counts the commits of the commit that is checked out that are on no branch and no branch of the server, blocking (GITBRANCH-033).
    ///
    /// # Errors
    ///
    /// Returns what Git said when it could not count them, in a sentence.
    fn count_commits_on_no_branch(&self, _top_folder: &Path) -> Result<u64, String> {
        Ok(0)
    }

    /// Reads the files in which the commit `before` and the one that is checked out now differ, blocking, or all files of the latter when there was no commit
    /// before (DIAG-016). A renamed file has two names.
    ///
    /// # Errors
    ///
    /// Returns what Git said when it could not compare them, in a sentence.
    fn read_files_changed_since(&self, _top_folder: &Path, _before: Option<&str>) -> Result<Vec<RepositoryPath>, String> {
        Err("This reader cannot compare the files of two commits.".to_owned())
    }
}

/// A read that was started. Dropping it ends the read, because nobody wants its result any more.
///
/// Keep the whole value until the result is there. A closure or task that only uses [`RunningRead::result`] takes only that field with it, and the rest is
/// dropped where the closure is made, which ends the read at once.
pub struct RunningRead {
    /// Where the one result arrives. It closes without one when the read could not finish.
    pub result: Receiver<RepositoryReading>,
    /// What ends the read when it is dropped. A reader that notices the closed channel by itself needs nothing here.
    pub guard: Option<Box<dyn Send>>,
}

impl fmt::Debug for RunningRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RunningRead").field("result", &self.result).finish_non_exhaustive()
    }
}

/// A branch read that was started. Dropping it ends the read, because nobody wants its result any more.
///
/// Keep the whole value until the result is there, as for [`RunningRead`].
pub struct RunningBranchRead {
    /// Where the one result arrives. It closes without one when the read could not finish.
    pub result: Receiver<BranchListing>,
    /// What ends the read when it is dropped. A reader that notices the closed channel by itself needs nothing here.
    pub guard: Option<Box<dyn Send>>,
}

impl fmt::Debug for RunningBranchRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RunningBranchRead").field("result", &self.result).finish_non_exhaustive()
    }
}

/// A read of two commits or branches that was started. Dropping it ends the read, because nobody wants its result any more.
///
/// Keep the whole value until the result is there, as for [`RunningRead`].
pub struct RunningComparedRead {
    /// Where the one result arrives. It closes without one when the read could not finish.
    pub result: Receiver<Result<ComparedCommits, String>>,
    /// What ends the read when it is dropped. A reader that notices the closed channel by itself needs nothing here.
    pub guard: Option<Box<dyn Send>>,
}

impl fmt::Debug for RunningComparedRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RunningComparedRead").field("result", &self.result).finish_non_exhaustive()
    }
}

/// A read of who changed the lines of a file that was started. Dropping it ends the read, because nobody wants the rest any more.
///
/// Keep the whole value until the end, as for [`RunningRead`].
pub struct RunningAnnotationRead {
    /// Where the lines arrive, in any order, and at last why Git could not tell the others, if that is so. It closes when the read has ended.
    pub found: Receiver<Result<AnnotatedLines, String>>,
    /// What ends the read when it is dropped. A reader that notices the closed channel by itself needs nothing here.
    pub guard: Option<Box<dyn Send>>,
}

impl fmt::Debug for RunningAnnotationRead {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("RunningAnnotationRead").field("found", &self.found).finish_non_exhaustive()
    }
}
