//! The [`DocumentEntry`] type.

use std::{
    cell::Cell,
    fmt,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{AnyView, App, AppContext as _, Context, Entity, FocusHandle, Global, SharedString, Subscription, Task};
use rustide_editor::{PreparedChange, StepId, TextToChange};
use rustide_platform::PathDestination;
use rustide_text::{EncodingDetection, LineIndex, ReversibleEdits, TextPosition, TextSnapshot};
use rustide_workspace::{DocumentPlace, FileMark};
use serde_json::{Value, json};

use crate::{
    DocumentEdits, DocumentSave, DocumentView, DocumentVisibility, FileAccess, SystemEncoding, TextFromDisk, TextStep, TextSurfaceHandle, UndoDirection,
    WorkInProgress, disk_state::DiskState, document_changer::DocumentChanger,
};

/// Reads something from a document's view.
type DocumentReader<T> = Rc<dyn Fn(&App) -> T>;

/// Starts saving a document over the contents of its file that are known or decided about, and returns the task that ends with the outcome.
type DocumentSaver = Rc<dyn Fn(Option<FileMark>, &mut App) -> Task<Result<DocumentSave, String>>>;

/// Records which content of its file the document replaces when it is saved.
type DocumentContentSetter = Rc<dyn Fn(FileMark, &mut App)>;

/// Puts the document's caret at a position.
type DocumentPositioner = Rc<dyn Fn(TextPosition, &mut App)>;

/// Puts the document at a place.
type DocumentPlacer = Rc<dyn Fn(DocumentPlace, &mut App)>;

/// Tells the document's view whether it is on screen.
type DocumentVisibilitySetter = Rc<dyn Fn(DocumentVisibility, &mut App)>;

/// Selects a range of the document's text.
type DocumentSelector = Rc<dyn Fn(Range<TextPosition>, &mut App)>;

/// Reads the text of one of the document's lines.
type DocumentLineReader = Rc<dyn Fn(LineIndex, &App) -> Option<String>>;

/// Calls the given function each time the document's view changes, for as long as the subscription is kept.
type DocumentObserver = Rc<dyn Fn(&mut App, Rc<dyn Fn(&mut App)>) -> Subscription>;

/// Marks the document as changed because its file is gone from the disk.
type DocumentMissingMarker = Rc<dyn Fn(&mut App)>;

/// Reads something from one of the two lists of the document's steps.
type DocumentStepReader<T> = Rc<dyn Fn(UndoDirection, &App) -> T>;

/// Reads the names of the document's steps at a range of positions.
type DocumentStepNameReader = Rc<dyn Fn(UndoDirection, Range<usize>, &App) -> Vec<SharedString>>;

/// Undoes or redoes a number of the document's steps.
type DocumentStepTaker = Rc<dyn Fn(UndoDirection, usize, &mut App) -> Result<(), String>>;

/// Reads which of the document's steps stand at a range of positions.
type DocumentStepIdReader = Rc<dyn Fn(UndoDirection, Range<usize>, &App) -> Vec<StepId>>;

/// The saves of all documents that are under way.
#[derive(Debug, Default)]
struct DocumentSaves(WorkInProgress);

impl Global for DocumentSaves {}

/// An open document as the document well holds it: its view, whatever kind of editor shows it.
#[derive(Clone)]
pub struct DocumentEntry {
    /// The document's file, which identifies it in the well, or the identifier of a document that is not a file.
    path: PathBuf,
    /// Whether the document shows a file (DOCWELL-040).
    is_file: bool,
    /// The view.
    view: AnyView,
    /// The view's focus handle.
    focus_handle: FocusHandle,
    /// Reads the tab's name.
    title: DocumentReader<SharedString>,
    /// Reads whether there are unsaved changes.
    is_dirty: DocumentReader<bool>,
    /// Reads the automation state.
    state: DocumentReader<Value>,
    /// Starts saving.
    save: DocumentSaver,
    /// Records the content of the file that saving may replace.
    set_disk_content: DocumentContentSetter,
    /// Tells the view whether it is on screen.
    set_visibility: DocumentVisibilitySetter,
    /// Reads whether the document is still being read.
    is_loading: DocumentReader<bool>,
    /// Reads where the document's path leads.
    destination: DocumentReader<Option<PathDestination>>,
    /// Reads whether the file is closed to the agent that opened it.
    is_refused: DocumentReader<bool>,
    /// Reads where the user is in the document.
    place: DocumentReader<Option<DocumentPlace>>,
    /// Puts the document at a place.
    put_place: DocumentPlacer,
    /// Reads whether the file turned out to be none that the editor can show.
    is_not_showable: DocumentReader<bool>,
    /// Reads where the main caret is.
    caret_position: DocumentReader<Option<TextPosition>>,
    /// Puts a single caret at a position.
    go_to_position: DocumentPositioner,
    /// Reads a line's text.
    line_text: DocumentLineReader,
    /// Reads the whole text.
    text_snapshot: DocumentReader<Option<TextSnapshot>>,
    /// Reads what is selected at the main caret.
    selected_range: DocumentReader<Option<Range<TextPosition>>>,
    /// Selects a range.
    select_range: DocumentSelector,
    /// Puts a single caret at a position and shows its line in the middle of the view.
    go_to_position_in_middle: DocumentPositioner,
    /// The text for features that mark it or put a box over it, or `None` when the editor shows none.
    text_surface: Option<TextSurfaceHandle>,
    /// Reads how many steps can be undone or redone.
    step_count: DocumentStepReader<usize>,
    /// Reads the names of steps.
    step_names: DocumentStepNameReader,
    /// Reads the number that differs each time the steps do.
    step_version: DocumentReader<u64>,
    /// Undoes or redoes steps.
    take_steps: DocumentStepTaker,
    /// Reads which steps there are.
    step_ids: DocumentStepIdReader,
    /// Changes the text.
    changer: DocumentChanger,
    /// Marks the document as changed because its file is gone from the disk.
    mark_missing: DocumentMissingMarker,
    /// Watches the view for changes.
    observe: DocumentObserver,
    /// How the file on disk stands to the document, shared by all its clones.
    disk_state: Rc<Cell<DiskState>>,
}

impl fmt::Debug for DocumentEntry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("DocumentEntry").field("path", &self.path).finish_non_exhaustive()
    }
}

impl DocumentEntry {
    /// Creates the entry of the document shown by `view`.
    pub fn new<V: DocumentView>(view: &Entity<V>, app: &App) -> Self {
        let title_view = view.clone();
        let dirty_view = view.clone();
        let state_view = view.clone();
        let save_view = view.clone();
        let content_view = view.clone();
        let visible_view = view.clone();
        let followed_view = view.clone();
        let placed_view = view.clone();
        let caret_view = view.clone();
        let line_view = view.clone();
        let text_view = view.clone();
        let selection_view = view.clone();
        let counted_view = view.clone();
        let named_view = view.clone();
        let versioned_view = view.clone();
        let stepped_view = view.clone();
        let listed_view = view.clone();
        let missing_view = view.clone();
        let observed_view = view.clone();
        Self {
            path: view.read(app).path().to_path_buf(),
            is_file: view.read(app).is_file_document(),
            view: view.clone().into(),
            focus_handle: view.read(app).focus_handle(app),
            title: Rc::new(move |reader_app| title_view.read(reader_app).title()),
            is_dirty: Rc::new(move |reader_app| dirty_view.read(reader_app).is_dirty()),
            state: Rc::new(move |reader_app| state_view.read(reader_app).state(reader_app)),
            save: Rc::new(move |decided, save_app| save_view.update(save_app, |saved, context| saved.save_over(decided, context))),
            set_disk_content: Rc::new(move |mark, content_app| content_view.update(content_app, |known, context| known.set_disk_content(mark, context))),
            set_visibility: Rc::new(move |visibility, setter_app| {
                visible_view.update(setter_app, |visible, context| visible.set_visibility(visibility, context));
            }),
            is_loading: reader(view, V::is_loading),
            destination: Rc::new(move |reader_app| followed_view.read(reader_app).destination().cloned()),
            is_refused: reader(view, V::is_refused),
            place: reader(view, V::place),
            put_place: Rc::new(move |place, place_app| placed_view.update(place_app, |placed, context| placed.put_place(place, context))),
            is_not_showable: reader(view, V::is_not_showable),
            caret_position: Rc::new(move |reader_app| caret_view.read(reader_app).caret_position()),
            go_to_position: positioner(view, V::go_to_position),
            line_text: Rc::new(move |line, reader_app| line_view.read(reader_app).line_text(line)),
            text_snapshot: Rc::new(move |reader_app| text_view.read(reader_app).text_snapshot()),
            selected_range: Rc::new(move |reader_app| selection_view.read(reader_app).selected_range()),
            select_range: selector(view, V::select_range),
            go_to_position_in_middle: positioner(view, V::go_to_position_in_middle),
            text_surface: V::text_surface(view),
            step_count: Rc::new(move |direction, reader_app| counted_view.read(reader_app).step_count(direction)),
            step_names: Rc::new(move |direction, range, reader_app| named_view.read(reader_app).step_names(direction, range)),
            step_version: Rc::new(move |reader_app| versioned_view.read(reader_app).step_version()),
            take_steps: Rc::new(move |direction, count, step_app| {
                stepped_view.update(step_app, |stepped, context| stepped.take_steps(direction, count, context))
            }),
            step_ids: Rc::new(move |direction, range, reader_app| listed_view.read(reader_app).step_ids(direction, range)),
            changer: DocumentChanger::new(view),
            mark_missing: Rc::new(move |missing_app| {
                missing_view.update(missing_app, DocumentView::mark_file_missing);
            }),
            observe: Rc::new(move |observer_app, callback| observer_app.observe(&observed_view, move |_, changed_app| callback(changed_app))),
            disk_state: Rc::new(Cell::new(DiskState::Same)),
        }
    }

    /// Returns the path of the document's file, or the identifier of a document that is not a file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns whether the document shows a file. A document without a file, such as the Git Repository window, has no tab color (DOCWELL-040).
    pub const fn is_file_document(&self) -> bool {
        self.is_file
    }

    /// Returns the view.
    pub const fn view(&self) -> &AnyView {
        &self.view
    }

    /// Returns the view's focus handle.
    pub const fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Returns the name shown on the tab.
    pub fn title(&self, app: &App) -> SharedString {
        (self.title)(app)
    }

    /// Returns the name lists show for the document: its title, followed by "*" when it has unsaved changes.
    pub fn label(&self, app: &App) -> SharedString {
        let title = self.title(app);
        if self.is_dirty(app) { format!("{title}*").into() } else { title }
    }

    /// Returns whether the document has unsaved changes.
    pub fn is_dirty(&self, app: &App) -> bool {
        (self.is_dirty)(app)
    }

    /// Returns the document's automation state. Of a document from a closed folder an agent gets only the path and that the rest is withheld (MCPOPTIONS-054),
    /// unless its file was not read because an agent opened it: then the state says that.
    pub fn state(&self, app: &App) -> Value {
        match self.check_text(app) {
            Err(withheld) if !self.is_refused(app) => json!({ "path": self.path.to_string_lossy(), "withheld": withheld }),
            Ok(()) | Err(_) => (self.state)(app),
        }
    }

    /// Checks whether a state may tell the one who reads it something of the document's text ([`FileAccess::check_text`]).
    ///
    /// # Errors
    ///
    /// Returns what stands in the place of the text.
    pub(crate) fn check_text(&self, app: &App) -> Result<(), String> {
        let access = FileAccess::now(app);
        if access.is_unrestricted() { Ok(()) } else { access.check_text(&self.path, self.destination(app).as_ref()) }
    }

    /// Returns where the document's path was found to lead when its file was read, or `None` when nobody looked.
    pub fn destination(&self, app: &App) -> Option<PathDestination> {
        (self.destination)(app)
    }

    /// Checks whether the one on whose behalf something happens right now may change and save the document (GITBASE-098, MCPOPTIONS-054).
    ///
    /// # Errors
    ///
    /// Returns why not: the document is from a folder that is closed to agents.
    pub fn check_access(&self, app: &App) -> Result<(), String> {
        let access = FileAccess::now(app);
        if access.is_unrestricted() { Ok(()) } else { access.check(&self.path, self.destination(app).as_ref()) }
    }

    /// Starts saving the document, unless it is closed to whoever wants that ([`DocumentEntry::check_access`]). The returned task ends with why it was not
    /// saved, also when another program has changed the file. A feature that saves documents before it goes on uses [`crate::save_documents`] instead, which
    /// asks the user then (OUTSIDE-040). Once it is saved, everybody who follows [`DocumentEdits`] is told. Rustide does not end while a document is being
    /// saved (EXITING-011).
    pub fn save(&self, app: &mut App) -> Task<Result<(), String>> {
        let saving = self.save_over(None, app);
        app.background_spawn(async move {
            match saving.await? {
                DocumentSave::Saved => Ok(()),
                DocumentSave::ChangedOnDisk(_) => Err("another program has changed the file".to_owned()),
            }
        })
    }

    /// Starts saving the document as [`Self::save`] does, over the content that its file held last and the one with the mark `decided`, as
    /// [`DocumentView::save_over`] says. When the file holds something else, its versions differ from then on.
    pub(crate) fn save_over(&self, decided: Option<FileMark>, app: &mut App) -> Task<Result<DocumentSave, String>> {
        if let Err(refusal) = self.check_access(app) {
            return Task::ready(Err(refusal));
        }
        let under_way = Self::saves(app).begin();
        let saving = (self.save)(decided, app);
        let path = self.path().to_path_buf();
        let saved_count = DocumentEdits::edit_count(app, &path);
        let disk_state = Rc::clone(&self.disk_state);
        app.spawn(async move |task_app| {
            let outcome = saving.await;
            drop(under_way);
            match outcome {
                Ok(DocumentSave::Saved) => {
                    disk_state.set(DiskState::Same);
                    task_app.update(|update_app| DocumentEdits::report_saved(update_app, &path, saved_count));
                }
                Ok(DocumentSave::ChangedOnDisk(_)) => disk_state.set(DiskState::Differs),
                Err(_) => {}
            }
            outcome
        })
    }

    /// Records that saving may replace the content of the file with the mark `mark` from now on, and no other ([`DocumentView::set_disk_content`]).
    pub(crate) fn set_disk_content(&self, mark: FileMark, app: &mut App) {
        (self.set_disk_content)(mark, app);
    }

    /// Returns the saves of all documents, for whoever has to wait until those that are under way have ended.
    pub fn saves(app: &mut App) -> WorkInProgress {
        app.default_global::<DocumentSaves>().0.clone()
    }

    /// Tells the document whether it is on screen.
    pub(crate) fn set_visibility(&self, visibility: DocumentVisibility, app: &mut App) {
        (self.set_visibility)(visibility, app);
    }

    /// Returns whether the document is still being read.
    pub fn is_loading(&self, app: &App) -> bool {
        (self.is_loading)(app)
    }

    /// Returns whether the file was not read because it is closed to the agent that opened it.
    pub(crate) fn is_refused(&self, app: &App) -> bool {
        (self.is_refused)(app)
    }

    /// Returns where the user is in the document, or `None` when there is nothing to remember (SOLSTATE-021).
    pub fn place(&self, app: &App) -> Option<DocumentPlace> {
        (self.place)(app)
    }

    /// Puts the document at `place`, as near as its text allows, once it was read (SOLSTATE-021).
    pub fn put_place(&self, place: DocumentPlace, app: &mut App) {
        (self.put_place)(place, app);
    }

    /// Returns whether the file was read and is none that its editor can show.
    pub fn is_not_showable(&self, app: &App) -> bool {
        (self.is_not_showable)(app)
    }

    /// Returns where the document's main caret is, or `None` while it has none.
    pub fn caret_position(&self, app: &App) -> Option<TextPosition> {
        (self.caret_position)(app)
    }

    /// Puts a single caret at `position` in the document, without editing it (NAVHIST-030).
    pub fn go_to_position(&self, position: TextPosition, app: &mut App) {
        (self.go_to_position)(position, app);
    }

    /// Returns the text of the document's `line`, or `None` when it has no such line.
    pub fn line_text(&self, line: LineIndex, app: &App) -> Option<String> {
        (self.line_text)(line, app)
    }

    /// Returns the document's text as it is now, or `None` while it has none.
    pub fn text_snapshot(&self, app: &App) -> Option<TextSnapshot> {
        (self.text_snapshot)(app)
    }

    /// Returns what is selected at the document's main caret, or `None` while it has none.
    pub fn selected_range(&self, app: &App) -> Option<Range<TextPosition>> {
        (self.selected_range)(app)
    }

    /// Makes `range` the document's only selection, without editing it.
    pub fn select_range(&self, range: Range<TextPosition>, app: &mut App) {
        (self.select_range)(range, app);
    }

    /// Puts a single caret at `position` as [`Self::go_to_position`] does, and shows its line in the middle of the view: how going to a symbol shows the name
    /// that it goes to (GODEF-019).
    pub fn go_to_position_in_middle(&self, position: TextPosition, app: &mut App) {
        (self.go_to_position_in_middle)(position, app);
    }

    /// Returns the text of the document for features that mark it or put a box over it, or `None` when its editor shows none.
    ///
    /// Access is checked here and not again by the handle: one that was taken for the user, such as that of an open box, goes on working while a command of an
    /// agent runs. So a command takes the handle it works with anew each time it runs, and never uses one that was kept for the user.
    ///
    /// # Errors
    ///
    /// Returns why not, when the document is closed to whoever wants that ([`DocumentEntry::check_access`]).
    pub fn text_surface(&self, app: &App) -> Result<Option<TextSurfaceHandle>, String> {
        self.check_access(app)?;
        Ok(self.text_surface.clone())
    }

    /// Returns how many of the document's steps can be undone, or redone.
    pub fn step_count(&self, direction: UndoDirection, app: &App) -> usize {
        (self.step_count)(direction, app)
    }

    /// Returns what the document's steps at the positions `range` are called, the step undone or redone next at 0.
    pub fn step_names(&self, direction: UndoDirection, range: Range<usize>, app: &App) -> Vec<SharedString> {
        (self.step_names)(direction, range, app)
    }

    /// Returns a number that differs each time the document's steps do.
    pub fn step_version(&self, app: &App) -> u64 {
        (self.step_version)(app)
    }

    /// Undoes, or redoes, `count` of the document's steps at once.
    ///
    /// # Errors
    ///
    /// Returns why the steps could not be taken, also when the document is closed to whoever wants that ([`DocumentEntry::check_access`]).
    pub fn take_steps(&self, direction: UndoDirection, count: usize, app: &mut App) -> Result<(), String> {
        self.check_access(app)?;
        (self.take_steps)(direction, count, app)
    }

    /// Returns which of the document's steps stand at the positions `range`, the step undone or redone next at 0.
    pub fn step_ids(&self, direction: UndoDirection, range: Range<usize>, app: &App) -> Vec<StepId> {
        (self.step_ids)(direction, range, app)
    }

    /// Changes the document's text as `step` says, as one step of its history. This is the way in which a feature changes few places in the text of an open
    /// document; what can have very many, such as replacing all matches in it, uses [`Self::text_to_change`] and [`Self::put_change`]. The carets and the
    /// selections stay at their text, and the document does not scroll. Returns which step it is, or `None` when the text was that already. One action that
    /// changes several files also tells [`crate::GlobalActions`], so that Undo takes it back in all of them.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed: the text has another version than the one that the edits are for, the document has no text, or it is closed to whoever
    /// wants that ([`DocumentEntry::check_access`]).
    pub fn change_text(&self, step: TextStep, app: &mut App) -> Result<Option<StepId>, String> {
        self.check_access(app)?;
        (self.changer.change_text)(step, app)
    }

    /// Returns the document's text with everything that follows it, for working out a change of it in the background with [`TextToChange::change`], or `None`
    /// when it has no text that can be changed. Taking it is quick, and the document can be edited meanwhile.
    pub fn text_to_change(&self, app: &App) -> Option<TextToChange> {
        (self.changer.text_to_change)(app)
    }

    /// Returns how the encoding of the document's file is found when it is read again: as when the document was opened (ENCODING-006).
    pub(crate) fn encoding_detection(&self, app: &App) -> EncodingDetection {
        (self.changer.encoding_detection)(app).unwrap_or_else(|| SystemEncoding::detection(app))
    }

    /// Returns whether `change` still fits. When it does not, it has to be worked out again from [`Self::text_to_change`].
    pub fn takes_change(&self, change: &PreparedChange, app: &App) -> bool {
        (self.changer.takes_change)(change, app)
    }

    /// Puts `change` in place as the step called `name`, like [`Self::change_text`], without taking longer the more places it has.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed: the change does not fit any more ([`Self::takes_change`]), the document has no text, or it is closed to whoever wants
    /// that ([`DocumentEntry::check_access`]).
    pub fn put_change(&self, change: PreparedChange, name: SharedString, app: &mut App) -> Result<Option<StepId>, String> {
        self.check_access(app)?;
        (self.changer.put_change)((change, name), app)
    }

    /// Puts `text` in place, the one that the file has on the disk, as [`crate::DocumentView::take_from_disk`] says.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed: the document was edited since the text was read, it has no text, or it is closed to whoever wants that
    /// ([`DocumentEntry::check_access`]).
    pub(crate) fn take_from_disk(&self, text: TextFromDisk, app: &mut App) -> Result<(), String> {
        self.check_access(app)?;
        (self.changer.take_from_disk)(text, app)
    }

    /// Marks the document as changed because its file is gone from the disk: its text stays, and saving it writes the file again (OUTSIDE-030).
    pub(crate) fn mark_file_missing(&self, app: &mut App) {
        (self.mark_missing)(app);
    }

    /// Returns how the document's file on disk stands to the document (OUTSIDE-100).
    pub(crate) fn disk_state(&self) -> DiskState {
        self.disk_state.get()
    }

    /// Records how the document's file on disk stands to the document (OUTSIDE-100).
    pub(crate) fn set_disk_state(&self, state: DiskState) {
        self.disk_state.set(state);
    }

    /// Takes `change` back, which was made in the file before the document was opened, and has it as the step called `name` that Redo makes next.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed: the document has steps to undo, or it is closed to whoever wants that ([`DocumentEntry::check_access`]).
    pub(crate) fn take_back_change(&self, change: &ReversibleEdits, name: SharedString, app: &mut App) -> Result<StepId, String> {
        self.check_access(app)?;
        (self.changer.take_back_change)(change, name, app)
    }

    /// Calls `callback` each time the document's view changes, while the returned subscription is kept.
    pub fn observe(&self, app: &mut App, callback: Rc<dyn Fn(&mut App)>) -> Subscription {
        (self.observe)(app, callback)
    }
}

/// Returns what reads something from the document of `view` by `read`, one of the functions of a [`DocumentView`].
fn reader<V: DocumentView, T: 'static>(view: &Entity<V>, read: fn(&V) -> T) -> DocumentReader<T> {
    let read_view = view.clone();
    Rc::new(move |app| read(read_view.read(app)))
}

/// Returns what puts the caret at a position in the document of `view` by `go`, one of the ways in which a [`DocumentView`] goes to a position.
fn positioner<V: DocumentView>(view: &Entity<V>, go: fn(&mut V, TextPosition, &mut Context<'_, V>)) -> DocumentPositioner {
    let positioned_view = view.clone();
    Rc::new(move |position, app| positioned_view.update(app, |positioned, context| go(positioned, position, context)))
}

/// Returns what selects a range in the document of `view` by `select`, one of the ways in which a [`DocumentView`] selects a range.
fn selector<V: DocumentView>(view: &Entity<V>, select: fn(&mut V, Range<TextPosition>, &mut Context<'_, V>)) -> DocumentSelector {
    let selecting_view = view.clone();
    Rc::new(move |range, app| selecting_view.update(app, |selecting, context| select(selecting, range, context)))
}
