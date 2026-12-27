//! Reading the version of a file in a commit, for the change marks of the editor and for comparisons (GITLINK-027, GITLINK-032).

use std::{
    ffi::OsString,
    io::{self, BufRead as _, BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Stdio},
    str,
    thread::{self, JoinHandle},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use rustide_platform::{ignores_letter_case, path_from_bytes};
use rustide_text::{EncodingDetection, LineEnding};
use rustide_user_interface::MAXIMUM_CHANGE_MARK_BYTES;
use rustide_workspace::TextFile;

use crate::{
    CommittedVersion, GitMessage, GitProgram, IndexStage, RepositoryPath, StoredText, commit_files::finish_reading, history_read,
    repository_path::is_same_name_ignoring_case, repository_snapshot::document_path_in,
};

/// How many times larger a text can be in the form that Git stores than in the one that a checkout writes. A character takes at most three bytes in UTF-8 for
/// each byte in another encoding.
const LARGEST_SHRINKING: u64 = 3;

/// How Git marks a repository inside this one in the index.
const REPOSITORY_MODE: &str = "160000";

/// Returns the text of `path` in `commit` of the repository at `top_folder`, with the conversions of a checkout and in the encoding that `detection` finds, or
/// `None` when it has no version there, Git cannot read it, or it is not text within [`MAXIMUM_CHANGE_MARK_BYTES`]. Blocks, so it is called on a background
/// thread (AGENTS.md rule 24).
pub(crate) fn read(program: &GitProgram, top_folder: &Path, commit: &str, (path, detection): (&RepositoryPath, EncodingDetection)) -> Option<String> {
    if program.is_missing() {
        return None;
    }
    let path = path_from_bytes(path.as_bytes())?;
    let bytes = read_checked_out(program, top_folder, commit, &path, MAXIMUM_CHANGE_MARK_BYTES).ok()??;
    detection.decode_file(&path, &bytes).ok().map(|decoded| decoded.text)
}

/// Returns what the version of the file at `path` in `commit` of the repository at `top_folder` is, in the encoding that `detection` finds, unless it has more
/// than `limit` bytes (GITLINK-027). Blocks, so it is called on a background thread (AGENTS.md rule 24).
pub(crate) fn read_version(
    program: &GitProgram,
    top_folder: &Path,
    commit: &str,
    (path, detection, limit): (&RepositoryPath, EncodingDetection, usize),
) -> CommittedVersion {
    match find_version(program, top_folder, commit, (path, detection, limit)) {
        Ok(Some(version)) => version,
        Ok(None) => CommittedVersion::NotThere,
        Err(message) => CommittedVersion::Unreadable { message },
    }
}

/// Returns what [`read_version`] returns, `None` when there is no such file, or what Git said when it could not read it.
fn find_version(
    program: &GitProgram,
    top_folder: &Path,
    commit: &str,
    (path, detection, maximum): (&RepositoryPath, EncodingDetection, usize),
) -> Result<Option<CommittedVersion>, GitMessage> {
    if program.is_missing() {
        return Err(message("Git was not found on this computer."));
    }
    if is_no_commit(commit) {
        return Err(message(&format!("{commit} is not a commit.")));
    }
    let Some((path, entry)) = find_file(program, top_folder, commit, path)? else { return Ok(None) };
    let stored_size = entry.size;
    // Git does not keep when a file was staged.
    let date = IndexStage::from_name(commit).is_none().then(|| commit_date(program, top_folder, commit)).flatten();
    let limit = u64::try_from(maximum).unwrap_or(u64::MAX);
    let too_large = CommittedVersion::TooLarge { size: stored_size.filter(|size| *size > limit), date };
    if stored_size.is_some_and(|size| size > limit.saturating_mul(LARGEST_SHRINKING)) {
        return Ok(Some(too_large));
    }
    let path = path_on_this_computer(&path)?;
    let Some(bytes) = read_checked_out(program, top_folder, commit, &path, maximum)? else { return Ok(Some(too_large)) };
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    Ok(Some(match detection.decode_file(&path, &bytes) {
        Ok(decoded) => {
            let line_ending = LineEnding::detect(&decoded.text);
            CommittedVersion::Text { file: TextFile { text: decoded.text, encoding: decoded.encoding, line_ending }, size, date }
        }
        Err(reason) => CommittedVersion::NotText { reason, size, date },
    }))
}

/// Returns the text that Git has stored for `path` in `commit` of the repository at `top_folder`, in the encoding that `detection` finds, without the
/// conversions of a checkout, so that no program of the repository is started (GITBASE-097, GITLINK-044). Blocks, so it is called on a background thread
/// (AGENTS.md rule 24).
///
/// # Errors
///
/// Returns in a sentence why there is no such text.
pub(crate) fn read_stored(
    program: &GitProgram,
    top_folder: &Path,
    commit: &str,
    (path, detection, limit): (&RepositoryPath, EncodingDetection, usize),
) -> Result<StoredText, String> {
    let said = |error: GitMessage| {
        // What Git says can name files, and agents read the message bar (GITLINK-027).
        tracing::debug!(reason = %error.reason(), "the stored text of a file could not be read");
        "Git cannot read the version of the last commit.".to_owned()
    };
    if program.is_missing() {
        return Err("Git was not found on this computer.".to_owned());
    }
    if is_no_commit(commit) {
        return Err(format!("{commit} is not a commit."));
    }
    let found = find_file(program, top_folder, commit, path).map_err(said)?;
    let (stored_path, entry) = found.ok_or_else(|| "The last commit does not have this file.".to_owned())?;
    let maximum = u64::try_from(limit).unwrap_or(u64::MAX);
    if entry.size.is_none_or(|size| size > maximum) {
        return Err("The file is too large to tell who changed its lines.".to_owned());
    }
    let place = path_on_this_computer(&stored_path).map_err(said)?;
    if has_filter(program, top_folder, &place).map_err(said)? {
        return Err("The repository has another program change this file for Git, so its lines are not those that Git knows.".to_owned());
    }
    let mut command = program.reading_command(&["cat-file", "blob", &entry.object]);
    let bytes = finish_reading(command.current_dir(top_folder).stdin(Stdio::null())).map_err(said)?;
    let decoded = detection.decode_file(&place, &bytes).map_err(|error| format!("Git cannot tell who changed the lines: {error}."))?;
    let line_breaks = |counted: &[u8]| counted.split(|byte| *byte == b'\n').count();
    if line_breaks(&bytes) != line_breaks(decoded.text.as_bytes()) {
        return Err("Git takes the lines of this file apart in another place, because of its encoding.".to_owned());
    }
    Ok(StoredText { path: stored_path, text: decoded.text })
}

/// Returns whether the attributes of the file at `path` name a filter, a program that changes what Git stores of it. Looking there starts none.
fn has_filter(program: &GitProgram, top_folder: &Path, path: &Path) -> Result<bool, GitMessage> {
    let mut command = program.reading_command(&["check-attr", "-z", "filter", "--"]);
    let output = finish_reading(command.arg(path).current_dir(top_folder).stdin(Stdio::null()))?;
    let value = output.split(|byte| *byte == 0).nth(2).unwrap_or_default();
    Ok(![&b"unspecified"[..], b"unset", b"set", b""].contains(&value))
}

/// Returns whether Git would store the file at `file` in the repository at `top_folder` under the same id as the version of `path` in `commit`, or `None` when
/// it cannot tell that (GITLINK-027). Blocks, so it is called on a background thread (AGENTS.md rule 24).
pub(crate) fn is_same(program: &GitProgram, top_folder: &Path, commit: &str, (path, file): (&RepositoryPath, &Path)) -> Option<bool> {
    let ids = ids_of(program, top_folder, commit, (path, file)).inspect_err(|said| tracing::debug!(reason = said.reason(), "Git cannot compare a file"));
    ids.ok().flatten().map(|(committed, now)| committed == now)
}

/// Returns the ids under which Git stores the version of `path` in `commit` and would store the file at `file`, or `None` when there is no such version or the
/// file is not in the repository.
fn ids_of(program: &GitProgram, top_folder: &Path, commit: &str, (path, file): (&RepositoryPath, &Path)) -> Result<Option<(String, String)>, GitMessage> {
    if program.is_missing() || is_no_commit(commit) {
        return Ok(None);
    }
    let Some(place) = document_path_in(top_folder, file) else { return Ok(None) };
    let Some((_, committed)) = find_file(program, top_folder, commit, path)? else { return Ok(None) };
    let mut command = program.reading_command(&["hash-object", "--"]);
    let output = finish_reading(command.arg(path_on_this_computer(&place)?).current_dir(top_folder).stdin(Stdio::null()))?;
    Ok(str::from_utf8(output.trim_ascii()).ok().map(|now| (committed.object, now.to_owned())))
}

/// Returns whether Git has the versions `one` and `other`, each a commit and a path in it, under one id, or `None` when it cannot tell that. A repository
/// inside this one has the id of its commit. Blocks, so it is called on a background thread (AGENTS.md rule 24).
pub(crate) fn are_same_versions(program: &GitProgram, top_folder: &Path, one: (&str, &RepositoryPath), other: (&str, &RepositoryPath)) -> Option<bool> {
    if program.is_missing() || is_no_commit(one.0) || is_no_commit(other.0) {
        return None;
    }
    let mut command = program.reading_command(&["rev-parse"]);
    for (commit, path) in [one, other] {
        command.arg(object_in(commit, &path_from_bytes(path.as_bytes())?));
    }
    let output = finish_reading(command.current_dir(top_folder).stdin(Stdio::null()))
        .inspect_err(|said| tracing::debug!(reason = said.reason(), "Git cannot compare two versions"))
        .ok()?;
    let mut ids = str::from_utf8(&output).ok()?.lines();
    Some(ids.next()? == ids.next()?)
}

/// Returns the name that Git takes for what `commit` has at `path`.
fn object_in(commit: &str, path: &Path) -> OsString {
    let mut object = OsString::from(format!("{commit}:"));
    object.push(path);
    object
}

/// Returns whether `commit` cannot name one, so that Git is not asked about it.
fn is_no_commit(commit: &str) -> bool {
    commit.is_empty() || commit.starts_with('-')
}

/// Returns the id under which Git has what `commit`, or a stage of the index, has at `path`, or `None` when that has nothing there (COMPARE-051). A repository
/// inside this one has the id of its commit. Blocks, so it is called on a background thread (AGENTS.md rule 24).
pub(crate) fn read_id(program: &GitProgram, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Result<Option<String>, GitMessage> {
    if program.is_missing() {
        return Err(message("Git was not found on this computer."));
    }
    if is_no_commit(commit) {
        return Err(message(&format!("{commit} is not a commit.")));
    }
    let mut command = program.reading_command(&["rev-parse", "--verify", "--quiet"]);
    command.arg(object_in(commit, &path_on_this_computer(path)?)).current_dir(top_folder).stdin(Stdio::null());
    let output = command.output().map_err(|error| message(&format!("Git could not be run: {error}")))?;
    let id = str::from_utf8(output.stdout.trim_ascii()).ok().filter(|id| output.status.success() && !id.is_empty());
    // Asked to be quiet, Git says nothing about a name that stands for nothing.
    if id.is_none() && !output.stderr.trim_ascii().is_empty() {
        return Err(GitMessage::from_output(&output.stderr));
    }
    Ok(id.map(str::to_owned))
}

/// Returns the entry of the file `path` in the stage `stage` of the index, or `None` when there is no such file. A repository inside this one is none.
fn find_in_index(program: &GitProgram, top_folder: &Path, stage: IndexStage, path: &RepositoryPath) -> Result<Option<ListedEntry>, GitMessage> {
    let mut command = program.reading_command(&["--literal-pathspecs", "ls-files", "--stage", "-z", "--"]);
    let output = finish_reading(command.arg(path_on_this_computer(path)?).current_dir(top_folder).stdin(Stdio::null()))?;
    let found = output.split(|byte| *byte == 0).find_map(|record| {
        let (metadata, name) = split_at_tab(record)?;
        let mut fields = str::from_utf8(metadata).ok()?.split(' ');
        let (mode, object, number) = (fields.next()?, fields.next()?, fields.next()?);
        let is_wanted = name == path.as_bytes() && stage.name().strip_prefix(':') == Some(number) && mode != REPOSITORY_MODE;
        is_wanted.then(|| object.to_owned())
    });
    let Some(object) = found else { return Ok(None) };
    let size = finish_reading(program.reading_command(&["cat-file", "-s", &object]).current_dir(top_folder).stdin(Stdio::null()))?;
    let size = str::from_utf8(size.trim_ascii()).ok().and_then(|text| text.parse().ok());
    Ok(Some(ListedEntry { name: path.as_bytes().to_vec(), object, is_tree: false, size }))
}

/// Returns the path of the file `path` in the index of the repository at `top_folder` with the spelling that it has there, or `None` when the index has no such
/// file. Where file names ignore letter case, a project can spell it otherwise than Git (COMPARE-080). Blocks, so it is called on a background thread
/// (AGENTS.md rule 24).
///
/// # Errors
///
/// Returns why it cannot be told: Git cannot read the index, or it has several files whose names differ from this one only in letter case.
pub(crate) fn spelled_in_index(program: &GitProgram, top_folder: &Path, path: &RepositoryPath) -> Result<Option<RepositoryPath>, GitMessage> {
    let own_path = path_on_this_computer(path)?;
    let mut command = program.reading_command(&["ls-files", "-z", "--"]);
    // Git ignores the case of ASCII letters alone. So a name with others is looked for in the whole list, which takes longer in a large repository.
    if path.as_bytes().is_ascii() || !ignores_letter_case() {
        let mut wanted = OsString::from(if ignores_letter_case() { ":(top,icase,literal)" } else { ":(top,literal)" });
        wanted.push(own_path);
        command.arg(wanted);
    }
    let output = finish_reading(command.current_dir(top_folder).stdin(Stdio::null()))?;
    let names = output.split(|byte| *byte == 0).map(|name| RepositoryPath::from_bytes(name.to_vec()));
    let mut found: Vec<RepositoryPath> = names.filter(|name| name.is_same_ignoring_case(path)).collect();
    // A file in conflict is there more than once.
    found.dedup();
    if found.contains(path) {
        return Ok(Some(path.clone()));
    }
    if found.len() > 1 {
        return Err(message("The repository has several files whose names differ from this one only in upper and lower case."));
    }
    Ok(found.pop())
}

/// Returns the path of the file `path` in `commit` as the commit or the index spells it, with its entry there, or `None` when there is no such file.
fn find_file(program: &GitProgram, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Result<Option<(RepositoryPath, ListedEntry)>, GitMessage> {
    if let Some(stage) = IndexStage::from_name(commit) {
        let Some(spelled) = spelled_in_index(program, top_folder, path)? else { return Ok(None) };
        return Ok(find_in_index(program, top_folder, stage, &spelled)?.map(|entry| (spelled, entry)));
    }
    if let Some(entry) = stored_file(program, top_folder, commit, path)? {
        return Ok(Some((path.clone(), entry)));
    }
    let Some(spelled) = ignores_letter_case().then(|| resolve_path(program, top_folder, commit, path)).flatten() else { return Ok(None) };
    let entry = stored_file(program, top_folder, commit, &spelled)?;
    Ok(entry.map(|entry| (spelled, entry)))
}

/// Returns the entry of the file spelled exactly `path` in `commit`, or `None` when there is no such file.
fn stored_file(program: &GitProgram, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Result<Option<ListedEntry>, GitMessage> {
    let mut command = program.reading_command(&["--literal-pathspecs", "ls-tree", "-z", "--long", "--full-tree", "--", commit]);
    let output = finish_reading(command.arg(path_on_this_computer(path)?).current_dir(top_folder).stdin(Stdio::null()))?;
    let mut entries = output.split_inclusive(|byte| *byte == 0).filter_map(parse_tree_entry);
    Ok(entries.find(|entry| !entry.is_tree && entry.name == path.as_bytes()))
}
/// Returns when `commit` was made, or `None` when Git does not tell it.
fn commit_date(program: &GitProgram, top_folder: &Path, commit: &str) -> Option<SystemTime> {
    let output = history_read::run(program, top_folder, &["log", "--max-count=1", "--format=%ct", commit, "--"])
        .inspect_err(|error| tracing::debug!(%error, "the date of a commit could not be read"))
        .ok()?;
    let seconds = str::from_utf8(&output).ok()?.trim().parse().ok()?;
    UNIX_EPOCH.checked_add(Duration::from_secs(seconds))
}

/// Returns `path` as a path of this computer.
fn path_on_this_computer(path: &RepositoryPath) -> Result<PathBuf, GitMessage> {
    path_from_bytes(path.as_bytes()).ok_or_else(|| message("This computer has no name for the path of the file."))
}

/// Returns what a checkout would write for the file at `path` in `commit`, or `None` when that is more than `maximum` bytes, of which nothing
/// more is read.
fn read_checked_out(program: &GitProgram, top_folder: &Path, commit: &str, path: &Path, maximum: usize) -> Result<Option<Vec<u8>>, GitMessage> {
    let not_run = |error: io::Error| message(&format!("Git could not be run: {error}"));
    let mut command = program.reading_command(&["cat-file", "--filters"]);
    command.arg(object_in(commit, path)).current_dir(top_folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().map_err(not_run)?;
    let (Some(mut stdout), Some(stderr)) = (child.stdout.take(), child.stderr.take()) else {
        end_child(&mut child);
        return Err(not_run(io::ErrorKind::BrokenPipe.into()));
    };
    let errors = match read_errors(stderr) {
        Ok(errors) => errors,
        Err(error) => {
            end_child(&mut child);
            return Err(not_run(error));
        }
    };
    let mut bytes = Vec::new();
    let limit = u64::try_from(maximum).unwrap_or(u64::MAX).saturating_add(1);
    let read = (&mut stdout).take(limit).read_to_end(&mut bytes);
    drop(stdout);
    if let Err(error) = read {
        end_child(&mut child);
        return Err(message(&format!("What Git printed could not be read: {error}")));
    }
    if bytes.len() > maximum {
        // Nobody waits for the errors, because a filter that still runs would keep them open.
        end_child(&mut child);
        return Ok(None);
    }
    let status = child.wait().map_err(not_run)?;
    if status.success() {
        return Ok(Some(bytes));
    }
    let said = errors.join().unwrap_or_default();
    Err(if said.trim_ascii().is_empty() { message(&format!("Git ended without saying why ({status}).")) } else { GitMessage::from_output(&said) })
}

/// Starts reading what Git and its filters write about errors on a thread of its own, because Git waits when nobody takes it. Only its beginning is kept.
fn read_errors(mut stderr: impl Read + Send + 'static) -> io::Result<JoinHandle<Vec<u8>>> {
    thread::Builder::new().name("git errors".to_owned()).spawn(move || {
        let mut said = Vec::new();
        let limit = u64::try_from(GitMessage::MAXIMUM_LENGTH).unwrap_or(u64::MAX);
        let read = (&mut stderr).take(limit).read_to_end(&mut said).and_then(|_| io::copy(&mut stderr, &mut io::sink()));
        if let Err(error) = read {
            tracing::debug!(%error, "what git said could not be read to its end");
        }
        said
    })
}

/// Returns the message that says `text`.
fn message(text: &str) -> GitMessage {
    GitMessage::from_output(text.as_bytes())
}

/// Returns the path of `path` in `commit` of the repository at `top_folder` with the spelling of the commit's tree, or `None` when there is no such file
/// there (GITLINK-030). Blocks, so it is called on a background thread (AGENTS.md rule 24).
pub(crate) fn resolve_path(program: &GitProgram, top_folder: &Path, commit: &str, path: &RepositoryPath) -> Option<RepositoryPath> {
    if program.is_missing() {
        return None;
    }
    let mut rest = path.as_bytes();
    if rest.is_empty() {
        return None;
    }
    let mut resolved: Vec<u8> = Vec::with_capacity(rest.len());
    let mut tree = commit.to_owned();
    while !rest.is_empty() {
        let (component, after) = split_component(rest)?;
        let wants_tree = !after.is_empty();
        let entry = find_tree_entry(program, top_folder, &tree, component, wants_tree)?;
        if !resolved.is_empty() {
            resolved.push(b'/');
        }
        resolved.extend_from_slice(&entry.name);
        if !wants_tree {
            return Some(RepositoryPath::from_bytes(resolved));
        }
        tree = entry.object;
        rest = after;
    }
    None
}

/// An entry of a tree in a commit, as [`find_tree_entry`] reads it.
#[derive(Debug)]
struct ListedEntry {
    /// Its name within the tree.
    name: Vec<u8>,
    /// The id of the object it names.
    object: String,
    /// Whether it names a folder rather than a file.
    is_tree: bool,
    /// The size in bytes that Git stores, when the listing has it.
    size: Option<u64>,
}

/// Returns the entry of `tree` named `wanted`, preferring the exact spelling and otherwise one that differs only in letter case, or `None` when Git cannot
/// read the tree or it has no such entry of the kind `wants_tree` asks for. Blocks, so it is called on a background thread (AGENTS.md rule 24).
fn find_tree_entry(program: &GitProgram, top_folder: &Path, tree: &str, wanted: &[u8], wants_tree: bool) -> Option<ListedEntry> {
    let mut command = program.reading_command(&["ls-tree", "-z", tree]);
    command.current_dir(top_folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().ok()?;
    let Some(stdout) = child.stdout.take() else {
        end_child(&mut child);
        return None;
    };
    let mut reader = BufReader::new(stdout);
    let mut folded: Option<ListedEntry> = None;
    let mut raw = Vec::new();
    loop {
        raw.clear();
        match reader.read_until(0, &mut raw) {
            Ok(0) => break,
            Ok(_) => {}
            Err(_) => {
                end_child(&mut child);
                return None;
            }
        }
        let Some(entry) = parse_tree_entry(&raw) else { continue };
        if entry.is_tree != wants_tree || !is_same_name_ignoring_case(&entry.name, wanted) {
            continue;
        }
        if entry.name == wanted {
            drop(reader);
            end_child(&mut child);
            return Some(entry);
        }
        if folded.is_none() {
            folded = Some(entry);
        }
    }
    drop(reader);
    let is_success = child.wait().is_ok_and(|status| status.success());
    is_success.then_some(folded).flatten()
}

/// Returns the entry that one record of `ls-tree -z`, also with `--long`, describes, or `None` when it is not one with a name and a known kind.
fn parse_tree_entry(raw: &[u8]) -> Option<ListedEntry> {
    let raw = raw.strip_suffix(&[0])?;
    let (metadata, name) = split_at_tab(raw)?;
    let mut fields = metadata.split(|byte| *byte == b' ');
    fields.next()?;
    let kind = fields.next()?;
    let object = fields.next()?;
    let is_tree = if kind == b"tree" {
        true
    } else if kind == b"blob" {
        false
    } else {
        return None;
    };
    let object = str::from_utf8(object).ok()?.to_owned();
    // The size is padded with spaces at its left.
    let size = fields.find(|field| !field.is_empty()).and_then(|field| str::from_utf8(field).ok()?.parse().ok());
    Some(ListedEntry { name: name.to_vec(), object, is_tree, size })
}

/// Splits a record in which Git lists a file into what stands before the tab and the name behind it.
fn split_at_tab(record: &[u8]) -> Option<(&[u8], &[u8])> {
    let tab = record.iter().position(|byte| *byte == b'\t')?;
    Some((record.get(..tab)?, record.get(tab.saturating_add(1)..)?))
}

/// Splits the first name off `bytes`, which holds a path with slashes between its names.
fn split_component(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let (component, rest) = match bytes.iter().position(|byte| *byte == b'/') {
        Some(index) => (bytes.get(..index)?, bytes.get(index.saturating_add(1)..)?),
        None => (bytes, &[][..]),
    };
    (!component.is_empty()).then_some((component, rest))
}

/// Ends `child`, which is no longer wanted, and reaps it.
fn end_child(child: &mut Child) {
    let _is_ended = child.kill();
    let _status = child.wait();
}

#[cfg(test)]
#[path = "../tests/unit/committed_file.rs"]
mod tests;
