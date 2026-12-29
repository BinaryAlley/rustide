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
use rustide_editor_view::{EditorView, TextInTab, TextInTabEditing};
use rustide_platform::PathDestination;
use rustide_text::{LineIndex, MergeBlock, MergeBlockKind, MergeSide, TextEncoding, TextPosition, TextVersion};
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
    merge_questions::{ACCEPT_ANSWER, AcceptMergeFacts, DISCARD_ANSWER, close_merge_question},
    merge_reading::{MergeReading, ReadMerge, check_can_merge, is_in_conflict},
    merge_run::read_ordinary_file,
    repository_state::RepositoryState,
};

/// Why something that needs the texts does nothing yet.
const NOT_LOADED: &str = "The versions of the file are not loaded.";

/// Why something waits while the merge is accepted.
const IS_ACCEPTING: &str = "The merge is being accepted.";

/// What is said when nobody told how accepting ended: the question was cancelled, or the operation was dropped.
const NOT_ACCEPTED: &str = "The merge was not accepted.";

/// A part of the merge editor that can have the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MergePart {
    /// The incoming text.
    Incoming,
    /// The result.
    Result,
    /// The current text.
    Current,
}

impl MergePart {
    /// Returns the name that the state has for it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Incoming => "incoming",
            Self::Result => "result",
            Self::Current => "current",
        }
    }
}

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

/// The three editors.
struct MergeEditors {
    /// The incoming text.
    incoming: Entity<EditorView>,
    /// The result.
    result: Entity<EditorView>,
    /// The current text.
    current: Entity<EditorView>,
}

impl MergeEditors {
    /// Returns the editor of `part`.
    const fn part(&self, part: MergePart) -> &Entity<EditorView> {
        match part {
            MergePart::Incoming => &self.incoming,
            MergePart::Result => &self.result,
            MergePart::Current => &self.current,
        }
    }
}

/// The versions and what is decided about them.
pub(crate) struct LoadedMerge {
    /// What is decided about each block.
    pub(crate) result: MergeResult,
    /// The editors that show the texts.
    editors: MergeEditors,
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
    /// Tells of typing in the result.
    _typing: Subscription,
}

impl LoadedMerge {
    /// Returns the lines of the result that the block `index` has.
    pub(crate) fn result_lines(&self, index: usize, app: &App) -> Option<Range<LineIndex>> {
        let text = self.editors.result.read(app).text_snapshot()?;
        let range = self.result.range(index);
        let (start, end) = (text.line_of(range.start), text.position_of(range.end));
        let is_inside_line = end.offset_in_line.get() > 0 && range.start != range.end;
        Some(start..if is_inside_line { LineIndex::new(end.line.get().saturating_add(1)) } else { end.line })
    }

    /// Returns where the caret of each part is.
    fn carets(&self, app: &App) -> [Option<TextPosition>; 3] {
        [MergePart::Incoming, MergePart::Result, MergePart::Current].map(|part| self.editors.part(part).read(app).caret_position())
    }

    /// Returns where the caret of `part` is among the blocks.
    fn place(&self, part: MergePart, app: &App) -> Option<ResultPlace> {
        let own = |carets: &[Option<TextPosition>; 3]| {
            let [incoming, result, current] = *carets;
            match part {
                MergePart::Incoming => incoming,
                MergePart::Result => result,
                MergePart::Current => current,
            }
        };
        let caret = own(&self.carets(app))?;
        if let Some((index, carets)) = &self.remembered
            && own(carets) == Some(caret)
        {
            return Some(ResultPlace::InBlock(*index));
        }
        let side = match part {
            MergePart::Incoming => MergeSide::Incoming,
            MergePart::Current => MergeSide::Current,
            MergePart::Result => {
                let text = self.editors.result.read(app).text_snapshot()?;
                return Some(self.result.place_at(text.offset_of(caret)));
            }
        };
        let blocks = self.result.merge().blocks();
        let above = blocks.partition_point(|block| block.lines(side).end <= caret.line);
        let is_inside = blocks.get(above).is_some_and(|block| block.lines(side).contains(&caret.line));
        Some(if is_inside { ResultPlace::InBlock(above) } else { ResultPlace::AboveBlock(above) })
    }

    /// Takes over what was typed in the result since it was looked at last (MERGEEDITOR-040, MERGEEDITOR-042). Returns whether there was anything.
    fn note_typing(&mut self, app: &App) -> bool {
        let editor = self.editors.result.read(app);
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
        if let Some(model) = self.editors.result.read(app).model() {
            self.seen = model.version();
        }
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
        let names = operation.map(|ongoing| [ongoing.incoming.clone(), ongoing.current.clone()]).unwrap_or_default();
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
        let ReadMerge { incoming, current, result, text, fingerprint, destination } = read;
        let (encoding, line_ending) = (current.encoding, current.line_ending);
        let mut create = |shown: TextFile, editing: TextInTabEditing| {
            let editor = TextInTab { path: self.file.clone(), text: shown, destination: Some(destination.clone()), editing }.create(context);
            if let Some(visibility) = self.visibility {
                editor.update(context, |view, view_context| view.set_visibility(visibility, view_context));
            }
            editor
        };
        let editors = MergeEditors {
            incoming: create(incoming, TextInTabEditing::ReadOnly),
            result: create(TextFile { text, encoding, line_ending }, TextInTabEditing::Allowed),
            current: create(current, TextInTabEditing::ReadOnly),
        };
        let typing = context.observe(&editors.result, |tab, _, observing| {
            if tab.loaded.as_mut().is_some_and(|merge| merge.note_typing(observing)) {
                tab.state_number = tab.state_number.saturating_add(1);
            }
            observing.notify();
        });
        let seen = editors.result.read(context).model().map(|model| model.version()).unwrap_or_default();
        LoadedMerge { result, editors, encoding, fingerprint, destination, seen, remembered: None, _typing: typing }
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
        merge.editors.result.update(app, |editor, _| editor.end_typing_run());
        Ok(merge)
    }

    /// Takes `side` of the block `index`, or of the one at the caret, or leaves it out when it is taken (MERGEEDITOR-031 to MERGEEDITOR-036).
    ///
    /// # Errors
    ///
    /// Returns why nothing changed: there is no such block or box, or the file is closed to an agent.
    pub(crate) fn toggle(&mut self, index: Option<usize>, side: MergeSide, context: &mut Context<'_, Self>) -> Result<(), String> {
        let merge = self.changing(context)?;
        let click = match index {
            Some(named) => merge.result.plan_toggle(named, side)?,
            None => {
                let index = self.current_block(context).ok_or_else(|| "The caret is in no difference.".to_owned())?;
                self.loaded.as_ref().ok_or_else(|| NOT_LOADED.to_owned())?.result.plan_toggle(index, side)?
            }
        };
        let block = click.first_block;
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
        let step = TextStep { name: click.name.clone(), version: merge.seen, edits: click.edits.clone() };
        let taken = merge.editors.result.update(context, |editor, editor_context| editor.change_text(step, editor_context))?;
        merge.result.note_click(click, taken);
        merge.follow_version(context);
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

    /// Puts the caret of all three texts at the first line of the block `index`, which scroll only when it is not in view.
    fn go_to_block(&mut self, index: usize, context: &mut Context<'_, Self>) {
        let Some(merge) = &mut self.loaded else { return };
        let first_line = |block: &MergeBlock, side: MergeSide| block.lines(side).start;
        let Some((incoming, current)) =
            merge.result.merge().blocks().get(index).map(|block| (first_line(block, MergeSide::Incoming), first_line(block, MergeSide::Current)))
        else {
            return;
        };
        let result = merge.result_lines(index, context).map(|lines| lines.start);
        for (part, line) in [(MergePart::Incoming, Some(incoming)), (MergePart::Result, result), (MergePart::Current, Some(current))] {
            if let Some(line) = line {
                merge.editors.part(part).update(context, |editor, editor_context| editor.show_line(line, editor_context));
            }
        }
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
        let text = merge.editors.result.read(context).text_snapshot().ok_or_else(|| NOT_LOADED.to_owned())?;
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
                CommandDispatcher::run_for(app, origin, |origin_app| service.update(origin_app, |git, git_context| git.accept_merge(merge, origin, git_context)))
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
                self.note_change(context);
            }
            None => {}
        }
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

    /// Returns the heading of `part` with `text` above its editor (MERGEEDITOR-010).
    fn part_with_heading(&self, part: MergePart, text: String, context: &Context<'_, Self>) -> AnyElement {
        let theme = ActiveTheme::of(context);
        let editor = self.loaded.as_ref().map(|merge| merge.editors.part(part).clone());
        div()
            .debug_selector(move || format!("merge-{}", part.name()))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .p(to_pixels(theme.metrics.git_history_gap_medium))
                    .bg(to_color(theme.colors.tool_window_background))
                    .text_color(to_color(theme.colors.text_primary))
                    .child(text),
            )
            .child(div().flex_1().min_h_0().children(editor))
            .into_any_element()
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

/// Returns the line of counts of `result`, such as "5 Conflicts (5 Remaining) | 3 AutoMerged (Incoming: 1, Current: 1, Both: 1)" (MERGEEDITOR-052).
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
        self.loaded.as_ref().map_or_else(|| self.focus_handle.clone(), |merge| merge.editors.part(self.part).focus_handle(app))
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
            let Some(tab) = asking.upgrade() else { return };
            match answer {
                ACCEPT_ANSWER => {
                    let accepting = tab.update(answer_app, |this, context| this.accept(MergeQuestion::Decided, context));
                    let told = tab.downgrade();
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
                    let (documents, identifier) = (tab.read(answer_app).documents.clone(), tab.read(answer_app).identifier.clone());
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
            for part in [MergePart::Incoming, MergePart::Result, MergePart::Current] {
                merge.editors.part(part).update(context, |editor, editor_context| editor.set_visibility(visibility, editor_context));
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
        self.loaded.as_ref().map(|merge| merge.editors.part(self.part).clone().into())
    }

    fn text_parts(&self, app: &App) -> Result<Vec<TextPart>, String> {
        // As in a comparison, searching stays closed to agents here.
        if matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return Err(SEARCH_CLOSED_TO_AGENTS.to_owned());
        }
        let Some(merge) = &self.loaded else { return Ok(Vec::new()) };
        let mut parts = vec![MergePart::Incoming, MergePart::Result, MergePart::Current];
        parts.sort_by_key(|part| *part != self.part);
        let text_part = |part: MergePart| TextPart {
            name: part.name(),
            surface: TextSurfaceHandle::new(merge.editors.part(part)),
            changes: None,
            joined: None,
        };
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
            merge.editors.result.update(context, |editor, editor_context| editor.take_steps(direction, steps.text_count, editor_context))?;
        }
        let first = match direction {
            UndoDirection::Undo => merge.result.note_undone(steps.count),
            UndoDirection::Redo => merge.result.note_redone(steps.count),
        };
        merge.follow_version(context);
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
                let handle = merge.editors.part(self.part).focus_handle(context);
                window.focus(&handle, context);
            } else {
                let focused = [MergePart::Incoming, MergePart::Result, MergePart::Current]
                    .into_iter()
                    .find(|part| merge.editors.part(*part).focus_handle(context).contains_focused(window, context));
                self.part = focused.unwrap_or(self.part);
            }
            self.takes_focus = false;
        }
        let root = div().debug_selector(|| "merge-editor".to_owned()).key_context(MERGE_KEY_CONTEXT).size_full().flex().flex_col();
        let bar = self.bar_element(context);
        let Some(merge) = &self.loaded else {
            return root.track_focus(&self.focus_handle).children(bar);
        };
        let theme = ActiveTheme::of(context);
        let counts = div()
            .debug_selector(|| "merge-counts".to_owned())
            .flex_none()
            .p(to_pixels(theme.metrics.git_history_gap_medium))
            .bg(to_color(theme.colors.tool_window_background))
            .text_color(to_color(theme.colors.text_primary))
            .child(counts_text(&merge.result));
        let sides = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(self.part_with_heading(MergePart::Incoming, format!("Incoming: {}", self.name_of(MergeSide::Incoming)), context))
            .child(self.part_with_heading(MergePart::Current, format!("Current: {}", self.name_of(MergeSide::Current)), context));
        let result = self.part_with_heading(MergePart::Result, format!("Result: {}", self.place.to_shown_text()), context);
        root.children(bar).child(counts).child(sides).child(result)
    }
}
