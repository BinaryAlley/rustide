//! Asking the installed Git who changed the lines of a file last, away from the user interface thread (GITLINK-040, GITLINK-044).

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, BufRead},
    path::PathBuf,
    str,
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use async_channel::Sender;

use crate::{
    AnnotatedCommit, AnnotatedLines, AnnotationRequest, CommitPerson, GitMessage, GitProgram, PreviousVersion, RepositoryPath, RepositoryReading,
    compared_commits_read::said,
    repository_read::{RepositoryRead, read_text},
    running_program::RunningProgram,
};

/// How Git is asked. It tells what it finds as soon as it finds it, and starts no program that turns a file into text (GITBASE-097). Commits that the user has
/// told Git to look past, with `blame.ignoreRevsFile`, are looked past here too.
const ANNOTATE: [&str; 5] = ["blame", "--incremental", "--root", "--no-textconv", "--encoding=UTF-8"];

/// What Git tells for every time after this one, in seconds since 1970, which is in the year 2106. Which one is meant cannot be known.
const BEYOND_TIME: u64 = 4_294_967_295;

/// The time zone that Git tells for a commit whose date it cannot write.
const UNKNOWN_TIME_ZONE: &str = "(unknown)";

/// A read of the notes beside the lines of one version of a file.
struct AnnotationRead<'request> {
    /// What runs Git.
    read: RepositoryRead,
    /// The repository's top folder.
    top_folder: PathBuf,
    /// What is asked.
    request: &'request AnnotationRequest,
    /// The commits with which the history on this computer begins although they have parents.
    cut_off_at: HashSet<String>,
    /// The commits that Git has told of. It describes each only once.
    commits: HashMap<String, Arc<AnnotatedCommit>>,
    /// Where the lines go.
    found: &'request Sender<Result<AnnotatedLines, String>>,
}

/// What Git has told of some lines before it ends with the name of the file.
#[derive(Debug, Default)]
struct ToldLines {
    /// The commit's id.
    commit: String,
    /// The first line in the file of that commit, from 0.
    original_first_line: usize,
    /// The first line in the version that was asked about, from 0.
    first_line: usize,
    /// How many lines there are.
    line_count: usize,
    /// The author's name.
    author: String,
    /// The author's e-mail address.
    email: String,
    /// When the commit was written.
    author_date: Option<SystemTime>,
    /// The first line of the message.
    summary: String,
    /// The version that the commit has changed. Git names it for each group of lines.
    previous: Option<PreviousVersion>,
}

/// Asks Git what `request` says in the repository at `top_folder` and sends the lines to `found` as they come, the wanted ones first, or in the end why Git
/// could not tell them. `running` ends it.
pub(crate) fn read_annotations(
    program: GitProgram,
    top_folder: PathBuf,
    request: &AnnotationRequest,
    running: Arc<RunningProgram>,
    found: &Sender<Result<AnnotatedLines, String>>,
) {
    let read = RepositoryRead::new(program, top_folder.clone(), running);
    let mut annotations = AnnotationRead { read, top_folder, request, cut_off_at: HashSet::new(), commits: HashMap::new(), found };
    if let Err(reading) = annotations.run() {
        let _is_wanted: bool = found.try_send(Err(format!("Git cannot tell who changed the lines: {}", said(reading)))).is_ok();
    }
}

impl AnnotationRead<'_> {
    /// Asks about the wanted lines and then about the others.
    fn run(&mut self) -> Result<(), RepositoryReading> {
        if self.request.line_count == 0 {
            return Ok(());
        }
        if self.request.commit.is_empty() || self.request.commit.starts_with('-') {
            return Err(unreadable(&format!("{} is not a commit.", self.request.commit)));
        }
        self.cut_off_at = self.read_cut_off()?;
        let count = self.request.line_count;
        let first = self.request.first_lines.clone().map(|lines| lines.start.min(count)..lines.end.min(count)).filter(|lines| !lines.is_empty());
        let Some(first) = first else { return self.ask(&[]) };
        self.ask(&[line_argument(first.start, first.end)])?;
        let others: Vec<String> =
            [(0, first.start), (first.end, count)].into_iter().filter(|(start, end)| start < end).map(|(start, end)| line_argument(start, end)).collect();
        if others.is_empty() { Ok(()) } else { self.ask(&others) }
    }

    /// Returns the commits whose parents are not on this computer because only a part of the history was fetched.
    fn read_cut_off(&self) -> Result<HashSet<String>, RepositoryReading> {
        let place = self.read.run_in_folder(&["rev-parse", "--git-path", "shallow"], read_text)?.into_output()?;
        match fs::read_to_string(self.top_folder.join(place)) {
            Ok(listed) => Ok(listed.lines().map(str::to_owned).collect()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(HashSet::new()),
            Err(error) => Err(unreadable(&format!("It could not be found out where the history begins: {error}"))),
        }
    }

    /// Asks about the lines that `lines` name, or about all.
    fn ask(&mut self, lines: &[String]) -> Result<(), RepositoryReading> {
        let Some(path) = str::from_utf8(self.request.path.as_bytes()).ok() else {
            return Err(unreadable("The name of the file is not valid text, so Git cannot be asked about its lines."));
        };
        let mut arguments = ANNOTATE.to_vec();
        arguments.extend(lines.iter().map(String::as_str));
        arguments.extend([self.request.commit.as_str(), "--", path]);
        let (commits, cut_off_at, found) = (&mut self.commits, &self.cut_off_at, self.found);
        let taken = self.read.run_in_folder(&arguments, |output| {
            read_lines(output, |described, moved_path| {
                let commit = Arc::clone(commits.entry(described.commit.clone()).or_insert_with(|| Arc::new(described.to_commit(cut_off_at))));
                let place = described.first_line..described.first_line.saturating_add(described.line_count);
                let previous = described.previous.clone();
                let annotated = AnnotatedLines { commit, path: moved_path, original_first_line: described.original_first_line, lines: place, previous };
                found.try_send(Ok(annotated)).map_err(|_| io::ErrorKind::Interrupted.into())
            })
        })?;
        taken.into_output()
    }
}

impl ToldLines {
    /// Returns the start of what Git tells of some lines, from its first line `header`: the commit, the first line there, the first line here and how many.
    fn from_header(header: &str) -> Option<Self> {
        let mut fields = header.split(' ');
        let commit = fields.next().filter(|id| id.len() >= 40 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))?.to_owned();
        let mut number = || fields.next()?.parse::<usize>().ok();
        let (original, first, line_count) = (number()?, number()?, number()?);
        Some(Self { commit, original_first_line: original.checked_sub(1)?, first_line: first.checked_sub(1)?, line_count, ..Self::default() })
    }

    /// Takes in one of the lines that describe the commit.
    fn take(&mut self, line: &str) {
        let (name, value) = line.split_once(' ').unwrap_or((line, ""));
        match name {
            "author" => value.clone_into(&mut self.author),
            "author-mail" => value.trim_start_matches('<').trim_end_matches('>').clone_into(&mut self.email),
            "author-time" => {
                let seconds = value.parse().ok().filter(|told| *told != BEYOND_TIME);
                self.author_date = seconds.and_then(|told| UNIX_EPOCH.checked_add(Duration::from_secs(told)));
            }
            // Git writes the first second of 1970 for a date that it cannot write, and this for its time zone. It comes after the time.
            "author-tz" if value == UNKNOWN_TIME_ZONE => self.author_date = None,
            "summary" => value.clone_into(&mut self.summary),
            _ => {}
        }
    }

    /// Returns the commit that was described, of which `cut_off_at` says whether the history begins there.
    fn to_commit(&self, cut_off_at: &HashSet<String>) -> AnnotatedCommit {
        AnnotatedCommit {
            id: self.commit.clone(),
            author: CommitPerson { name: self.author.clone(), email: self.email.clone() },
            author_date: self.author_date,
            summary: self.summary.clone(),
            is_history_cut_off: cut_off_at.contains(&self.commit),
        }
    }
}

/// Reads what Git prints with `--incremental` and hands on each group of lines when it is complete, with the path that the file had then.
fn read_lines(output: &mut dyn BufRead, mut hand_on: impl FnMut(&ToldLines, RepositoryPath) -> io::Result<()>) -> io::Result<()> {
    let not_understood = || io::Error::new(io::ErrorKind::InvalidData, "it is not what Git prints about the lines of a file");
    let mut told: Option<ToldLines> = None;
    let mut line = Vec::new();
    loop {
        line.clear();
        if output.read_until(b'\n', &mut line)? == 0 {
            return if told.is_none() { Ok(()) } else { Err(io::ErrorKind::UnexpectedEof.into()) };
        }
        let content = line.strip_suffix(b"\n").unwrap_or(&line);
        told = match (told.take(), content.strip_prefix(b"filename ")) {
            (None, _) => Some(str::from_utf8(content).ok().and_then(ToldLines::from_header).ok_or_else(not_understood)?),
            (Some(complete), Some(name)) => {
                hand_on(&complete, path_from_output(name).ok_or_else(not_understood)?)?;
                None
            }
            (Some(mut current), None) => {
                match content.strip_prefix(b"previous ") {
                    Some(version) => current.previous = Some(previous_from_output(version).ok_or_else(not_understood)?),
                    None => current.take(&String::from_utf8_lossy(content)),
                }
                Some(current)
            }
        };
    }
}

/// Returns the version that Git printed as `version`: the commit's id and the path.
fn previous_from_output(version: &[u8]) -> Option<PreviousVersion> {
    let end = version.iter().position(|byte| *byte == b' ')?;
    let (id, name) = version.split_at_checked(end)?;
    Some(PreviousVersion { commit: str::from_utf8(id).ok()?.to_owned(), path: path_from_output(name.strip_prefix(b" ")?)? })
}

/// Returns the path that Git printed as `name`, in quotation marks when it has unusual characters.
fn path_from_output(name: &[u8]) -> Option<RepositoryPath> {
    if name.starts_with(b"\"") {
        return RepositoryPath::from_text(str::from_utf8(name).ok()?);
    }
    (!name.is_empty()).then(|| RepositoryPath::from_bytes(name.to_vec()))
}

/// Returns the argument that names the lines from `start` up to `end`, both from 0.
fn line_argument(start: usize, end: usize) -> String {
    format!("-L{},{end}", start.saturating_add(1))
}

/// Returns the reading that says `reason`.
fn unreadable(reason: &str) -> RepositoryReading {
    RepositoryReading::Unreadable { message: GitMessage::from_output(reason.as_bytes()) }
}

#[cfg(test)]
#[path = "../tests/unit/annotation_read.rs"]
mod tests;
