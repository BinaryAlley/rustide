//! Reading the history, the branches, the tags and the files of a commit with the installed Git program (GITBASE access list items 15, 21).

use std::{path::Path, process::Stdio};

use crate::{BranchInfo, CommitPerson, CommitSets, GitProgram, HistoryCommit, HistoryReading, HistoryRequest, RefsReading, TagInfo};

/// The fields that `git for-each-ref` prints for each reference, separated by NUL bytes: the whole reference name, the object's id and kind, the
/// peeled object's id, the upstream branch, the symbolic target, whether it is the current one, the author's date, author's name, commit subject
/// and the tag message's first line.
const REFS_FORMAT: &str = "--format=%(refname)%00%(objectname)%00%(objecttype)%00%(*objectname)%00%(upstream:short)%00%(symref)%00%(HEAD)%00%(authordate:format-local:%Y-%m-%d %H:%M)%00%(authorname)%00%(subject)%00%(contents:subject)";

/// The fields that `git log` prints for each commit, separated by NUL bytes and preceded by a record separator: whole id, parents, author's name
/// and e-mail address and date, committer's name and e-mail address and date, and the whole message.
const LOG_FORMAT: &str = "--format=%x1e%H%x00%P%x00%an%x00%ae%x00%ad%x00%cn%x00%ce%x00%cd%x00%B";

/// The record separator that [`LOG_FORMAT`] puts before each commit.
const RECORD_SEPARATOR: char = '\u{1e}';

/// The field separator of the formats.
const FIELD_SEPARATOR: char = '\0';

/// Reads the branches and the tags of the repository at `top_folder` (GITHISTORY-011, GITBRANCH-071).
pub(crate) fn read_refs(program: &GitProgram, top_folder: &Path) -> Result<RefsReading, String> {
    let output = run(program, top_folder, &["for-each-ref", REFS_FORMAT, "refs/heads", "refs/remotes", "refs/tags"])?;
    let text = String::from_utf8_lossy(&output);
    let mut reading = RefsReading::default();
    for line in text.lines() {
        if line.is_empty() {
            continue;
        }
        let fields: Vec<&str> = line.split(FIELD_SEPARATOR).collect();
        let Some([ref_name, object_name, object_type, peeled_name, upstream, symref, head, date, author, subject, message]) = fields.get(..11) else {
            continue;
        };
        // What stands for another branch, such as `origin/HEAD`, is no branch of its own.
        if !symref.is_empty() {
            continue;
        }
        if let Some(name) = ref_name.strip_prefix("refs/heads/") {
            reading.branches.push(BranchInfo {
                name: name.to_owned(),
                is_remote: false,
                is_current: *head == "*",
                commit: (*object_name).to_owned(),
                subject: (*subject).to_owned(),
                author: (*author).to_owned(),
                date: (*date).to_owned(),
                upstream: (!upstream.is_empty()).then(|| (*upstream).to_owned()),
                outgoing: None,
                incoming: None,
            });
        } else if let Some(name) = ref_name.strip_prefix("refs/remotes/") {
            reading.branches.push(BranchInfo {
                name: name.to_owned(),
                is_remote: true,
                is_current: false,
                commit: (*object_name).to_owned(),
                subject: (*subject).to_owned(),
                author: (*author).to_owned(),
                date: (*date).to_owned(),
                upstream: None,
                outgoing: None,
                incoming: None,
            });
        } else if let Some(name) = ref_name.strip_prefix("refs/tags/") {
            let commit = if *object_type == "tag" && !peeled_name.is_empty() { (*peeled_name).to_owned() } else { (*object_name).to_owned() };
            reading.tags.push(TagInfo { name: name.to_owned(), commit, message: (*message).to_owned() });
        }
    }
    reading.branches.sort_by(|one, other| {
        one.is_remote.cmp(&other.is_remote).then_with(|| one.name.to_lowercase().cmp(&other.name.to_lowercase())).then_with(|| one.name.cmp(&other.name))
    });
    reading.tags.sort_by(|one, other| one.name.to_lowercase().cmp(&other.name.to_lowercase()).then_with(|| one.name.cmp(&other.name)));
    Ok(reading)
}

/// Reads one page of the history that `request` describes (GITHISTORY-037).
pub(crate) fn read_history(program: &GitProgram, top_folder: &Path, request: &HistoryRequest) -> Result<HistoryReading, String> {
    let skip = format!("--skip={}", request.skip);
    let maximum = request.count.saturating_add(1);
    let max_count = format!("--max-count={maximum}");
    let mut arguments: Vec<&str> = vec!["log", "--topo-order", "--date=format-local:%Y-%m-%d %H:%M", LOG_FORMAT, &skip, &max_count];
    if request.first_parent_only {
        arguments.push("--first-parent");
    }
    arguments.extend(request.refs.iter().map(String::as_str));
    arguments.push("--");
    if let Some(path) = &request.path {
        arguments.push(path.as_str());
    }
    if request.refs.is_empty() {
        return Ok(HistoryReading::default());
    }
    let output = run(program, top_folder, &arguments)?;
    let text = String::from_utf8_lossy(&output);
    let mut commits: Vec<HistoryCommit> = text
        .split(RECORD_SEPARATOR)
        .filter(|record| !record.is_empty())
        .filter_map(|record| parse_commit(record.strip_suffix('\n').unwrap_or(record)))
        .collect();
    let has_more = commits.len() > request.count;
    commits.truncate(request.count);
    Ok(HistoryReading { commits, has_more })
}

/// Parses one record of [`LOG_FORMAT`] into a commit, or returns `None` when it is malformed.
fn parse_commit(record: &str) -> Option<HistoryCommit> {
    let mut fields = record.splitn(9, FIELD_SEPARATOR);
    let id = fields.next()?.to_owned();
    if id.is_empty() {
        return None;
    }
    let parents: Vec<String> = fields.next()?.split_whitespace().map(str::to_owned).collect();
    let author_name = fields.next()?.to_owned();
    let author_email = fields.next()?.to_owned();
    let author_date = fields.next()?.to_owned();
    let committer_name = fields.next()?.to_owned();
    let committer_email = fields.next()?.to_owned();
    let committer_date = fields.next()?.to_owned();
    let message = fields.next()?.trim_end_matches(['\n', '\r']).to_owned();
    Some(HistoryCommit {
        id,
        parents,
        message,
        author: CommitPerson { name: author_name, email: author_email },
        committer: CommitPerson { name: committer_name, email: committer_email },
        author_date,
        committer_date,
        is_outgoing: false,
        is_incoming: false,
    })
}

/// Reads which commits the references `refs` have that no branch of the server has, and which commits the branches of the server have that `refs`
/// do not (GITHISTORY-032). A repository without a remote has none of either.
pub(crate) fn read_commit_sets(program: &GitProgram, top_folder: &Path, refs: &[String]) -> Result<CommitSets, String> {
    if refs.is_empty() {
        return Ok(CommitSets::default());
    }
    let remotes = run(program, top_folder, &["remote"])?;
    if String::from_utf8_lossy(&remotes).trim().is_empty() {
        return Ok(CommitSets::default());
    }
    let mut outgoing_arguments: Vec<&str> = vec!["rev-list"];
    outgoing_arguments.extend(refs.iter().map(String::as_str));
    outgoing_arguments.extend(["--not", "--remotes"]);
    let outgoing = lines(&run(program, top_folder, &outgoing_arguments)?);
    let mut incoming_arguments: Vec<&str> = vec!["rev-list", "--remotes", "--not"];
    incoming_arguments.extend(refs.iter().map(String::as_str));
    let incoming = lines(&run(program, top_folder, &incoming_arguments)?);
    Ok(CommitSets { outgoing, incoming })
}

/// Returns the nonempty lines of `output` as strings.
fn lines(output: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(output).lines().filter(|line| !line.is_empty()).map(str::to_owned).collect()
}

/// Counts the commits that `descendant` has and `ancestor` does not (GITHISTORY-061).
pub(crate) fn count_commits_between(program: &GitProgram, top_folder: &Path, ancestor: &str, descendant: &str) -> Result<u64, String> {
    if ancestor.trim().is_empty() || descendant.trim().is_empty() {
        return Ok(0);
    }
    if ancestor.trim().starts_with('-') || descendant.trim().starts_with('-') {
        return Err("A commit cannot start with a dash.".to_owned());
    }
    let range = format!("{}..{}", ancestor.trim(), descendant.trim());
    let output = run(program, top_folder, &["rev-list", "--count", &range])?;
    parse_count(&output)
}

/// Counts the commits of the commit that is checked out that are on no branch and no branch of the server (GITBRANCH-033).
pub(crate) fn count_commits_on_no_branch(program: &GitProgram, top_folder: &Path) -> Result<u64, String> {
    let output = run(program, top_folder, &["rev-list", "--count", "HEAD", "--not", "--branches", "--remotes"])?;
    parse_count(&output)
}

/// Parses the number that `git rev-list --count` printed.
fn parse_count(output: &[u8]) -> Result<u64, String> {
    let text = String::from_utf8_lossy(output);
    text.trim().parse::<u64>().map_err(|_| format!("Git did not print a number of commits: {}", text.trim()))
}

/// Runs `program` with `arguments` in `top_folder`, reading only, and returns what it printed, or what it said when it did not succeed.
fn run(program: &GitProgram, top_folder: &Path, arguments: &[&str]) -> Result<Vec<u8>, String> {
    let mut command = program.reading_command(arguments);
    command.current_dir(top_folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let output = command.output().map_err(|error| format!("Git could not be run: {error}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if message.is_empty() { Err(format!("Git ended without saying why ({}).", output.status)) } else { Err(message) }
}
