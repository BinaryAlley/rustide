//! Change tracking in the text editor: the marks beside added, changed and deleted lines, compared with the file as it was opened or with its last
//! commit (EDITOR-007, EDITOR-008, EDITOR-133 to EDITOR-135, GITLINK-030 to GITLINK-034).

use std::{cell::RefCell, cmp::Ordering, mem, ops::Range, rc::Rc, sync::Arc};

use gpui::{App, AppContext as _, Context, Subscription, Task};
use rustide_commands::{CommandError, CommandId};
use rustide_editor::{DisplayRow, EditorModel};
use rustide_text::{ByteOffset, LineIndex, TextSnapshot, TextVersion};
use rustide_user_interface::{ChangeMarkKind, ChangeMarks, ChangeMarksReading, LineChange, MAXIMUM_CHANGE_MARK_BYTES, Setting, SettingsRegistry, line_changes};

use crate::{
    EditorView,
    editor_frame::EditorFrame,
    editor_geometry::{EditorGeometry, mark_top, marked_part, to_float},
    followed_settings::EditorSwitch,
};

/// What the change marks compare the text with (EDITOR-007, EDITOR-135).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum ChangeTrackingMode {
    /// The file's version in the last commit (GITLINK-030).
    #[default]
    Git,
    /// The file as it was opened (EDITOR-007).
    File,
}

impl ChangeTrackingMode {
    /// Returns its name as the settings file and the editor's state write it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Git => "git",
            Self::File => "file",
        }
    }
}

/// The setting that decides what change marks compare the text with (EDITOR-007, EDITOR-135).
pub(crate) const CHANGE_TRACKING_MODE: Setting<ChangeTrackingMode> = Setting {
    name: "editor.change-tracking-mode",
    default: ChangeTrackingMode::Git,
    description: "What change marks compare the text with: the file's version in the last commit (git) or the file as it was opened (file).",
};

/// Registers the setting of the change marks.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the setting is already registered.
pub(crate) fn register_change_tracking(app: &mut App) -> Result<(), CommandError> {
    SettingsRegistry::register(app, &CHANGE_TRACKING_MODE).map_err(|name| CommandError::DuplicateId { id: CommandId::new(name) })
}

/// What the editor's marks are compared with, as the editor's state writes it (EDITOR-135).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ComparedWith {
    /// The file as it was opened or last saved (EDITOR-007).
    #[default]
    File,
    /// The file's version in the last commit (GITLINK-030).
    LastCommit,
}

impl ComparedWith {
    /// Returns its name as the editor's state writes it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::LastCommit => "lastCommit",
        }
    }
}

/// A mark resolved for the text as it is now, in lines counted from 0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResolvedChange {
    /// What kind of change the mark stands for.
    pub(crate) kind: ChangeMarkKind,
    /// For added and changed lines the lines they cover, from the first included to the last excluded; for deleted lines, an empty range at the line
    /// before which they stood, which can be the line after the last.
    pub(crate) lines: Range<usize>,
    /// Whether the change is saved in the file.
    pub(crate) is_saved: bool,
}

/// A mark as the editor draws it in the margin, in pixels from the text area's top left corner.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct FrameChangeMark {
    /// What kind of change the mark stands for.
    pub(crate) kind: ChangeMarkKind,
    /// Whether the change is saved in the file.
    pub(crate) is_saved: bool,
    /// Whether this is a mark of "File changes" (EDITOR-007) rather than of "Git changes" (EDITOR-133).
    pub(crate) is_file_changes: bool,
    /// The top edge.
    pub(crate) top: f32,
    /// The height.
    pub(crate) height: f32,
}

impl FrameChangeMark {
    /// Returns what the mark stands for in words, for its tooltip (EDITOR-133).
    pub(crate) fn description(&self) -> String {
        let kind = match (self.is_file_changes, self.kind) {
            (true, _) | (false, ChangeMarkKind::Changed) => "Changed",
            (false, ChangeMarkKind::Added) => "Added",
            (false, ChangeMarkKind::Deleted) => "Deleted",
        };
        let state = if self.is_saved { "saved" } else { "not saved" };
        format!("{kind}, {state}")
    }
}

/// A mark as the editor draws it in the vertical scroll bar, in pixels from the bar's top.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScrollBarChangeMark {
    /// What kind of change the mark stands for.
    pub(crate) kind: ChangeMarkKind,
    /// Whether the change is saved in the file.
    pub(crate) is_saved: bool,
    /// Whether this is a mark of "File changes" (EDITOR-007) rather than of "Git changes" (EDITOR-133).
    pub(crate) is_file_changes: bool,
    /// The top edge.
    pub(crate) top: f32,
    /// The height.
    pub(crate) height: f32,
}

/// What the provider last said about the file, and whether a request is under way (GITLINK-031).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum ProviderState {
    /// No provider answered for this text: there is none, or the document is not open.
    #[default]
    Unavailable,
    /// A request is under way; the old marks are not shown while it is.
    Pending,
    /// The file has no committed version, so the marks of "File changes" show (EDITOR-134).
    NoCommittedVersion,
    /// Marks the provider gave for a version of the text.
    Marks {
        /// The version the marks were computed for.
        version: TextVersion,
        /// The changes, as the provider gave them.
        changes: Vec<LineChange>,
    },
}

/// The lines of the current text that differ from the saved text (EDITOR-008).
#[derive(Debug, Clone)]
struct SavedDiff {
    /// The lines of the current text that are added or changed since the saved text, as byte ranges.
    changed: Vec<Range<ByteOffset>>,
    /// The places in the current text where the saved text has lines that it lacks, as byte offsets.
    deleted_at: Vec<ByteOffset>,
    /// The lines of the current text that are added or changed since the saved text, counted from 0, in order and not overlapping.
    changed_lines: Vec<Range<usize>>,
    /// The lines before which the saved text has lines that the current text lacks, counted from 0, in order.
    deleted_lines: Vec<usize>,
}

impl SavedDiff {
    /// Works out the differences of `current` from `saved`.
    fn of(saved: &TextSnapshot, current: &TextSnapshot) -> Self {
        let differences = line_changes(saved, current);
        let mut changed = Vec::new();
        let mut deleted_at = Vec::new();
        let mut changed_lines = Vec::new();
        let mut deleted_lines = Vec::new();
        for change in &differences {
            match change.kind {
                ChangeMarkKind::Deleted => {
                    deleted_at.push(change.range.start);
                    deleted_lines.push(boundary_line(current, change.range.start));
                }
                ChangeMarkKind::Added | ChangeMarkKind::Changed => {
                    changed.push(change.range.clone());
                    if let Some(lines) = resolve_line_range(current, &change.range) {
                        changed_lines.push(lines);
                    }
                }
            }
        }
        changed.sort_by_key(|range| range.start);
        merge_ranges(&mut changed);
        changed_lines.sort_by_key(|lines| lines.start);
        merge_ranges(&mut changed_lines);
        deleted_at.sort();
        deleted_lines.sort_unstable();
        deleted_lines.dedup();
        Self { changed, deleted_at, changed_lines, deleted_lines }
    }

    /// Returns whether `change` is saved in the file: none of its lines differs from the saved text, and no deleted line lies in it.
    fn is_saved(&self, change: &LineChange) -> bool {
        match change.kind {
            ChangeMarkKind::Deleted => self.deleted_at.binary_search(&change.range.start).is_err(),
            ChangeMarkKind::Added | ChangeMarkKind::Changed => {
                let first_changed = self.changed.partition_point(|range| range.end <= change.range.start);
                let overlaps = self.changed.get(first_changed).is_some_and(|range| range.start < change.range.end);
                let first_deleted = self.deleted_at.partition_point(|at| *at < change.range.start);
                let contains_deletion = self.deleted_at.get(first_deleted).is_some_and(|at| *at < change.range.end);
                !overlaps && !contains_deletion
            }
        }
    }

    /// Writes the runs of `lines` that share a saved state into `runs`, in order, each with whether its lines are saved (EDITOR-008).
    fn saved_runs(&self, lines: Range<usize>, runs: &mut Vec<(Range<usize>, bool)>) {
        runs.clear();
        if lines.is_empty() {
            return;
        }
        let first_deleted = self.deleted_lines.partition_point(|boundary| *boundary < lines.start);
        if self.deleted_lines.get(first_deleted).is_some_and(|boundary| *boundary < lines.end) {
            runs.push((lines, false));
            return;
        }
        let mut cursor = lines.start;
        let mut index = self.changed_lines.partition_point(|changed| changed.end <= lines.start);
        while let Some(changed) = self.changed_lines.get(index) {
            if changed.start >= lines.end {
                break;
            }
            let start = changed.start.max(lines.start);
            let end = changed.end.min(lines.end);
            if cursor < start {
                push_saved_run(runs, cursor..start, true);
            }
            let unsaved_start = cursor.max(start);
            if unsaved_start < end {
                push_saved_run(runs, unsaved_start..end, false);
            }
            cursor = cursor.max(end);
            index = index.saturating_add(1);
        }
        if cursor < lines.end {
            push_saved_run(runs, cursor..lines.end, true);
        }
    }
}

/// What the editor works out in the background for the text at one version.
#[derive(Debug)]
struct LocalComparison {
    /// The version of the text.
    version: TextVersion,
    /// The differences from the saved text.
    saved: SavedDiff,
    /// The changed lines against the opened text, when the marks may need them.
    file_changes: Option<Vec<LineChange>>,
}

/// How the scroll bar's change marks are laid out (EDITOR-038).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ScrollBarLayout {
    /// How many text rows the document has.
    pub(crate) rows: usize,
    /// How many text rows are in view.
    pub(crate) visible: usize,
    /// The height of the bar.
    pub(crate) track: f32,
    /// The least height of a mark.
    pub(crate) minimum: f32,
}

/// Where the marks in the scroll bar were worked out for.
#[derive(Debug, Clone, PartialEq)]
struct ScrollBarPlace {
    /// The version of the resolved marks.
    revision: u64,
    /// The lines shown as which rows.
    display: rustide_editor::DisplayMap,
    /// The rows, the height of the bar and the least height of a mark.
    layout: ScrollBarLayout,
}

/// The marks in one scroll bar as they were worked out last, and where for. Each pane of a split editor has its own, because its scroll bar has its own
/// height (SPLIT-006).
#[derive(Debug, Default)]
pub(crate) struct ScrollBarMarks(RefCell<Option<(ScrollBarPlace, Rc<[ScrollBarChangeMark]>)>>);

/// The change marks of one open document and how they stay up to date (EDITOR-007, GITLINK-031).
#[derive(Debug)]
pub(crate) struct ChangeTracking {
    /// What the marks are compared with.
    mode: ChangeTrackingMode,
    /// The text as it was opened or last loaded from disk.
    opened: Option<TextSnapshot>,
    /// The text as it was last saved.
    saved: Option<TextSnapshot>,
    /// What the provider last said.
    provider_state: ProviderState,
    /// The local comparison for the version it was worked out for.
    local: Option<LocalComparison>,
    /// The marks resolved for the current text.
    marks: Vec<ResolvedChange>,
    /// What the marks are really compared with (EDITOR-135).
    compared_with: ComparedWith,
    /// Whether nothing is compared and there are no marks: the setting is off (EDITOR-007), or the text is above the size for which marks are shown
    /// (GITLINK-034).
    is_idle: bool,
    /// The lines that a preview draws as changed, counted from 0, if one does.
    previewed_lines: Option<Arc<[Range<usize>]>>,
    /// The marks of the text with these lines, which are drawn in place of `marks` then.
    previewed_marks: Option<Vec<ResolvedChange>>,
    /// How often the resolved marks changed, which tells the scroll bar marks when to be worked out again.
    revision: u64,
    /// The generation of the local comparison under way.
    local_generation: u64,
    /// The generation of the provider request under way.
    provider_generation: u64,
    /// The local comparison under way. Replacing it ends the one before.
    local_task: Option<Task<()>>,
    /// The provider request under way. Replacing it ends the one before.
    provider_task: Option<Task<()>>,
    /// Where the scroll bar marks were worked out for, and the marks.
    scroll_bar: ScrollBarMarks,
    /// Follows the setting and the announcements of the provider.
    _subscriptions: Vec<Subscription>,
}

impl Default for ChangeTracking {
    fn default() -> Self {
        Self {
            mode: ChangeTrackingMode::Git,
            opened: None,
            saved: None,
            provider_state: ProviderState::Unavailable,
            local: None,
            marks: Vec::new(),
            compared_with: ComparedWith::File,
            is_idle: false,
            previewed_lines: None,
            previewed_marks: None,
            revision: 0,
            local_generation: 0,
            provider_generation: 0,
            local_task: None,
            provider_task: None,
            scroll_bar: ScrollBarMarks::default(),
            _subscriptions: Vec::new(),
        }
    }
}

impl ChangeTracking {
    /// Creates the change tracking of a document, which follows the setting and the announcements of the provider while `self` lives.
    pub(crate) fn new(context: &mut Context<'_, EditorView>) -> Self {
        let mode = SettingsRegistry::get(context, &CHANGE_TRACKING_MODE);
        let setting = context.observe_global::<SettingsRegistry>(EditorView::change_tracking_setting_changed);
        let provider = context.observe_global::<ChangeMarks>(EditorView::change_tracking_provider_changed);
        Self { mode, _subscriptions: vec![setting, provider], ..Self::default() }
    }

    /// Forgets everything kept for the text before, such as when another file was loaded into the view.
    pub(crate) fn reset(&mut self) {
        self.opened = None;
        self.saved = None;
        self.provider_state = ProviderState::Unavailable;
        self.local = None;
        self.marks.clear();
        self.compared_with = ComparedWith::File;
        self.is_idle = false;
        self.local_generation = self.local_generation.saturating_add(1);
        self.provider_generation = self.provider_generation.saturating_add(1);
        self.local_task = None;
        self.provider_task = None;
        self.scroll_bar.0.replace(None);
        self.revision = self.revision.saturating_add(1);
    }

    /// Makes `snapshot` the text as it was opened and as it was saved, as when the file is opened or loaded from disk.
    pub(crate) fn open(&mut self, snapshot: TextSnapshot) {
        self.opened = Some(snapshot.clone());
        self.saved = Some(snapshot);
    }

    /// Makes `snapshot` the text as it was last saved.
    pub(crate) fn note_saved(&mut self, snapshot: TextSnapshot) {
        self.saved = Some(snapshot);
    }

    /// Returns why the marks are not those of the changes since the last commit, in a sentence, or `None` when they are, are still being worked out, or are
    /// not shown at all (COMPARE-087).
    pub(crate) const fn reason_against_last_commit(&self) -> Option<&'static str> {
        match (self.is_idle, self.mode, &self.provider_state) {
            (true, _, _) | (false, ChangeTrackingMode::Git, ProviderState::Unavailable | ProviderState::Pending | ProviderState::Marks { .. }) => None,
            (false, ChangeTrackingMode::File, _) => {
                Some("The marks show what changed since the file was opened, not since the last commit. The tracking mode in the options decides that.")
            }
            (false, ChangeTrackingMode::Git, ProviderState::NoCommittedVersion) => {
                Some("The last commit does not have this file, so there is nothing to compare it with.")
            }
        }
    }

    /// Returns the kind of the added or changed lines since the last commit that `line` belongs to and whether they are saved, if it does.
    pub(crate) fn mark_since_commit(&self, line: LineIndex) -> Option<(ChangeMarkKind, bool)> {
        let mark = self.marks_since_commit().iter().find(|mark| mark.lines.contains(&line.get()))?;
        Some((mark.kind, mark.is_saved))
    }

    /// Returns whether something changed at `line` since the last commit: the line itself, or lines that were removed right above or below it.
    pub(crate) fn has_change_since_commit(&self, line: LineIndex) -> bool {
        self.has_change_since_commit_in(&(line..LineIndex::new(line.get().saturating_add(1))))
    }

    /// Returns whether something changed in `lines` since the last commit: one of the lines, or lines that were removed among them or right above or below
    /// them.
    pub(crate) fn has_change_since_commit_in(&self, lines: &Range<LineIndex>) -> bool {
        let (start, end) = (lines.start.get(), lines.end.get());
        let is_in_lines = |mark: &ResolvedChange| {
            let changed = &mark.lines;
            if changed.is_empty() { (start..=end).contains(&changed.start) } else { changed.start < end && start < changed.end }
        };
        self.marks_since_commit().iter().any(is_in_lines)
    }

    /// Returns the marks while they are those of the changes since the last commit, or none.
    fn marks_since_commit(&self) -> &[ResolvedChange] {
        match self.compared_with {
            ComparedWith::LastCommit => &self.marks,
            ComparedWith::File => &[],
        }
    }

    /// Returns whether the local comparison has to work out the changed lines against the opened text too.
    fn needs_file_changes(&self, app: &App) -> bool {
        match self.mode {
            ChangeTrackingMode::File => true,
            ChangeTrackingMode::Git => match &self.provider_state {
                ProviderState::NoCommittedVersion => true,
                ProviderState::Unavailable => ChangeMarks::provider(app).is_none(),
                ProviderState::Pending | ProviderState::Marks { .. } => false,
            },
        }
    }

    /// Returns the marks to draw: those of the text, with the lines that a preview changes (RENAME-011).
    fn drawn_marks(&self) -> &[ResolvedChange] {
        self.previewed_marks.as_deref().unwrap_or(&self.marks)
    }

    /// Works out which marks are drawn, after those of the text or the previewed lines have changed, and has the scroll bar work its own out again.
    fn follow_marks(&mut self) {
        let lines = self.previewed_lines.as_deref().filter(|_| !self.is_idle);
        self.previewed_marks = lines.map(|lines| with_previewed_lines(&self.marks, lines));
        self.revision = self.revision.saturating_add(1);
        self.scroll_bar.0.replace(None);
    }

    /// Returns the marks in the scroll bar, worked out again only when the marks, the view or the size of the bar changed.
    pub(crate) fn scroll_bar_marks(&self, display: &rustide_editor::DisplayMap, line_count: usize, layout: ScrollBarLayout) -> Rc<[ScrollBarChangeMark]> {
        let known = &self.scroll_bar.0;
        let is_current =
            known.borrow().as_ref().is_some_and(|(known, _)| known.revision == self.revision && known.layout == layout && known.display == *display);
        if !is_current {
            let place = ScrollBarPlace { revision: self.revision, display: display.clone(), layout };
            let marks: Rc<[ScrollBarChangeMark]> = scroll_bar_marks_of(self.drawn_marks(), self.compared_with == ComparedWith::File, line_count, &place).into();
            known.replace(Some((place, marks)));
        }
        known.borrow().as_ref().map_or_else(|| Rc::from([]), |(_, marks)| Rc::clone(marks))
    }

    /// Exchanges the marks in the scroll bar as they were worked out last for `other`: those of the scroll bar of another pane of the editor (SPLIT-006).
    pub(crate) const fn exchange_scroll_bar_marks(&mut self, other: &mut ScrollBarMarks) {
        mem::swap(&mut self.scroll_bar, other);
    }

    /// Returns the marks to draw in the margin, from the top of the text to the bottom, in the frame as it is now.
    pub(crate) fn frame_marks(
        &self,
        model: &EditorModel,
        frame: &EditorFrame,
        geometry: &EditorGeometry,
        scroll_top: f32,
        triangle_height: f32,
    ) -> Vec<FrameChangeMark> {
        if self.drawn_marks().is_empty() || frame.rows.is_empty() {
            return Vec::new();
        }
        let is_file_changes = self.compared_with == ComparedWith::File;
        let mut marks = row_marks(self, model, frame, is_file_changes, geometry.line_height);
        marks.extend(deleted_triangles(self, model, geometry, frame, scroll_top, triangle_height));
        marks.sort_by(|first, second| first.top.partial_cmp(&second.top).unwrap_or(Ordering::Equal));
        marks
    }
}

impl EditorView {
    /// Starts change tracking for the text just loaded into the view.
    pub(crate) fn change_tracking_loaded(&mut self, context: &mut Context<'_, Self>) {
        // An embedded editor has no change marks (PEEK-005).
        if self.embedding.is_inside() {
            return;
        }
        let Some(snapshot) = self.model().map(EditorModel::snapshot) else { return };
        self.change_tracking.reset();
        self.change_tracking.open(snapshot);
        self.follow_change_tracking(context);
    }

    /// Brings the marks up to date after the text changed, was loaded from disk or was saved. Those of a document that came back with others wait until it is
    /// shown (SOLSTATE-034).
    pub(crate) fn follow_change_tracking(&mut self, context: &mut Context<'_, Self>) {
        if self.embedding.is_inside() || self.coming_back.waits_to_be_shown {
            return;
        }
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        if !self.followed_settings.is_on(EditorSwitch::TrackChanges) || snapshot.length().get() > MAXIMUM_CHANGE_MARK_BYTES {
            self.change_tracking.is_idle = true;
            self.change_tracking.marks.clear();
            self.change_tracking.compared_with = ComparedWith::File;
            self.change_tracking.local = None;
            self.change_tracking.local_task = None;
            self.change_tracking.provider_task = None;
            self.change_tracking.local_generation = self.change_tracking.local_generation.saturating_add(1);
            self.change_tracking.provider_generation = self.change_tracking.provider_generation.saturating_add(1);
            self.change_tracking.provider_state = ProviderState::Unavailable;
            self.change_tracking.follow_marks();
            return;
        }
        self.change_tracking.is_idle = false;
        if self.change_tracking.opened.is_none() {
            self.change_tracking.opened = Some(snapshot.clone());
        }
        if self.change_tracking.saved.is_none() {
            self.change_tracking.saved = Some(snapshot);
        }
        let has_provider = ChangeMarks::provider(context).is_some();
        if self.change_tracking.mode == ChangeTrackingMode::Git && has_provider {
            if !matches!(self.change_tracking.provider_state, ProviderState::NoCommittedVersion) {
                self.request_provider_marks(context);
            }
        } else {
            self.change_tracking.provider_generation = self.change_tracking.provider_generation.saturating_add(1);
            self.change_tracking.provider_task = None;
            self.change_tracking.provider_state = ProviderState::Unavailable;
        }
        self.request_local_comparison(context);
        self.rebuild_change_marks(context);
    }

    /// Brings the marks up to date after the document was saved, which changes which changes are saved.
    pub(crate) fn follow_change_tracking_after_save(&mut self, context: &mut Context<'_, Self>) {
        if self.change_tracking.is_idle {
            return;
        }
        if self.change_tracking.opened.is_some() {
            self.request_local_comparison(context);
            self.rebuild_change_marks(context);
        }
    }

    /// Starts comparing the text of the model in the background with the opened and saved texts it was given.
    fn request_local_comparison(&mut self, context: &mut Context<'_, Self>) {
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let (Some(opened), Some(saved)) = (self.change_tracking.opened.clone(), self.change_tracking.saved.clone()) else { return };
        let include_file_changes = self.change_tracking.needs_file_changes(context);
        self.change_tracking.local_generation = self.change_tracking.local_generation.saturating_add(1);
        let generation = self.change_tracking.local_generation;
        let comparing = context.background_spawn(async move { compare_locally(&snapshot, &opened, &saved, include_file_changes) });
        self.change_tracking.local_task = Some(context.spawn(async move |view, task_context| {
            let comparison = comparing.await;
            let applied = view.update(task_context, |this, update_context| {
                if this.change_tracking.local_generation != generation {
                    return;
                }
                let Some(current_version) = this.model().map(EditorModel::version) else { return };
                if comparison.version != current_version {
                    return;
                }
                this.change_tracking.local = Some(comparison);
                this.rebuild_change_marks(update_context);
                update_context.notify();
            });
            if let Err(error) = applied {
                tracing::debug!(%error, "an editor closed before its change marks were compared");
            }
        }));
    }

    /// Asks the provider for the marks of the file at the text as it is now, away from the user interface thread (GITLINK-031, GITLINK-032).
    pub(crate) fn request_provider_marks(&mut self, context: &mut Context<'_, Self>) {
        if self.change_tracking.is_idle {
            return;
        }
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        let Some(provider) = ChangeMarks::provider(context) else {
            self.change_tracking.provider_state = ProviderState::Unavailable;
            return;
        };
        let path = self.file_path().to_path_buf();
        self.change_tracking.provider_generation = self.change_tracking.provider_generation.saturating_add(1);
        let generation = self.change_tracking.provider_generation;
        self.change_tracking.provider_state = ProviderState::Pending;
        let computing = context.background_spawn(async move { provider.change_marks(&path, &snapshot) });
        self.change_tracking.provider_task = Some(context.spawn(async move |view, task_context| {
            let reading = computing.await;
            let applied = view.update(task_context, |this, update_context| {
                if this.change_tracking.provider_generation != generation {
                    return;
                }
                this.take_provider_reading(reading, update_context);
            });
            if let Err(error) = applied {
                tracing::debug!(%error, "an editor closed before its change marks arrived");
            }
        }));
    }

    /// Takes `reading` from the provider, which was asked for the text as it is now.
    fn take_provider_reading(&mut self, reading: ChangeMarksReading, context: &mut Context<'_, Self>) {
        let Some(version) = self.model().map(EditorModel::version) else { return };
        match reading {
            ChangeMarksReading::Marks { version: marks_version, changes } if marks_version == version => {
                self.change_tracking.provider_state = ProviderState::Marks { version: marks_version, changes };
                self.rebuild_change_marks(context);
            }
            ChangeMarksReading::Marks { .. } => {
                // Marks of another text cannot be mapped safely and are dropped (AGENTS.md rule 25).
                self.change_tracking.provider_state = ProviderState::Pending;
                self.rebuild_change_marks(context);
            }
            ChangeMarksReading::NoCommittedVersion => {
                self.change_tracking.provider_state = ProviderState::NoCommittedVersion;
                let needs_local = self.change_tracking.local.as_ref().is_none_or(|local| local.version != version || local.file_changes.is_none());
                if needs_local {
                    self.request_local_comparison(context);
                }
                self.rebuild_change_marks(context);
            }
        }
        context.notify();
    }

    /// Drops the marks and asks again when the setting of the change tracking mode changed.
    fn change_tracking_setting_changed(&mut self, context: &mut Context<'_, Self>) {
        let mode = SettingsRegistry::get(context, &CHANGE_TRACKING_MODE);
        if mode == self.change_tracking.mode {
            return;
        }
        self.change_tracking.mode = mode;
        self.change_tracking.provider_generation = self.change_tracking.provider_generation.saturating_add(1);
        self.change_tracking.provider_task = None;
        self.change_tracking.provider_state = ProviderState::Unavailable;
        self.follow_change_tracking(context);
        context.notify();
    }

    /// Drops the old marks and asks again when the provider or what it compares files with changed (GITLINK-002).
    fn change_tracking_provider_changed(&mut self, context: &mut Context<'_, Self>) {
        if self.change_tracking.mode != ChangeTrackingMode::Git || self.change_tracking.is_idle {
            return;
        }
        self.change_tracking.provider_generation = self.change_tracking.provider_generation.saturating_add(1);
        self.change_tracking.provider_task = None;
        self.change_tracking.provider_state = ProviderState::Unavailable;
        if ChangeMarks::provider(context).is_some() {
            self.request_provider_marks(context);
        }
        self.rebuild_change_marks(context);
        context.notify();
    }

    /// Draws `lines`, which are counted from 0, in order and apart, as changed and not saved, as a preview has them (RENAME-011), or the marks of the text as
    /// they are again. The marks that automation reads stay those of the text.
    pub(crate) fn preview_changed_lines(&mut self, lines: Option<Arc<[Range<usize>]>>) {
        // An embedded editor has no change marks (PEEK-005).
        let lines = lines.filter(|_| !self.embedding.is_inside());
        let is_known = match (&self.change_tracking.previewed_lines, &lines) {
            (Some(known), Some(lines)) => Arc::ptr_eq(known, lines),
            (known, lines) => known.is_none() && lines.is_none(),
        };
        if !is_known {
            self.change_tracking.previewed_lines = lines;
            self.change_tracking.follow_marks();
        }
    }

    /// Works out the marks of the current text from the local comparison and what the provider said.
    pub(crate) fn rebuild_change_marks(&mut self, context: &mut Context<'_, Self>) {
        let Some(model) = self.model() else { return };
        let snapshot = model.snapshot();
        if self.change_tracking.is_idle {
            self.change_tracking.marks.clear();
            self.change_tracking.compared_with = ComparedWith::File;
            self.finish_rebuild();
            return;
        }
        let resolved = self.resolve_current_marks(&snapshot, context);
        let (marks, compared_with) = resolved;
        self.change_tracking.marks = marks;
        self.change_tracking.compared_with = compared_with;
        self.finish_rebuild();
    }

    /// Returns the marks of `snapshot` and what they are compared with, as the sources stand now.
    fn resolve_current_marks(&self, snapshot: &TextSnapshot, app: &App) -> (Vec<ResolvedChange>, ComparedWith) {
        let tracking = &self.change_tracking;
        let Some(local) = tracking.local.as_ref().filter(|local| local.version == snapshot.version()) else {
            return (Vec::new(), ComparedWith::File);
        };
        let has_provider = ChangeMarks::provider(app).is_some();
        if tracking.mode == ChangeTrackingMode::Git && has_provider {
            match &tracking.provider_state {
                ProviderState::Marks { version, changes } if *version == snapshot.version() => {
                    let marks = resolve_changes(snapshot, changes.iter(), &local.saved, None);
                    return (marks, ComparedWith::LastCommit);
                }
                ProviderState::Marks { .. } | ProviderState::Pending | ProviderState::Unavailable => {
                    return (Vec::new(), ComparedWith::File);
                }
                ProviderState::NoCommittedVersion => {}
            }
        }
        let Some(changes) = local.file_changes.as_deref() else { return (Vec::new(), ComparedWith::File) };
        let marks =
            resolve_changes(snapshot, changes.iter().filter(|change| change.kind != ChangeMarkKind::Deleted), &local.saved, Some(ChangeMarkKind::Changed));
        (marks, ComparedWith::File)
    }

    /// Notes that the resolved marks changed, so that the scroll bar works them out again.
    fn finish_rebuild(&mut self) {
        self.change_tracking.follow_marks();
    }

    /// Returns the change tracking fields of the document's state (EDITOR-135).
    pub(crate) fn change_tracking_state(&self) -> serde_json::Value {
        let marks: Vec<serde_json::Value> = self
            .change_tracking
            .marks
            .iter()
            .map(|mark| match mark.kind {
                ChangeMarkKind::Deleted => serde_json::json!({
                    "kind": "deleted",
                    "line": mark.lines.start.saturating_add(1),
                    "isSaved": mark.is_saved,
                }),
                ChangeMarkKind::Added | ChangeMarkKind::Changed => serde_json::json!({
                    "kind": if mark.kind == ChangeMarkKind::Added { "added" } else { "changed" },
                    "startLine": mark.lines.start.saturating_add(1),
                    "endLine": mark.lines.end,
                    "isSaved": mark.is_saved,
                }),
            })
            .collect();
        serde_json::json!({
            "changeTrackingMode": self.change_tracking.mode.name(),
            "changesComparedWith": self.change_tracking.compared_with.name(),
            "changeMarks": marks,
        })
    }
}

/// Returns the comparison of `snapshot` with the opened and saved texts, worked out away from the user interface thread.
fn compare_locally(snapshot: &TextSnapshot, opened: &TextSnapshot, saved: &TextSnapshot, include_file_changes: bool) -> LocalComparison {
    let saved_diff = SavedDiff::of(saved, snapshot);
    let file_changes = include_file_changes.then_some(line_changes(opened, snapshot));
    LocalComparison { version: snapshot.version(), saved: saved_diff, file_changes }
}

/// Returns the resolved marks for `changes` of `snapshot`, with their saved state from `saved`.
fn resolve_changes<'change>(
    snapshot: &TextSnapshot,
    changes: impl Iterator<Item = &'change LineChange>,
    saved: &SavedDiff,
    kind_override: Option<ChangeMarkKind>,
) -> Vec<ResolvedChange> {
    let mut ordered: Vec<&LineChange> = changes.collect();
    ordered.sort_by_key(|change| change.range.start);
    let mut marks: Vec<ResolvedChange> = Vec::new();
    let mut runs: Vec<(Range<usize>, bool)> = Vec::new();
    for change in ordered {
        let Some((kind, lines)) = resolve_one(snapshot, change, kind_override) else { continue };
        if kind == ChangeMarkKind::Deleted {
            let is_saved = saved.is_saved(change);
            push_merged(&mut marks, ResolvedChange { kind, lines, is_saved });
        } else {
            saved.saved_runs(lines, &mut runs);
            for (run_lines, is_saved) in &runs {
                push_merged(&mut marks, ResolvedChange { kind, lines: run_lines.clone(), is_saved: *is_saved });
            }
        }
    }
    marks
}

/// Returns the kind and the lines in `snapshot` that `change` stands for, or `None` for an empty range.
fn resolve_one(snapshot: &TextSnapshot, change: &LineChange, kind_override: Option<ChangeMarkKind>) -> Option<(ChangeMarkKind, Range<usize>)> {
    let kind = kind_override.unwrap_or(change.kind);
    if kind == ChangeMarkKind::Deleted {
        let boundary = boundary_line(snapshot, change.range.start);
        return Some((kind, boundary..boundary));
    }
    resolve_line_range(snapshot, &change.range).map(|lines| (kind, lines))
}

/// Returns the lines in `snapshot` that the byte `range` covers, or `None` for an empty range.
fn resolve_line_range(snapshot: &TextSnapshot, range: &Range<ByteOffset>) -> Option<Range<usize>> {
    if range.end <= range.start {
        return None;
    }
    let start = snapshot.line_of(range.start).get();
    let end = line_exclusive_at(snapshot, range.end);
    (start < end).then_some(start..end)
}

/// Joins the ranges of `ranges`, which are in order by their starts, where they touch or overlap.
fn merge_ranges<Position: Ord>(ranges: &mut Vec<Range<Position>>) {
    let mut merged: Vec<Range<Position>> = Vec::with_capacity(ranges.len());
    for range in ranges.drain(..) {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => {
                if range.end > last.end {
                    last.end = range.end;
                }
            }
            _ => merged.push(range),
        }
    }
    *ranges = merged;
}

/// Adds `lines` to `runs` with `is_saved`, joining it with the last run when both have the same saved state and touch.
fn push_saved_run(runs: &mut Vec<(Range<usize>, bool)>, lines: Range<usize>, is_saved: bool) {
    if let Some(last) = runs.last_mut()
        && last.1 == is_saved
        && last.0.end == lines.start
    {
        last.0.end = lines.end;
        return;
    }
    runs.push((lines, is_saved));
}

/// Adds `mark` to `marks`, joining it with the last one when both are of lines, of the same kind and saved state, and touch.
fn push_merged(marks: &mut Vec<ResolvedChange>, mark: ResolvedChange) {
    if mark.kind != ChangeMarkKind::Deleted
        && let Some(last) = marks.last_mut()
        && last.kind == mark.kind
        && last.is_saved == mark.is_saved
        && last.lines.end == mark.lines.start
    {
        last.lines.end = mark.lines.end;
        return;
    }
    marks.push(mark);
}

/// Returns the line that begins at `offset`, or the line after the last when `offset` is at the end of the text.
fn boundary_line(snapshot: &TextSnapshot, offset: ByteOffset) -> usize {
    if offset >= snapshot.length() {
        return snapshot.line_count();
    }
    let line = snapshot.line_of(offset);
    let start = snapshot.line_start(line).unwrap_or_default();
    if start == offset { line.get() } else { line.get().saturating_add(1) }
}

/// Returns the line after the last line that ends at or before `offset`: the line that begins at `offset`, or the one after it when `offset` is inside it.
fn line_exclusive_at(snapshot: &TextSnapshot, offset: ByteOffset) -> usize {
    if offset >= snapshot.length() {
        let last = snapshot.last_line();
        let starts_at_end = snapshot.line_start(last).is_some_and(|start| start == offset);
        return if starts_at_end { last.get() } else { snapshot.line_count() };
    }
    let line = snapshot.line_of(offset);
    let start = snapshot.line_start(line).unwrap_or_default();
    if start == offset { line.get() } else { line.get().saturating_add(1) }
}

/// Returns `marks`, which are in order and apart, with `lines` changed and not saved too. A line that is marked keeps its kind.
fn with_previewed_lines(marks: &[ResolvedChange], lines: &[Range<usize>]) -> Vec<ResolvedChange> {
    let unsaved = |kind, covered| ResolvedChange { kind, lines: covered, is_saved: false };
    let mut found = Vec::with_capacity(marks.len().saturating_add(lines.len()));
    let mut waiting = lines.iter().cloned();
    let mut next = waiting.next();
    for mark in marks {
        // What lies before the mark.
        while let Some(before) = next.clone().filter(|before| before.start < mark.lines.start) {
            found.push(unsaved(ChangeMarkKind::Changed, before.start..before.end.min(mark.lines.start)));
            next = if before.end > mark.lines.start { Some(mark.lines.start..before.end) } else { waiting.next() };
        }
        if mark.lines.is_empty() {
            found.push(mark.clone());
            continue;
        }
        let mut at = mark.lines.start;
        while let Some(inside) = next.clone().filter(|inside| inside.start < mark.lines.end) {
            if at < inside.start {
                found.push(ResolvedChange { lines: at..inside.start, ..mark.clone() });
            }
            at = inside.end.min(mark.lines.end);
            found.push(unsaved(mark.kind, inside.start..at));
            next = if inside.end > mark.lines.end { Some(mark.lines.end..inside.end) } else { waiting.next() };
        }
        if at < mark.lines.end {
            found.push(ResolvedChange { lines: at..mark.lines.end, ..mark.clone() });
        }
    }
    found.extend(next.into_iter().chain(waiting).map(|rest| unsaved(ChangeMarkKind::Changed, rest)));
    found
}

/// Returns the marks of the visible rows of `frame`, one mark around a run of neighboring rows with the same kind and saved state.
fn row_marks(tracking: &ChangeTracking, model: &EditorModel, frame: &EditorFrame, is_file_changes: bool, line_height: f32) -> Vec<FrameChangeMark> {
    let display = model.outlining().display_map();
    let line_count = model.snapshot().line_count();
    let row_count = display.row_count();
    let mut marks: Vec<FrameChangeMark> = Vec::new();
    let first_line = frame.rows.first().map_or(0, |row| row.number.saturating_sub(1));
    let mut next_mark = first_mark_at_or_after(tracking.drawn_marks(), first_line);
    let mut previous_marked_row: Option<usize> = None;
    for (index, row) in frame.rows.iter().enumerate() {
        let line = LineIndex::new(row.number.saturating_sub(1));
        let display_row = display.row_of_line(line);
        let start = line.get();
        let end = if display_row.get().saturating_add(1) < row_count {
            display.line_of_row(DisplayRow::new(display_row.get().saturating_add(1))).get()
        } else {
            line_count
        }
        .max(start.saturating_add(1));
        let Some((kind, is_saved)) = row_mark(tracking, start..end, &mut next_mark) else {
            previous_marked_row = None;
            continue;
        };
        let bottom = row.top + line_height;
        let is_adjacent = previous_marked_row.is_some_and(|previous| previous.saturating_add(1) == index);
        match marks.last_mut() {
            Some(last) if is_adjacent && last.kind == kind && last.is_saved == is_saved => last.height = bottom - last.top,
            _ => marks.push(FrameChangeMark { kind, is_saved, is_file_changes, top: row.top, height: line_height }),
        }
        previous_marked_row = Some(index);
    }
    marks
}

/// Returns the first index in `marks` that can affect lines at or below `first_line`.
fn first_mark_at_or_after(marks: &[ResolvedChange], first_line: usize) -> usize {
    marks.partition_point(|mark| match mark.kind {
        ChangeMarkKind::Deleted => mark.lines.start <= first_line,
        ChangeMarkKind::Added | ChangeMarkKind::Changed => mark.lines.end <= first_line,
    })
}

/// Returns the aggregated mark of the lines `lines` of one visible row, which hides them all inside a collapsed row.
fn row_mark(tracking: &ChangeTracking, lines: Range<usize>, next_mark: &mut usize) -> Option<(ChangeMarkKind, bool)> {
    let mut found: Option<(ChangeMarkKind, bool)> = None;
    while let Some(mark) = tracking.drawn_marks().get(*next_mark) {
        let is_before = match mark.kind {
            ChangeMarkKind::Deleted => mark.lines.start <= lines.start,
            ChangeMarkKind::Added | ChangeMarkKind::Changed => mark.lines.end <= lines.start,
        };
        if !is_before {
            break;
        }
        *next_mark = next_mark.saturating_add(1);
    }
    let mut index = *next_mark;
    while let Some(mark) = tracking.drawn_marks().get(index) {
        if mark.lines.start >= lines.end {
            break;
        }
        let affects = match mark.kind {
            ChangeMarkKind::Deleted => mark.lines.start > lines.start && mark.lines.start < lines.end,
            ChangeMarkKind::Added | ChangeMarkKind::Changed => mark.lines.start < lines.end && lines.start < mark.lines.end,
        };
        if affects {
            let kind = if mark.kind == ChangeMarkKind::Deleted { ChangeMarkKind::Changed } else { mark.kind };
            found = Some(match found {
                None => (kind, mark.is_saved),
                Some((known_kind, known_saved)) => (merge_kinds(known_kind, kind), known_saved && mark.is_saved),
            });
        }
        index = index.saturating_add(1);
    }
    found
}

/// Returns the kind of a collapsed row that hides changes of `first` and `second` kinds (EDITOR-008).
const fn merge_kinds(first: ChangeMarkKind, second: ChangeMarkKind) -> ChangeMarkKind {
    if matches!(first, ChangeMarkKind::Added) && matches!(second, ChangeMarkKind::Added) { ChangeMarkKind::Added } else { ChangeMarkKind::Changed }
}

/// Returns the triangles of deleted lines that lie between visible lines of `frame` (EDITOR-133).
fn deleted_triangles(
    tracking: &ChangeTracking,
    model: &EditorModel,
    geometry: &EditorGeometry,
    frame: &EditorFrame,
    scroll_top: f32,
    triangle_height: f32,
) -> Vec<FrameChangeMark> {
    let display = model.outlining().display_map();
    let line_count = model.snapshot().line_count();
    let last_row = DisplayRow::new(display.row_count().saturating_sub(1));
    let first_line = frame.rows.first().map_or(0, |row| row.number.saturating_sub(1));
    let last_line = frame.rows.last().map_or(first_line, |row| row.number.saturating_sub(1));
    let start = tracking.drawn_marks().partition_point(|mark| mark.lines.start < first_line);
    let end = tracking.drawn_marks().partition_point(|mark| mark.lines.start <= last_line.saturating_add(1));
    let visible = tracking.drawn_marks().get(start..end).map_or(&[][..], |marks| marks);
    let mut found = Vec::new();
    for mark in visible.iter().filter(|mark| mark.kind == ChangeMarkKind::Deleted) {
        let boundary = mark.lines.start;
        let is_hidden = boundary < line_count && display.is_hidden(LineIndex::new(boundary));
        if is_hidden {
            continue;
        }
        let boundary_y = if boundary == 0 {
            geometry.y_of_shown_row(display, DisplayRow::new(0), scroll_top)
        } else if boundary >= line_count {
            geometry.y_of_shown_row(display, last_row, scroll_top) + geometry.line_height
        } else {
            let row = display.row_of_line(LineIndex::new(boundary));
            geometry.y_of_shown_row(display, row, scroll_top)
        };
        let in_frame = frame.rows.iter().any(|row| boundary_y >= row.top && boundary_y <= row.top + geometry.line_height);
        if !in_frame {
            continue;
        }
        found.push(FrameChangeMark {
            kind: ChangeMarkKind::Deleted,
            is_saved: mark.is_saved,
            is_file_changes: false,
            top: boundary_y - triangle_height / 2.0,
            height: triangle_height,
        });
    }
    found
}

/// Returns the marks in the scroll bar for `marks`, at the places that match their lines (EDITOR-038).
fn scroll_bar_marks_of(marks: &[ResolvedChange], is_file_changes: bool, line_count: usize, place: &ScrollBarPlace) -> Vec<ScrollBarChangeMark> {
    if marks.is_empty() {
        return Vec::new();
    }
    let layout = place.layout;
    let rows = layout.rows.max(1);
    // How tall one row of the text is in the mapped part of the bar.
    let (_, marked_height) = marked_part(layout.rows, layout.visible, layout.track, layout.minimum);
    let step = (marked_height - layout.minimum) / to_float(rows.saturating_sub(1).max(1));
    let mut found = Vec::with_capacity(marks.len());
    for mark in marks {
        match mark.kind {
            ChangeMarkKind::Deleted => {
                // Reference hints take no room here: the marks stand for the lines of the text (EDITOR-038).
                let offset = if mark.lines.start == 0 {
                    0.0
                } else if mark.lines.start >= line_count {
                    to_float(place.display.row_count().saturating_sub(1))
                } else {
                    to_float(place.display.row_of_line(LineIndex::new(mark.lines.start)).get())
                };
                let height = (step + layout.minimum).min(layout.track).max(layout.minimum);
                let boundary = mark_top(offset, rows, layout.visible, layout.track, layout.minimum);
                let top = (boundary - layout.minimum / 2.0).clamp(0.0, (layout.track - height).max(0.0));
                found.push(ScrollBarChangeMark { kind: ChangeMarkKind::Deleted, is_saved: mark.is_saved, is_file_changes, top, height });
            }
            ChangeMarkKind::Added | ChangeMarkKind::Changed => {
                let start_line = mark.lines.start.min(line_count.saturating_sub(1));
                let end_line = mark.lines.end.saturating_sub(1).min(line_count.saturating_sub(1));
                let start_offset = to_float(place.display.row_of_line(LineIndex::new(start_line)).get());
                // The mark reaches past the last line it covers, not only to its top.
                let end_offset = to_float(place.display.row_of_line(LineIndex::new(end_line)).get()) + 1.0;
                let top = mark_top(start_offset, rows, layout.visible, layout.track, layout.minimum);
                let bottom = mark_top(end_offset, rows, layout.visible, layout.track, layout.minimum) + layout.minimum;
                found.push(ScrollBarChangeMark { kind: mark.kind, is_saved: mark.is_saved, is_file_changes, top, height: (bottom - top).max(layout.minimum) });
            }
        }
    }
    found
}

#[cfg(test)]
#[path = "../tests/unit/change_tracking.rs"]
mod tests;
