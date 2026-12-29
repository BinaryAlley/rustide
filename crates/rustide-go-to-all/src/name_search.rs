//! Looking for names: [`search_names`].

use std::{
    cmp::Ordering,
    future,
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering as MemoryOrdering},
    },
};

use gpui::{BackgroundExecutor, Task};
use rustide_host_protocol::{Declaration, DeclaringFile};
use rustide_user_interface::file_icon;
use rustide_workspace::{FileKind, SourcePosition};

use crate::{
    MAXIMUM_ROW_COUNT,
    declaration_index::DeclarationIndex,
    found_row::{FoundRow, RowKind, RowPlace},
    name_pattern::{MatchQuality, NamePattern},
    search_filter::SearchFilter,
    search_place::{SearchPlace, SearchReach},
    solution_files::{SolutionFile, SolutionFiles},
    typed_query::{LinePlace, TypedQuery},
    worker_count,
};

/// How many files a thread looks through before it takes the next ones, and gives way to other work.
const FILES_PER_STEP: usize = 1_000;

/// What names are looked for in.
#[derive(Debug, Clone)]
pub(crate) struct NameSources {
    /// The files of the solution.
    pub(crate) files: Arc<SolutionFiles>,
    /// What they declare.
    pub(crate) declarations: Arc<DeclarationIndex>,
    /// The active document, which a line without a file belongs to.
    pub(crate) active_document: Option<PathBuf>,
    /// Which of them are looked at.
    pub(crate) reach: SearchReach,
}

/// Rows, with whether there would be more.
#[derive(Debug, Default)]
pub(crate) struct FoundRows {
    /// The rows, in their order.
    pub(crate) rows: Vec<Arc<FoundRow>>,
    /// Whether more was found than is kept.
    pub(crate) has_more: bool,
}

/// A name that matches.
#[derive(Debug, Clone)]
struct NameHit {
    /// How well.
    quality: MatchQuality,
    /// What it names.
    source: HitSource,
}

/// What a name that matches belongs to.
#[derive(Debug, Clone)]
enum HitSource {
    /// The declaration at this place in the list of this file.
    Declaration(Arc<DeclaringFile>, usize),
    /// A file.
    File(Arc<SolutionFile>),
}

impl HitSource {
    /// Returns what it is.
    fn kind(&self) -> RowKind {
        self.declaration().map_or(RowKind::File, |declaration| RowKind::of_declaration(declaration.icon))
    }

    /// Returns the declaration, if it is one.
    fn declaration(&self) -> Option<&Declaration> {
        match self {
            Self::Declaration(file, index) => file.declarations.get(*index),
            Self::File(_) => None,
        }
    }

    /// Returns what orders it among those of the same quality and kind: the name, the path and the line.
    fn order(&self) -> (&str, &Path, u32) {
        match self {
            Self::Declaration(file, index) => {
                let declaration = file.declarations.get(*index);
                (declaration.map_or("", |known| known.name.as_str()), Path::new(&file.path), declaration.map_or(0, |known| known.line))
            }
            Self::File(file) => (&file.name, &file.path, 0),
        }
    }
}

impl NameHit {
    /// Compares two hits: the better one is less. Of the same quality and kind, the shorter name is, because more of it matches (GOTOALL-010).
    fn compare(&self, other: &Self) -> Ordering {
        let ranks = (self.quality, self.source.kind()).cmp(&(other.quality, other.source.kind()));
        ranks.then_with(|| {
            let ((one_name, one_path, one_line), (other_name, other_path, other_line)) = (self.source.order(), other.source.order());
            (one_name.len(), one_name, one_path, one_line).cmp(&(other_name.len(), other_name, other_path, other_line))
        })
    }
}

/// The best hits so far.
#[derive(Debug, Default)]
struct BestHits {
    /// The hits, of which those behind the best ones are thrown away now and then.
    hits: Vec<NameHit>,
    /// Whether some were thrown away.
    has_more: bool,
}

impl BestHits {
    /// Adds `hit`.
    fn add(&mut self, hit: NameHit) {
        self.hits.push(hit);
        if self.hits.len() >= MAXIMUM_ROW_COUNT.saturating_mul(4) {
            self.cut();
        }
    }

    /// Puts the hits in order and keeps the best.
    fn cut(&mut self) {
        self.hits.sort_unstable_by(NameHit::compare);
        self.has_more |= self.hits.len() > MAXIMUM_ROW_COUNT;
        self.hits.truncate(MAXIMUM_ROW_COUNT);
    }
}

/// Looks for the types, members and files that `query` names, on several threads, and returns the best rows. Dropping the future ends the search, at the latest
/// with the files that are being looked through.
pub(crate) async fn search_names(query: TypedQuery, sources: NameSources, executor: BackgroundExecutor) -> FoundRows {
    if let Some(place) = query.line_place() {
        return files_with_line(&place, &sources);
    }
    let pattern = Arc::new(NamePattern::new(&query.text));
    let declaring: Arc<[Arc<DeclaringFile>]> =
        if query.wants(SearchFilter::Types) || query.wants(SearchFilter::Members) { sources.declarations.files().into() } else { Arc::default() };
    let next = Arc::new(AtomicUsize::new(0));
    let tasks: Vec<Task<BestHits>> = (0..worker_count(&executor))
        .map(|_| {
            let (query, sources, pattern, declaring, next) = (query.clone(), sources.clone(), Arc::clone(&pattern), Arc::clone(&declaring), Arc::clone(&next));
            executor.spawn(async move {
                let mut best = BestHits::default();
                while let Some(files) = declaring.get(next_step(&next, declaring.len())).filter(|files| !files.is_empty()) {
                    add_declarations(files, (&query, &pattern), &sources, &mut best);
                    // A search that nobody waits for any more ends here.
                    future::ready(()).await;
                }
                best.cut();
                best
            })
        })
        .collect();
    let mut best = BestHits::default();
    if query.wants(SearchFilter::Files) {
        for file in sources.files.files.iter().filter(|file| sources.reach.holds_file(file)) {
            if let Some(found) = pattern.match_file(&file.name, &file.place) {
                best.add(NameHit { quality: found.quality, source: HitSource::File(Arc::clone(file)) });
            }
        }
    }
    for task in tasks {
        let part = task.await;
        best.has_more |= part.has_more;
        best.hits.extend(part.hits);
    }
    best.cut();
    let rows = best.hits.iter().filter_map(|hit| row_of(hit, &pattern, &sources.files)).map(Arc::new).collect();
    FoundRows { rows, has_more: best.has_more }
}

/// Returns the places of the files that are looked through next, of `count`; an empty range when there are none left.
fn next_step(next: &AtomicUsize, count: usize) -> Range<usize> {
    let start = next.fetch_add(FILES_PER_STEP, MemoryOrdering::Relaxed).min(count);
    start..start.saturating_add(FILES_PER_STEP).min(count)
}

/// Adds what `files` declare that matches.
fn add_declarations(files: &[Arc<DeclaringFile>], (query, pattern): (&TypedQuery, &NamePattern), sources: &NameSources, best: &mut BestHits) {
    let (wants_types, wants_members) = (query.wants(SearchFilter::Types), query.wants(SearchFilter::Members));
    // Looking a file up costs more than comparing its names, so that comes last.
    for file in files {
        let mut is_held = None;
        for (index, declaration) in file.declarations.iter().enumerate() {
            let is_type = RowKind::of_declaration(declaration.icon) == RowKind::Type;
            if !(if is_type { wants_types } else { wants_members }) {
                continue;
            }
            let Some(found) = pattern.match_declaration(&declaration.name, &declaration.container) else { continue };
            if !*is_held.get_or_insert_with(|| sources.reach.holds(Path::new(&file.path), &sources.files)) {
                break;
            }
            best.add(NameHit { quality: found.quality, source: HitSource::Declaration(Arc::clone(file), index) });
        }
    }
}

/// Returns the row for `hit`.
fn row_of(hit: &NameHit, pattern: &NamePattern, files: &SolutionFiles) -> Option<FoundRow> {
    match &hit.source {
        HitSource::Declaration(declaring, _) => {
            let declaration = hit.source.declaration()?;
            let marks = pattern.match_declaration(&declaration.name, &declaration.container)?.marks;
            let path = PathBuf::from(&declaring.path);
            let file = files.get(&path);
            let file_name = path.file_name().map_or_default(|name| name.to_string_lossy().into_owned());
            Some(FoundRow::of_declaration(declaration, marks, (path, file_name), file.and_then(|known| known.project.clone())))
        }
        HitSource::File(file) => {
            let marks = pattern.match_file(&file.name, &file.place)?.marks;
            let (title_marks, place_marks) = if hit.quality == MatchQuality::Path { (Vec::new(), marks) } else { (marks, Vec::new()) };
            Some(FoundRow { title_marks, ..file_row(file, place_marks) })
        }
    }
}

/// Returns the row for `file` as a whole, with `marks` in its path.
fn file_row(file: &SolutionFile, marks: Vec<Range<usize>>) -> FoundRow {
    FoundRow {
        kind: RowKind::File,
        icon: file_icon(FileKind::of_path(&file.path)),
        title: file.name.clone(),
        title_marks: Vec::new(),
        detail: String::new(),
        place: RowPlace::Path { text: file.place.clone(), marks },
        path: file.path.clone(),
        position: None,
        length: 0,
    }
}

/// Returns the rows for the line `place`: in the active document, or in each file whose name contains what stands before the line (GOTOALL-009).
fn files_with_line(place: &LinePlace, sources: &NameSources) -> FoundRows {
    let position = SourcePosition { line: place.line, column: place.column };
    let detail = place.column.map_or_else(|| format!("ln {}", place.line), |column| format!("ln {}, ch {column}", place.line));
    let at_line = |row: FoundRow| Arc::new(FoundRow { detail: detail.clone(), position: Some(position), ..row });
    if place.file.is_empty() {
        let active = sources.active_document.as_ref().filter(|path| sources.reach.access.check(path, None).is_ok());
        let row = active.filter(|_| sources.reach.place != SearchPlace::Nothing).map(|path| at_line(recent_or_file_row(path, RowKind::File, &sources.files)));
        return FoundRows { rows: row.into_iter().collect(), has_more: false };
    }
    let pattern = NamePattern::new(&place.file);
    let mut best = BestHits::default();
    for file in sources.files.files.iter().filter(|file| sources.reach.holds_file(file)) {
        // The path does not count here: the line is one of a file that the text names.
        if let Some(found) = pattern.match_file(&file.name, "") {
            best.add(NameHit { quality: found.quality, source: HitSource::File(Arc::clone(file)) });
        }
    }
    best.cut();
    let rows = best.hits.iter().filter_map(|hit| row_of(hit, &pattern, &sources.files)).map(at_line).collect();
    FoundRows { rows, has_more: best.has_more }
}

/// Returns those of `rows`, which stand for whole files, whose name or path matches `text`, the best match first and equal ones in the order they have
/// (GOTOALL-024).
pub(crate) fn matching_files(rows: impl Iterator<Item = FoundRow>, text: &str) -> Vec<Arc<FoundRow>> {
    let pattern = NamePattern::new(text);
    let mut hits: Vec<(MatchQuality, Arc<FoundRow>)> = rows
        .filter_map(|row| {
            let RowPlace::Path { text: place, .. } = &row.place else { return None };
            let found = pattern.match_file(&row.title, place)?;
            let (title_marks, marks) = if found.quality == MatchQuality::Path { (Vec::new(), found.marks) } else { (found.marks, Vec::new()) };
            let place = RowPlace::Path { text: place.clone(), marks };
            Some((found.quality, Arc::new(FoundRow { title_marks, place, ..row })))
        })
        .collect();
    hits.sort_by_key(|(quality, _)| *quality);
    hits.into_iter().map(|(_, row)| row).collect()
}

/// Returns the row of the kind `kind` for the file at `path`, whether or not it is one of the solution.
pub(crate) fn recent_or_file_row(path: &Path, kind: RowKind, files: &SolutionFiles) -> FoundRow {
    let title = path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned());
    let icon = if kind == RowKind::RecentFile { "recent-file" } else { file_icon(FileKind::of_path(path)) };
    FoundRow {
        kind,
        icon,
        title,
        title_marks: Vec::new(),
        detail: String::new(),
        place: RowPlace::Path { text: files.place_of(path), marks: Vec::new() },
        path: path.to_path_buf(),
        position: None,
        length: 0,
    }
}

#[cfg(test)]
#[path = "../tests/unit/name_search.rs"]
mod tests;
