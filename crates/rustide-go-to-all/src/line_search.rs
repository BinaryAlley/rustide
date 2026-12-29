//! Looking for lines of text: [`search_lines`].

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    future::ready,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

use async_channel::Sender;
use gpui::{BackgroundExecutor, Priority, Task};
use parking_lot::Mutex;
use regex::Regex;
use rustide_platform::{PathMap, is_hidden_folder, is_on_another_computer};
use rustide_text::{EncodingDetection, TextSnapshot};
use rustide_text_search::{FileText, TextPattern};
use rustide_workspace::SourcePosition;

use crate::{
    MAXIMUM_ROW_COUNT,
    found_row::{FoundRow, RowKind, RowPlace, length_of},
    name_search::FoundRows,
    search_place::SearchReach,
    solution_files::{SolutionFile, SolutionFiles},
    worker_count,
};

/// The most bytes of a line that a row shows before the match, and behind where it begins.
const SHOWN_BEFORE_MATCH: usize = 200;

/// The most bytes of a line that a row shows from the match on.
const SHOWN_FROM_MATCH: usize = 400;

/// What lines are looked for in.
#[derive(Debug, Clone)]
pub(crate) struct LineSources {
    /// The files of the solution.
    pub(crate) files: Arc<SolutionFiles>,
    /// The texts of the open documents, saved or not (GOTOALL-023).
    pub(crate) documents: Arc<PathMap<TextSnapshot>>,
    /// Which files are looked at.
    pub(crate) reach: SearchReach,
    /// How the encoding of a file is found.
    pub(crate) detection: EncodingDetection,
}

/// Sets a flag when it is dropped, so that threads which look at the flag end with the search.
struct StopOnDrop(Arc<AtomicBool>);

impl Drop for StopOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// One of the threads of a search.
struct LineWorker {
    /// What is searched.
    sources: Arc<LineSources>,
    /// What is looked for. Each thread has its own, because they would get into each other's way with one.
    pattern: Regex,
    /// The place of the file that is taken next.
    next: Arc<AtomicUsize>,
    /// Whether to stop.
    is_stopped: Arc<AtomicBool>,
    /// Which folders are hidden, as far as that was looked up.
    hidden_folders: Arc<Mutex<HashMap<PathBuf, bool>>>,
    /// Takes the rows of each file with its place.
    found: Sender<(usize, Vec<Arc<FoundRow>>)>,
}

/// Looks for the lines that `pattern` finds, and tells `news` the rows in the order of the files and lines while it goes on. Returns whether there would be
/// more than [`MAXIMUM_ROW_COUNT`]. Dropping the future ends the search, at the latest with the files that are being read.
///
/// # Errors
///
/// Returns that the pattern is too large.
pub(crate) async fn search_lines(pattern: TextPattern, sources: LineSources, news: &Sender<FoundRows>, executor: BackgroundExecutor) -> Result<bool, String> {
    let ready_pattern = pattern.compile()?;
    let is_stopped = Arc::new(AtomicBool::new(false));
    let _stop = StopOnDrop(Arc::clone(&is_stopped));
    let sources = Arc::new(LineSources { reach: SearchReach { access: sources.reach.access.with_followed_folders(), ..sources.reach.clone() }, ..sources });
    let (next, hidden_folders) = (Arc::new(AtomicUsize::new(0)), Arc::default());
    let (found, results) = async_channel::unbounded();
    let _workers: Vec<Task<()>> = (0..worker_count(&executor))
        .map(|_| {
            let worker = LineWorker {
                sources: Arc::clone(&sources),
                pattern: ready_pattern.clone(),
                next: Arc::clone(&next),
                is_stopped: Arc::clone(&is_stopped),
                hidden_folders: Arc::clone(&hidden_folders),
                found: found.clone(),
            };
            executor.spawn_with_priority(Priority::Low, worker.work(executor.clone()))
        })
        .collect();
    drop(found);
    let (mut waiting, mut next_file, mut count) = (BTreeMap::new(), 0_usize, 0_usize);
    while let Ok((position, rows)) = results.recv().await {
        waiting.insert(position, rows);
        let mut in_order = Vec::new();
        while let Some(next_rows) = waiting.remove(&next_file) {
            next_file = next_file.saturating_add(1);
            in_order.extend(next_rows);
        }
        if in_order.is_empty() {
            continue;
        }
        let room = MAXIMUM_ROW_COUNT.saturating_sub(count);
        let has_more = in_order.len() > room;
        in_order.truncate(room);
        count = count.saturating_add(in_order.len());
        if news.send(FoundRows { rows: in_order, has_more }).await.is_err() || has_more {
            return Ok(has_more);
        }
    }
    Ok(false)
}

impl LineWorker {
    /// Searches one file after the other until there is none left or the search ends.
    async fn work(self, executor: BackgroundExecutor) {
        while !self.is_stopped.load(Ordering::Relaxed) {
            let position = self.next.fetch_add(1, Ordering::Relaxed);
            let Some(file) = self.sources.files.files.get(position) else { return };
            if self.found.send((position, self.search(file))).await.is_err() {
                return;
            }
            // Waiting for a task that does nothing lets other work in the background have its turn.
            executor.spawn_with_priority(Priority::Low, ready(())).await;
        }
    }

    /// Returns the rows of `file`. One that may not be read, cannot be read or holds no text has none.
    fn search(&self, file: &SolutionFile) -> Vec<Arc<FoundRow>> {
        if !self.sources.reach.holds_file(file) {
            return Vec::new();
        }
        if let Some(open) = self.sources.documents.get(&file.path) {
            return rows_in(&open.to_text(), &self.pattern, file, &self.is_stopped);
        }
        if is_on_another_computer(&file.path, &self.sources.files.folder) || self.is_hidden(&file.path) {
            return Vec::new();
        }
        let access = &self.sources.reach.access;
        if !access.is_unrestricted() && access.follow_in_folders(&file.path).is_err() {
            return Vec::new();
        }
        match FileText::read(&file.path, self.sources.detection) {
            FileText::Text(text) => rows_in(&text, &self.pattern, file, &self.is_stopped),
            FileText::Binary | FileText::Unread(_) => Vec::new(),
        }
    }

    /// Returns whether a folder between that of the solution and the file at `path` is hidden.
    fn is_hidden(&self, path: &Path) -> bool {
        let folder = &self.sources.files.folder;
        path.ancestors().skip(1).take_while(|above| *above != folder && above.starts_with(folder)).any(|above| {
            if let Some(known) = self.hidden_folders.lock().get(above) {
                return *known;
            }
            let is_hidden = fs::symlink_metadata(above).is_ok_and(|metadata| is_hidden_folder(above, &metadata));
            self.hidden_folders.lock().insert(above.to_path_buf(), is_hidden);
            is_hidden
        })
    }
}

/// Returns a row for each match of `pattern` in `text`, the text of `file`, up to one more than are kept of a whole search.
fn rows_in(text: &str, pattern: &Regex, file: &SolutionFile, is_stopped: &AtomicBool) -> Vec<Arc<FoundRow>> {
    let mut rows = Vec::new();
    let (mut line_start, mut line_number, mut counted_to) = (0_usize, 1_u32, 0_usize);
    for found in pattern.find_iter(text).filter(|found| !found.is_empty()) {
        if rows.len() > MAXIMUM_ROW_COUNT || is_stopped.load(Ordering::Relaxed) {
            break;
        }
        let between = text.get(counted_to..found.start()).unwrap_or_default();
        for (offset, _) in between.match_indices('\n') {
            line_number = line_number.saturating_add(1);
            line_start = counted_to.saturating_add(offset).saturating_add(1);
        }
        counted_to = found.start();
        let rest = text.get(line_start..).unwrap_or_default();
        let line = rest.split(['\r', '\n']).next().unwrap_or_default();
        let in_line = found.start().saturating_sub(line_start)..found.end().saturating_sub(line_start).min(line.len());
        rows.push(Arc::new(line_row(line, in_line, line_number, file)));
    }
    rows
}

/// Returns the row for the bytes `found` of `line`, which is the line `number` of `file`.
fn line_row(line: &str, found: Range<usize>, number: u32, file: &SolutionFile) -> FoundRow {
    let indentation = line.len().saturating_sub(line.trim_start().len()).min(found.start);
    let start = line.ceil_char_boundary(indentation.max(found.start.saturating_sub(SHOWN_BEFORE_MATCH)));
    let end = line.floor_char_boundary(found.start.saturating_add(SHOWN_FROM_MATCH).min(line.len()));
    let mark = found.start.saturating_sub(start)..found.end.min(end).saturating_sub(start);
    let matched = line.get(found.clone()).unwrap_or_default();
    FoundRow {
        kind: RowKind::Line,
        icon: "text-line",
        title: line.get(start..end).unwrap_or_default().replace('\t', " "),
        title_marks: vec![mark],
        detail: format!("ln {number}"),
        place: RowPlace::Path { text: file.place.clone(), marks: Vec::new() },
        path: file.path.clone(),
        position: Some(SourcePosition { line: number, column: Some(length_of(line.get(..found.start).unwrap_or_default()).saturating_add(1)) }),
        length: length_of(matched),
    }
}

#[cfg(test)]
#[path = "../tests/unit/line_search.rs"]
mod tests;
