//! The [`RepositoryRead`] type.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{ExitStatus, Stdio},
    sync::Arc,
    thread,
};

use crate::{
    ChangeSection, ChangedFile, CommitCounts, FollowedBranch, GitMessage, GitProgram, GitVersion, LastCommit, OngoingOperation, OngoingOperationKind, Remote,
    RemoteAhead, RepositoryPath, RepositoryReading, RepositorySnapshot, ServerCommit, Stash, TagInfo, commit_date::spaced_date_text,
    commit_files::count_listing, history_read, operation_files::OperationFiles, operation_run::marker_line, repository_status::RepositoryStatus,
    running_program::RunningProgram, stash::stash_message_and_branch,
};

/// How many bytes of what Git prints are taken over at once. A repository with 100,000 changed files has a status of about 15 MB.
const BUFFER_SIZE: usize = 64 * 1024;

/// One read of the repository that a folder is in, with several runs of Git after each other.
///
/// The steps return the reading that the whole read ends with as an error when they find that there is nothing more to read.
#[derive(Debug)]
pub(crate) struct RepositoryRead {
    /// The Git program.
    program: GitProgram,
    /// The folder.
    folder: PathBuf,
    /// What runs, and whether the read was ended.
    running: Arc<RunningProgram>,
}

/// Where a repository is.
#[derive(Debug)]
struct RepositoryPlace {
    /// Its top folder.
    top: PathBuf,
    /// The folder with the data of this working folder.
    data: PathBuf,
    /// The folder with the data it shares with linked worktrees, which mostly is the same.
    common: PathBuf,
}

/// The branch and tag references of a repository, as `for-each-ref` prints them.
#[derive(Debug)]
struct BranchRefs {
    /// The names of the local branches, without `refs/heads/`.
    local_names: Vec<String>,
    /// The names of the remote branches, without `refs/remotes/`.
    remote_names: Vec<String>,
    /// The full reference name and the commit of each remote branch.
    remote_tips: Vec<(String, String)>,
    /// The tags, sorted by name without regard to case (GITHISTORY-091).
    tags: Vec<TagInfo>,
}

/// What came out of one run of Git.
#[derive(Debug)]
pub(crate) struct GitRun<Output> {
    /// What was made of its output.
    output: io::Result<Output>,
    /// What it wrote about problems.
    error_output: Vec<u8>,
    /// How it ended.
    pub(crate) status: ExitStatus,
}

impl RepositoryRead {
    /// Creates the read of the repository that `folder` is in, with `program`. It ends when `running` is ended.
    pub(crate) const fn new(program: GitProgram, folder: PathBuf, running: Arc<RunningProgram>) -> Self {
        Self { program, folder, running }
    }

    /// Reads the repository, or returns `None` when the read was ended meanwhile.
    pub(crate) fn finish(&self) -> Option<RepositoryReading> {
        let reading = self.read_snapshot().map_or_else(|reading| reading, |snapshot| RepositoryReading::Ready(Box::new(snapshot)));
        (!self.running.is_ended()).then_some(reading)
    }

    /// Reads the state of the repository.
    fn read_snapshot(&self) -> Result<RepositorySnapshot, RepositoryReading> {
        self.check_version()?;
        let place = self.find_repository()?;
        let mut status = self.read_status()?;
        let operation = OperationFiles::read(&place.data);
        if operation.as_ref().is_some_and(|files| files.kind == OngoingOperationKind::Rebase) {
            status.swap_conflict_sides();
        }
        let ongoing_operation = operation.map(|files| self.name_sides(files, &status));
        let is_gone = status.commit.is_some() && status.commit_counts.is_none();
        let remotes = self.read_remotes()?;
        let commit_counts = self.count_commits(&status, !remotes.is_empty())?;
        let push_remote = status.branch.as_deref().and_then(|branch| self.read_push_remote(branch));
        let branch_refs = self.read_branch_refs()?;
        let server_ahead = self.read_server_ahead(&status, &remotes, &branch_refs.remote_tips)?;
        let (conflict_hashes, conflict_markers) = read_conflict_files(&place.top, &status.files);
        let prepared_message = ongoing_operation.is_some().then(|| self.read_prepared_message(&place.data)).flatten();
        let last_commit = status.commit.as_ref().and_then(|_| self.read_last_commit());
        let data_folders = if place.data == place.common { vec![place.data] } else { vec![place.common, place.data] };
        let stashes = self.read_stashes();
        let tags = branch_refs.tags;
        Ok(RepositorySnapshot {
            top_folder: place.top,
            data_folders,
            branch: status.branch,
            commit: status.commit,
            followed_branch: status.followed_branch.map(|name| FollowedBranch { name, is_gone }),
            commit_counts,
            ongoing_operation,
            prepared_message,
            last_commit,
            files: status.files,
            ignored_folders: status.ignored_folders,
            all_ignored_folders: status.all_ignored_folders,
            ignored_files: status.ignored_files,
            stashes,
            tags,
            remotes,
            push_remote,
            server_ahead,
            conflict_hashes,
            conflict_markers,
            local_branch_names: branch_refs.local_names,
            remote_branch_names: branch_refs.remote_names,
        })
    }

    /// Checks that there is a Git program that is new enough.
    fn check_version(&self) -> Result<(), RepositoryReading> {
        if self.program.is_missing() {
            return Err(RepositoryReading::GitNotFound);
        }
        if self.program.is_new_enough() {
            return Ok(());
        }
        let text = self.run(None, &["version"], Stdio::null(), read_text)?.into_output()?;
        let Some(installed) = GitVersion::parse(&text) else {
            return Err(unreadable(&format!("The program that was run as Git does not say which version it is: {text}")));
        };
        if installed < GitVersion::MINIMUM {
            return Err(RepositoryReading::GitTooOld { installed, needed: GitVersion::MINIMUM });
        }
        self.program.set_new_enough();
        Ok(())
    }

    /// Finds the repository and checks that it does not ignore the folder.
    fn find_repository(&self) -> Result<RepositoryPlace, RepositoryReading> {
        if !self.folder.is_dir() {
            return Err(unreadable(&format!("There is no folder {}.", self.folder.display())));
        }
        // The way up is last because it is missing where there are no files to work on, such as inside the repository's data.
        let run = self.run_in_folder(&["rev-parse", "--path-format=absolute", "--git-dir", "--git-common-dir", "--show-cdup"], read_text)?;
        if !run.status.success() && !self.is_repository_expected() {
            return Err(RepositoryReading::NoRepository);
        }
        let text = run.into_output()?;
        let mut lines = text.split('\n');
        let data = lines.next().unwrap_or_default();
        let is_found_by_its_files = self.is_found_by_its_files(Path::new(data));
        if is_found_by_its_files && !self.is_repository_expected() {
            return Err(RepositoryReading::NoRepository);
        }
        let (false, Some(common), Some(way_up)) = (is_found_by_its_files, lines.next(), lines.next()) else {
            return Err(unreadable("The solution is in a folder of a repository that holds no files to work on."));
        };
        if !way_up.is_empty() && self.run_in_folder(&["check-ignore", "--quiet", "--", "."], read_text)?.status.success() {
            return Err(RepositoryReading::NoRepository);
        }
        Ok(RepositoryPlace { top: self.top_folder(way_up)?, data: data.into(), common: common.into() })
    }

    /// Returns whether Git took the folder, or one above it, for the repository's data only because of the files in it, and not because an entry `.git` leads
    /// there (GITBASE-098). Versions before 2.38 do that whatever Rustide asks for. An entry that is a file can name any folder, also one above it.
    fn is_found_by_its_files(&self, data: &Path) -> bool {
        // Git writes the path in its own way. What cannot be resolved is compared as it is.
        let resolved = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
        let (folder, data) = (resolved(&self.folder), resolved(data));
        folder.starts_with(&data) && !folder.ancestors().take_while(|ancestor| ancestor.starts_with(&data)).any(|ancestor| ancestor.join(".git").is_file())
    }

    /// Returns whether the folder or one above it holds what looks like a repository, so that it is broken, or refused, if Git finds none.
    fn is_repository_expected(&self) -> bool {
        self.folder.ancestors().any(|folder| {
            let data = folder.join(".git");
            // Git passes by an empty folder with this name.
            data.is_file() || fs::read_dir(data).is_ok_and(|mut entries| entries.next().is_some())
        })
    }

    /// Returns the folder that `way_up`, such as `../../`, leads to, written as the folder of the solution is where that is possible.
    fn top_folder(&self, way_up: &str) -> Result<PathBuf, RepositoryReading> {
        let depth = Path::new(way_up).components().count();
        let real_folder = self.folder.canonicalize().unwrap_or_default();
        // Git goes up from the real folder. The folders above the one of the solution are others when that is a link.
        if let (Some(folder), Some(real_top)) = (self.folder.ancestors().nth(depth), real_folder.ancestors().nth(depth))
            && folder.canonicalize().is_ok_and(|real_path| real_path == real_top)
        {
            return Ok(folder.to_owned());
        }
        let text = self.run_in_folder(&["rev-parse", "--show-toplevel"], read_text)?.into_output()?;
        // Git writes slashes everywhere, and the system's own separators are put between the parts again.
        Ok(Path::new(&text).components().collect())
    }

    /// Reads the stashes of the repository, newest first, each with its message, its branch, the date it was made, the commit it is based on and how
    /// many files it changes (GITSTASH-002, GITSTASH-030). What cannot be read of one stash leaves it out, since a repository that can be read must stay
    /// readable.
    fn read_stashes(&self) -> Vec<Stash> {
        // With `--date`, Git names a stash by its date in %gd, so the places are counted here. The list has all of them, newest first.
        let format = "--format=%H%x00%gs%x00%cd%x00%P%x00%B";
        let listed = self.run_in_folder(&["stash", "list", "-z", "--date=raw", format], read_bytes).and_then(GitRun::into_output);
        let listed = match listed {
            Ok(listed) => listed,
            Err(reading) => {
                tracing::warn!(?reading, "the stashes of the repository could not be read");
                return Vec::new();
            }
        };
        let fields: Vec<&[u8]> = listed.split(|byte| *byte == 0).collect();
        let mut stashes = Vec::new();
        for (index, record) in fields.as_chunks::<5>().0.iter().enumerate() {
            if let Some(stash) = self.stash_from_record(index, record) {
                stashes.push(stash);
            }
        }
        stashes
    }

    /// Returns the stash that one record of `git stash list` describes, the one at `index`, or `None` when it cannot be understood. Git is asked for the
    /// numbers of its date, because it would end at one that it cannot write (GITBASE-097).
    fn stash_from_record(&self, index: usize, record: &[&[u8]]) -> Option<Stash> {
        let [id, subject, raw_date, parents, raw] = record else { return None };
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let id = text(id);
        let place = format!("stash@{{{index}}}");
        let subject = text(subject);
        let raw_date = text(raw_date);
        let date = spaced_date_text(&raw_date);
        let timestamp = raw_date.split_once(' ').and_then(|(seconds, _)| seconds.parse().ok()).unwrap_or_default();
        let parents = text(parents);
        let base_commit = parents.split_whitespace().next().unwrap_or_default().to_owned();
        let (message, branch) = stash_message_and_branch(&text(raw));
        let file_count = self.stash_file_count(&id);
        Some(Stash { id, subject, message, branch, date, timestamp, place, base_commit, file_count })
    }

    /// Returns how many files the stash with the commit `id` changes, new files included (GITSTASH-002).
    fn stash_file_count(&self, id: &str) -> u64 {
        self.run_in_folder(&["stash", "show", "--name-status", "-z", "--include-untracked", id], |output| {
            let mut bytes = Vec::new();
            output.read_to_end(&mut bytes)?;
            Ok(bytes)
        })
        .and_then(GitRun::into_output)
        .map_or(0, |bytes| count_listing(&bytes))
    }

    /// Reads the branch and the changed files.
    fn read_status(&self) -> Result<RepositoryStatus, RepositoryReading> {
        const ARGUMENTS: [&str; 7] = ["status", "--porcelain=v2", "--branch", "--ahead-behind", "-z", "--untracked-files=all", "--ignored=matching"];
        let read = |arguments: &[&str]| self.run_in_folder(arguments, |output| RepositoryStatus::read(output))?.into_output();
        // To find renamed files, Git compares the contents of files, which it cannot do when a partial clone does not have them. It can do without.
        read(&ARGUMENTS).or_else(|_| read(&[&ARGUMENTS[..], &["--no-renames"]].concat()))
    }

    /// Returns how far the branch and the server are apart (GITCHANGES-022), knowing whether the repository has any remote.
    fn count_commits(&self, status: &RepositoryStatus, has_remotes: bool) -> Result<Option<CommitCounts>, RepositoryReading> {
        let (Some(commit), None) = (&status.commit, status.commit_counts) else { return Ok(status.commit_counts) };
        if !has_remotes {
            return Ok(None);
        }
        let count = self.run_in_folder(&["rev-list", "--count", commit, "--not", "--remotes", "--"], read_text)?.into_output()?;
        let outgoing = count.parse().map_err(|_| unreadable(&format!("Git did not print a number of commits: {count}")))?;
        Ok(Some(CommitCounts { outgoing, incoming: 0 }))
    }

    /// Reads the repository's remotes and their addresses, without secrets (GITREMOTE-060, GITBASE-036).
    fn read_remotes(&self) -> Result<Vec<Remote>, RepositoryReading> {
        let text = self.run_in_folder(&["remote", "-v"], read_text)?.into_output()?;
        let mut addresses: Vec<(String, Option<String>, Option<String>)> = Vec::new();
        for line in text.lines().filter(|line| !line.trim().is_empty()) {
            let Some((name, rest)) = line.split_once('\t') else { continue };
            let (address, is_fetch) = match rest.strip_suffix(" (fetch)") {
                Some(address) => (address, true),
                None => match rest.strip_suffix(" (push)") {
                    Some(address) => (address, false),
                    None => continue,
                },
            };
            if address.trim().is_empty() {
                continue;
            }
            let index = if let Some(index) = addresses.iter().position(|(known, _, _)| known == name) {
                index
            } else {
                addresses.push((name.to_owned(), None, None));
                addresses.len().saturating_sub(1)
            };
            let Some(entry) = addresses.get_mut(index) else { continue };
            let slot = if is_fetch { &mut entry.1 } else { &mut entry.2 };
            if slot.is_none() {
                *slot = Some(address.to_owned());
            }
        }
        let remotes = addresses.into_iter().filter_map(|(name, fetch, push)| {
            let fetch = fetch.or_else(|| push.clone())?;
            Some(Remote::new(name, &fetch, push.as_deref()))
        });
        Ok(remotes.filter(|remote| !remote.fetch_address.is_empty()).collect())
    }

    /// Reads the remote that the user's configuration sets for pushing the branch `branch`, if it names one (GITREMOTE-041), in one Git call.
    fn read_push_remote(&self, branch: &str) -> Option<String> {
        let output =
            self.run_in_folder(&["config", "-z", "--get-regexp", "^(branch\\..*\\.pushremote|remote\\.pushdefault)$"], read_text).ok()?.into_output().ok()?;
        let mut branch_push_remote = None;
        let mut default_push_remote = None;
        for record in output.split('\0').filter(|record| !record.is_empty()) {
            let Some((key, value)) = record.split_once('\n') else { continue };
            let value = value.trim();
            if value.is_empty() {
                continue;
            }
            if key == "remote.pushdefault" {
                default_push_remote = Some(value.to_owned());
            } else if let Some(name) = key.strip_prefix("branch.")
                && key.ends_with(".pushremote")
                && name.strip_suffix(".pushremote") == Some(branch)
            {
                branch_push_remote = Some(value.to_owned());
            }
        }
        branch_push_remote.or(default_push_remote)
    }

    /// Reads the local and remote branch references and the tags of the repository in one Git call (GITBRANCH-053, GITBRANCH-060, GITREMOTE-044,
    /// GITHISTORY-091). What cannot be read of the tags leaves them out, since a repository that can be read must stay readable.
    fn read_branch_refs(&self) -> Result<BranchRefs, RepositoryReading> {
        let text = self.run_in_folder(&["for-each-ref", history_read::REFS_FORMAT, "refs/heads", "refs/remotes", "refs/tags"], read_text)?.into_output()?;
        let mut refs = BranchRefs { local_names: Vec::new(), remote_names: Vec::new(), remote_tips: Vec::new(), tags: Vec::new() };
        let mut tag_lines = String::new();
        for line in text.lines() {
            let mut fields = line.split('\0');
            let (Some(reference), Some(object), Some(_object_type), Some(_peeled), Some(_upstream), Some(symref)) =
                (fields.next(), fields.next(), fields.next(), fields.next(), fields.next(), fields.next())
            else {
                continue;
            };
            if !symref.is_empty() {
                continue;
            }
            if let Some(name) = reference.strip_prefix("refs/heads/") {
                refs.local_names.push(name.to_owned());
            } else if let Some(name) = reference.strip_prefix("refs/remotes/") {
                refs.remote_names.push(name.to_owned());
                refs.remote_tips.push((reference.to_owned(), object.to_owned()));
            } else if reference.starts_with("refs/tags/") {
                tag_lines.push_str(line);
                tag_lines.push('\n');
            }
        }
        refs.tags = history_read::parse_tags(&tag_lines);
        Ok(refs)
    }

    /// Reads the commits that the remote branches named after the checked-out branch have and the branch does not (GITREMOTE-044).
    fn read_server_ahead(
        &self,
        status: &RepositoryStatus,
        remotes: &[Remote],
        remote_tips: &[(String, String)],
    ) -> Result<Vec<RemoteAhead>, RepositoryReading> {
        let (Some(branch), false) = (status.branch.as_deref(), remotes.is_empty()) else { return Ok(Vec::new()) };
        let mut ahead = Vec::new();
        for remote in remotes {
            let refname = format!("refs/remotes/{}/{branch}", remote.name);
            let Some((_, tip)) = remote_tips.iter().find(|(name, _)| *name == refname) else { continue };
            if status.commit.as_deref() == Some(tip.as_str()) {
                continue;
            }
            let mut arguments = vec!["log", "-z", "--format=%h%x00%ae%x00%an%x00%s", tip.as_str()];
            if status.commit.is_some() {
                arguments.extend(["--not", "HEAD"]);
            }
            arguments.push("--");
            let log = self.run_in_folder(&arguments, read_text)?.into_output()?;
            let fields: Vec<&str> = log.split('\0').collect();
            let commits: Vec<ServerCommit> = fields
                .as_chunks::<4>()
                .0
                .iter()
                .map(|[short_id, email, name, summary]| ServerCommit {
                    short_id: (*short_id).to_owned(),
                    summary: (*summary).to_owned(),
                    author: format!("{name} <{email}>"),
                })
                .collect();
            if !commits.is_empty() {
                ahead.push(RemoteAhead { remote: remote.name.clone(), branch: branch.to_owned(), commits });
            }
        }
        Ok(ahead)
    }

    /// Names both sides of the operation in progress that `files` describe (GITCONFLICT-023).
    fn name_sides(&self, files: OperationFiles, status: &RepositoryStatus) -> OngoingOperation {
        let current_commit = files.current_commit.as_ref().or(status.commit.as_ref());
        let current = files.current_branch.or_else(|| status.branch.clone()).or_else(|| current_commit.map(|commit| self.short_id(commit)));
        let branch = match files.kind {
            OngoingOperationKind::Merge | OngoingOperationKind::Rebase => self.branch_at(&files.incoming_commit),
            OngoingOperationKind::CherryPick | OngoingOperationKind::Revert => None,
        };
        OngoingOperation {
            kind: files.kind,
            step: files.step,
            current: current.unwrap_or_default(),
            incoming: branch.unwrap_or_else(|| self.short_id(&files.incoming_commit)),
        }
    }

    /// Returns the commit message that Git has prepared in `data_folder` for the operation in progress (GITCONFLICT-025), if it has. Git itself takes its
    /// remarks out, because the user's configuration says what they begin with.
    fn read_prepared_message(&self, data_folder: &Path) -> Option<String> {
        let prepared = File::open(data_folder.join("MERGE_MSG")).ok()?;
        let run = self.run(Some(&self.folder), &["stripspace", "--strip-comments"], prepared.into(), read_text);
        let message = run.and_then(GitRun::into_output).ok()?;
        (!message.is_empty()).then_some(message)
    }

    /// Returns the commit that is checked out, with its short id and its message, for amending (GITCHANGES-071).
    fn read_last_commit(&self) -> Option<LastCommit> {
        let text = self.run_in_folder(&["log", "-1", "--format=%h%x00%B"], read_text).ok()?.into_output().ok()?;
        let (short_id, message) = text.split_once('\0')?;
        Some(LastCommit { short_id: short_id.to_owned(), message: message.to_owned() })
    }

    /// Returns the name of a branch that is at `commit`, if there is one; one of the repository itself comes before one on the server.
    fn branch_at(&self, commit: &str) -> Option<String> {
        // What stands for another branch, such as `origin/HEAD`, has an empty line.
        let format = "--format=%(if)%(symref)%(then)%(else)%(refname:lstrip=2)%(end)";
        let text = self.run_in_folder(&["for-each-ref", "--points-at", commit, format, "refs/heads", "refs/remotes"], read_text).ok()?.into_output().ok()?;
        text.lines().find(|name| !name.is_empty()).map(str::to_owned)
    }

    /// Returns `commit` as short as Git writes it in this repository, or the whole id when there is no such commit.
    fn short_id(&self, commit: &str) -> String {
        let shortened = self.run_in_folder(&["rev-parse", "--short", commit], read_text).and_then(GitRun::into_output);
        shortened.unwrap_or_else(|_| commit.to_owned())
    }

    /// Runs Git with `arguments` in the folder, and makes of its output what `read` does.
    pub(crate) fn run_in_folder<Output>(
        &self,
        arguments: &[&str],
        read: impl FnOnce(&mut dyn BufRead) -> io::Result<Output>,
    ) -> Result<GitRun<Output>, RepositoryReading> {
        self.run(Some(&self.folder), arguments, Stdio::null(), read)
    }

    /// Runs Git with `arguments` in `folder`, or where Rustide runs, hands it `input`, and makes of its output what `read` does.
    fn run<Output>(
        &self,
        folder: Option<&Path>,
        arguments: &[&str],
        input: Stdio,
        read: impl FnOnce(&mut dyn BufRead) -> io::Result<Output>,
    ) -> Result<GitRun<Output>, RepositoryReading> {
        let mut command = self.program.reading_command(arguments);
        command.stdin(input).stdout(Stdio::piped()).stderr(Stdio::piped());
        if let Some(folder) = folder {
            command.current_dir(folder);
        }
        let failed = |error: io::Error| unreadable(&format!("Git could not be run: {error}"));
        let (program, streams) = self.running.start(&mut command).map_err(|error| {
            // The same error can mean that the folder has gone.
            let is_folder_there = folder.is_none_or(Path::is_dir);
            if error.kind() == io::ErrorKind::NotFound && is_folder_there { RepositoryReading::GitNotFound } else { failed(error) }
        })?;
        let (Some(standard_output), Some(mut standard_error)) = (streams.stdout, streams.stderr) else {
            return Err(failed(io::ErrorKind::BrokenPipe.into()));
        };
        // Git waits when nobody takes what it writes, so both streams are read at the same time.
        let (output, error_output) = thread::scope(|scope| {
            let errors = thread::Builder::new().name("git errors".to_owned()).spawn_scoped(scope, move || {
                let mut error_output = Vec::new();
                standard_error.read_to_end(&mut error_output).map(|_| error_output)
            })?;
            let output = read(&mut BufReader::with_capacity(BUFFER_SIZE, standard_output));
            let error_output = errors.join().map_err(|_| io::Error::other("the thread that reads what git says ended"))??;
            Ok((output, error_output))
        })
        .map_err(failed)?;
        let status = program.wait().map_err(failed)?;
        Ok(GitRun { output, error_output, status })
    }
}

impl<Output> GitRun<Output> {
    /// Returns whether Git did not succeed and said nothing about it, which is how some of its commands answer that there is nothing.
    pub(crate) fn has_failed_silently(&self) -> bool {
        !self.status.success() && self.error_output.trim_ascii().is_empty()
    }

    /// Returns what was made of the output, or what Git said when it did not succeed.
    pub(crate) fn into_output(self) -> Result<Output, RepositoryReading> {
        match self.output {
            Ok(output) if self.status.success() => Ok(output),
            _ if !self.error_output.trim_ascii().is_empty() => Err(RepositoryReading::Unreadable { message: GitMessage::from_output(&self.error_output) }),
            Ok(_) => Err(unreadable(&format!("Git ended without saying why ({}).", self.status))),
            Err(error) => Err(unreadable(&format!("What Git printed could not be read: {error}"))),
        }
    }
}

/// Reads an output whole, as bytes.
pub(crate) fn read_bytes(output: &mut dyn BufRead) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    output.read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// Reads a short output whole, without the line break at its end.
pub(crate) fn read_text(output: &mut dyn BufRead) -> io::Result<String> {
    let mut bytes = Vec::new();
    output.read_to_end(&mut bytes)?;
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_suffix('\n').map_or(&*text, |line| line.trim_end_matches('\r')).to_owned())
}

/// Returns the reading for a repository that cannot be read because of `problem`.
fn unreadable(problem: &str) -> RepositoryReading {
    RepositoryReading::Unreadable { message: GitMessage::from_output(problem.as_bytes()) }
}

/// Returns the hashes of the files in conflict on disk, by path, for telling later whether one was edited (GITCONFLICT-022), and the first line with a
/// conflict marker of each that has one (GITCONFLICT-021).
fn read_conflict_files(top_folder: &Path, files: &[ChangedFile]) -> (BTreeMap<RepositoryPath, u64>, BTreeMap<RepositoryPath, usize>) {
    let mut hashes = BTreeMap::new();
    let mut markers = BTreeMap::new();
    for file in files.iter().filter(|file| file.section == ChangeSection::Unmerged) {
        let Some(relative) = file.path.to_path() else { continue };
        let place = top_folder.join(relative);
        if let Some(hash) = repository_file_hash(&place) {
            hashes.insert(file.path.clone(), hash);
        }
        if let Ok(Some(line)) = marker_line(&place) {
            markers.insert(file.path.clone(), line);
        }
    }
    (hashes, markers)
}

/// Returns the FNV-1a hash of the file at `place`, or `None` when there is no such file.
fn repository_file_hash(place: &Path) -> Option<u64> {
    if !place.metadata().ok()?.is_file() {
        return None;
    }
    let mut file = File::open(place).ok()?;
    let mut hash: u64 = 0xCBF2_9CE4_8422_2325;
    let mut buffer = [0_u8; 8192];
    loop {
        let count = file.read(&mut buffer).ok()?;
        if count == 0 {
            break;
        }
        for byte in buffer.get(..count)? {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
        }
    }
    Some(hash)
}
