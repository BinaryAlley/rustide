//! [`GlobalShell`]: the shell with a folder of text files and an editor for them, for the tests of actions that change several files at once
//! (specs/shell/undo-redo.md, UNDOREDO-045 to UNDOREDO-057).

use std::{
    cell::RefCell,
    fs,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, SharedString, Task, TestAppContext, Window,
    div,
};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_editor::{EditorModel, EditorSettings, StepId};
use rustide_platform::PathDestination;
use rustide_text::{ByteOffset, LineEnding, ReversibleEdits, TextEdit, TextEncoding, TextSnapshot, apply_edits};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, ChangedFile, CommandDispatcher, DockingService, DocumentEditorFactory, DocumentEntry, DocumentView, DocumentWell, GlobalActions,
    NavigationService, SolutionService, StateRegistry, StatusMessage, TextStep, UndoDirection, register_docking_commands, register_document_editor,
    register_shell_commands, register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, KnownText, TextFile};
use serde_json::Value;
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
}

impl TextDocument {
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

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }

    fn destination(&self) -> Option<&PathDestination> {
        Some(&self.destination)
    }

    fn text_snapshot(&self) -> Option<TextSnapshot> {
        Some(self.model.snapshot())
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
                    can_open: |path| path.extension().is_some_and(|extension| extension == "txt"),
                    open: Rc::new(move |path, open_app| {
                        let text = fs::read_to_string(&path).unwrap_or_default();
                        let view = open_app.new(|view_context| TextDocument {
                            destination: PathDestination::of(&path),
                            model: EditorModel::new(&text, LineEnding::LineFeed, EditorSettings::default()),
                            focus_handle: view_context.focus_handle(),
                            path,
                        });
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
