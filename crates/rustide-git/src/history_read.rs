//! Reading the history, the branches, the tags and the files of a commit with the installed Git program (GITBASE access list items 15, 21).

use std::{path::Path, process::Stdio};

use crate::{
    BranchInfo, CommitPerson, CommitSets, GitProgram, HistoryCommit, HistoryReading, HistoryRequest, RefsReading, RepositoryPath, TagInfo,
    commit_date::local_minute_text,
};

/// The fields that `git for-each-ref` prints for each reference, separated by NUL bytes: the whole reference name, the object's id and kind, the
/// peeled object's id, the upstream branch, the symbolic target, whether it is the current one, the author's date, author's name, commit subject
/// and the tag message's first line.
pub(crate) const REFS_FORMAT: &str = "--format=%(refname)%00%(objectname)%00%(objecttype)%00%(*objectname)%00%(upstream:short)%00%(symref)%00%(HEAD)%00%(authordate:unix)%00%(authorname)%00%(subject)%00%(contents:subject)";

/// The fields that `git log` prints for each commit, separated by NUL bytes: whole id, parents, author's name and e-mail address and date, committer's
/// name and e-mail address and date, and the whole message. The dates are the seconds since 1970, which Git writes of every commit (GITBASE-097). Commits are
/// separated by NUL bytes as well, since `git log -z` prints them so, and a message cannot hold one.
pub(crate) const LOG_FORMAT: &str = "--format=%H%x00%P%x00%an%x00%ae%x00%at%x00%cn%x00%ce%x00%ct%x00%B";

/// The field separator of the formats.
const FIELD_SEPARATOR: char = '\0';

/// Reads the branches and the tags of the repository at `top_folder` (GITHISTORY-011, GITBRANCH-071).
pub(crate) fn read_refs(program: &GitProgram, top_folder: &Path) -> Result<RefsReading, String> {
    let output = run(program, top_folder, &["for-each-ref", REFS_FORMAT, "refs/heads", "refs/remotes", "refs/tags"])?;
    Ok(parse_refs(&String::from_utf8_lossy(&output)))
}

/// Returns the branches and tags that `git for-each-ref` printed with [`REFS_FORMAT`].
pub(crate) fn parse_refs(text: &str) -> RefsReading {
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
                date: local_minute_text(date),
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
                date: local_minute_text(date),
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
    reading
}

/// Returns the tags that `git for-each-ref` printed with [`REFS_FORMAT`].
pub(crate) fn parse_tags(text: &str) -> Vec<TagInfo> {
    parse_refs(text).tags
}

/// Reads one page of the history that `request` describes (GITHISTORY-037).
pub(crate) fn read_history(program: &GitProgram, top_folder: &Path, request: &HistoryRequest) -> Result<HistoryReading, String> {
    let skip = format!("--skip={}", request.skip);
    let maximum = request.count.saturating_add(1);
    let max_count = format!("--max-count={maximum}");
    let pathspec = request.path.as_ref().map(pathspec_for);
    let mut arguments: Vec<&str> = vec!["log", "-z", "--topo-order", LOG_FORMAT, &skip, &max_count];
    if request.first_parent_only {
        arguments.push("--first-parent");
    }
    arguments.extend(request.refs.iter().map(String::as_str));
    arguments.push("--");
    if let Some(pathspec) = pathspec.as_deref() {
        arguments.push(pathspec);
    }
    if request.refs.is_empty() {
        return Ok(HistoryReading::default());
    }
    let output = run(program, top_folder, &arguments)?;
    let text = String::from_utf8_lossy(&output);
    let mut commits = parse_commits(&text);
    let has_more = commits.len() > request.count;
    commits.truncate(request.count);
    Ok(HistoryReading { commits, has_more })
}

/// Returns the path expression for `git log` that names exactly the file `path` (GITCHANGES-083).
///
/// A path that is valid text is passed literally, so that no character in it is read as a pattern. One that is not is matched with a glob that stands for
/// each byte that cannot be written in a command line argument.
fn pathspec_for(path: &RepositoryPath) -> String {
    let bytes = path.as_bytes();
    if let Ok(text) = str::from_utf8(bytes) {
        return format!(":(literal){text}");
    }
    let mut pattern = String::from(":(glob)");
    let mut position = 0_usize;
    while position < bytes.len() {
        let rest = bytes.get(position..).unwrap_or_default();
        match str::from_utf8(rest) {
            Ok(text) => {
                push_glob_literal(&mut pattern, text);
                break;
            }
            Err(error) => {
                let valid_length = error.valid_up_to();
                let valid_end = position.saturating_add(valid_length);
                if let Some(text) = bytes.get(position..valid_end).and_then(|chunk| str::from_utf8(chunk).ok()) {
                    push_glob_literal(&mut pattern, text);
                }
                let invalid_length = error.error_len().unwrap_or_else(|| bytes.len().saturating_sub(valid_end)).max(1);
                let invalid_end = valid_end.saturating_add(invalid_length).min(bytes.len());
                for _ in valid_end..invalid_end {
                    pattern.push('?');
                }
                position = invalid_end;
            }
        }
    }
    pattern
}

/// Appends `text` to a glob `pattern`, escaping the characters that the glob would take for patterns.
fn push_glob_literal(pattern: &mut String, text: &str) {
    for character in text.chars() {
        if matches!(character, '*' | '?' | '[' | ']' | '\\') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
}

/// Returns the commits that `git log -z` printed with [`LOG_FORMAT`].
pub(crate) fn parse_commits(text: &str) -> Vec<HistoryCommit> {
    let mut fields = text.split(FIELD_SEPARATOR);
    let mut commits = Vec::new();
    while let Some(id) = fields.next() {
        if id.is_empty() {
            break;
        }
        let (
            Some(parents),
            Some(author_name),
            Some(author_email),
            Some(author_date),
            Some(committer_name),
            Some(committer_email),
            Some(committer_date),
            Some(message),
        ) = (fields.next(), fields.next(), fields.next(), fields.next(), fields.next(), fields.next(), fields.next(), fields.next())
        else {
            break;
        };
        commits.push(HistoryCommit {
            id: id.to_owned(),
            parents: parents.split_whitespace().map(str::to_owned).collect(),
            message: message.trim_end_matches(['\n', '\r']).to_owned(),
            author: CommitPerson { name: author_name.to_owned(), email: author_email.to_owned() },
            committer: CommitPerson { name: committer_name.to_owned(), email: committer_email.to_owned() },
            author_date: local_minute_text(author_date),
            committer_date: local_minute_text(committer_date),
            is_outgoing: false,
            is_incoming: false,
        });
    }
    commits
}

/// Reads which commits the references `refs` have that no branch of the server has, and which commits the branch on the server that the local references
/// follow has that `refs` do not (GITHISTORY-032). A repository without a remote has none of either, and a reference that follows no branch on the server
/// has no incoming commits.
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
    // The dashes end the names of commits: a file can be called like one.
    outgoing_arguments.extend(["--not", "--remotes", "--"]);
    let outgoing = lines(&run(program, top_folder, &outgoing_arguments)?);
    let incoming = read_incoming(program, top_folder, refs)?;
    Ok(CommitSets { outgoing, incoming })
}

/// Returns the commits that the server branches that the local references in `refs` follow have and that `refs` do not.
fn read_incoming(program: &GitProgram, top_folder: &Path, refs: &[String]) -> Result<Vec<String>, String> {
    let mut upstream_arguments: Vec<&str> = vec!["for-each-ref", "--format=%(upstream)"];
    upstream_arguments.extend(refs.iter().filter(|reference| reference.starts_with("refs/heads/")).map(String::as_str));
    if upstream_arguments.len() <= 2 {
        return Ok(Vec::new());
    }
    let output = run(program, top_folder, &upstream_arguments)?;
    let upstream_refs: Vec<String> = String::from_utf8_lossy(&output).lines().map(str::trim).filter(|line| !line.is_empty()).map(str::to_owned).collect();
    if upstream_refs.is_empty() {
        return Ok(Vec::new());
    }
    let mut incoming_arguments: Vec<&str> = vec!["rev-list"];
    incoming_arguments.extend(upstream_refs.iter().map(String::as_str));
    incoming_arguments.push("--not");
    incoming_arguments.extend(refs.iter().map(String::as_str));
    incoming_arguments.push("--");
    Ok(lines(&run(program, top_folder, &incoming_arguments)?))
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
    let output = run(program, top_folder, &["rev-list", "--count", &range, "--"])?;
    parse_count(&output)
}

/// Counts the commits of the commit that is checked out that are on no branch and no branch of the server (GITBRANCH-033).
pub(crate) fn count_commits_on_no_branch(program: &GitProgram, top_folder: &Path) -> Result<u64, String> {
    let output = run(program, top_folder, &["rev-list", "--count", "HEAD", "--not", "--branches", "--remotes", "--"])?;
    parse_count(&output)
}

/// Reads the files in which the commit `before` and the one that is checked out differ, or all files of the latter without one (DIAG-016). Git compares the ids
/// of folders and files, so what is the same costs nothing, and what is in a file is never read. What another repository inside this one has checked out is
/// left out.
pub(crate) fn read_files_changed_since(program: &GitProgram, top_folder: &Path, before: Option<&str>) -> Result<Vec<RepositoryPath>, String> {
    let output = match before {
        Some(commit) if commit.is_empty() || commit.starts_with('-') => return Err(format!("{commit} is not a commit.")),
        Some(commit) => run(program, top_folder, &["diff-tree", "-r", "-z", "--name-only", "--no-renames", "--ignore-submodules=all", commit, "HEAD", "--"])?,
        None => run(program, top_folder, &["ls-tree", "-r", "-z", "--name-only", "--full-tree", "HEAD"])?,
    };
    Ok(output.split(|byte| *byte == 0).filter(|path| !path.is_empty()).map(|path| RepositoryPath::from_bytes(path.to_vec())).collect())
}

/// Parses the number that `git rev-list --count` printed.
fn parse_count(output: &[u8]) -> Result<u64, String> {
    let text = String::from_utf8_lossy(output);
    text.trim().parse::<u64>().map_err(|_| format!("Git did not print a number of commits: {}", text.trim()))
}

/// Runs `program` with `arguments` in `top_folder`, reading only, and returns what it printed, or what it said when it did not succeed.
pub(crate) fn run(program: &GitProgram, top_folder: &Path, arguments: &[&str]) -> Result<Vec<u8>, String> {
    if program.is_missing() {
        return Err("Git could not be run: program not found".to_owned());
    }
    let mut command = program.reading_command(arguments);
    command.current_dir(top_folder).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let output = command.output().map_err(|error| format!("Git could not be run: {error}"))?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if message.is_empty() { Err(format!("Git ended without saying why ({}).", output.status)) } else { Err(message) }
}
