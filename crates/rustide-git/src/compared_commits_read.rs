//! Reading what two commits or two branches differ in with the installed Git, away from the user interface thread (COMPARE-073, COMPARE-074, COMPARE-106).

use std::{ops::Range, path::PathBuf, sync::Arc};

use crate::{
    ComparedCommits, ComparedEnd, ComparedNames, ComparedWay, GitProgram, HistoryCommit, RepositoryReading, commit_files,
    history_read::{LOG_FORMAT, parse_commits},
    repository_read::{GitRun, RepositoryRead, read_bytes, read_text},
    running_program::RunningProgram,
};

/// What the whole names of the branches of the servers begin with.
pub(crate) const REMOTE_BRANCHES: &str = "refs/remotes/";

/// What is said when both names are those of one branch.
pub(crate) const SAME_BRANCH: &str = "Both are the same branch, so there is nothing to compare.";

/// How many digits of a commit's id are needed to name it, the fewest that Git takes.
const SHORTEST_ID: usize = 4;

/// How many digits the longest id has, one of a repository with SHA-256.
const LONGEST_ID: usize = 64;

/// How many digits a shortened id has. A whole one, which a repository with SHA-1 has at 40, is never taken for a branch.
const SHORT_IDS: Range<usize> = SHORTEST_ID..40;

/// A read of what two commits or branches differ in.
struct ComparedRead(RepositoryRead);

/// Reads the two that `names` names in the repository at `top_folder` and the files in which they differ. `running` ends it.
///
/// # Errors
///
/// Returns in a sentence which of the names is unknown, or what Git said.
pub(crate) fn read_compared(program: GitProgram, top_folder: PathBuf, names: &ComparedNames, running: Arc<RunningProgram>) -> Result<ComparedCommits, String> {
    let read = ComparedRead(RepositoryRead::new(program, top_folder, running));
    match names {
        ComparedNames::Branches { base, compare, way } => read.branches(base, compare, *way),
        ComparedNames::Commits([one, other]) => read.commits(one, other),
    }
}

/// Finds the commit whose id begins with `id` in the repository at `top_folder` (COMPARE-072, COMPARE-106).
///
/// # Errors
///
/// Returns in a sentence that there is none, or what Git said.
pub(crate) fn find_commit(program: GitProgram, top_folder: PathBuf, id: &str) -> Result<HistoryCommit, String> {
    let read = ComparedRead(RepositoryRead::new(program, top_folder, Arc::default()));
    let id = read.find_commit(id)?;
    read.describe([&id, &id]).map(|[commit, _]| commit)
}

impl ComparedRead {
    /// Compares the branches called `base` and `compare` the way `way`, or directly when they have no commit in common.
    fn branches(&self, base: &str, compare: &str, way: ComparedWay) -> Result<ComparedCommits, String> {
        let [(base_reference, base_id), (compare_reference, compare_id)] = self.find_branches([base, compare])?;
        if base_reference == compare_reference {
            return Err(SAME_BRANCH.to_owned());
        }
        let merge_base = self.merge_base(&base_id, &compare_id)?;
        let taken_way = if merge_base.is_some() { way } else { ComparedWay::Direct };
        let left = merge_base.as_deref().filter(|_| taken_way == ComparedWay::SinceParted).unwrap_or(&base_id);
        let files = self.files_between(left, &compare_id)?;
        let [base_commit, compare_commit] = self.describe([&base_id, &compare_id])?;
        Ok(ComparedCommits {
            base: ComparedEnd { reference: Some(base_reference), commit: base_commit },
            compare: ComparedEnd { reference: Some(compare_reference), commit: compare_commit },
            merge_base,
            way: taken_way,
            files,
        })
    }

    /// Compares two commits directly, the older one at the left, whichever is named first.
    fn commits(&self, one: &str, other: &str) -> Result<ComparedCommits, String> {
        let (first, second) = (self.find_commit(one)?, self.find_commit(other)?);
        if first == second {
            return Err("Both are the same commit, so there is nothing to compare.".to_owned());
        }
        let merge_base = self.merge_base(&first, &second)?;
        let is_second_older = match merge_base.as_deref() {
            Some(common) if common == second => true,
            Some(common) if common == first => false,
            Some(_) | None => self.committed_at(&second)? < self.committed_at(&first)?,
        };
        let (older, newer) = if is_second_older { (second, first) } else { (first, second) };
        let files = self.files_between(&older, &newer)?;
        let [base, compare] = self.describe([&older, &newer])?;
        Ok(ComparedCommits {
            base: ComparedEnd { reference: None, commit: base },
            compare: ComparedEnd { reference: None, commit: compare },
            merge_base,
            way: ComparedWay::Direct,
            files,
        })
    }

    /// Returns the whole names and the newest commits of the branches called `names`, looked up at once so that both are of one state (COMPARE-073). Each is
    /// one of this repository, or else one of the server, unless it is named whole as one of the server (COMPARE-106).
    fn find_branches(&self, names: [&str; 2]) -> Result<[(String, String); 2], String> {
        let unknown = |name: &str| format!("There is no branch \"{name}\".");
        if let Some(refused) = names.into_iter().find(|name| name.is_empty() || name.starts_with('-')) {
            return Err(unknown(refused));
        }
        let wanted = names.map(|name| {
            let whole = name.starts_with(REMOTE_BRANCHES).then(|| name.to_owned());
            [whole, Some(format!("refs/heads/{name}")), Some(format!("{REMOTE_BRANCHES}{name}"))].map(Option::unwrap_or_default)
        });
        let format = "--format=%(refname)%00%(objectname)%00%(symref)";
        let patterns = wanted.iter().flatten().map(String::as_str).filter(|reference| !reference.is_empty());
        let arguments: Vec<&str> = ["for-each-ref", format].into_iter().chain(patterns).collect();
        let listing = self.text(&arguments)?;
        // Git takes the names as patterns, so more than was asked for can be listed. What stands for another branch, such as `origin/HEAD`, is none itself.
        let known: Vec<(&str, &str)> = listing
            .lines()
            .filter_map(|line| {
                let mut fields = line.split('\0');
                let (reference, commit, target) = (fields.next()?, fields.next()?, fields.next()?);
                target.is_empty().then_some((reference, commit))
            })
            .collect();
        let found = |name: &str, references: &[String; 3]| {
            let first = references.iter().find_map(|reference| known.iter().find(|(listed, _)| listed == reference));
            first.map(|(reference, commit)| ((*reference).to_owned(), (*commit).to_owned())).ok_or_else(|| unknown(name))
        };
        let ([base, compare], [of_base, of_compare]) = (names, &wanted);
        Ok([found(base, of_base)?, found(compare, of_compare)?])
    }

    /// Returns the whole id of the commit whose id begins with `id`. Expressions that Git understands besides ids are none.
    fn find_commit(&self, id: &str) -> Result<String, String> {
        let unknown = || format!("There is no commit \"{id}\".");
        let digits = id.to_ascii_lowercase();
        if !(SHORTEST_ID..=LONGEST_ID).contains(&digits.len()) || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(unknown());
        }
        // A branch can be called like the beginning of an id, and Git would take that first. Behind `-g`, as `git describe` writes it, it is always an id.
        let name = if SHORT_IDS.contains(&digits.len()) { format!("commit-0-g{digits}") } else { digits.clone() };
        let run = self.0.run_in_folder(&["rev-parse", "--verify", "--quiet", &format!("{name}^{{commit}}")], read_text).map_err(said)?;
        // What begins otherwise is the commit of a tag, or that of a branch with such a name.
        run.into_output().ok().filter(|found| found.starts_with(&digits)).ok_or_else(unknown)
    }

    /// Returns the commit that `one` and `other` have in common, the one Git names when there are several, or `None` when there is none.
    fn merge_base(&self, one: &str, other: &str) -> Result<Option<String>, String> {
        let run = self.0.run_in_folder(&["merge-base", one, other], read_text).map_err(said)?;
        if run.has_failed_silently() {
            return Ok(None);
        }
        run.into_output().map(Some).map_err(said)
    }

    /// Returns when `commit` was committed, in seconds.
    fn committed_at(&self, commit: &str) -> Result<i64, String> {
        let text = self.text(&["log", "--max-count=1", "--format=%ct", commit, "--"])?;
        text.trim().parse().map_err(|_| "Git did not say when a commit was made.".to_owned())
    }

    /// Returns the files that differ between the commits `left` and `right`. Git compares what it keeps of both, so no file of the work tree is read.
    fn files_between(&self, left: &str, right: &str) -> Result<Vec<crate::CommitFile>, String> {
        let arguments = ["diff-tree", "-r", "-z", "--name-status", "-M", "--no-ext-diff", left, right, "--"];
        let output = self.0.run_in_folder(&arguments, read_bytes).and_then(GitRun::into_output).map_err(said)?;
        commit_files::parse_name_status_z(&output).map_err(|message| message.reason().to_owned())
    }

    /// Returns the commits with the whole ids `ids` with their messages, authors and dates.
    fn describe(&self, ids: [&str; 2]) -> Result<[HistoryCommit; 2], String> {
        let [one, other] = ids;
        let commit = |id: &str| {
            let output = self.text(&["log", "-z", "--max-count=1", LOG_FORMAT, id, "--"])?;
            parse_commits(&output).into_iter().next().ok_or_else(|| "Git did not describe a commit.".to_owned())
        };
        Ok([commit(one)?, commit(other)?])
    }

    /// Runs Git with `arguments` and returns what it printed as text.
    fn text(&self, arguments: &[&str]) -> Result<String, String> {
        self.0.run_in_folder(arguments, read_text).and_then(GitRun::into_output).map_err(said)
    }
}

/// Returns in a sentence why Git could not read something.
pub(crate) fn said(reading: RepositoryReading) -> String {
    match reading {
        RepositoryReading::Unreadable { message } => message.reason().to_owned(),
        RepositoryReading::GitNotFound => "Git was not found on this computer.".to_owned(),
        RepositoryReading::GitTooOld { installed, needed } => format!("Rustide needs Git {needed} or later. This computer has {installed}."),
        RepositoryReading::NoRepository | RepositoryReading::Ready(_) => "The repository cannot be used.".to_owned(),
    }
}
