//! The [`DocumentEntry`] type.

use std::{
    cell::{Cell, RefCell},
    fmt,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use async_channel::Receiver;
use gpui::{AnyView, App, AppContext as _, Context, Entity, FocusHandle, Global, SharedString, Subscription, Task};
use rustide_commands::{CommandOrigin, Guarded, ReadingNeeds};
use rustide_editor::{PreparedChange, StepId, TextToChange};
use rustide_platform::PathDestination;
use rustide_text::{EncodingDetection, LineIndex, ReversibleEdits, TextPosition, TextSnapshot};
use rustide_workspace::{AgentChange, AgentWriting, DocumentPlace, FileFingerprint, TabWords};
use serde_json::{Value, json};

use crate::{
    AgentPermissions, CommandDispatcher, DocumentEdits, DocumentSave, DocumentSaveAs, DocumentView, DocumentVisibility, Evaluations, FileAccess, FilesInChange,
    OpenFiles, QuestionItem, RecoveredText, SaveTarget, SecondView, SystemEncoding, TextFromDisk, TextPart, TextStep, TextSurfaceHandle, UndoDirection,
    UnsavedText, WorkInProgress, WritingStart, disk_state::DiskState, document_changer::DocumentChanger, waiting_tab::WaitingTab,
};

/// Reads something from a document's view.
type DocumentReader<T> = Rc<dyn Fn(&App) -> T>;

/// Gets a document ready to be saved, and returns the task that ends when it is, or `None` when it is already.
type DocumentSavePreparer = Rc<dyn Fn(&mut App) -> Option<Task<Result<(), String>>>>;

/// Starts saving a document over the contents of its file that are known or decided about, and returns the task that ends with the outcome.
type DocumentSaver = Rc<dyn Fn(Option<FileFingerprint>, WritingStart, &mut App) -> Task<Result<DocumentSave, String>>>;

/// Starts writing a document to another file, and returns the task that ends with the outcome.
type DocumentAsSaver = Rc<dyn Fn(SaveTarget, &mut App) -> Task<Result<DocumentSaveAs, String>>>;

/// Gives the document's view a value, such as a place to go to.
type DocumentSetter<T> = Rc<dyn Fn(T, &mut App)>;

/// Asks before the document closes, or returns `None` when the document has no question of its own.
type DocumentClosingAsker = Rc<dyn Fn(&mut App) -> Option<Result<(), String>>>;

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

/// The saves that are under way, of all documents and of the changed files of features.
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
    /// Whether the document closes with the solution ([`DocumentView::closes_with_solution`]).
    closes_with_solution: bool,
    /// The file of the project that a document without a file is about, whose color its tab takes (DOCWELL-040).
    colored_project: Option<PathBuf>,
    /// The view.
    view: AnyView,
    /// The view's focus handle.
    focus_handle: FocusHandle,
    /// Reads the tab's name, or what stands for one that is kept from AI agents.
    title: DocumentReader<SharedString>,
    /// Reads the tab's name when it is kept from AI agents.
    guarded_title: DocumentReader<Option<Guarded<SharedString>>>,
    /// Reads what the tooltip of the tab says.
    tooltip: DocumentReader<SharedString>,
    /// Reads the name of the document's icon.
    icon_name: DocumentReader<&'static str>,
    /// Reads whether there are unsaved changes.
    is_dirty: DocumentReader<bool>,
    /// Reads [`DocumentView::shows_modified_marker`].
    shows_modified_marker: DocumentReader<bool>,
    /// Reads whether a text that the view shows has unsaved changes.
    shows_unsaved_text: DocumentReader<bool>,
    /// Reads what would be lost with the document.
    loss_on_closing: DocumentReader<Option<SharedString>>,
    /// Lets the view ask in its own words before it closes.
    ask_before_closing: DocumentClosingAsker,
    /// Reads the automation state.
    state: DocumentReader<Value>,
    /// Gets the document ready to be saved.
    prepare_save: DocumentSavePreparer,
    /// Starts saving.
    save: DocumentSaver,
    /// Starts writing the text to another file.
    save_as: DocumentAsSaver,
    /// Creates the entry anew, with the path that the view has now.
    renew: DocumentReader<Self>,
    /// Records the content of the file that saving may replace.
    set_disk_content: DocumentSetter<FileFingerprint>,
    /// Reads the content of the file that saving may replace.
    disk_content: DocumentReader<Option<FileFingerprint>>,
    /// Tells the view whether it is on screen.
    set_visibility: DocumentSetter<DocumentVisibility>,
    /// Reads whether the document is still being read.
    is_loading: DocumentReader<bool>,
    /// Reads where the document's path leads.
    destination: DocumentReader<Option<PathDestination>>,
    /// Reads whether the file is closed to the agent that opened it.
    is_refused: DocumentReader<bool>,
    /// Reads where the user is in the document.
    place: DocumentReader<Option<DocumentPlace>>,
    /// Puts the document at a place.
    put_place: DocumentSetter<DocumentPlace>,
    /// Reads what a tab that is no file shows, in words.
    words: DocumentReader<Option<TabWords>>,
    /// Reads whether the file turned out to be none that the editor can show.
    is_not_showable: DocumentReader<bool>,
    /// Reads where the main caret is.
    caret_position: DocumentReader<Option<TextPosition>>,
    /// Puts a single caret at a position.
    go_to_position: DocumentSetter<TextPosition>,
    /// Reads a line's text.
    line_text: DocumentLineReader,
    /// Reads the whole text.
    text_snapshot: DocumentReader<Option<TextSnapshot>>,
    /// Reads the whole text with what saving it would need.
    unsaved_text: DocumentReader<Option<UnsavedText>>,
    /// Reads what is selected at the main caret.
    selected_range: DocumentReader<Option<Range<TextPosition>>>,
    /// Selects a range.
    select_range: DocumentSetter<Range<TextPosition>>,
    /// Puts a single caret at a position and shows its line in the middle of the view.
    go_to_position_in_middle: DocumentSetter<TextPosition>,
    /// The text for features that mark it or put a box over it, or `None` when the editor shows none.
    text_surface: Option<TextSurfaceHandle>,
    /// Reads which texts the view shows beside each other.
    text_parts: DocumentReader<Result<Vec<TextPart>, String>>,
    /// Reads which document the view shows a text of.
    shown_document: DocumentReader<Option<Self>>,
    /// Reads which view of an open file is inside the view.
    second_view: DocumentReader<Option<SecondView>>,
    /// Reads which view the view holds as its main part.
    held_view: DocumentReader<Option<AnyView>>,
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
    /// How the document follows what happens to its file.
    file_follower: FileFollower,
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

/// How a document follows what happens to its file on disk.
#[derive(Clone)]
struct FileFollower {
    /// Marks the document as changed because the file is gone.
    mark_missing: DocumentMissingMarker,
    /// Reads whether the document can go along when the file gets another name.
    can_follow_rename: DocumentReader<bool>,
    /// Makes the document that of the renamed file.
    follow_rename: DocumentSetter<(PathBuf, PathDestination)>,
    /// What is closed when the last save has ended, shared by all clones of the entry.
    last_save: Rc<RefCell<Option<Receiver<()>>>>,
}

impl FileFollower {
    /// Returns how the document of `view` follows its file.
    fn new<V: DocumentView>(view: &Entity<V>) -> Self {
        let marked = view.clone();
        Self {
            mark_missing: Rc::new(move |app| marked.update(app, V::mark_file_missing)),
            can_follow_rename: reader(view, V::can_follow_rename),
            follow_rename: setter(view, V::follow_rename),
            last_save: Rc::default(),
        }
    }
}

impl DocumentEntry {
    /// Creates the entry of the document shown by `view`.
    pub fn new<V: DocumentView>(view: &Entity<V>, app: &App) -> Self {
        let [prepared_view, save_view, written_view, closing_view, renewed_view, followed_view] = [(); 6].map(|()| view.clone());
        let [line_view, selection_view] = [(); 2].map(|()| view.clone());
        let [counted_view, named_view, versioned_view, stepped_view, listed_view, observed_view] = [(); 6].map(|()| view.clone());
        Self {
            path: view.read(app).path().to_path_buf(),
            is_file: view.read(app).is_file_document(),
            closes_with_solution: view.read(app).closes_with_solution(),
            colored_project: view.read(app).colored_project().map(Path::to_path_buf),
            view: view.clone().into(),
            focus_handle: view.read(app).focus_handle(app),
            title: reader(view, V::title),
            guarded_title: reader(view, V::guarded_title),
            tooltip: reader(view, V::tooltip),
            icon_name: reader(view, V::icon_name),
            is_dirty: reader(view, V::is_dirty),
            shows_modified_marker: reader(view, V::shows_modified_marker),
            shows_unsaved_text: reader(view, V::shows_unsaved_text),
            loss_on_closing: reader_in_app(view, V::loss_on_closing),
            ask_before_closing: Rc::new(move |asking_app| V::ask_before_closing(&closing_view, asking_app)),
            state: reader_in_app(view, V::state),
            prepare_save: Rc::new(move |save_app| prepared_view.update(save_app, V::prepare_save)),
            save: Rc::new(move |decided, start, save_app| save_view.update(save_app, |saved, context| saved.save_over(decided, start, context))),
            save_as: Rc::new(move |target, save_app| written_view.update(save_app, |written, context| written.save_as(target, context))),
            renew: Rc::new(move |renew_app| Self::new(&renewed_view, renew_app)),
            set_disk_content: setter(view, V::set_disk_content),
            disk_content: reader(view, V::disk_content),
            set_visibility: setter(view, V::set_visibility),
            is_loading: reader(view, V::is_loading),
            destination: Rc::new(move |reader_app| followed_view.read(reader_app).destination().cloned()),
            is_refused: reader(view, V::is_refused),
            place: reader(view, V::place),
            put_place: setter(view, V::put_place),
            words: reader_in_app(view, V::words),
            is_not_showable: reader(view, V::is_not_showable),
            caret_position: reader(view, V::caret_position),
            go_to_position: setter(view, V::go_to_position),
            line_text: Rc::new(move |line, reader_app| line_view.read(reader_app).line_text(line)),
            text_snapshot: reader(view, V::text_snapshot),
            unsaved_text: reader(view, V::unsaved_text),
            selected_range: Rc::new(move |reader_app| selection_view.read(reader_app).selected_range()),
            select_range: setter(view, V::select_range),
            go_to_position_in_middle: setter(view, V::go_to_position_in_middle),
            text_surface: V::text_surface(view),
            text_parts: reader_in_app(view, V::text_parts),
            shown_document: reader_in_app(view, V::shown_document),
            second_view: reader_in_app(view, V::second_view),
            held_view: reader_in_app(view, V::held_view),
            step_count: Rc::new(move |direction, reader_app| counted_view.read(reader_app).step_count(direction)),
            step_names: Rc::new(move |direction, range, reader_app| named_view.read(reader_app).step_names(direction, range)),
            step_version: Rc::new(move |reader_app| versioned_view.read(reader_app).step_version()),
            take_steps: Rc::new(move |direction, count, step_app| {
                stepped_view.update(step_app, |stepped, context| stepped.take_steps(direction, count, context))
            }),
            step_ids: Rc::new(move |direction, range, reader_app| listed_view.read(reader_app).step_ids(direction, range)),
            changer: DocumentChanger::new(view),
            file_follower: FileFollower::new(view),
            observe: Rc::new(move |observer_app, callback| observer_app.observe(&observed_view, move |_, changed_app| callback(changed_app))),
            disk_state: Rc::new(Cell::new(DiskState::Same)),
        }
    }

    /// Returns the path of the document's file, or the identifier of a document that is not a file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns what a message calls the document: its path, or its title when it has no file, which only the user is told (RECOVER-061).
    pub(crate) fn full_name(&self, app: &App) -> String {
        if self.is_file {
            self.path.display().to_string()
        } else if FileAccess::now(app).is_unrestricted() {
            self.title(app).to_string()
        } else {
            "A document without a file".to_owned()
        }
    }

    /// Returns whether the document shows a file. A document without a file, such as the Git Repository window, has no tab color of its own (DOCWELL-040).
    pub const fn is_file_document(&self) -> bool {
        self.is_file
    }

    /// Returns the file of the project whose color the tab takes, for a document without a file that is about one project (DOCWELL-040).
    pub(crate) fn colored_project(&self) -> Option<&Path> {
        self.colored_project.as_deref()
    }

    /// Returns whether the document closes with the solution (RECENTSLN-008): one that shows a file or compares versions of files, a new one that was never
    /// saved while it has a text to lose, and a tab that came back with the solution and was not opened yet (SOLSTATE-035). Tabs that show something else never
    /// have unsaved changes.
    pub(crate) fn closes_with_solution(&self, app: &App) -> bool {
        self.closes_with_solution || self.is_dirty(app) || self.waiting_tab().is_some()
    }

    /// Returns the view when it only stands in the place of a tab that its feature has not opened yet.
    pub(crate) fn waiting_tab(&self) -> Option<Entity<WaitingTab>> {
        self.view.clone().downcast().ok()
    }

    /// Returns what the tab shows in words, when it is no file and can be opened again from these ([`DocumentView::words`]).
    pub fn words(&self, app: &App) -> Option<TabWords> {
        if self.is_file { None } else { (self.words)(app) }
    }

    /// Returns what the tooltip of the tab says ([`DocumentView::tooltip`]).
    pub fn tooltip(&self, app: &App) -> SharedString {
        (self.tooltip)(app)
    }

    /// Returns the view of an open file that the tab shows beside something else ([`DocumentView::second_view`]).
    pub fn second_view(&self, app: &App) -> Option<SecondView> {
        (self.second_view)(app)
    }

    /// Returns the document that Undo, Redo and Save act on while this one is active: the one whose text it shows ([`DocumentView::shown_document`]), or
    /// itself. Whether an agent may change it is asked of that document ([`Self::check_access`]).
    pub(crate) fn changed_by_commands(&self, app: &App) -> Self {
        self.document_shown(app).unwrap_or_else(|| self.clone())
    }

    /// Lets the view ask in its own words before it closes ([`DocumentView::ask_before_closing`]). Returns `None` when it has no question of its own.
    pub(crate) fn ask_before_closing(&self, app: &mut App) -> Option<Result<(), String>> {
        (self.ask_before_closing)(app)
    }

    /// Returns the document that the view shows a text of beside something else ([`DocumentView::shown_document`]).
    pub(crate) fn document_shown(&self, app: &App) -> Option<Self> {
        (self.shown_document)(app)
    }

    /// Returns the view that commands and states of its kind act on: the one that the tab's view holds ([`DocumentView::held_view`]), or the tab's view itself.
    pub fn main_view(&self, app: &App) -> AnyView {
        (self.held_view)(app).unwrap_or_else(|| self.view.clone())
    }

    /// Returns the view.
    pub const fn view(&self) -> &AnyView {
        &self.view
    }

    /// Returns the view's focus handle.
    pub const fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    /// Returns the name shown on the tab, for whoever asks right now: an agent that may not read it gets the one that stands for it
    /// ([`DocumentView::guarded_title`]).
    pub fn title(&self, app: &App) -> SharedString {
        let guarded = (self.guarded_title)(app);
        guarded.and_then(|title| AgentPermissions::read(app, &title).ok().cloned()).unwrap_or_else(|| (self.title)(app))
    }

    /// Returns the name shown on the tab, for drawing it, whoever is behind what happens right now.
    pub(crate) fn drawn_title(&self, app: &App) -> SharedString {
        (self.guarded_title)(app).map_or_else(|| (self.title)(app), |title| title.unguarded().clone())
    }

    /// Returns the name of the icon that stands at the document in the list of open documents (DOCWELL-030).
    pub fn icon_name(&self, app: &App) -> &'static str {
        (self.icon_name)(app)
    }

    /// Returns the name lists tell for the document: its title for whoever asks right now, followed by "*" when it has unsaved changes.
    pub fn label(&self, app: &App) -> SharedString {
        self.marked(self.title(app), app)
    }

    /// Returns the name lists show for the document, for drawing it: [`Self::drawn_title`], marked as [`Self::label`] marks it.
    pub(crate) fn drawn_label(&self, app: &App) -> SharedString {
        self.marked(self.drawn_title(app), app)
    }

    /// Returns `title`, followed by "*" when the document has unsaved changes, or looks so ([`DocumentView::shows_modified_marker`]).
    fn marked(&self, title: SharedString, app: &App) -> SharedString {
        if (self.shows_modified_marker)(app) { format!("{title}*").into() } else { title }
    }

    /// Returns whether a text that the view shows has unsaved changes ([`DocumentView::shows_unsaved_text`]).
    pub(crate) fn shows_unsaved_text(&self, app: &App) -> bool {
        (self.shows_unsaved_text)(app)
    }

    /// Returns whether the document has unsaved changes.
    pub fn is_dirty(&self, app: &App) -> bool {
        (self.is_dirty)(app)
    }

    /// Returns the document with what it keeps nowhere else, as the list of a question has it, or `None` when closing it loses nothing but unsaved changes
    /// ([`DocumentView::loss_on_closing`]). An agent that may not read the title reads neither of both.
    pub(crate) fn loss_on_closing(&self, app: &App) -> Option<QuestionItem> {
        let loss = (self.loss_on_closing)(app)?;
        let item = QuestionItem::new(self.drawn_title(app)).with_detail(loss);
        Some(match (self.guarded_title)(app) {
            Some(guarded) => item.guarded(guarded.needs(), (self.title)(app)),
            None => item,
        })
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

    /// Returns what an agent needs to read words that are taken from the document now ([`FileAccess::needs_of`]).
    pub fn reading_needs(&self, app: &App) -> ReadingNeeds {
        FileAccess::needs_of(app, &self.path, self.destination(app).as_ref())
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

    /// Notes that the file at `path`, which leads to `destination` as far as somebody looked, is being written until the returned value is dropped, when an
    /// agent wants that or the text has something of an agent in it, as `has_text_of_agents` says (MCPOPTIONS-061).
    pub(crate) fn note_writing((path, destination): (&Path, Option<PathDestination>), has_text_of_agents: bool, app: &mut App) -> Option<AgentWriting> {
        if !has_text_of_agents && !matches!(CommandDispatcher::origin(app), CommandOrigin::Agent(_)) {
            return None;
        }
        let followed = destination.and_then(|found| found.path().map(Path::to_path_buf));
        Some(Evaluations::gate(app).begin_writing(AgentChange::of_files([path.to_path_buf()].into_iter().chain(followed))))
    }

    /// Starts saving the document, unless it is closed to whoever wants that ([`DocumentEntry::check_access`]). The returned task ends with why it was not
    /// saved, also when another program has changed the file. A feature that saves documents before it goes on uses [`crate::save_documents`] instead, which
    /// asks the user then (OUTSIDE-040). The document gets itself ready first ([`DocumentView::prepare_save`]). Once it is saved, everybody who follows
    /// [`DocumentEdits`] is told. Rustide does not end while a document is being saved (EXITING-011).
    pub fn save(&self, app: &mut App) -> Task<Result<(), String>> {
        let saving = self.save_over(None, WritingStart::default(), app);
        app.background_spawn(async move {
            match saving.await? {
                DocumentSave::Saved => Ok(()),
                DocumentSave::ChangedOnDisk(_) => Err("another program has changed the file".to_owned()),
            }
        })
    }

    /// Starts saving the document as [`Self::save`] does, over the content that its file held last and the one with the fingerprint `decided`, as
    /// [`DocumentView::save_over`] says. When the file holds something else, its versions differ from then on. While the file gets another name this waits, and
    /// then saves under the name that it has. Nothing is written once `start` is forbidden.
    pub(crate) fn save_over(&self, decided: Option<FileFingerprint>, start: WritingStart, app: &mut App) -> Task<Result<DocumentSave, String>> {
        self.once_ready(app, move |ready, save_app| ready.save_ready(decided, start, save_app))
    }

    /// Gets the document ready to be saved ([`DocumentView::prepare_save`]), and then runs `save` with the entry that it has by then, on behalf of whoever
    /// wants it. Without anything to get ready, that is at once. Neither is done for whom the document is closed ([`DocumentEntry::check_access`]).
    fn once_ready<T: 'static>(&self, app: &mut App, save: impl FnOnce(&Self, &mut App) -> Task<Result<T, String>> + 'static) -> Task<Result<T, String>> {
        if let Err(refusal) = self.check_access(app) {
            return Task::ready(Err(refusal));
        }
        let Some(preparing) = (self.prepare_save)(app) else { return save(self, app) };
        let (document, origin, under_way) = (self.clone(), CommandDispatcher::origin(app), Self::saves(app).begin());
        app.spawn(async move |task_app| {
            let _under_way = under_way;
            preparing.await?;
            let save_now = |save_app: &mut App| {
                let ready = document.as_it_is_now(save_app);
                // An agent has waited for that.
                match ready.check_access(save_app).and_then(|()| AgentPermissions::check_going_on(save_app, &[])) {
                    Ok(()) => save(&ready, save_app),
                    Err(refusal) => Task::ready(Err(refusal)),
                }
            };
            task_app.update(|save_app| CommandDispatcher::run_for(save_app, origin, save_now)).await
        })
    }

    /// Gets the document ready to be written to another file with [`Self::save_as`] ([`DocumentView::prepare_save`]). The task ends with why it must not be.
    pub(crate) fn get_ready(&self, app: &mut App) -> Task<Result<(), String>> {
        self.once_ready(app, |_, _| Task::ready(Ok(())))
    }

    /// Starts saving the document, which is ready for that, as [`Self::save_over`] says.
    fn save_ready(&self, decided: Option<FileFingerprint>, start: WritingStart, app: &mut App) -> Task<Result<DocumentSave, String>> {
        if let Err(refusal) = self.check_access(app) {
            return Task::ready(Err(refusal));
        }
        if let Some(end) = self.destination(app).and_then(|destination| FilesInChange::of(app).rename_end(&destination)) {
            let (document, origin, waiting) = (self.clone(), CommandDispatcher::origin(app), Self::saves(app).begin());
            return app.spawn(async move |task_app| {
                let _waiting = waiting;
                let _closed = end.recv().await;
                let save = |save_app: &mut App| document.as_it_is_now(save_app).save_ready(decided, start, save_app);
                task_app.update(|save_app| CommandDispatcher::run_for(save_app, origin, save)).await
            });
        }
        let (saving_now, ended) = async_channel::bounded::<()>(1);
        self.file_follower.last_save.replace(Some(ended));
        let under_way = Self::saves(app).begin();
        let writing = Self::note_writing((&self.path, self.destination(app)), DocumentEdits::has_text_of_agents(app, &self.path), app);
        let path = self.path().to_path_buf();
        let saved_count = Rc::new(Cell::new(0));
        let (save, saved_path, counted) = (Rc::clone(&self.save), path.clone(), Rc::clone(&saved_count));
        let saving = Evaluations::write_noted(app, writing, move |save_app| {
            let saving = save(decided, start, save_app);
            counted.set(DocumentEdits::edit_count(save_app, &saved_path));
            saving
        });
        let disk_state = Rc::clone(&self.disk_state);
        app.spawn(async move |task_app| {
            let _saving_now = saving_now;
            let outcome = saving.await;
            drop(under_way);
            match outcome {
                Ok(DocumentSave::Saved) => {
                    disk_state.set(DiskState::Same);
                    task_app.update(|update_app| DocumentEdits::report_saved(update_app, &path, saved_count.get()));
                }
                Ok(DocumentSave::ChangedOnDisk(_)) => disk_state.set(DiskState::Differs),
                Err(_) => {}
            }
            outcome
        })
    }

    /// Starts writing the document to the file of `target` ([`DocumentView::save_as`]), whose path leads to `destination`, unless one of the two is closed to
    /// whoever wants that. Rustide does not end while it is written (EXITING-011).
    pub(crate) fn save_as(&self, target: SaveTarget, destination: PathDestination, app: &mut App) -> Task<Result<DocumentSaveAs, String>> {
        if let Err(refusal) = self.check_access(app).and_then(|()| FileAccess::now(app).check(&target.path, None)) {
            return Task::ready(Err(refusal));
        }
        let under_way = Self::saves(app).begin();
        let writing = Self::note_writing((&target.path, Some(destination)), DocumentEdits::holds_text_of_agents(app, &self.path), app);
        let save_as = Rc::clone(&self.save_as);
        let saving = Evaluations::write_noted(app, writing, move |save_app| save_as(target, save_app));
        app.spawn(async move |_| {
            let outcome = saving.await;
            drop(under_way);
            outcome
        })
    }

    /// Returns the entry of the same document as it is now, after it became that of another file.
    pub(crate) fn renewed(&self, app: &App) -> Self {
        (self.renew)(app)
    }

    /// Returns the entry that the document has by now: its file can have got another name since this one was taken.
    pub(crate) fn as_it_is_now(&self, app: &App) -> Self {
        let view = self.view.entity_id();
        let known = OpenFiles::now(app).with_view(view).cloned();
        known.or_else(|| OpenFiles::shown_beside(app).with_view(view).cloned()).unwrap_or_else(|| self.clone())
    }

    /// Waits until the save that was started last has ended, if there was one.
    pub(crate) async fn save_ended(&self) {
        let last_save = self.file_follower.last_save.borrow().clone();
        if let Some(ended) = last_save {
            let _closed = ended.recv().await;
        }
    }

    /// Returns whether the document can go along when its file gets another name ([`DocumentView::can_follow_rename`]).
    pub(crate) fn can_follow_rename(&self, app: &App) -> bool {
        self.is_file && (self.file_follower.can_follow_rename)(app)
    }

    /// Makes the document that of its file, which was renamed to `path` and leads to `destination` ([`DocumentView::follow_rename`]). Returns its new entry.
    pub(crate) fn follow_rename(&self, path: PathBuf, destination: PathDestination, app: &mut App) -> Self {
        (self.file_follower.follow_rename)((path, destination), app);
        let renewed = self.renewed(app);
        renewed.set_disk_state(self.disk_state());
        renewed
    }

    /// Records that saving may replace the content of the file with the fingerprint `fingerprint` from now on, and no other
    /// ([`DocumentView::set_disk_content`]).
    pub(crate) fn set_disk_content(&self, fingerprint: FileFingerprint, app: &mut App) {
        (self.set_disk_content)(fingerprint, app);
    }

    /// Returns the fingerprint of the content that saving may replace, when it is known ([`DocumentView::disk_content`]).
    pub(crate) fn disk_content(&self, app: &App) -> Option<FileFingerprint> {
        (self.disk_content)(app)
    }

    /// Returns the saves of all documents and of the changed files of features ([`crate::ChangedFilesHook`]), for whoever has to wait until those that are
    /// under way have ended.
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

    /// Returns the document's text as it is now with what saving it would need, or `None` when its editor has none to keep.
    pub(crate) fn unsaved_text(&self, app: &App) -> Option<UnsavedText> {
        (self.unsaved_text)(app)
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

    /// Returns the text of the document, whoever asks, for what only maps places in it and tells nobody of its text.
    pub(crate) const fn surface_to_map(&self) -> Option<&TextSurfaceHandle> {
        self.text_surface.as_ref()
    }

    /// Returns the texts that the tab shows beside each other, when it shows several, the one with the keyboard first ([`DocumentView::text_parts`]). There are
    /// none for whoever the tab is closed to.
    pub fn text_parts(&self, app: &App) -> Vec<TextPart> {
        self.searchable_parts(app).unwrap_or_default()
    }

    /// Does what [`Self::text_parts`] does for whoever wants to know why there are none.
    ///
    /// # Errors
    ///
    /// Returns why whoever asks right now cannot search in the tab.
    pub fn searchable_parts(&self, app: &App) -> Result<Vec<TextPart>, String> {
        // A tab without a file has no path that lies in a folder of an agent, so what the view says comes before that.
        let parts = (self.text_parts)(app)?;
        self.check_access(app)?;
        Ok(parts)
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

    /// Puts the text of a copy in place, as [`crate::DocumentView::recover_text`] says.
    ///
    /// # Errors
    ///
    /// Returns why nothing was changed.
    pub(crate) fn recover_text(&self, text: RecoveredText, app: &mut App) -> Result<(), String> {
        self.check_access(app)?;
        (self.changer.recover_text)(text, app)
    }

    /// Marks the document as changed because its file is gone from the disk: its text stays, and saving it writes the file again (OUTSIDE-030).
    pub(crate) fn mark_file_missing(&self, app: &mut App) {
        (self.file_follower.mark_missing)(app);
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

/// Returns what [`reader`] does, for a function that also reads the application.
fn reader_in_app<V: DocumentView, T: 'static>(view: &Entity<V>, read: fn(&V, &App) -> T) -> DocumentReader<T> {
    let read_view = view.clone();
    Rc::new(move |app| read(read_view.read(app), app))
}

/// Returns what gives the document of `view` a value by `set`, one of the functions of a [`DocumentView`], such as one that goes to a position.
fn setter<V: DocumentView, T: 'static>(view: &Entity<V>, set: fn(&mut V, T, &mut Context<'_, V>)) -> DocumentSetter<T> {
    let set_view = view.clone();
    Rc::new(move |value, app| set_view.update(app, |changed, context| set(changed, value, context)))
}
