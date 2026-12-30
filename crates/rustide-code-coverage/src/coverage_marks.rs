//! The [`CoverageMarks`] type: the marks beside the lines of the open documents (COVERAGE-020 to COVERAGE-024, COVERAGE-040, COVERAGE-041).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::Arc,
};

use gpui::{App, AppContext as _, Context, Entity, EntityId, Subscription, Task};
use rustide_editor::TextMarks;
use rustide_text::{TextSnapshot, TextVersion};
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::{DocumentEntry, DocumentWell, LineBar, LineTooltip, MarkWords, SettingsRegistry, TextMarkKind, TextSurfaceHandle};

use crate::{
    coverage_line::LineKind,
    coverage_service::{CoverageService, RunCoverage},
    coverage_settings::ShownKinds,
    marked_lines::MarkedLines,
    run_reading::is_changed_since,
};

/// Returns a kind of mark that is only a bar beside its line, in the margin or in the scroll bar. Each place has kinds of its own, because each has switches of
/// its own (COVERAGE-024).
const fn bar(id: &'static str, order: u32, margin: Option<fn(&ThemeColors) -> ThemeColor>, scroll_bar: Option<fn(&ThemeColors) -> ThemeColor>) -> TextMarkKind {
    TextMarkKind {
        id,
        order,
        fill: |colors| colors.breakpoint_no_fill,
        border: None,
        scroll_bar: None,
        text: None,
        margin_icon: None,
        line_bar: Some(LineBar { margin, scroll_bar }),
    }
}

/// The bar of a covered line in the margin.
static COVERED_IN_MARGIN: TextMarkKind = bar("code-coverage.covered", 20, Some(|colors| colors.coverage_covered), None);
/// The bar of a partially covered line in the margin.
static PARTIAL_IN_MARGIN: TextMarkKind = bar("code-coverage.partially-covered", 21, Some(|colors| colors.coverage_partially_covered), None);
/// The bar of an uncovered line in the margin.
static UNCOVERED_IN_MARGIN: TextMarkKind = bar("code-coverage.uncovered", 22, Some(|colors| colors.coverage_uncovered), None);
/// The mark of a covered line in the scroll bar.
static COVERED_IN_SCROLL_BAR: TextMarkKind = bar("code-coverage.covered-in-scroll-bar", 23, None, Some(|colors| colors.coverage_covered));
/// The mark of a partially covered line in the scroll bar, over those of covered ones (COVERAGE-021).
static PARTIAL_IN_SCROLL_BAR: TextMarkKind = bar("code-coverage.partially-covered-in-scroll-bar", 24, None, Some(|colors| colors.coverage_partially_covered));
/// The mark of an uncovered line in the scroll bar, over all others (COVERAGE-021).
static UNCOVERED_IN_SCROLL_BAR: TextMarkKind = bar("code-coverage.uncovered-in-scroll-bar", 25, None, Some(|colors| colors.coverage_uncovered));

/// Returns the kinds of mark for lines of the kind `kind`, in the margin and in the scroll bar.
const fn mark_kinds(kind: LineKind) -> [&'static TextMarkKind; 2] {
    match kind {
        LineKind::Covered => [&COVERED_IN_MARGIN, &COVERED_IN_SCROLL_BAR],
        LineKind::PartiallyCovered => [&PARTIAL_IN_MARGIN, &PARTIAL_IN_SCROLL_BAR],
        LineKind::Uncovered => [&UNCOVERED_IN_MARGIN, &UNCOVERED_IN_SCROLL_BAR],
    }
}

/// What is known of the text that was tested, for one document.
#[derive(Debug, Clone)]
enum TestedText {
    /// Nobody has looked yet, or the text could not be compared because it had unsaved changes.
    Unknown,
    /// The document had this text, which is the one that was tested.
    Known(TextSnapshot),
    /// The file is another one than was tested, as long as the document has this version.
    Changed(TextVersion),
}

/// An open document whose file has results.
struct MarkedDocument {
    /// Its file.
    path: PathBuf,
    /// Its text.
    surface: TextSurfaceHandle,
    /// The coverage that the marks are of.
    coverage: Arc<RunCoverage>,
    /// The text that was tested.
    tested: TestedText,
    /// Whether it had unsaved changes when it was looked at last, and in which version.
    seen: (bool, TextVersion),
    /// The lines that are marked.
    marked: Option<Arc<MarkedLines>>,
    /// What finds the lines again, while it does.
    working: Option<Task<()>>,
}

/// What finding the lines of a document needs.
struct Search {
    /// The file.
    path: PathBuf,
    /// The coverage.
    coverage: Arc<RunCoverage>,
    /// The text that was tested, or `None` when `current` is that text unless the file has changed.
    tested: Option<TextSnapshot>,
    /// The text of the document now.
    current: TextSnapshot,
}

impl Search {
    /// Returns the text that was tested with the lines that are to be marked, or `None` when the file has changed since. This reads the disk and compares
    /// texts.
    fn run(self) -> Option<(TextSnapshot, MarkedLines)> {
        let tested = match self.tested {
            Some(tested) => tested,
            None if is_changed_since(&self.path, self.coverage.tested_at) => return None,
            None => self.current.clone(),
        };
        let measured = self.coverage.results.file_at(&self.path).map(|file| self.coverage.results.lines_of(file)).unwrap_or_default();
        let marked = MarkedLines::new(&measured, &tested, &self.current);
        Some((tested, marked))
    }
}

/// Marks the lines of the open documents, and has the marks follow what the user types.
pub(crate) struct CoverageMarks {
    /// The results.
    service: Entity<CoverageService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The documents whose files have results, by their view.
    marked: HashMap<EntityId, MarkedDocument>,
    /// The subscriptions to the results, the documents and the settings.
    _subscriptions: [Subscription; 3],
}

impl CoverageMarks {
    /// Creates what marks the results of `service` in `documents`.
    pub(crate) fn new(service: &Entity<CoverageService>, documents: &Entity<DocumentWell>, context: &mut Context<'_, Self>) -> Self {
        let subscriptions = [
            context.observe(service, |this, _, observer_context| this.follow(observer_context)),
            context.observe(documents, |this, _, observer_context| this.follow(observer_context)),
            context.observe_global::<SettingsRegistry>(|this, observer_context| {
                for document in this.marked.values() {
                    show(document, observer_context);
                }
            }),
        ];
        Self { service: service.clone(), documents: documents.clone(), marked: HashMap::new(), _subscriptions: subscriptions }
    }

    /// Returns the lines that the document at `path` shows, or `None` when it is not open or nothing is known of it yet.
    pub(crate) fn lines_of(&self, path: &Path) -> Option<&Arc<MarkedLines>> {
        self.marked.values().filter(|document| document.path == path).find_map(|document| document.marked.as_ref())
    }

    /// Looks at the open documents and the results again. This runs with every change of an open document, so there it only compares versions.
    fn follow(&mut self, context: &mut Context<'_, Self>) {
        let coverage = self.service.read(context).coverage().cloned();
        let Some(coverage) = coverage else {
            for (_, document) in self.marked.drain() {
                clear(&document.surface, context);
            }
            return;
        };
        let documents = self.documents.read(context);
        let second_views = documents.second_views(context);
        let mut open: HashMap<EntityId, (PathBuf, TextSurfaceHandle, bool)> = HashMap::new();
        for entry in documents.documents().into_iter().chain(&second_views) {
            if let Some(surface) = surface_with_results(entry, &coverage, context) {
                open.insert(entry.view().entity_id(), (entry.path().to_path_buf(), surface, entry.is_dirty(context)));
            }
        }
        self.marked.retain(|view, document| {
            let is_kept = open.get(view).is_some_and(|(path, ..)| *path == document.path) && Arc::ptr_eq(&document.coverage, &coverage);
            if !is_kept && document.surface.is_open() {
                clear(&document.surface, context);
            }
            is_kept
        });
        for (view, (path, surface, is_dirty)) in open {
            let Some(text) = surface.text_snapshot(context) else { continue };
            let seen = (is_dirty, text.version());
            let document = self.marked.entry(view).or_insert_with(|| MarkedDocument {
                path,
                surface,
                coverage: Arc::clone(&coverage),
                tested: TestedText::Unknown,
                seen,
                marked: None,
                working: None,
            });
            let (was_dirty, seen_version) = document.seen;
            document.seen = seen;
            // A text that changes without unsaved changes before or after was read from the disk again, where another program has written it (COVERAGE-041).
            if !was_dirty && !is_dirty && seen_version != text.version() && matches!(&document.tested, TestedText::Known(tested) if !tested.is_same_text(&text))
            {
                document.tested = TestedText::Unknown;
            }
            self.find_lines(view, text, context);
        }
    }

    /// Finds the lines of the document `view`, whose text is `current` now, unless they are known for this version or are being looked for.
    fn find_lines(&mut self, view: EntityId, current: TextSnapshot, context: &mut Context<'_, Self>) {
        let Some(document) = self.marked.get_mut(&view) else { return };
        if document.working.is_some() || document.marked.as_ref().is_some_and(|marked| marked.version == current.version()) {
            return;
        }
        let tested = match &document.tested {
            TestedText::Known(tested) => Some(tested.clone()),
            // Of a text with unsaved changes nobody knows what the file holds.
            TestedText::Unknown | TestedText::Changed(_) if document.seen.0 => return,
            TestedText::Changed(version) if *version == current.version() => return,
            TestedText::Unknown | TestedText::Changed(_) => None,
        };
        let version = current.version();
        let search = Search { path: document.path.clone(), coverage: Arc::clone(&document.coverage), tested, current };
        let searching = context.background_spawn(async move { search.run() });
        document.working = Some(context.spawn(async move |this, task_context| {
            let found = searching.await;
            if this.update(task_context, |marks, marks_context| marks.take_lines(view, version, found, marks_context)).is_err() {
                tracing::debug!("Rustide ended while lines were compared");
            }
        }));
    }

    /// Takes what was `found` for the version `version` of the document `view`, and looks again when its text has changed meanwhile.
    fn take_lines(&mut self, view: EntityId, version: TextVersion, found: Option<(TextSnapshot, MarkedLines)>, context: &mut Context<'_, Self>) {
        let Some(document) = self.marked.get_mut(&view) else { return };
        document.working = None;
        let changed_path = match found {
            Some((tested, marked)) => {
                document.tested = TestedText::Known(tested);
                document.marked = Some(Arc::new(marked));
                None
            }
            None => {
                document.tested = TestedText::Changed(version);
                document.marked = None;
                Some(document.path.clone())
            }
        };
        show(document, context);
        let now = document.surface.text_snapshot(context);
        if let Some(path) = changed_path {
            self.service.update(context, |service, service_context| service.note_changed(&path, service_context));
        }
        context.notify();
        if let Some(now) = now {
            self.find_lines(view, now, context);
        }
    }
}

/// Returns the text of `entry` when it is there and its file has results.
fn surface_with_results(entry: &DocumentEntry, coverage: &RunCoverage, app: &App) -> Option<TextSurfaceHandle> {
    if entry.is_loading(app) || coverage.results.file_at(entry.path()).is_none() {
        return None;
    }
    entry.text_surface(app).ok().flatten()
}

/// Shows the marks of `document` that the settings want, each with its tooltip, and no others.
fn show(document: &MarkedDocument, app: &mut App) {
    let Some(marked) = &document.marked else { return clear(&document.surface, app) };
    let places = [ShownKinds::in_margin(app), ShownKinds::in_scroll_bar(app)];
    for (kind, ranges) in marked.ranges() {
        for (mark_kind, place) in mark_kinds(*kind).into_iter().zip(places) {
            let marks = if place.has(*kind) && !ranges.is_empty() { TextMarks::new(Arc::clone(ranges), marked.version).map(Some) } else { Ok(None) };
            match marks {
                Ok(marks) => {
                    let known = Arc::clone(marked);
                    let tooltip = LineTooltip::new(move |line, version| known.line(line, version).map(|measured| measured.tooltip().into()));
                    let words = marks.is_some().then(|| MarkWords { after_line: None, icon_tooltip: None, bar_tooltip: Some(tooltip) });
                    document.surface.set_mark_words(mark_kind, words, app);
                    document.surface.set_marks(mark_kind, marks, app);
                }
                Err(error) => tracing::warn!(%error, "covered lines cannot be marked"),
            }
        }
    }
}

/// Takes all marks away from `surface`.
fn clear(surface: &TextSurfaceHandle, app: &mut App) {
    for kind in [LineKind::Covered, LineKind::PartiallyCovered, LineKind::Uncovered] {
        for mark_kind in mark_kinds(kind) {
            surface.set_marks(mark_kind, None, app);
            surface.set_mark_words(mark_kind, None, app);
        }
    }
}
