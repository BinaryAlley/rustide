//! The [`FindStep`] type.

use std::{
    future::ready,
    ops::Range,
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use gpui::{BackgroundExecutor, Task};
use parking_lot::Mutex;
use regex::Regex;
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_text_search::{SearchedParts, TextPattern};
use rustide_workspace::SourcePosition;

use crate::{
    edited_files::{EditedFile, EditedFiles},
    file_text::FileText,
    file_to_search::{FileToSearch, TextSource},
    files_to_search::FilesToSearch,
    line_cursor::LineCursor,
    path_key::PathKey,
    search_access::SearchAccess,
    search_round::{FileStand, RoundCourse, RoundStand},
    search_run::worker_count,
    searched_file::{CurrentText, text_of},
};

/// Which match a find step goes to (FINDFILES-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepDirection {
    /// The next one.
    Next,
    /// The previous one.
    Previous,
    /// The first one in the next file.
    SkipFile,
}

/// Where a find step starts: in the active document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StepStart {
    /// The document's key.
    pub(crate) key: PathKey,
    /// What is selected at its caret, in bytes.
    pub(crate) selection: Range<usize>,
}

/// Which way a find step goes, and from where.
#[derive(Debug, Clone)]
pub(crate) struct StepCourse {
    /// Which match it goes to.
    pub(crate) direction: StepDirection,
    /// Where it starts.
    pub(crate) start: Option<StepStart>,
    /// Where it starts instead, unless a match is selected.
    pub(crate) other_start: Option<OtherStart>,
    /// What it has to know as a step of a round, which ends where it began, or `None` when it goes through all files again and again.
    pub(crate) round: Option<RoundCourse>,
}

/// A place in the active document where a find step starts although the caret is elsewhere, as the box of Quick Find wants it (QUICKFIND-011): from there it
/// shows the first match while the user types.
#[derive(Debug, Clone)]
pub(crate) struct OtherStart {
    /// The text of the document.
    pub(crate) text: TextSnapshot,
    /// The place, in bytes.
    pub(crate) offset: usize,
}

/// The match that a find step goes to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundMatch {
    /// The file's path.
    pub(crate) path: PathBuf,
    /// The file's key.
    pub(crate) key: PathKey,
    /// The match.
    pub(crate) place: Range<SourcePosition>,
    /// The number of the first edit that is not in the text in which it was found, or `None` when that is every edit since the step began.
    pub(crate) first_edit: Option<u64>,
    /// Whether the search went over the end of the last file, or the beginning of the first, to get there. In a round that is the end of this file.
    pub(crate) has_begun_again: bool,
    /// How far the round is with it, if it is one.
    pub(crate) stand: Option<RoundStand>,
}

/// A search for one match, on threads of its own. Dropping it ends the search.
#[derive(Debug)]
pub(crate) struct FindStep {
    /// Whether the threads are to stop.
    is_stopped: Arc<AtomicBool>,
    /// The files that were edited meanwhile.
    edited_files: Arc<EditedFiles>,
}

/// What the threads of a find step share.
struct SharedStep {
    /// Whether the threads are to stop.
    is_stopped: Arc<AtomicBool>,
    /// The files, in order.
    files: Vec<FileToSearch>,
    /// The looks at files, in the order in which their matches count.
    looks: Vec<Look>,
    /// The key of the file in which the round began, if the step is one of a round.
    first: Option<PathKey>,
    /// The index of the look that the next thread takes.
    next_look: AtomicUsize,
    /// What is found so far that counts first, with the index of its look.
    best: Mutex<Option<(usize, FoundMatch)>>,
    /// Which files may be read.
    access: Arc<SearchAccess>,
    /// The files that were edited meanwhile.
    edited_files: Arc<EditedFiles>,
}

/// A look at one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Look {
    /// The index of the file.
    pub(crate) file_index: usize,
    /// Which match in it counts.
    pub(crate) wanted: WantedMatch,
    /// Whether the search has begun again before it.
    pub(crate) has_begun_again: bool,
    /// How far a round is in the file with a match that this finds, or `None` when the step is not one of a round.
    pub(crate) stand: Option<FileStand>,
}

/// Which match in a file a find step is after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WantedMatch {
    /// The first one.
    First,
    /// The last one.
    Last,
    /// The first one behind this selection.
    FirstAfter(Range<usize>),
    /// The last one that begins before this offset.
    LastBefore(usize),
    /// The first one behind this selection, or of all without one, if it begins before this offset.
    FirstUpTo(Option<Range<usize>>, usize),
    /// The last one that begins before the second offset, or of all without one, if it does not begin before the first.
    LastFrom(usize, Option<usize>),
}

impl FindStep {
    /// Starts looking for `pattern` in `files`, as far as `access` allows, on `course`. The task ends with the match, or `None` when
    /// there is none, or with why the search could not begin. A step that was dropped finds nothing.
    pub(crate) fn begin(
        pattern: TextPattern,
        files: FilesToSearch,
        mut course: StepCourse,
        access: Arc<SearchAccess>,
        executor: &BackgroundExecutor,
    ) -> (Self, Task<Result<Option<FoundMatch>, String>>) {
        let is_stopped = Arc::new(AtomicBool::new(false));
        let edited_files = Arc::<EditedFiles>::default();
        let (stopping, shared_texts) = (Arc::clone(&is_stopped), Arc::clone(&edited_files));
        let task_executor = executor.clone();
        let task = executor.spawn(async move {
            let ready_pattern = pattern.compile()?;
            access.prepare();
            files.check(&access)?;
            let ordered: Vec<FileToSearch> = files.into_ordered(&stopping).collect();
            let (direction, round) = (course.direction, course.round.take());
            let start = course.start_of(&ready_pattern);
            let (looks, first) = match round {
                Some(known) => known.looks(&ordered, direction, start),
                None => (looks(&ordered, direction, start), None),
            };
            let shared = Arc::new(SharedStep {
                is_stopped: stopping,
                files: ordered,
                looks,
                first,
                next_look: AtomicUsize::new(0),
                best: Mutex::default(),
                access,
                edited_files: shared_texts,
            });
            let workers: Vec<Task<()>> = (0..worker_count(&task_executor))
                .map(|_| task_executor.spawn(search_files(Arc::clone(&shared), ready_pattern.clone(), task_executor.clone())))
                .collect();
            for worker in workers {
                worker.await;
            }
            let best = shared.best.lock().take();
            Ok(best.map(|(_, found)| found))
        });
        (Self { is_stopped, edited_files }, task)
    }

    /// Takes note of what the file with the key `key` is now, because it was edited.
    pub(crate) fn set_edited(&self, key: &PathKey, file: EditedFile) {
        self.edited_files.set(key, file);
    }
}

impl StepCourse {
    /// Returns where a step for `pattern` starts. It reads the text, so it runs off the user interface thread.
    fn start_of(self, pattern: &Regex) -> Option<StepStart> {
        let start = self.start?;
        let Some(OtherStart { text, offset }) = self.other_start else { return Some(start) };
        let searched = text.to_text();
        let selection = &start.selection;
        let first = searched.is_char_boundary(selection.start).then(|| pattern.find_at(&searched, selection.start)).flatten();
        if !selection.is_empty() && first.is_some_and(|found| found.range() == *selection) {
            return Some(start);
        }
        // The selection can begin before that place, and a match in it does not come before it.
        let place = if self.direction == StepDirection::Previous { offset.min(selection.start) } else { offset };
        Some(StepStart { selection: place..place, ..start })
    }
}

impl Drop for FindStep {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

impl SharedStep {
    /// Returns the next look with its index, or `None` when there is none, when a match that counts before it was found, or when the step is stopped.
    fn next_look(&self) -> Option<(usize, &Look)> {
        let index = self.next_look.fetch_add(1, Ordering::Relaxed);
        let is_over = self.is_stopped.load(Ordering::Relaxed) || self.best.lock().as_ref().is_some_and(|(best, _)| *best < index);
        if is_over { None } else { self.looks.get(index).map(|look| (index, look)) }
    }

    /// Returns the match that `look` finds. A file that cannot be read has none.
    fn find(&self, look: &Look, pattern: &Regex) -> Option<FoundMatch> {
        let file = self.files.get(look.file_index)?;
        let current = match look.wanted {
            WantedMatch::First | WantedMatch::Last => text_of(file, &self.access, &self.edited_files),
            // The caret is a place in the text of the document when the step began.
            WantedMatch::FirstAfter(_) | WantedMatch::LastBefore(_) | WantedMatch::FirstUpTo(..) | WantedMatch::LastFrom(..) => {
                text_of(file, &self.access, &EditedFiles::default())
            }
        };
        let CurrentText { text: FileText::Text(text), first_edit, .. } = current else { return None };
        let parts = if let TextSource::Part(_, parts) = &file.source { Some(parts) } else { None };
        let found = look.wanted.find(&text, (pattern, parts), &self.is_stopped)?;
        let mut line = LineCursor::new(&text);
        line.advance_to(found.start);
        let start = line.position_of(found.start);
        line.advance_to(found.end);
        let place = start..line.position_of(found.end);
        let stand = self.first.clone().zip(look.stand).map(|(first, in_file)| RoundStand { first, in_file });
        Some(FoundMatch { path: file.path.clone(), key: file.key.clone(), place, first_edit, has_begun_again: look.has_begun_again, stand })
    }
}

impl WantedMatch {
    /// Returns the range of the match of `pattern` in `text`, or `None` when there is none or `is_stopped` was set meanwhile. With `parts` only those matches
    /// count that are wholly inside one of them.
    pub(crate) fn find(&self, text: &str, (pattern, parts): (&Regex, Option<&SearchedParts>), is_stopped: &AtomicBool) -> Option<Range<usize>> {
        let has_stopped = || is_stopped.load(Ordering::Relaxed);
        let counts = |found: &Range<usize>| parts.is_none_or(|known| known.contains(&(ByteOffset::new(found.start)..ByteOffset::new(found.end))));
        let behind = |found: &Range<usize>| {
            if found.is_empty() { Some(text.get(found.end..)?.chars().next()?.len_utf8().saturating_add(found.end)) } else { Some(found.end) }
        };
        let first_from = |place: usize| {
            let mut found = pattern.find_at(text, place)?.range();
            while !counts(&found) && !has_stopped() {
                found = pattern.find_at(text, behind(&found)?)?.range();
            }
            Some(found).filter(counts)
        };
        let first_behind = |selection: &Range<usize>| {
            let found = first_from(text.floor_char_boundary(selection.end))?;
            // The caret is at an empty match once the search has gone there, so that one is not the next. Right behind a match there is none either, as in a
            // search through the whole text.
            let is_match = || pattern.find_at(text, text.floor_char_boundary(selection.start)).is_some_and(|known| known.range() == *selection);
            let is_here = found.is_empty() && found.start == selection.end && (selection.is_empty() || is_match());
            if is_here { first_from(behind(&found)?) } else { Some(found) }
        };
        let last_before = |limit: Option<usize>| {
            let goes_on = |start: usize| limit.is_none_or(|end| start < end) && !has_stopped();
            pattern.find_iter(text).map(|found| found.range()).take_while(|found| goes_on(found.start)).filter(counts).last()
        };
        match self {
            Self::First => first_from(0),
            Self::Last => last_before(None),
            Self::LastBefore(limit) => last_before(Some(*limit)),
            Self::FirstAfter(selection) => first_behind(selection),
            Self::FirstUpTo(selection, end) => {
                let first = selection.as_ref().map_or_else(|| first_from(0), first_behind);
                first.filter(|found| found.start < *end)
            }
            Self::LastFrom(start, limit) => last_before(*limit).filter(|found| found.start >= *start),
        }
    }
}

/// Returns the looks that a step in `direction` from `start` takes at `files`, in the order in which their matches count. An active document that is not among
/// the files is no start: then the search takes all files from one end to the other. Those of a step in a round are in another order ([`RoundCourse::looks`]).
fn looks(files: &[FileToSearch], direction: StepDirection, start: Option<StepStart>) -> Vec<Look> {
    let start_index = start.as_ref().and_then(|known| files.binary_search_by(|file| file.key.cmp(&known.key)).ok());
    let is_backward = direction == StepDirection::Previous;
    let whole = if is_backward { WantedMatch::Last } else { WantedMatch::First };
    let look = |has_begun_again: bool| {
        let wanted = whole.clone();
        move |file_index: usize| Look { file_index, wanted: wanted.clone(), has_begun_again, stand: None }
    };
    let Some((index, known)) = start_index.zip(start) else {
        let in_order = (0..files.len()).map(look(false));
        return if is_backward { in_order.rev().collect() } else { in_order.collect() };
    };
    let rest_of_the_file = match direction {
        StepDirection::Next => Some(WantedMatch::FirstAfter(known.selection)),
        StepDirection::Previous => Some(WantedMatch::LastBefore(known.selection.start)),
        StepDirection::SkipFile => None,
    };
    let here = rest_of_the_file.map(|wanted| Look { file_index: index, wanted, has_begun_again: false, stand: None });
    let behind = index.saturating_add(1)..files.len();
    if is_backward {
        // The file where the step starts comes last once more, whole, for what it has on the other side of the caret.
        here.into_iter().chain((0..index).rev().map(look(false))).chain((index..files.len()).rev().map(look(true))).collect()
    } else {
        here.into_iter().chain(behind.map(look(false))).chain((0..=index).map(look(true))).collect()
    }
}

/// Takes one look after the other at the files until the match is found that counts first.
async fn search_files(shared: Arc<SharedStep>, pattern: Regex, executor: BackgroundExecutor) {
    while let Some((index, look)) = shared.next_look() {
        if let Some(found) = shared.find(look, &pattern) {
            let mut best = shared.best.lock();
            if best.as_ref().is_none_or(|(known, _)| index < *known) {
                *best = Some((index, found));
            }
        }
        // Waiting for a task that does nothing lets other work in the background have its turn.
        executor.spawn(ready(())).await;
    }
}

#[cfg(test)]
#[path = "../tests/unit/find_step.rs"]
mod tests;
