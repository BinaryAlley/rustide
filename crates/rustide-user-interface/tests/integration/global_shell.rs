//! [`GlobalShell`]: the shell with a folder of text files and an editor for them, for the tests of actions that change several files at once
//! (specs/shell/undo-redo.md, UNDOREDO-045 to UNDOREDO-057).

use std::{
    cell::RefCell,
    fs,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
    sync::{Arc, atomic::AtomicBool},
};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Task, TestAppContext, Window,
    div,
};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{EditorModel, EditorSettings, PreparedChange, StepId, TextToChange};
use rustide_host_protocol::{DocumentChange, FileEdits, Utf16Offset};
use rustide_platform::PathDestination;
use rustide_text::{ByteOffset, LineEnding, ReversibleEdits, TextEdit, TextEncoding, TextSnapshot, apply_edits};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ChangedFile, CommandDispatcher, DockingService, DocumentEditorFactory, DocumentEntry, DocumentSaveAs, DocumentView, DocumentWell,
    FileChangesError, FileRename, GlobalActions, NavigationService, SaveTarget, SolutionService, StateRegistry, StatusMessage, TextFromDisk, TextStep,
    UndoDirection, register_docking_commands, register_document_editor, register_shell_commands, register_shell_states, rename_items,
};
use rustide_workspace::{HostLaunchOptions, KnownText, RenamePlan, SolutionFile, SolutionLoad, SolutionLoadEvent, TextFile};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use tempfile::TempDir;

/// A document with the text of its file and a history.
pub(crate) struct TextDocument {
    /// Its file.
    path: PathBuf,
    /// Where that leads.
    destination: PathDestination,
    /// Its text and its steps.
    model: EditorModel,
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// Whether its file is still being read, which takes a while when its name begins with "late".
    is_loading: bool,
}

/// A change of several files that was started, until its outcome is there. Dropping it gives the change up.
pub(crate) struct StartedChange {
    /// The outcome.
    outcome: Rc<RefCell<Option<Result<(), FileChangesError>>>>,
    /// What waits for it.
    _waiting: Task<()>,
}

impl StartedChange {
    /// Returns the outcome, if it is there.
    pub(crate) fn outcome(&self) -> Option<Result<(), FileChangesError>> {
        self.outcome.borrow().clone()
    }
}

impl TextDocument {
    /// Returns whether the name of the file begins with `beginning`.
    fn is_called(path: &Path, beginning: &str) -> bool {
        path.file_name().is_some_and(|name| name.to_string_lossy().starts_with(beginning))
    }

    /// Runs `change` and reports the edit that it made.
    fn edit<Output>(&mut self, context: &mut Context<'_, Self>, change: impl FnOnce(&mut EditorModel) -> Output) -> Output {
        let before = self.model.snapshot();
        let output = change(&mut self.model);
        let after = self.model.snapshot();
        if let Ok(Some(made)) = self.model.changed_since(before.version()) {
            NavigationService::report_edit(context, &self.path, &before, &after, made, after.position_of(ByteOffset::new(0)));
        }
        context.notify();
        output
    }
}

impl Focusable for TextDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextDocument {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().track_focus(&self.focus_handle)
    }
}

impl DocumentView for TextDocument {
    fn title(&self) -> SharedString {
        self.path.file_name().unwrap_or_default().to_string_lossy().into_owned().into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        self.model.is_modified()
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        let outcome = TextFile::write(&self.path, &self.model.snapshot().to_text(), TextEncoding::Utf8).map_err(|error| error.to_string());
        self.model.mark_saved();
        context.notify();
        Task::ready(outcome)
    }

    fn save_as(&mut self, target: SaveTarget, context: &mut Context<'_, Self>) -> Task<Result<DocumentSaveAs, String>> {
        if let Err(error) = TextFile::write(&target.path, &self.model.snapshot().to_text(), TextEncoding::Utf8) {
            return Task::ready(Err(error.to_string()));
        }
        let saved = context.entity();
        let take = move |app: &mut App| {
            saved.update(app, |document, saved_context| {
                document.destination = PathDestination::of(&target.path);
                document.path = target.path;
                document.model.mark_saved();
                saved_context.notify();
            });
        };
        Task::ready(Ok(DocumentSaveAs::Written(Box::new(take))))
    }

    fn can_follow_rename(&self) -> bool {
        !Self::is_called(&self.path, "staying")
    }

    fn follow_rename(&mut self, (path, destination): (PathBuf, PathDestination), context: &mut Context<'_, Self>) {
        (self.path, self.destination) = (path, destination);
        context.notify();
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }

    fn is_loading(&self) -> bool {
        self.is_loading
    }

    fn destination(&self) -> Option<&PathDestination> {
        (!self.is_loading).then_some(&self.destination)
    }

    fn text_snapshot(&self) -> Option<TextSnapshot> {
        (!self.is_loading).then(|| self.model.snapshot())
    }

    fn text_to_change(&self) -> Option<TextToChange> {
        (!self.is_loading).then(|| self.model.text_to_change())
    }

    fn takes_change(&self, change: &PreparedChange) -> bool {
        self.model.takes(change)
    }

    fn put_change(&mut self, change: PreparedChange, _name: SharedString, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        if Self::is_called(&self.path, "refusing") {
            return Err("It refuses every change.".to_owned());
        }
        self.edit(context, |model| model.put_change(change, "Change")).map_err(|error| error.to_string())
    }

    fn take_from_disk(&mut self, text: TextFromDisk, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.edit(context, |model| model.put_change(text.change, "Load")).map_err(|error| error.to_string())?;
        self.model.mark_saved();
        Ok(())
    }

    fn step_count(&self, direction: UndoDirection) -> usize {
        match direction {
            UndoDirection::Undo => self.model.undo_step_count(),
            UndoDirection::Redo => self.model.redo_step_count(),
        }
    }

    fn step_version(&self) -> u64 {
        self.model.version().get()
    }

    fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        let taken = self.edit(context, |model| match direction {
            UndoDirection::Undo => model.undo_steps(count),
            UndoDirection::Redo => model.redo_steps(count),
        });
        taken.map(drop).map_err(|error| error.to_string())
    }

    fn step_names(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        let names = match direction {
            UndoDirection::Undo => self.model.undo_step_names(range),
            UndoDirection::Redo => self.model.redo_step_names(range),
        };
        names.into_iter().map(SharedString::from).collect()
    }

    fn step_ids(&self, direction: UndoDirection, range: Range<usize>) -> Vec<StepId> {
        match direction {
            UndoDirection::Undo => self.model.undo_step_ids(range),
            UndoDirection::Redo => self.model.redo_step_ids(range),
        }
    }

    fn change_text(&mut self, step: TextStep, context: &mut Context<'_, Self>) -> Result<Option<StepId>, String> {
        self.edit(context, |model| model.change_text(step.edits, "Change")).map_err(|error| error.to_string())
    }

    fn take_back_change(&mut self, change: &ReversibleEdits, _name: SharedString, context: &mut Context<'_, Self>) -> Result<StepId, String> {
        let taken = self.edit(context, |model| model.take_back_change(change, "Change")).map_err(|error| error.to_string())?;
        taken.ok_or_else(|| "It was edited.".to_owned())
    }
}

/// The shell with an editor for `.txt` files, and a folder with such files.
pub(crate) struct GlobalShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The views that the editor created, also those that were closed.
    created: Rc<RefCell<Vec<Entity<TextDocument>>>>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The folder.
    folder: TempDir,
}

impl GlobalShell {
    /// Sets up the shell with `files`, each with its name and its text.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(files: &[(&str, &str)]) -> Result<Self, String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        for (name, text) in files {
            let path = folder.path().join(name);
            path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|()| fs::write(&path, text)).map_err(|error| error.to_string())?;
        }
        let context = TestAppContext::single();
        let created: Rc<RefCell<Vec<Entity<TextDocument>>>> = Rc::default();
        let factory_created = Rc::clone(&created);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let documents = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_document_editor(
                app,
                DocumentEditorFactory {
                    id: "text",
                    can_open: |path| path.extension().is_some_and(|extension| extension == "txt" || extension == "csproj"),
                    open: Rc::new(move |path, open_app| {
                        let text = fs::read_to_string(&path).unwrap_or_default();
                        let view = open_app.new(|view_context| TextDocument {
                            destination: PathDestination::of(&path),
                            // A byte order mark is no text.
                            model: EditorModel::new(text.trim_start_matches('\u{feff}'), LineEnding::LineFeed, EditorSettings::default()),
                            focus_handle: view_context.focus_handle(),
                            is_loading: TextDocument::is_called(&path, "late"),
                            path,
                        });
                        let (loaded, reading) = (view.clone(), open_app.background_spawn(async {}));
                        open_app
                            .spawn(async move |task_app| {
                                reading.await;
                                loaded.update(task_app, |document, document_context| {
                                    document.is_loading = false;
                                    document_context.notify();
                                });
                            })
                            .detach();
                        factory_created.borrow_mut().push(view.clone());
                        DocumentEntry::new(&view, open_app)
                    }),
                },
            );
            Ok::<_, String>(documents)
        })?;
        Ok(Self { context, created, documents, folder })
    }

    /// Returns the path of the file `name`.
    pub(crate) fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Runs the command `id` with the arguments `pairs`, to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        self.run_for(CommandOrigin::User, id, pairs)
    }

    /// Runs the command `id` with the arguments `pairs` on behalf of `origin`, to its end.
    pub(crate) fn run_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start_for(origin, id, pairs);
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` with the arguments `pairs` on behalf of `origin`. What it starts in the background has not run yet.
    pub(crate) fn start_for(&self, origin: CommandOrigin, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.context.update(|app| CommandDispatcher::run_for(app, origin, |run_app| CommandDispatcher::run(CommandId::new(id), &arguments, run_app)))
    }

    /// Writes a solution without projects into `folder` and opens it for the user, in the place of the one that is open.
    ///
    /// # Panics
    ///
    /// Panics when that is not possible, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a solution that cannot be opened must fail the test")]
    pub(crate) fn open_solution_in(&self, folder: &Path) {
        let path = folder.join("Shop.slnx");
        fs::write(&path, "<Solution />").expect("the solution file can be written");
        let solution = SolutionFile::read(&path).expect("the solution file is valid");
        let (sender, events) = async_channel::unbounded();
        for event in [SolutionLoadEvent::SolutionRead(solution), SolutionLoadEvent::Finished] {
            sender.try_send(event).expect("the channel has no limit and is open");
        }
        self.context.update(|app| {
            let service = SolutionService::main(app).expect("the shell has a solution service");
            service.update(app, |opening, context| opening.open_load(SolutionLoad::with_events(events), context));
        });
        self.context.run_until_parked();
    }

    /// Opens the file `name` and makes its document the active one.
    pub(crate) fn open(&self, name: &str) {
        self.run("file.open-file", &[("path", &self.path(name).to_string_lossy())]);
        assert!(self.entry(name).is_some(), "{name} was not opened");
    }

    /// Closes the document of the file `name` with `answer` when Rustide asks.
    pub(crate) fn close(&self, name: &str, answer: &str) {
        self.run("window.close-document", &[("path", &self.path(name).to_string_lossy())]);
        if self.question().is_some() {
            self.answer(answer);
        }
        assert!(self.entry(name).is_none(), "{name} is still open");
    }

    /// Gives the open question the answer `answer`.
    pub(crate) fn answer(&self, answer: &str) {
        let question = self.state_at("shell.question", "/id").to_string();
        self.run("window.answer-question", &[("question", &question), ("answer", answer)]);
    }

    /// Returns the number of the open question, if there is one.
    pub(crate) fn question(&self) -> Option<u64> {
        self.state("shell.question").get("id").and_then(Value::as_u64)
    }

    /// Puts `text` at the beginning of the open document of the file `name`. What that leads to in the background has not run yet.
    ///
    /// # Panics
    ///
    /// Panics when the document is not open, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a document that is not open must fail the test that types in it")]
    pub(crate) fn type_at_start(&self, name: &str, text: &str) {
        let entry = self.entry(name).expect("the document is open");
        let view = self.created.borrow().iter().find(|view| view.entity_id() == entry.view().entity_id()).cloned().expect("the editor created it");
        let edits = vec![TextEdit::insert(ByteOffset::new(0), text)];
        let typed = self.context.update(|app| view.update(app, |document, context| document.edit(context, |model| model.change_text(edits, "Typing"))));
        assert!(typed.is_ok_and(|step| step.is_some()), "{name} was not edited");
    }

    /// Replaces `old` by `new` where it stands first in each of the files `names`, in the editor or on disk, as one action called `description`.
    ///
    /// # Errors
    ///
    /// Returns which file could not be changed.
    pub(crate) fn replace(&self, names: &[&str], (old, new): (&str, &str), description: &'static str) -> Result<(), String> {
        self.context.update(|app| {
            let mut files = Vec::new();
            for name in names {
                let entry = self.documents.read(app).find(&self.path(name)).cloned();
                files.push(match entry {
                    Some(entry) => replace_in_document(&entry, (old, new), description, app)?,
                    None => replace_on_disk(&self.path(name), (old, new))?,
                });
            }
            GlobalActions::record(app, description.into(), files);
            Ok(())
        })
    }

    /// Returns what replaces `old` by `new` where it stands first in the file `name`, as the language host would answer it now: in the document when it is
    /// open.
    pub(crate) fn edits_of(&self, name: &str, texts: (&str, &str)) -> FileEdits {
        let document = self.entry(name).and_then(|entry| self.context.read(|app| entry.text_snapshot(app)));
        let text = document.as_ref().map_or_else(|| self.on_disk(name), TextSnapshot::to_text);
        file_edits(&self.path(name), document.map(|snapshot| snapshot.version().get()), &text, texts)
    }

    /// Changes `files` as one action called `title` for the user, to its end.
    pub(crate) fn change_files(&self, title: &'static str, files: Vec<FileEdits>) -> Result<(), FileChangesError> {
        self.change_files_for(CommandOrigin::User, title, files)
    }

    /// Changes `files` as one action called `title` on behalf of `origin`, to its end.
    ///
    /// # Panics
    ///
    /// Panics when there is no outcome in the end, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a change that never ends must fail the test that waits for it")]
    pub(crate) fn change_files_for(&self, origin: CommandOrigin, title: &'static str, files: Vec<FileEdits>) -> Result<(), FileChangesError> {
        let started = self.start_change_for(origin, title, files);
        self.context.run_until_parked();
        started.outcome().expect("the change has ended")
    }

    /// Starts to change `files` as one action called `title` for the user. What that does in the background has not run yet.
    pub(crate) fn start_change(&self, title: &'static str, files: Vec<FileEdits>) -> StartedChange {
        self.start_change_for(CommandOrigin::User, title, files)
    }

    /// Starts to change `files` as [`Self::start_change`] does, on behalf of `origin`.
    pub(crate) fn start_change_for(&self, origin: CommandOrigin, title: &'static str, files: Vec<FileEdits>) -> StartedChange {
        self.start(origin, |run_app| GlobalActions::change_files(run_app, title.into(), files))
    }

    /// Changes `files` as one action called `title` for the user, to its end, and writes those on disk that are not open.
    ///
    /// # Panics
    ///
    /// Panics when there is no outcome in the end, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a change that never ends must fail the test that waits for it")]
    pub(crate) fn change_and_write_files(&self, title: &'static str, files: Vec<FileEdits>) -> Result<(), FileChangesError> {
        let started = self.start_writing_for(CommandOrigin::User, title, files);
        self.context.run_until_parked();
        started.outcome().expect("the change has ended")
    }

    /// Starts to change `files` as [`Self::change_and_write_files`] does, on behalf of `origin`. What that does in the background has not run yet.
    pub(crate) fn start_writing_for(&self, origin: CommandOrigin, title: &'static str, files: Vec<FileEdits>) -> StartedChange {
        self.start(origin, |run_app| GlobalActions::change_and_write_files(run_app, title.into(), files))
    }

    /// Changes `files` as one action called `title` as [`Self::change_and_write_files`] does, with the new name that `rename` gives a file.
    ///
    /// # Panics
    ///
    /// Panics when there is no outcome in the end, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a change that never ends must fail the test that waits for it")]
    pub(crate) fn change_files_and_rename(&self, title: &'static str, files: Vec<FileEdits>, rename: FileRename) -> Result<(), FileChangesError> {
        let started = self.start_renaming_for(CommandOrigin::User, title, files, rename);
        self.context.run_until_parked();
        started.outcome().expect("the change has ended")
    }

    /// Starts to do what [`Self::change_files_and_rename`] does, on behalf of `origin`. What that does in the background has not run yet.
    pub(crate) fn start_renaming_for(&self, origin: CommandOrigin, title: &'static str, files: Vec<FileEdits>, rename: FileRename) -> StartedChange {
        self.start(origin, |run_app| GlobalActions::change_files_and_rename(run_app, title.into(), files, rename))
    }

    /// Starts the rename that `plan` says, on behalf of `origin`, until `stop` is set.
    pub(crate) fn start_renaming_items(&self, origin: CommandOrigin, plan: RenamePlan, stop: Arc<AtomicBool>) -> StartedChange {
        self.start(origin, |run_app| rename_items(run_app, plan, stop))
    }

    /// Starts the change that `change` begins, on behalf of `origin`.
    fn start(&self, origin: CommandOrigin, change: impl FnOnce(&mut App) -> Task<Result<(), FileChangesError>>) -> StartedChange {
        let outcome: Rc<RefCell<Option<Result<(), FileChangesError>>>> = Rc::default();
        let told = Rc::clone(&outcome);
        let waiting = self.context.update(|app| {
            let changing = CommandDispatcher::run_for(app, origin, change);
            app.spawn(async move |_| {
                let ended = changing.await;
                *told.borrow_mut() = Some(ended);
            })
        });
        StartedChange { outcome, _waiting: waiting }
    }

    /// Returns the names of the open documents, in tab order.
    pub(crate) fn open_names(&self) -> Vec<String> {
        self.context.read(|app| self.documents.read(app).documents().into_iter().map(name_of).collect())
    }

    /// Returns the name of the active document, if there is one.
    pub(crate) fn active_name(&self) -> Option<String> {
        self.context.read(|app| self.documents.read(app).active().map(name_of))
    }

    /// Returns the texts of the files `names` as a person sees them: those of the editors where they are open, and otherwise those on disk.
    pub(crate) fn texts<const COUNT: usize>(&self, names: [&str; COUNT]) -> [String; COUNT] {
        names.map(|name| {
            let in_the_editor = self.entry(name).and_then(|entry| self.context.read(|app| entry.text_snapshot(app)));
            in_the_editor.map_or_else(|| self.on_disk(name), |text| text.to_text())
        })
    }

    /// Returns the text of the file `name` on disk.
    pub(crate) fn on_disk(&self, name: &str) -> String {
        fs::read_to_string(self.path(name)).unwrap_or_default()
    }

    /// Returns the open document of the file `name`.
    pub(crate) fn entry(&self, name: &str) -> Option<DocumentEntry> {
        self.context.read(|app| self.documents.read(app).find(&self.path(name)).cloned())
    }

    /// Returns the registered state `state`.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns what the registered state `state` has at `pointer`, a JSON pointer, or null.
    pub(crate) fn state_at(&self, state: &str, pointer: &str) -> Value {
        self.state(state).pointer(pointer).cloned().unwrap_or_default()
    }

    /// Returns the text in the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns whether there is a global action that can be undone, and one that can be redone.
    pub(crate) fn global_enabled(&self) -> (bool, bool) {
        let is_enabled = |id| self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)));
        (is_enabled("edit.undo-last-global-action"), is_enabled("edit.redo-last-global-action"))
    }
}

/// Returns the name of the file of `entry`.
fn name_of(entry: &DocumentEntry) -> String {
    entry.path().file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Returns what replaces `old` by `new` where it stands first in `text`, for the file at `path` with that text: in `version` of its document, or on disk.
///
/// # Panics
///
/// Panics when `old` is not in `text`, which makes the test fail.
#[expect(clippy::expect_used, reason = "a text without the words to replace must fail the test")]
pub(crate) fn file_edits(path: &Path, version: Option<u64>, text: &str, (old, new): (&str, &str)) -> FileEdits {
    let before = text.split_once(old).expect("the words are in the text").0;
    let units = |part: &str| u32::try_from(part.encode_utf16().count()).unwrap_or(u32::MAX);
    let start = units(before);
    let edit = DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(start + units(old)), text: new.to_owned() };
    let digits = |byte: u8| [byte >> 4, byte & 15].map(|digit| char::from_digit(u32::from(digit), 16).unwrap_or_default());
    let text_hash = version.is_none().then(|| Sha256::digest(text).into_iter().flat_map(digits).collect());
    FileEdits { path: path.to_string_lossy().into_owned(), version, text_hash, edits: vec![edit] }
}

/// Returns the edit that replaces `old` by `new` where it stands first in `text`.
fn edit_of(text: &str, (old, new): (&str, &str)) -> Result<ReversibleEdits, String> {
    let start = text.find(old).ok_or_else(|| format!("{old:?} is not in {text:?}"))?;
    let edit = TextEdit::new(ByteOffset::new(start)..ByteOffset::new(start + old.len()), new);
    ReversibleEdits::new(text, vec![edit]).map_err(|error| error.to_string())
}

/// Replaces in the document of `entry`.
fn replace_in_document(entry: &DocumentEntry, texts: (&str, &str), description: &'static str, app: &mut App) -> Result<ChangedFile, String> {
    let before = entry.text_snapshot(app).ok_or("the document has no text")?;
    let change = edit_of(&before.to_text(), texts)?;
    let step = TextStep { name: description.into(), version: before.version(), edits: change.edits().to_vec() };
    let made = entry.change_text(step, app)?.ok_or("nothing was changed")?;
    let after = entry.text_snapshot(app).ok_or("the document has no text")?;
    Ok(ChangedFile::in_document(entry, made, change, (before, after), app))
}

/// Replaces in the closed file at `path`.
fn replace_on_disk(path: &Path, texts: (&str, &str)) -> Result<ChangedFile, String> {
    let before = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let change = edit_of(&before, texts)?;
    let after = apply_edits(&before, change.edits()).map_err(|error| error.to_string())?;
    fs::write(path, &after).map_err(|error| error.to_string())?;
    Ok(ChangedFile::on_disk(path.to_path_buf(), PathDestination::of(path), change, (KnownText::of(&before), KnownText::of(&after))))
}
