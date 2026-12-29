//! The [`MergeEditorTab`] type: both versions of a file in conflict above the result, in a tab of its own (specs/git/merge-editor.md).

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::{
        Arc, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use async_channel::Sender;
use gpui::{
    AnyElement, AnyView, App, AppContext as _, AsyncApp, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, WeakEntity, Window, div,
};
use rustide_commands::{CommandArguments, CommandOrigin};
use rustide_editor::StepId;
use rustide_editor_view::{EditorView, TextInTab, TextInTabEditing, ViewPlace};
use rustide_platform::PathDestination;
use rustide_text::{LineIndex, MergeBlock, MergeBlockKind, MergeSide, TextComparison, TextEncoding, TextPosition, TextVersion};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DocumentView, DocumentVisibility, DocumentWell, FileAccess, QuestionService, SEARCH_CLOSED_TO_AGENTS, SystemEncoding,
    TextPart, TextStep, TextSurfaceHandle, UndoDirection, to_color, to_pixels,
};
use rustide_workspace::{FileFingerprint, TextFile};
use serde_json::{Value, json};

use crate::{
    AcceptedMerge, BlockChoice, BlockDirection, GitService, MergeResult, PlannedClick, RepositoryPath, ResultPlace,
    compare_conflict::ConflictVersion,
    compared_commits_commands::ended,
    history_window::run_command_later,
    merge_commands::{LOAD_MERGE_AGAIN, MERGE_KEY_CONTEXT, OTHER_REPOSITORY},
    merge_editor_view::MergeControls,
    merge_look::MergeLook,
    merge_part::MergePart,
    merge_questions::{ACCEPT_ANSWER, AcceptMergeFacts, DISCARD_ANSWER, close_merge_question},
    merge_reading::{MergeReading, ReadMerge, check_can_merge, is_in_conflict},
    merge_rows::MergeRows,
    merge_run::read_ordinary_file,
    repository_state::RepositoryState,
};

/// Why something that needs the texts does nothing yet.
const NOT_LOADED: &str = "The versions of the file are not loaded.";

/// Why something waits while the merge is accepted.
const IS_ACCEPTING: &str = "The merge is being accepted.";

/// What is said when nobody told how accepting ended: the question was cancelled, or the operation was dropped.
const NOT_ACCEPTED: &str = "The merge was not accepted.";

/// Whether open conflicts are asked about before a merge is accepted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MergeQuestion {
    /// They are (MERGEEDITOR-061).
    Asks,
    /// Another question has said so already (MERGEEDITOR-064).
    Decided,
}

/// Why accepting is off until the versions are read anew (MERGEEDITOR-065).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BarReason {
    /// The file on disk is not as it was.
    Changed,
    /// The file is not in conflict any more.
    Ended,
}

impl BarReason {
    /// Returns the name that the state has for it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Ended => "ended",
        }
    }

    /// Returns what the bar says.
    pub(crate) const fn sentence(self) -> &'static str {
        match self {
            Self::Changed => "The file has changed on the disk since its versions were read, so this merge cannot be accepted.",
            Self::Ended => "The conflict of this file has ended outside of this editor, so this merge cannot be accepted.",
        }
    }
}

/// The versions and what is decided about them.
pub(crate) struct LoadedMerge {
    /// What is decided about each block.
    pub(crate) result: MergeResult,
    /// Where the changed words of the upper texts are, with the incoming one at the left.
    pub(crate) comparison: TextComparison,
    /// How the three texts are laid out beside each other.
    pub(crate) rows: MergeRows,
    /// For which version of the layout and how many lines of the result that was worked out.
    laid_out: Option<(u64, usize)>,
    /// The editors that show the texts, in the order of [`MergePart::ALL`].
    editors: [Entity<EditorView>; 3],
    /// How far each was scrolled when they were brought together last.
    seen_places: [Option<ViewPlace>; 3],
    /// The line of the caret of each then.
    seen_lines: [Option<LineIndex>; 3],
    /// The encoding of the current version (MERGEEDITOR-072).
    encoding: TextEncoding,
    /// What the file on disk holds for all that is known, or `None` when there is none.
    fingerprint: Option<FileFingerprint>,
    /// Where the path of the file leads.
    destination: PathDestination,
    /// The version of the result's text that [`Self::result`] knows.
    seen: TextVersion,
    /// The block that was gone to last, with the caret of each part then. One without text cannot be told from the lines above by the caret alone.
    remembered: Option<(usize, [Option<TextPosition>; 3])>,
    /// Tell when an editor changes, is scrolled or moves its caret.
    _following: [Subscription; 3],
}

impl LoadedMerge {
    /// Returns the editor of `part`.
    pub(crate) const fn editor(&self, part: MergePart) -> &Entity<EditorView> {
        part.of(&self.editors)
    }

    /// Returns the lines of the result that the block `index` has.
    pub(crate) fn result_lines(&self, index: usize, app: &App) -> Option<Range<LineIndex>> {
        Some(self.result.lines(index, &self.editor(MergePart::Result).read(app).text_snapshot()?))
    }

    /// Returns where the caret of each part is.
    fn carets(&self, app: &App) -> [Option<TextPosition>; 3] {
        MergePart::ALL.map(|part| self.editor(part).read(app).caret_position())
    }

    /// Returns the line of the caret of each part.
    fn caret_lines(&self, app: &App) -> [Option<LineIndex>; 3] {
        self.carets(app).map(|caret| caret.map(|position| position.line))
    }

    /// Lays the texts out anew when lines were taken or written, or came or went (MERGEEDITOR-026, MERGEEDITOR-054). Returns whether it did.
    fn lay_out(&mut self, app: &mut App) -> bool {
        let Some(text) = self.editor(MergePart::Result).read(app).text_snapshot() else { return false };
        let laid_out = Some((self.result.layout_version(), text.line_count()));
        if self.laid_out == laid_out {
            return false;
        }
        self.laid_out = laid_out;
        self.rows = MergeRows::new(&self.result, &text);
        for part in MergePart::ALL {
            let rooms = self.rows.rooms(part).clone();
            self.editor(part).clone().update(app, |editor, context| editor.set_row_rooms(rooms, context));
        }
        true
    }

    /// Scrolls and zooms the other texts to where that of `part` is when it was moved since they were brought together, or in any case after `None` was put
    /// in the place of what is known (MERGEEDITOR-054).
    fn scroll_together(&mut self, part: MergePart, app: &mut App) {
        let Some(place) = self.editor(part).read(app).view_place() else { return };
        if *part.of(&self.seen_places) == Some(place) {
            return;
        }
        for other in MergePart::ALL.into_iter().filter(|other| *other != part) {
            self.editor(other).clone().update(app, |editor, context| editor.take_view_place(place, context));
        }
        self.seen_places = MergePart::ALL.map(|each| self.editor(each).read(app).view_place());
    }

    /// Brings the other texts to where that of `part` is, whichever was moved last.
    fn bring_together(&mut self, part: MergePart, app: &mut App) {
        self.seen_places = [None; 3];
        self.scroll_together(part, app);
    }

    /// Puts the carets of the other texts beside that of `part` when that has gone to another line, or always when `None` is known of it (MERGEEDITOR-054).
    fn follow_caret(&mut self, part: MergePart, app: &mut App) {
        let editor = self.editor(part).read(app);
        let line = editor.caret_position().map(|position| position.line);
        let Some(depth) = editor.caret_depth().filter(|_| *part.of(&self.seen_lines) != line) else { return };
        for other in MergePart::ALL.into_iter().filter(|other| *other != part) {
            self.editor(other).clone().update(app, |view, context| view.put_caret_at_depth(depth, context));
        }
        self.seen_lines = self.caret_lines(app);
    }

    /// Returns where the caret of `part` is among the blocks.
    fn place(&self, part: MergePart, app: &App) -> Option<ResultPlace> {
        let caret = self.editor(part).read(app).caret_position()?;
        if let Some((index, carets)) = &self.remembered
            && *part.of(carets) == Some(caret)
        {
            return Some(ResultPlace::InBlock(*index));
        }
        let Some(side) = part.side() else {
            let text = self.editor(part).read(app).text_snapshot()?;
            return Some(self.result.place_at(text.offset_of(caret)));
        };
        let blocks = self.result.merge().blocks();
        let above = blocks.partition_point(|block| block.lines(side).end <= caret.line);
        let is_inside = blocks.get(above).is_some_and(|block| block.lines(side).contains(&caret.line));
        Some(if is_inside { ResultPlace::InBlock(above) } else { ResultPlace::AboveBlock(above) })
    }

    /// Takes over what was typed in the result since it was looked at last (MERGEEDITOR-040, MERGEEDITOR-042). Returns whether there was anything.
    fn note_typing(&mut self, app: &App) -> bool {
        let editor = self.editor(MergePart::Result).read(app);
        let Some(model) = editor.model() else { return false };
        let version = model.version();
        if version == self.seen {
            return false;
        }
        match model.edits_since(self.seen) {
            Ok(edits) => {
                let step = editor.step_ids(UndoDirection::Undo, 0..1).first().copied();
                let name = editor.step_names(UndoDirection::Undo, 0..1).into_iter().next().unwrap_or_else(|| "Typing".into());
                self.result.note_edits(&edits, step, name);
            }
            Err(error) => tracing::error!(%error, "what was typed in a merge could not be followed"),
        }
        self.seen = version;
        true
    }

    /// Takes over the version of the result's text after a change that [`Self::result`] is told in another way.
    fn follow_version(&mut self, app: &App) {
        let version = self.editor(MergePart::Result).read(app).model().map(rustide_editor::EditorModel::version);
        self.seen = version.unwrap_or(self.seen);
    }
}

/// Reading that goes on. Dropping it stops it (MERGEEDITOR-075).
struct ReadingVersions {
    /// Tells the comparison to stop.
    is_stopped: Arc<AtomicBool>,
    /// Takes over what was read.
    _task: Task<()>,
}

impl Drop for ReadingVersions {
    fn drop(&mut self) {
        self.is_stopped.store(true, Ordering::Relaxed);
    }
}

/// Accepting that goes on.
struct Acceptance {
    /// The version of the result that is accepted.
    version: TextVersion,
    /// What the file holds once it was written.
    written: Arc<OnceLock<FileFingerprint>>,
    /// Who waits for the end.
    waiting: Vec<Sender<Result<(), String>>>,
    /// Waits for the end.
    _task: Task<()>,
}

/// The merge editor of a file (MERGEEDITOR-001).
pub(crate) struct MergeEditorTab {
    /// What the document well keeps the tab as. It is in the folder of the file, so that an agent reaches it only where it reaches the file.
    identifier: PathBuf,
    /// The Git feature, which reads the versions and accepts the merge.
    service: WeakEntity<GitService>,
    /// Where the tab is.
    documents: WeakEntity<DocumentWell>,
    /// The repository's top folder.
    top_folder: PathBuf,
    /// The path of the file in the repository.
    place: RepositoryPath,
    /// The file.
    file: PathBuf,
    /// What the incoming and the current side are called, empty when it is not known.
    names: [String; 2],
    /// The versions, once they were read.
    loaded: Option<LoadedMerge>,
    /// Reads them.
    reading: Option<ReadingVersions>,
    /// Accepts the merge.
    acceptance: Option<Acceptance>,
    /// Looks whether the file on disk is as it was.
    looking: Option<Task<()>>,
    /// How the texts are arranged and what is marked in them.
    pub(crate) look: MergeLook,
    /// What the parts around the texts remember.
    pub(crate) controls: MergeControls,
    /// The block at the caret when the tab was drawn last, for the texts, which cannot be asked while they are drawn.
    shown_block: Option<usize>,
    /// The part with the focus.
    part: MergePart,
    /// Whether that part takes the focus when it is drawn next.
    takes_focus: bool,
    /// Why accepting is off.
    bar: Option<BarReason>,
    /// Why the versions could not be read, or why the merge was not accepted.
    problem: Option<SharedString>,
    /// Whether the tab was closed to the agent that opened it.
    is_refused: bool,
    /// Whether the tab is on screen, once somebody has said so.
    visibility: Option<DocumentVisibility>,
    /// What was known of the repository when it was looked at last.
    known_state: Option<Arc<RepositoryState>>,
    /// Grows with everything that the state tells.
    state_number: u64,
    /// Has the focus while there are no texts.
    focus_handle: FocusHandle,
    /// Tells when more is known of the repository.
    _repository: Subscription,
}

impl MergeEditorTab {
    /// Creates the tab in `documents` for the file `(place, file)` of the repository at `top_folder`, which `service` reads. It shows nothing before
    /// [`Self::load`].
    pub(crate) fn new(
        service: &Entity<GitService>,
        documents: &Entity<DocumentWell>,
        top_folder: PathBuf,
        (place, file): (RepositoryPath, PathBuf),
        context: &mut Context<'_, Self>,
    ) -> Self {
        let mut identifier = file.clone().into_os_string();
        identifier.push("|merge");
        Self {
            identifier: identifier.into(),
            service: service.downgrade(),
            documents: documents.downgrade(),
            top_folder,
            place,
            file,
            names: [String::new(), String::new()],
            loaded: None,
            reading: None,
            acceptance: None,
            looking: None,
            look: MergeLook::default(),
            controls: MergeControls::default(),
            shown_block: None,
            part: MergePart::Result,
            takes_focus: false,
            bar: None,
            problem: None,
            is_refused: false,
            visibility: None,
            known_state: None,
            state_number: 0,
            focus_handle: context.focus_handle(),
            _repository: context.observe(service, |tab, git, observing| tab.repository_changed(&git, observing)),
        }
    }

    /// Returns whether it merges the file at `place` of the repository at `top_folder`.
    pub(crate) fn is_of(&self, top_folder: &Path, place: &RepositoryPath) -> bool {
        self.top_folder == top_folder && self.place == *place
    }

    /// Returns the repository's top folder.
    pub(crate) fn top_folder(&self) -> &Path {
        &self.top_folder
    }

    /// Returns the file.
    pub(crate) fn file(&self) -> &Path {
        &self.file
    }

    /// Returns what `side` is called.
    pub(crate) fn name_of(&self, side: MergeSide) -> &str {
        let [incoming, current] = &self.names;
        match side {
            MergeSide::Incoming => incoming,
            MergeSide::Current => current,
        }
    }

    /// Returns the versions, once they were read.
    pub(crate) const fn loaded(&self) -> Option<&LoadedMerge> {
        self.loaded.as_ref()
    }

    /// Returns whether the versions were read.
    pub(crate) const fn is_loaded(&self) -> bool {
        self.loaded.is_some()
    }

    /// Returns whether the versions are being read.
    pub(crate) const fn is_reading(&self) -> bool {
        self.reading.is_some()
    }

    /// Returns whether the merge is being accepted.
    pub(crate) const fn is_accepting(&self) -> bool {
        self.acceptance.is_some()
    }

    /// Returns whether the versions can be read anew: they could not be read, or are not those of the file any more (MERGEEDITOR-065).
    pub(crate) const fn can_load_again(&self) -> bool {
        !self.is_reading() && !self.is_accepting() && (self.bar.is_some() || !self.is_loaded())
    }

    /// Returns why accepting is off, if it is.
    pub(crate) const fn bar(&self) -> Option<BarReason> {
        self.bar
    }

    /// Returns why the versions could not be read, or why the merge was not accepted.
    pub(crate) fn problem(&self) -> Option<&str> {
        self.problem.as_deref()
    }

    /// Returns how the texts are arranged and what is marked in them.
    pub(crate) const fn look(&self) -> &MergeLook {
        &self.look
    }

    /// Returns the block that held the caret when the tab was drawn last.
    pub(crate) const fn shown_block(&self) -> Option<usize> {
        self.shown_block
    }

    /// Returns the path of the file from the repository's folder.
    pub(crate) fn shown_path(&self) -> String {
        self.place.to_shown_text()
    }

    /// Makes `tab` the active one.
    pub(crate) fn activate(tab: &Entity<Self>, app: &mut App) {
        let (documents, identifier) = (tab.read(app).documents.clone(), tab.read(app).identifier.clone());
        let activated = documents.update(app, |well, context| well.activate(&identifier, context).is_ok());
        tracing::trace!(is_active = activated.unwrap_or(false), "the tab of a merge was brought to the front");
    }

    /// Changes how the texts look with `change`. Nothing that was decided changes (MERGEEDITOR-014).
    pub(crate) fn change_look(&mut self, change: impl FnOnce(&mut MergeLook), context: &mut Context<'_, Self>) {
        change(&mut self.look);
        self.give_looks(context);
        self.note_change(context);
    }

    /// Gives each text what the layout says of it.
    fn give_looks(&self, context: &mut Context<'_, Self>) {
        let Some(merge) = &self.loaded else { return };
        for part in MergePart::ALL {
            let look = self.text_look(part, context);
            merge.editor(part).update(context, |editor, editor_context| editor.set_look_in_tab(look, editor_context));
        }
    }

    /// Follows the text of `part` after it was changed, was scrolled, or its caret was moved.
    fn part_changed(&mut self, part: MergePart, context: &mut Context<'_, Self>) {
        let Some(merge) = &mut self.loaded else { return };
        if part == MergePart::Result && merge.note_typing(context) {
            self.state_number = self.state_number.saturating_add(1);
        }
        if merge.lay_out(context) {
            merge.bring_together(part, context);
        }
        merge.follow_caret(part, context);
        merge.scroll_together(part, context);
        context.notify();
    }

    /// Lays the texts out after a step that changed what is taken, with the text that has the focus staying where it is.
    fn lay_out(&mut self, context: &mut Context<'_, Self>) {
        let part = self.part;
        if let Some(merge) = &mut self.loaded
            && merge.lay_out(context)
        {
            merge.bring_together(part, context);
        }
    }

    /// Returns the part with the focus.
    pub(crate) const fn part(&self) -> MergePart {
        self.part
    }

    /// Returns a number that grows with everything that the state tells.
    pub(crate) const fn state_number(&self) -> u64 {
        self.state_number
    }

    /// Returns the block that holds the caret of the part with the focus.
    pub(crate) fn current_block(&self, app: &App) -> Option<usize> {
        match self.loaded.as_ref()?.place(self.part, app)? {
            ResultPlace::InBlock(index) => Some(index),
            ResultPlace::AboveBlock(_) => None,
        }
    }

    /// Checks whether the file is open to whoever asks (MERGEEDITOR-082).
    ///
    /// # Errors
    ///
    /// Returns the sentence that an agent gets.
    pub(crate) fn check_access(&self, app: &App) -> Result<(), String> {
        FileAccess::now(app).check(&self.file, self.loaded.as_ref().map(|merge| &merge.destination))
    }

    /// Reads the versions in the background, for the first time or anew, which forgets what was decided (MERGEEDITOR-002, MERGEEDITOR-065).
    ///
    /// # Errors
    ///
    /// Returns why nothing is read: the file is not in conflict any more, or its repository is not the one that is shown.
    pub(crate) fn load(&mut self, context: &mut Context<'_, Self>) -> Result<(), String> {
        let git = self.service.upgrade().ok_or_else(ended)?;
        let service = git.read(context);
        let snapshot = service.state().usable_snapshot()?;
        if snapshot.top_folder != self.top_folder {
            return Err(OTHER_REPOSITORY.to_owned());
        }
        check_can_merge(snapshot, &self.place)?;
        let operation = snapshot.ongoing_operation.as_ref();
        let names = operation.map_or_default(|ongoing| [ongoing.incoming.clone(), ongoing.current.clone()]);
        let reading = MergeReading {
            reader: service.repository_reader(),
            guard: service.reading_guard(),
            top_folder: self.top_folder.clone(),
            place: self.place.clone(),
            file: self.file.clone(),
            stages: [ConflictVersion::Incoming.stage(operation), ConflictVersion::Current.stage(operation)],
            detection: SystemEncoding::detection(context),
            access: FileAccess::now(context),
        };
        let is_stopped = Arc::<AtomicBool>::default();
        let stopping = Arc::clone(&is_stopped);
        let read = context.background_spawn(async move { reading.read(&stopping) });
        let task = context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let versions = read.await;
            let taken = tab.update(task_context, |this, update_context| this.take(versions, update_context));
            tracing::trace!(is_there = taken.is_ok(), "the versions of a file in conflict were read");
        });
        self.names = names;
        self.problem = None;
        self.reading = Some(ReadingVersions { is_stopped, _task: task });
        self.note_change(context);
        Ok(())
    }

    /// Takes over the `versions` that were read, or why they could not be.
    fn take(&mut self, versions: Result<ReadMerge, String>, context: &mut Context<'_, Self>) {
        self.reading = None;
        match versions {
            Ok(read) => {
                let loaded = self.show(read, context);
                self.loaded = Some(loaded);
                self.give_looks(context);
                self.lay_out(context);
                self.bar = None;
                self.is_refused = false;
                if self.loaded.as_ref().is_some_and(|merge| !merge.result.merge().blocks().is_empty()) {
                    self.go_to_block(0, context);
                }
            }
            Err(reason) => {
                self.is_refused = self.check_access(context).is_err();
                self.problem = Some(reason.into());
            }
        }
        self.note_change(context);
    }

    /// Returns `read` with new editors that show it (MERGEEDITOR-012, MERGEEDITOR-055).
    fn show(&self, read: ReadMerge, context: &mut Context<'_, Self>) -> LoadedMerge {
        let ReadMerge { incoming, current, comparison, result, text, fingerprint, destination } = read;
        let (encoding, line_ending) = (current.encoding, current.line_ending);
        let mut create = |shown: TextFile, editing: TextInTabEditing| {
            let editor = TextInTab { path: self.file.clone(), text: shown, destination: Some(destination.clone()), editing }.create(context);
            if let Some(visibility) = self.visibility {
                editor.update(context, |view, view_context| view.set_visibility(visibility, view_context));
            }
            editor
        };
        let result_file = TextFile { text, encoding, line_ending };
        let editors =
            [create(incoming, TextInTabEditing::ReadOnly), create(result_file, TextInTabEditing::Allowed), create(current, TextInTabEditing::ReadOnly)];
        let following = MergePart::ALL.map(|part| context.observe(part.of(&editors), move |tab: &mut Self, _, observing| tab.part_changed(part, observing)));
        let seen = MergePart::Result.of(&editors).read(context).model().map_or_default(rustide_editor::EditorModel::version);
        LoadedMerge {
            result,
            comparison,
            rows: MergeRows::default(),
            laid_out: None,
            editors,
            seen_places: [None; 3],
            seen_lines: [None; 3],
            encoding,
            fingerprint,
            destination,
            seen,
            remembered: None,
            _following: following,
        }
    }

    /// Takes note that something changed that the state tells.
    fn note_change(&mut self, context: &mut Context<'_, Self>) {
        self.state_number = self.state_number.saturating_add(1);
        context.notify();
    }

    /// Returns the merge for a change of it, after what was typed was taken over.
    fn changing(&mut self, app: &mut App) -> Result<&mut LoadedMerge, String> {
        self.check_access(app)?;
        if self.is_accepting() {
            return Err(IS_ACCEPTING.to_owned());
        }
        let merge = self.loaded.as_mut().ok_or_else(|| NOT_LOADED.to_owned())?;
        merge.note_typing(app);
        // What is typed after this is a step of its own (MERGEEDITOR-043).
        merge.editor(MergePart::Result).clone().update(app, |editor, _| editor.end_typing_run());
        Ok(merge)
    }

    /// Takes `side` of the block `index`, or of the one at the caret, or leaves it out when it is taken (MERGEEDITOR-031 to MERGEEDITOR-036).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: there is no such block or box, or the file is closed to an agent.
    pub(crate) fn toggle(&mut self, index: Option<usize>, side: MergeSide, context: &mut Context<'_, Self>) -> Result<(), String> {
        let merge = self.changing(context)?;
        let click = if let Some(named) = index {
            merge.result.plan_toggle(named, side)?
        } else {
            let at_caret = self.current_block(context).ok_or_else(|| "The caret is in no difference.".to_owned())?;
            self.loaded.as_ref().ok_or_else(|| NOT_LOADED.to_owned())?.result.plan_toggle(at_caret, side)?
        };
        let block = click.first_block();
        self.carry_out(click, context)?;
        self.go_to_block(block, context);
        Ok(())
    }

    /// Takes `side` of every conflict, or leaves it out everywhere when it is taken everywhere (MERGEEDITOR-037).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed.
    pub(crate) fn toggle_all(&mut self, side: MergeSide, context: &mut Context<'_, Self>) -> Result<(), String> {
        let click = self.changing(context)?.result.plan_all(side)?;
        self.carry_out(click, context)
    }

    /// Does what `click` says, as one step.
    fn carry_out(&mut self, click: PlannedClick, context: &mut Context<'_, Self>) -> Result<(), String> {
        let merge = self.loaded.as_mut().ok_or_else(|| NOT_LOADED.to_owned())?;
        let step = TextStep { name: click.name().clone(), version: merge.seen, edits: click.edits().to_vec() };
        let taken = merge.editor(MergePart::Result).clone().update(context, |editor, editor_context| editor.change_text(step, editor_context))?;
        merge.result.note_click(click, taken);
        merge.follow_version(context);
        self.lay_out(context);
        self.note_change(context);
        Ok(())
    }

    /// Goes to the next block of `choice` in `direction`. Beyond the last one nothing happens (MERGEEDITOR-050).
    ///
    /// # Errors
    ///
    /// Returns that there are no texts yet, or that the file is closed to an agent.
    pub(crate) fn go_to_neighbor(&mut self, direction: BlockDirection, choice: BlockChoice, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.check_access(context)?;
        let merge = self.loaded.as_mut().ok_or_else(|| NOT_LOADED.to_owned())?;
        merge.note_typing(context);
        let found = merge.place(self.part, context).and_then(|place| merge.result.neighbor(place, direction, choice));
        if let Some(index) = found {
            self.go_to_block(index, context);
        }
        Ok(())
    }

    /// Puts the caret of all three texts at the first line of the block `index`. That with the focus scrolls only when it is not in view, and the others with
    /// it.
    fn go_to_block(&mut self, index: usize, context: &mut Context<'_, Self>) {
        let active = self.part;
        let Some(merge) = &mut self.loaded else { return };
        let first_line = |block: &MergeBlock, side: MergeSide| block.lines(side).start;
        let Some((incoming, current)) =
            merge.result.merge().blocks().get(index).map(|block| (first_line(block, MergeSide::Incoming), first_line(block, MergeSide::Current)))
        else {
            return;
        };
        let result = merge.result_lines(index, context).map(|lines| lines.start);
        for (part, line) in [(MergePart::Incoming, Some(incoming)), (MergePart::Result, result), (MergePart::Current, Some(current))] {
            let Some(line) = line else { continue };
            merge.editor(part).clone().update(context, |editor, editor_context| {
                if part == active { editor.show_line(line, editor_context) } else { editor.put_caret_on_line(line, editor_context) }
            });
        }
        merge.bring_together(active, context);
        merge.seen_lines = merge.caret_lines(context);
        merge.remembered = Some((index, merge.carets(context)));
        self.note_change(context);
    }

    /// Gives the focus to `part`.
    pub(crate) fn focus_part(&mut self, part: MergePart, context: &mut Context<'_, Self>) {
        self.part = part;
        self.takes_focus = true;
        self.note_change(context);
    }

    /// Checks whether the merge can be accepted.
    ///
    /// # Errors
    ///
    /// Returns why not: the versions are not loaded, the file or its conflict is not as it was, or it is being accepted.
    pub(crate) fn check_acceptable(&self) -> Result<(), String> {
        if !self.is_loaded() || self.is_reading() {
            return Err(NOT_LOADED.to_owned());
        }
        if self.is_accepting() {
            return Err(IS_ACCEPTING.to_owned());
        }
        self.bar.map_or(Ok(()), |reason| Err(reason.sentence().to_owned()))
    }

    /// Returns the merge as it is now for accepting it, and waits for the end of that: the tab closes when it was accepted, and stays with the reason otherwise
    /// (MERGEEDITOR-060, MERGEEDITOR-062). The Git feature can be busy with this, so nothing is asked of it here.
    ///
    /// # Errors
    ///
    /// Returns why it cannot be accepted.
    pub(crate) fn begin_accept(&mut self, question: MergeQuestion, context: &mut Context<'_, Self>) -> Result<Arc<AcceptedMerge>, String> {
        self.check_access(context)?;
        self.check_acceptable()?;
        let merge = self.loaded.as_mut().ok_or_else(|| NOT_LOADED.to_owned())?;
        merge.note_typing(context);
        let text = merge.editor(MergePart::Result).read(context).text_snapshot().ok_or_else(|| NOT_LOADED.to_owned())?;
        let (telling, ended) = async_channel::bounded(1);
        let accepted = AcceptedMerge {
            open_conflicts: merge.result.open_count(),
            asks: question == MergeQuestion::Asks,
            ended: Some(telling),
            ..AcceptedMerge::new(self.top_folder.clone(), self.place.clone(), (text, merge.encoding), merge.fingerprint)
        };
        let (documents, identifier) = (self.documents.clone(), self.identifier.clone());
        let task = context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            let end = ended.recv().await.ok();
            let closes = tab.update(task_context, |this, update_context| this.follow_end(end, update_context)).unwrap_or(false);
            if closes && documents.update(task_context, |well, well_context| well.close(&identifier, well_context).is_err()).unwrap_or(true) {
                tracing::debug!("the tab of an accepted merge was closed already");
            }
        });
        self.acceptance = Some(Acceptance { version: merge.seen, written: Arc::clone(&accepted.written), waiting: Vec::new(), _task: task });
        self.problem = None;
        self.note_change(context);
        Ok(Arc::new(accepted))
    }

    /// Takes over how accepting ended, or that nothing was done for `None`. Returns whether the tab closes.
    fn follow_end(&mut self, end: Option<Result<(), String>>, context: &mut Context<'_, Self>) -> bool {
        let Some(acceptance) = self.acceptance.take() else { return false };
        if let Some((merge, written)) = self.loaded.as_mut().zip(acceptance.written.get()) {
            // Written and not staged: another try finds its own text there.
            merge.fingerprint = Some(*written);
        }
        let told = end.clone().unwrap_or_else(|| Err(NOT_ACCEPTED.to_owned()));
        for waiting in &acceptance.waiting {
            tracing::trace!(is_there = waiting.try_send(told.clone()).is_ok(), "accepting a merge has ended");
        }
        let mut closes = false;
        match end {
            Some(Ok(())) => {
                // What was typed meanwhile is not in the file. It can still be read, but there is no conflict left for it.
                closes = self.loaded.as_ref().is_some_and(|merge| merge.seen == acceptance.version);
                self.bar = Some(BarReason::Ended);
            }
            Some(Err(reason)) => {
                self.problem = Some(reason.into());
                self.look_at_file(context);
            }
            None => {}
        }
        // While it was accepted, nobody looked at the repository.
        self.known_state = None;
        self.note_change(context);
        closes
    }

    /// Accepts the merge for whoever asks right now, and returns the task that ends with the outcome (MERGEEDITOR-063).
    fn accept(&mut self, question: MergeQuestion, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        let origin = CommandDispatcher::origin(context);
        let merge = match self.begin_accept(question, context) {
            Ok(merge) => merge,
            Err(reason) => return Task::ready(Err(reason)),
        };
        let (telling, ended) = async_channel::bounded(1);
        if let Some(acceptance) = &mut self.acceptance {
            acceptance.waiting.push(telling);
        }
        let service = self.service.clone();
        // Later, because the Git feature reads every document, and this one is changing.
        context.spawn(async move |_, task_context: &mut AsyncApp| {
            let started = task_context.update(|app| {
                CommandDispatcher::run_for(app, origin, |origin_app| {
                    service.update(origin_app, |git, git_context| git.accept_merge(merge, origin, git_context))
                })
            });
            started.unwrap_or_else(|error| Err(error.to_string()))?;
            ended.recv().await.unwrap_or_else(|_| Err(NOT_ACCEPTED.to_owned()))
        })
    }

    /// Looks at the repository of `git` when more is known of it: the conflict can have ended elsewhere, or the file can have changed (MERGEEDITOR-065).
    fn repository_changed(&mut self, git: &Entity<GitService>, context: &mut Context<'_, Self>) {
        if self.is_accepting() || !self.is_loaded() {
            return;
        }
        let state = Arc::clone(&git.read(context).state);
        if self.known_state.as_ref().is_some_and(|known| Arc::ptr_eq(known, &state)) {
            return;
        }
        let is_unmerged = state.snapshot().filter(|snapshot| snapshot.top_folder == self.top_folder).map(|snapshot| is_in_conflict(snapshot, &self.place));
        self.known_state = Some(state);
        match is_unmerged {
            Some(true) => self.look_at_file(context),
            Some(false) => {
                self.bar = Some(BarReason::Ended);
                self.close_when_nothing_was_done(context);
                self.note_change(context);
            }
            None => {}
        }
    }

    /// Closes the tab, whose conflict has ended, when nothing was decided or typed in it. What was undone counts as nothing (MERGEEDITOR-067).
    fn close_when_nothing_was_done(&mut self, context: &mut Context<'_, Self>) {
        let Some(merge) = &mut self.loaded else { return };
        merge.note_typing(context);
        if merge.result.undo_count() > 0 {
            return;
        }
        let (documents, identifier) = (self.documents.clone(), self.identifier.clone());
        // Later, because the document well asks this tab while it closes it.
        context.defer(move |app| {
            if documents.update(app, |well, well_context| well.close(&identifier, well_context).is_err()).unwrap_or(true) {
                tracing::debug!("the tab of an ended conflict was closed already");
            }
        });
    }

    /// Looks in the background whether the file on disk is as it was.
    fn look_at_file(&mut self, context: &mut Context<'_, Self>) {
        if self.bar.is_some() {
            return;
        }
        let file = self.file.clone();
        let read = context.background_spawn(async move { read_ordinary_file(&file).map(|bytes| bytes.as_deref().map(FileFingerprint::of)) });
        self.looking = Some(context.spawn(async move |tab: WeakEntity<Self>, task_context: &mut AsyncApp| {
            // What cannot be read now, such as while another program writes it, is looked at again before it is written.
            let Ok(found) = read.await else { return };
            let told = tab.update(task_context, |this, update_context| {
                let is_changed = this.loaded.as_ref().is_some_and(|merge| merge.fingerprint != found);
                if is_changed && !this.is_accepting() && this.bar.is_none() {
                    this.bar = Some(BarReason::Changed);
                    this.note_change(update_context);
                }
            });
            tracing::trace!(is_there = told.is_ok(), "the file of a merge was looked at");
        }));
    }

    /// Returns the ids of the steps that can be undone or redone next.
    fn known_step_ids(merge: &MergeResult, direction: UndoDirection) -> Vec<StepId> {
        match direction {
            UndoDirection::Undo => merge.undo_ids().collect(),
            UndoDirection::Redo => merge.redo_ids().collect(),
        }
    }

    /// Returns the bar with why accepting is off and the link that reads the versions anew, or with what went wrong.
    fn bar_element(&self, context: &Context<'_, Self>) -> Option<AnyElement> {
        let theme = ActiveTheme::of(context);
        let told = self.bar.map(|reason| SharedString::from(reason.sentence())).or_else(|| self.problem.clone())?;
        let link = self.can_load_again().then(|| {
            div()
                .id("merge-load-again")
                .debug_selector(|| "merge-load-again".to_owned())
                .cursor_pointer()
                .text_color(to_color(theme.colors.text_primary))
                .underline()
                .on_click(context.listener(|_, _, _, click_context| run_command_later(click_context, LOAD_MERGE_AGAIN, CommandArguments::default())))
                .child("Load Again")
        });
        Some(
            div()
                .debug_selector(|| "merge-bar".to_owned())
                .flex_none()
                .flex()
                .gap(to_pixels(theme.metrics.git_history_gap_medium))
                .p(to_pixels(theme.metrics.git_history_gap_medium))
                .bg(to_color(theme.colors.tool_window_background))
                .text_color(to_color(theme.colors.text_primary))
                .child(told)
                .children(link)
                .into_any_element(),
        )
    }
}

/// Returns the line of counts of `result`, such as "5 Conflicts (5 Remaining) | 3 `AutoMerged` (Incoming: 1, Current: 1, Both: 1)" (MERGEEDITOR-052).
pub(crate) fn counts_text(result: &MergeResult) -> String {
    let conflicts = if result.conflict_count() == 1 { "Conflict" } else { "Conflicts" };
    let [incoming, current, both] = [MergeBlockKind::Incoming, MergeBlockKind::Current, MergeBlockKind::Both].map(|kind| result.count_of(kind));
    let merged = incoming.saturating_add(current).saturating_add(both);
    format!(
        "{} {conflicts} ({} Remaining) | {merged} AutoMerged (Incoming: {incoming}, Current: {current}, Both: {both})",
        result.conflict_count(),
        result.open_count()
    )
}

impl Focusable for MergeEditorTab {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.loaded.as_ref().map_or_else(|| self.focus_handle.clone(), |merge| merge.editor(self.part).focus_handle(app))
    }
}

impl DocumentView for MergeEditorTab {
    fn title(&self) -> SharedString {
        self.file.file_name().map_or_else(|| self.place.to_shown_text(), |name| name.to_string_lossy().into_owned()).into()
    }

    fn tooltip(&self) -> SharedString {
        format!("Merge of {}", self.file.display()).into()
    }

    fn path(&self) -> &Path {
        &self.identifier
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn is_dirty(&self) -> bool {
        // From the start, and also when everything is undone, until the merge is accepted (MERGEEDITOR-013, MERGEEDITOR-044).
        self.is_loaded() && self.bar != Some(BarReason::Ended)
    }

    fn ask_before_closing(view: &Entity<Self>, app: &mut App) -> Option<Result<(), String>> {
        let tab = view.read(app);
        if !tab.is_dirty() {
            return None;
        }
        if tab.is_accepting() {
            return Some(Err(IS_ACCEPTING.to_owned()));
        }
        let open_conflicts = tab.loaded.as_ref()?.result.open_count();
        let facts = AcceptMergeFacts { top_folder: tab.top_folder.clone(), path: tab.place.clone(), open_conflicts };
        let question = close_merge_question(&facts, CommandDispatcher::origin(app));
        let asking = view.downgrade();
        let answered = move |answer: &'static str, answer_app: &mut App| {
            let Some(asked) = asking.upgrade() else { return };
            match answer {
                ACCEPT_ANSWER => {
                    let accepting = asked.update(answer_app, |this, context| this.accept(MergeQuestion::Decided, context));
                    let told = asked.downgrade();
                    answer_app
                        .spawn(async move |task_context: &mut AsyncApp| {
                            let Err(reason) = accepting.await else { return };
                            let kept = told.update(task_context, |this, context| {
                                this.problem = Some(reason.into());
                                this.note_change(context);
                            });
                            tracing::trace!(is_there = kept.is_ok(), "a merge was not accepted before its tab closed");
                        })
                        .detach();
                }
                DISCARD_ANSWER => {
                    let (documents, identifier) = (asked.read(answer_app).documents.clone(), asked.read(answer_app).identifier.clone());
                    if documents.update(answer_app, |well, context| well.close(&identifier, context).is_err()).unwrap_or(true) {
                        tracing::debug!("the tab of a discarded merge was closed already");
                    }
                }
                _ => {}
            }
        };
        Some(QuestionService::ask(app, question, answered).map(drop).map_err(|error| error.to_string()))
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        self.accept(MergeQuestion::Asks, context)
    }

    fn state(&self, _: &App) -> Value {
        json!({ "kind": "merge", "isLoading": self.is_reading() })
    }

    fn set_visibility(&mut self, visibility: DocumentVisibility, context: &mut Context<'_, Self>) {
        self.visibility = Some(visibility);
        if let Some(merge) = &self.loaded {
            for part in MergePart::ALL {
                merge.editor(part).update(context, |editor, editor_context| editor.set_visibility(visibility, editor_context));
            }
            if !self.is_accepting() {
                self.look_at_file(context);
            }
        }
    }

    fn is_loading(&self) -> bool {
        self.is_reading()
    }

    fn is_refused(&self) -> bool {
        self.is_refused
    }

    fn destination(&self) -> Option<&PathDestination> {
        self.loaded.as_ref().map(|merge| &merge.destination)
    }

    fn held_view(&self, _: &App) -> Option<AnyView> {
        self.loaded.as_ref().map(|merge| merge.editor(self.part).clone().into())
    }

    fn text_parts(&self, app: &App) -> Result<Vec<TextPart>, String> {
        // As in a comparison, searching stays closed to agents here.
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return Err(SEARCH_CLOSED_TO_AGENTS.to_owned());
        }
        let Some(merge) = &self.loaded else { return Ok(Vec::new()) };
        let mut parts = MergePart::ALL;
        parts.sort_by_key(|part| *part != self.part);
        let text_part = |part: MergePart| TextPart { name: part.name(), surface: TextSurfaceHandle::new(merge.editor(part)), changes: None, joined: None };
        Ok(parts.into_iter().map(text_part).collect())
    }

    fn step_count(&self, direction: UndoDirection) -> usize {
        self.loaded.as_ref().map_or(0, |merge| match direction {
            UndoDirection::Undo => merge.result.undo_count(),
            UndoDirection::Redo => merge.result.redo_count(),
        })
    }

    fn step_names(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        let Some(merge) = &self.loaded else { return Vec::new() };
        match direction {
            UndoDirection::Undo => merge.result.undo_names().skip(range.start).take(range.len()).cloned().collect(),
            UndoDirection::Redo => merge.result.redo_names().skip(range.start).take(range.len()).cloned().collect(),
        }
    }

    fn step_version(&self) -> u64 {
        self.state_number
    }

    fn step_ids(&self, direction: UndoDirection, range: Range<usize>) -> Vec<StepId> {
        let Some(merge) = &self.loaded else { return Vec::new() };
        Self::known_step_ids(&merge.result, direction).into_iter().skip(range.start).take(range.len()).collect()
    }

    fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let merge = self.changing(context)?;
        let steps = match direction {
            UndoDirection::Undo => merge.result.steps_to_undo(count),
            UndoDirection::Redo => merge.result.steps_to_redo(count),
        };
        let steps = steps.ok_or_else(|| format!("There is nothing to {}.", direction.word().to_lowercase()))?;
        if steps.text_count > 0 {
            let editor = merge.editor(MergePart::Result).clone();
            editor.update(context, |view, view_context| view.take_steps(direction, steps.text_count, view_context))?;
        }
        let first = match direction {
            UndoDirection::Undo => merge.result.note_undone(steps.count),
            UndoDirection::Redo => merge.result.note_redone(steps.count),
        };
        merge.follow_version(context);
        self.lay_out(context);
        // Where the text changed, its own steps have put the caret.
        if let Some(index) = first.filter(|_| steps.text_count == 0) {
            self.go_to_block(index, context);
        }
        self.note_change(context);
        Ok(())
    }
}

impl Render for MergeEditorTab {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        if let Some(merge) = &self.loaded {
            if self.takes_focus {
                let handle = merge.editor(self.part).focus_handle(context);
                window.focus(&handle, context);
            } else {
                let focused = MergePart::ALL.into_iter().find(|part| merge.editor(*part).focus_handle(context).contains_focused(window, context));
                self.part = focused.unwrap_or(self.part);
            }
            self.takes_focus = false;
        }
        self.shown_block = self.current_block(context);
        let root = div().debug_selector(|| "merge-editor".to_owned()).key_context(MERGE_KEY_CONTEXT).size_full().flex().flex_col();
        let (bar, over) = (self.bar_element(context), self.render_over(window, context));
        let Some(merge) = &self.loaded else {
            return root.track_focus(&self.focus_handle).children(bar);
        };
        let theme = ActiveTheme::of(context);
        root.child(self.render_toolbar(&theme, context))
            .children(bar)
            .child(Self::render_counts(merge, &theme, context))
            .child(self.render_texts(merge, &theme, context))
            .children(over)
    }
}
