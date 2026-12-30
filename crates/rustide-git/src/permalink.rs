//! Copy Permalink: the address of lines of a file at the hosting service, for the commit that is checked out (GITLINK-047). The address is only put together;
//! nothing is sent to any server.

use std::{fmt::Write as _, ops::Range, rc::Rc};

use gpui::{App, ClipboardItem, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId};
use rustide_editor_view::{AGENT_OPERATION_NOTE, TextInUse};
use rustide_text::{ComparedSide, LineIndex, TextComparison};
use rustide_user_interface::{CommandDispatcher, copy_to_clipboard};

use crate::{
    GitService, Remote, RepositoryPath,
    git_service::set_check,
    range_commands::{ComparedRange, NOT_COMMITTED},
};

/// Copies the address of the selected lines.
pub(crate) const COPY_PERMALINK: CommandId = CommandId::new("git.copy-permalink");

/// Why there is no address.
const NO_SERVICE: &str = "The repository has no remote at a hosting service whose addresses are known.";

/// A hosting service, by the form of its addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HostingService {
    /// The form of GitHub.
    GitHub,
    /// The form of GitLab.
    GitLab,
    /// The form of Bitbucket.
    Bitbucket,
    /// The form of Azure DevOps.
    AzureDevOps,
}

impl HostingService {
    /// Returns the service at `host`, which is in small letters, or `None` when it is not known.
    fn of(host: &str) -> Option<Self> {
        if host == "dev.azure.com" || host == "ssh.dev.azure.com" || host.ends_with(".visualstudio.com") {
            return Some(Self::AzureDevOps);
        }
        // A Bitbucket server of one's own has other addresses.
        if web_host(host) == "bitbucket.org" {
            return Some(Self::Bitbucket);
        }
        // A host that only has the name of a service inside one of its own names can be anything.
        let is_called = |name: &str| host.split('.').any(|part| part == name);
        [("github", Self::GitHub), ("gitlab", Self::GitLab)].into_iter().find_map(|(name, service)| is_called(name).then_some(service))
    }

    /// Returns the page of the repository at `host` with the path `repository`, or `None` when that is no path of one.
    fn page(self, host: &str, repository: &str) -> Option<String> {
        let parts: Vec<&str> = repository.split('/').collect();
        if parts.iter().any(|part| part.is_empty()) {
            return None;
        }
        if self != Self::AzureDevOps {
            return (parts.len() >= 2).then(|| format!("https://{}/{}", web_host(host), repository.strip_suffix(".git").unwrap_or(repository)));
        }
        if let ["v3", organization, project, name] = parts.as_slice() {
            // The form over SSH, which is the same for both hosts.
            return Some(format!("https://dev.azure.com/{organization}/{project}/_git/{name}"));
        }
        let has_name = parts.iter().position(|part| *part == "_git").is_some_and(|place| place.saturating_add(2) == parts.len());
        has_name.then(|| format!("https://{host}/{repository}"))
    }

    /// Returns the address below `page` of the file `path`, which is escaped, in `commit`, with the first and the last of its lines, counted from 1.
    fn address(self, page: &str, commit: &str, path: &str, lines: Option<(usize, usize)>) -> String {
        let is_one = lines.is_some_and(|(first, last)| first == last);
        let (base, marks) = match self {
            Self::GitHub => (format!("{page}/blob/{commit}/{path}"), ["#L", "-L"]),
            Self::GitLab => (format!("{page}/-/blob/{commit}/{path}"), ["#L", "-"]),
            Self::Bitbucket => (format!("{page}/src/{commit}/{path}"), ["#lines-", ":"]),
            Self::AzureDevOps => {
                let file = format!("{page}?path=/{path}&version=GC{commit}");
                // The marked text ends before the first column of the line below.
                return lines.map_or_else(
                    || file.clone(),
                    |(first, last)| format!("{file}&line={first}&lineEnd={}&lineStartColumn=1&lineEndColumn=1", last.saturating_add(1)),
                );
            }
        };
        let [before_first, before_last] = marks;
        match lines {
            None => base,
            Some((first, _)) if is_one => format!("{base}{before_first}{first}"),
            Some((first, last)) => format!("{base}{before_first}{first}{before_last}{last}"),
        }
    }
}

/// Returns the host of the pages for `host`, which can be the one that only takes SSH over the port of web pages.
fn web_host(host: &str) -> &str {
    match host {
        "ssh.github.com" => "github.com",
        "altssh.gitlab.com" => "gitlab.com",
        "altssh.bitbucket.org" => "bitbucket.org",
        _ => host,
    }
}

/// Returns the address of `lines` of the file `path` in `commit`, in the repository whose address stands for `page` ([`Remote::web_page_url`]), or `None` when
/// the hosting service is not known.
fn permalink(page: &str, commit: &str, path: &RepositoryPath, lines: Option<&Range<LineIndex>>) -> Option<String> {
    // What is left of an address with a user name or a password in an unusual place must not get into the link.
    if page.contains(['@', '?', '#']) || page.contains(cannot_stand_in_address) {
        return None;
    }
    let (host, repository) = page.strip_prefix("https://")?.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let (name, port) = host.split_once(':').unwrap_or((&host, ""));
    // A host with something escaped is another one than it seems to be.
    if name.contains('%') || !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let service = HostingService::of(name)?;
    let shown_page = service.page(&host, repository.trim_matches('/'))?;
    let shown = lines.filter(|range| range.start < range.end).map(|range| (range.start.get().saturating_add(1), range.end.get()));
    Some(service.address(&shown_page, commit, &escaped(path.as_bytes()), shown))
}

/// Returns whether `character` can only stand in an address when it is escaped, so that it could end a link or begin something else where one is pasted.
fn cannot_stand_in_address(character: char) -> bool {
    !character.is_ascii_graphic() || "\"<>\\^`{|}".contains(character)
}

/// Returns `path` with everything escaped that has a meaning in an address or cannot stand in one, but for the slashes between the folders.
fn escaped(path: &[u8]) -> String {
    let mut text = String::with_capacity(path.len());
    for byte in path {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(byte) {
            text.push(char::from(*byte));
        } else {
            // Writing to a string cannot fail.
            let _is_written = write!(text, "%{byte:02X}").is_ok();
        }
    }
    text
}

/// Returns the lines that the left text of `comparison`, which is that of the commit, has for `lines` of the right one. Lines that were added are left out;
/// when all of them were, there are none.
fn committed_lines(comparison: &TextComparison, lines: &Range<LineIndex>) -> Option<Range<LineIndex>> {
    let (first, end) = (lines.start.get(), lines.end.get());
    let mut found: Option<(usize, usize)> = None;
    let mut add = |start: usize, stop: usize| {
        if start < stop {
            found = Some(found.map_or((start, stop), |(known_start, known_stop)| (known_start.min(start), known_stop.max(stop))));
        }
    };
    let counts = [ComparedSide::Left, ComparedSide::Right].map(|side| LineIndex::new(comparison.text(side).line_count()));
    let [left_count, right_count] = counts;
    let differences = (0..comparison.difference_count()).filter_map(|index| comparison.difference(index)).map(|known| (known.left_lines, known.right_lines));
    let (mut left_line, mut right_line) = (0_usize, 0_usize);
    for (left, right) in differences.chain([(left_count..left_count, right_count..right_count)]) {
        // The equal lines above the difference.
        let start = first.max(right_line);
        let stop = end.min(right.start.get());
        let to_left = |line: usize| line.saturating_sub(right_line).saturating_add(left_line);
        if start < stop {
            add(to_left(start), to_left(stop));
        }
        if first < right.end.get() && right.start.get() < end {
            add(left.start.get(), left.end.get());
        }
        (left_line, right_line) = (left.end.get(), right.end.get());
    }
    found.map(|(start, stop)| LineIndex::new(start)..LineIndex::new(stop))
}

/// Registers Copy Permalink, which acts with `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when it is already registered.
pub(crate) fn register_copy_permalink(app: &mut App, service: &Entity<GitService>) -> Result<(), CommandError> {
    let command = Command::new(COPY_PERMALINK, "Copy Permalink").with_agent_access(AgentAccess::Harmless).with_result_note(AGENT_OPERATION_NOTE);
    let copying = service.downgrade();
    let run = move |_: &CommandArguments, run_app: &mut App| {
        let running = copying.upgrade().ok_or("The Git service has ended.")?;
        running.update(run_app, |git, context| git.copy_permalink(context))
    };
    CommandDispatcher::register_maybe_starting(app, command, Rc::new(run))?;
    set_check(app, COPY_PERMALINK, service, |git, check_app| git.check_permalink(check_app).map(drop));
    Ok(())
}

impl GitService {
    /// Returns the document that has the keyboard, the lines of it that are meant, and the page of its repository.
    ///
    /// # Errors
    ///
    /// Returns why there is no address for them.
    fn check_permalink(&self, app: &App) -> Result<(TextInUse, Range<LineIndex>, String), String> {
        let (text, path) = Self::document_in_use(app)?;
        // Of several carets the main one counts.
        let caret_line = || text.caret_line(app).map(|line| line..LineIndex::new(line.get().saturating_add(1)));
        let lines = text.lines(app).or_else(caret_line).ok_or_else(|| "The text is not loaded yet.".to_owned())?;
        let remote = self.state().usable_snapshot()?.chosen_fetch_remote();
        let page = remote.and_then(Remote::web_page_url).ok_or_else(|| NO_SERVICE.to_owned())?;
        let (_, wanted) = self.wanted_comparison(Some(&path), app)?;
        if !wanted.has_both_versions() {
            return Err(NOT_COMMITTED.to_owned());
        }
        permalink(&page, &wanted.commit, &wanted.committed_place, None).ok_or_else(|| NO_SERVICE.to_owned())?;
        Ok((text, lines, page))
    }

    /// Puts the address of the selected lines on the clipboard, once it is known which lines of the commit they are.
    ///
    /// # Errors
    ///
    /// Returns why there is none.
    fn copy_permalink(&self, context: &mut Context<'_, Self>) -> Result<Option<u64>, String> {
        let (text, lines, page) = self.check_permalink(context)?;
        let copy = move |git: &mut Self, range: ComparedRange, copy_context: &mut Context<'_, Self>| {
            git.check_same_commit(&range, "copied")?;
            let shown = committed_lines(&range.comparison, &range.lines);
            let link = permalink(&page, &range.wanted.commit, &range.wanted.committed_place, shown.as_ref()).ok_or_else(|| NO_SERVICE.to_owned())?;
            copy_to_clipboard(ClipboardItem::new_string(link), copy_context);
            Ok(())
        };
        self.compare_range((text, lines), copy, context)
    }
}

#[cfg(test)]
#[path = "../tests/unit/permalink.rs"]
mod tests;
