//! What the note beside a block of lines tells and offers: its tooltip and its menu (GITLINK-043, GITLINK-045, COMPARE-089).

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use rustide_commands::{MenuCommandRow, MenuItem};
use rustide_editor_view::MAXIMUM_COMPARED_BYTES;
use rustide_text::{EncodingDetection, TextComparison, TextDifference, TextSnapshot, TextVersion, WhiteSpaceAtEnds};
use rustide_user_interface::{FileAccess, local_time_text};

use crate::{
    AnnotatedLines, HistoryCommit, RepositoryPath, RepositoryReader,
    changes_commands::{ANNOTATE_VERSION, COMPARE_WITH_PREVIOUS, VIEW_FILE_HISTORY},
    changes_rows::{absolute_os_path, absolute_path_text},
    compare_commands::may_read,
    compared_commits_access::Asker,
    history_commands::OPEN_COMMIT_DETAILS_IN_TAB,
    reading_guard::ReadingGuard,
};

/// How many characters of a message the tooltip shows.
const MESSAGE_CHARACTERS: usize = 2_000;

/// How many lines of a message the tooltip shows.
const MESSAGE_LINES: usize = 30;

/// What it takes to ask Git about the repository of a tab.
#[derive(Clone)]
pub(crate) struct AnnotatedRepository {
    /// What reads the repository.
    pub(crate) reader: Arc<dyn RepositoryReader>,
    /// What decides whether Git may read in it.
    pub(crate) guard: Arc<ReadingGuard>,
    /// The repository's top folder.
    pub(crate) top_folder: PathBuf,
    /// How the encodings are found.
    pub(crate) detection: EncodingDetection,
}

/// What the tooltip says of a block that Git still has to be asked for.
#[derive(Debug)]
pub(crate) struct BlockDetails {
    /// The commit with its whole message.
    commit: HistoryCommit,
    /// Whether the version before has no lines in the place of the block's, or `None` when nobody can say.
    are_added: Option<bool>,
    /// Whether everything was looked at, and not only what is open to an agent.
    pub(crate) is_whole: bool,
}

/// Reads the [`BlockDetails`] of a block.
pub(crate) struct DetailsReading {
    /// The repository.
    pub(crate) repository: AnnotatedRepository,
    /// The block.
    pub(crate) block: CommittedBlock,
    /// What the one may do who wants them.
    pub(crate) access: FileAccess,
}

/// The committed lines of a block.
#[derive(Debug, Clone)]
pub(crate) struct CommittedBlock {
    /// What Git said of the first of them.
    pub(crate) told: Arc<AnnotatedLines>,
    /// Where they are in the version of the commit, from 0.
    pub(crate) original_lines: Range<usize>,
}

/// A block of the shown text with what is known of it.
pub(crate) struct ShownBlock<'tab> {
    /// Its lines in the tab, from 0.
    pub(crate) lines: Range<usize>,
    /// What Git said of them, or `None` for lines that are not committed.
    pub(crate) committed: Option<CommittedBlock>,
    /// What else was read of them, if that is there.
    pub(crate) details: Option<&'tab BlockDetails>,
    /// The repository's top folder.
    pub(crate) top_folder: &'tab Path,
    /// The path of the tab's file in the repository.
    pub(crate) place: &'tab RepositoryPath,
    /// Whether this repository is the one that is shown now, whose history can be seen.
    pub(crate) is_repository_shown: bool,
}

impl DetailsReading {
    /// Reads them. Blocks, so it is called on a background thread (AGENTS.md rule 24). The texts are read only when both paths of the file are open to the one
    /// who asks, which is looked up first (GITBASE-098).
    ///
    /// # Errors
    ///
    /// Returns in a sentence why the commit cannot be read.
    pub(crate) fn read(&self) -> Result<BlockDetails, String> {
        may_read(&self.repository.guard, &self.repository.top_folder)?;
        let commit = self.repository.reader.find_commit(&self.repository.top_folder, &self.block.told.commit.id)?;
        let is_whole = self.access.is_unrestricted() || self.block.paths().all(|path| self.is_open(path));
        let are_added = if is_whole { self.are_added() } else { None };
        Ok(BlockDetails { commit, are_added, is_whole })
    }

    /// Returns whether the one who asks may use the file at `path`, wherever that leads.
    fn is_open(&self, path: &RepositoryPath) -> bool {
        absolute_os_path(&self.repository.top_folder, path).is_some_and(|named| self.access.check(&named, None).is_ok() && self.access.follow(&named).is_ok())
    }

    /// Returns whether the version before has no lines in the place of the block's, or `None` when nobody can say.
    fn are_added(&self) -> Option<bool> {
        let told = &self.block.told;
        let Some(previous) = &told.previous else { return (!told.commit.is_history_cut_off).then_some(true) };
        let read = |commit: &str, path: &RepositoryPath| {
            let AnnotatedRepository { reader, top_folder, detection, .. } = &self.repository;
            reader
                .read_stored_text(top_folder, commit, path, *detection, MAXIMUM_COMPARED_BYTES)
                .inspect_err(|reason| tracing::debug!(reason, "a version of a file with notes cannot be compared"))
                .ok()
                .filter(|stored| !has_lone_return(&stored.text))
        };
        let (before, after) = (read(&previous.commit, &previous.path)?, read(&told.commit.id, &told.path)?);
        have_nothing_in_their_place(&before.text, &after.text, &self.block.original_lines)
    }
}

impl CommittedBlock {
    /// Returns the paths that the file has in the commit and in the version before.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &RepositoryPath> {
        [Some(&self.told.path), self.told.previous.as_ref().map(|previous| &previous.path)].into_iter().flatten()
    }
}

impl ShownBlock<'_> {
    /// Returns what the tooltip says to `asker`, who gets a path only when it is open to them (GITLINK-045).
    pub(crate) fn tooltip(&self, asker: Asker<'_>) -> String {
        let numbers = shown_numbers(&self.lines);
        let mut told = Vec::new();
        let path = if let Some(block) = &self.committed {
            told.extend(self.commit_lines(block));
            told.push(format!("{}: {numbers}", self.change_word(block, asker)));
            &block.told.path
        } else {
            told.push(format!("Not committed: {numbers}"));
            self.place
        };
        if asker.access.is_unrestricted() || asker.check_named(self.top_folder).is_ok() {
            told.push(format!("Repository: {}", self.top_folder.display()));
        }
        if is_told(path, self.top_folder, asker) {
            told.push(format!("File: {}", path.to_shown_text()));
        }
        if let Some(block) = &self.committed {
            let message = self.details.map_or(&block.told.commit.summary, |details| &details.commit.message);
            told.extend([String::new(), limited(message)]);
        }
        told.join("\n")
    }

    /// Returns the rows of the menu for `asker`. A row that would name a path that is closed to them is disabled, without
    /// the path. The details of the commit can be opened without one.
    pub(crate) fn menu(&self, asker: Asker<'_>) -> Vec<MenuItem> {
        let history = MenuCommandRow::new(VIEW_FILE_HISTORY).with_argument("path", &absolute_path_text(self.top_folder, Some(self.place)));
        let details = MenuCommandRow::new(OPEN_COMMIT_DETAILS_IN_TAB).with_label("View Commit Details");
        let [mut compare, mut annotate] = [COMPARE_WITH_PREVIOUS, ANNOTATE_VERSION].map(MenuCommandRow::new);
        let mut details = match &self.committed {
            Some(block) => details.with_argument("commit", &block.told.commit.id),
            None => details.available_when(false),
        };
        if let Some(block) = self.committed.as_ref().filter(|block| can_name(&block.told.path, self.top_folder, asker)) {
            details = details.with_argument("path", &block.told.path.to_text());
            let path = absolute_path_text(self.top_folder, Some(&block.told.path));
            let of_version = |row: MenuCommandRow| row.with_argument("path", &path).with_argument("commit", &block.told.commit.id);
            let line = block.original_lines.start.saturating_add(1).to_string();
            compare = of_version(compare).with_argument("line", &line).available_when(self.has_version_before(block));
            // Git takes the name of the file as text, so it cannot be asked about another one (GITLINK-043).
            annotate = of_version(annotate).available_when(str::from_utf8(block.told.path.as_bytes()).is_ok());
        } else {
            compare = compare.available_when(false);
            annotate = annotate.available_when(false);
        }
        vec![
            MenuItem::CommandRow(details),
            MenuItem::Separator,
            MenuItem::CommandRow(history.with_label("View History").available_when(self.is_repository_shown)),
            MenuItem::CommandRow(compare.with_label("Compare with Previous...")),
            MenuItem::CommandRow(annotate.with_label("Annotate This Version")),
        ]
    }

    /// Returns what the tooltip says of the commit of `block`, as far as it is known by now.
    fn commit_lines(&self, block: &CommittedBlock) -> Vec<String> {
        let told = &block.told.commit;
        let id = format!("Commit: {}", told.id);
        if let Some(commit) = self.details.map(|details| &details.commit) {
            return vec![
                id,
                format!("Author: {} <{}> {}", commit.author.name, commit.author.email, commit.author_date),
                format!("Committer: {} <{}> {}", commit.committer.name, commit.committer.email, commit.committer_date),
            ];
        }
        let date = told.author_date.and_then(local_time_text).unwrap_or_default();
        vec![id, format!("Author: {} <{}> {date}", told.author.name, told.author.email)]
    }

    /// Returns what stands before the numbers of the lines of `block`: whether they were added or changed, when that is known and `asker` may be told.
    fn change_word(&self, block: &CommittedBlock, asker: Asker<'_>) -> &'static str {
        let is_open = block.paths().all(|path| is_told(path, self.top_folder, asker));
        match self.details.and_then(|details| details.are_added).filter(|_| is_open) {
            Some(true) => "Added",
            Some(false) => "Changed",
            None => "Last change of",
        }
    }

    /// Returns whether the file has a version before that of `block`. In a merge that is the one of the first parent (COMPARE-089).
    fn has_version_before(&self, block: &CommittedBlock) -> bool {
        let first_parent = self.details.and_then(|details| details.commit.parents.first());
        block.told.previous.as_ref().is_some_and(|previous| first_parent.is_none_or(|parent| *parent == previous.commit))
    }
}

/// Returns whether `asker` may be told of `path` in the repository at `top_folder` (GITLINK-045). One that is not valid text is told when its folder is open.
pub(crate) fn is_told(path: &RepositoryPath, top_folder: &Path, asker: Asker<'_>) -> bool {
    asker.access.is_unrestricted()
        || match absolute_os_path(top_folder, path) {
            Some(named) => asker.check_told(&named).is_ok(),
            None => asker.check_told_unnameable(top_folder, path).is_ok(),
        }
}

/// Returns whether `asker` may be told of `path` in the repository at `top_folder` and name it in a command, which an agent can only do with a path that this
/// computer can have (GITBASE-090).
fn can_name(path: &RepositoryPath, top_folder: &Path, asker: Asker<'_>) -> bool {
    asker.access.is_unrestricted() || (absolute_os_path(top_folder, path).is_some() && is_told(path, top_folder, asker))
}

/// Returns `lines`, from 0, as they are numbered beside the text.
fn shown_numbers(lines: &Range<usize>) -> String {
    let first = lines.start.saturating_add(1);
    if lines.end > first { format!("lines {first} to {}", lines.end) } else { format!("line {first}") }
}

/// Returns `message`, or its beginning when it is long.
fn limited(message: &str) -> String {
    let whole = message.trim_end();
    let end_of_characters = whole.char_indices().nth(MESSAGE_CHARACTERS).map_or(whole.len(), |(offset, _)| offset);
    let end_of_lines = whole.match_indices('\n').nth(MESSAGE_LINES.saturating_sub(1)).map_or(whole.len(), |(offset, _)| offset);
    let end = end_of_characters.min(end_of_lines);
    match whole.get(..end) {
        Some(beginning) if end < whole.len() => format!("{}...", beginning.trim_end()),
        Some(_) | None => whole.to_owned(),
    }
}

/// Returns whether a line of `text` ends with a carriage return alone. Git counts the lines of such a text in another way.
fn has_lone_return(text: &str) -> bool {
    text.bytes().zip(text.bytes().skip(1).chain([0])).any(|(byte, next)| byte == b'\r' && next != b'\n')
}

/// Returns whether `before` has nothing where `lines` of `after` are, or `None` when these lines are the same in both.
fn have_nothing_in_their_place(before: &str, after: &str, lines: &Range<usize>) -> Option<bool> {
    let [left, right] = [before, after].map(|text| TextSnapshot::new(text, TextVersion::default()));
    let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false))?;
    let is_among_them = |found: &TextDifference| found.right_lines.start.get() < lines.end && lines.start < found.right_lines.end.get();
    let mut differences = (0..comparison.difference_count()).filter_map(|index| comparison.difference(index)).filter(is_among_them).peekable();
    differences.peek()?;
    Some(differences.all(|found| found.left_lines.is_empty()))
}

#[cfg(test)]
#[path = "../tests/unit/annotation_block.rs"]
mod tests;
