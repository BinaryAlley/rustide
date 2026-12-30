//! [`FileCommandShell`]: the shell with a fake editor, a tool window whose selected items can be saved and one that has
//! none, for the tests of the file commands (specs/shell/file-commands.md).

use std::{
    cell::RefCell,
    env, fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use futures_channel::oneshot;
use gpui::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_text::{ByteOffset, LineIndex, TextPosition, TextSnapshot, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockSide, DockingService, DocumentEditorFactory, DocumentEntry, DocumentWell, FloatingHost, MainWindow, SHOW_TOOL_WINDOW,
    SelectedItems, SolutionService, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId, ToolWindowSaving, install_key_bindings,
    register_docking_commands, register_document_editor, register_shell_commands, register_shell_states, register_tool_window, tool_window,
};
use rustide_workspace::{FileFingerprint, HostLaunchOptions};
use serde_json::{Value, json};
use tempfile::TempDir;

use crate::fake_document_view::{FakeDocumentView, report_insertion};

/// The tool window whose selected items Save Selected Items applies to, as Solution Explorer's are (FILECMD-020).
pub(crate) const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

/// A tool window with no items to save.
pub(crate) const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// A status bar message no command shows, so that a test sees whether a command changed the status bar.
pub(crate) const UNTOUCHED: &str = "nothing has changed this message";

/// A tool window whose selected items a test sets.
pub(crate) struct FakeToolWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// The name tests find its drawn bounds by.
    selector: &'static str,
    /// What is selected in it.
    selected: SelectedItems,
    /// The files that saving what is selected saves.
    covered: Vec<PathBuf>,
}

impl Focusable for FakeToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FakeToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let selector = self.selector;
        div().size_full().track_focus(&self.focus_handle).debug_selector(move || selector.to_owned())
    }
}

/// The shell with a fake editor for `.txt` files and the tool windows [`EXPLORER`] and [`OUTPUT`].
pub(crate) struct FileCommandShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
    /// The tool windows.
    pub(crate) docking: Entity<DockingService>,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The explorer's content.
    explorer: Entity<FakeToolWindow>,
    /// The views the fake editor created.
    created: Rc<RefCell<Vec<Entity<FakeDocumentView>>>>,
    /// The folders of the solutions opened so far; removed when the shell is dropped.
    folders: Vec<TempDir>,
}

impl FileCommandShell {
    /// Sets up the shell with nothing open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_floating_host(FloatingHost::OwnWindow)
    }

    /// Does what [`FileCommandShell::new`] does on a desktop where floating tool windows are in `host` (DOCK-070).
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_floating_host(host: FloatingHost) -> Result<Self, String> {
        let context = TestAppContext::single();
        let created: Rc<RefCell<Vec<Entity<FakeDocumentView>>>> = Rc::default();
        let factory_created = Rc::clone(&created);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (documents, docking, solution, explorer) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25).with_floating_host(host));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_document_editor(
                app,
                DocumentEditorFactory {
                    id: "fake",
                    can_open: |path| path.extension().is_some_and(|extension| extension == "txt"),
                    open: Rc::new(move |path, open_app| {
                        let view = open_app.new(|view_context| FakeDocumentView::new(&path, view_context));
                        factory_created.borrow_mut().push(view.clone());
                        DocumentEntry::new(&view, open_app)
                    }),
                },
            );
            let explorer = add_tool_window(app, &docking, EXPLORER, true)?;
            add_tool_window(app, &docking, OUTPUT, false)?;
            Ok::<_, String>((documents, docking, solution, explorer))
        })?;
        Ok(Self { context, documents, docking, solution, explorer, created, folders: Vec::new() })
    }

    /// Opens the main window, with every command's shortcut bound, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.run_until_parked();
        window.clone()
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as automation does, and lets what it
    /// started settle.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Opens the document `name` and returns its path; the file need not exist.
    pub(crate) fn open(&self, name: &str) -> PathBuf {
        let path = env::temp_dir().join(name);
        self.run("file.open-file", &[("path", &path.to_string_lossy())]);
        path
    }

    /// Opens a changed document called `name` with a text that has no file, as one that comes back after a crash, and returns its identifier.
    pub(crate) fn open_new(&self, name: &str) -> PathBuf {
        let text = Some(TextSnapshot::new("new", TextVersion::default()));
        self.open_without_file(name, |view| FakeDocumentView { is_dirty: true, text, ..view })
    }

    /// Opens a tab called `name` that shows a window, not a document, and returns its identifier.
    pub(crate) fn open_window_document(&self, name: &str) -> PathBuf {
        self.open_without_file(name, |view| view)
    }

    /// Opens a tab called `name` that shows no file, with the view that `with` makes of a clean one, and returns its identifier.
    fn open_without_file(&self, name: &str, with: impl FnOnce(FakeDocumentView) -> FakeDocumentView) -> PathBuf {
        let identifier = env::temp_dir().join("new-documents").join(name);
        self.context.update(|app| {
            let view = app.new(|view_context| with(FakeDocumentView { is_file: false, ..FakeDocumentView::new(&identifier, view_context) }));
            self.created.borrow_mut().push(view.clone());
            let entry = DocumentEntry::new(&view, app);
            self.documents.update(app, |well, context| well.open(entry, context));
        });
        self.context.run_until_parked();
        identifier
    }

    /// Gives the document at `path` the text `text`, without reporting an edit.
    pub(crate) fn give_text(&self, path: &Path, text: &str) {
        self.update_document(path, |view| view.text = Some(TextSnapshot::new(text, TextVersion::default())));
    }

    /// Gives the document at `path` unsaved changes.
    pub(crate) fn change(&self, path: &Path) {
        self.update_document(path, |view| view.is_dirty = true);
    }

    /// Makes saving the document at `path` fail because of `reason`.
    pub(crate) fn fail_saving(&self, path: &Path, reason: &str) {
        self.update_document(path, |view| view.save_outcome = Err(reason.to_owned()));
    }

    /// Lets another program write `content` into the file of the document at `path`, as the document finds out when it is saved.
    pub(crate) fn change_on_disk(&self, path: &Path, content: &str) {
        self.update_document(path, |view| view.disk_mark = Some(FileFingerprint::of(content.as_bytes())));
    }

    /// Makes the next save of the document at `path` last until the returned sender is used or dropped.
    pub(crate) fn hold_saving(&self, path: &Path) -> oneshot::Sender<()> {
        let (opener, gate) = oneshot::channel();
        self.update_document(path, |view| view.save_gate = Some(gate));
        opener
    }

    /// Makes `lines` the text of the document at `path`, without reporting an edit.
    pub(crate) fn set_lines(&self, path: &Path, lines: &[&str]) {
        self.update_document(path, |view| view.lines = lines.iter().map(|line| (*line).to_owned()).collect());
    }

    /// Returns the line of the caret of the document at `path` and the bytes before it on that line, both counted from 0.
    pub(crate) fn caret(&self, path: &Path) -> Option<(usize, usize)> {
        let view = self.view(path)?;
        Some(self.context.read(|app| (view.read(app).caret.line.get(), view.read(app).caret.offset_in_line.get())))
    }

    /// Reports that `count` lines were inserted before the line `line`, counted from 0, of the document at `path`, as its editor does, and lets
    /// everything that follows edits catch up.
    pub(crate) fn insert_lines(&self, path: &Path, line: usize, count: usize) {
        let start = TextPosition::new(LineIndex::new(line), ByteOffset::new(0));
        self.context.update(|app| report_insertion(app, path, start, &"\n".repeat(count)));
        self.settle();
    }

    /// Lets work that waits for a moment, such as bringing a long list up to date, be done.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(Duration::from_secs(1));
        self.context.run_until_parked();
    }

    /// Returns whether the document at `path` has unsaved changes, and how many times it was saved.
    pub(crate) fn changes_and_saves(&self, path: &Path) -> Option<(bool, usize)> {
        let view = self.view(path)?;
        Some(self.context.read(|app| (view.read(app).is_dirty, view.read(app).saves)))
    }

    /// Selects `selected` in the explorer; saving it saves the files `covered`.
    pub(crate) fn select(&self, selected: &SelectedItems, covered: &[&Path]) {
        self.context.update(|app| {
            self.explorer.update(app, |explorer, context| {
                explorer.selected = selected.clone();
                explorer.covered = covered.iter().map(|path| path.to_path_buf()).collect();
                context.notify();
            });
        });
        self.context.run_until_parked();
    }

    /// Returns the explorer's focus handle.
    pub(crate) fn explorer_focus(&self) -> FocusHandle {
        self.context.read(|app| self.explorer.read(app).focus_handle.clone())
    }

    /// Gives the focus to the tool window `id`, as its keyboard shortcut and its tab do.
    pub(crate) fn show(&self, id: ToolWindowId) -> CommandOutcome {
        self.run(SHOW_TOOL_WINDOW.as_str(), &[("toolWindow", id.as_str())])
    }

    /// Opens an empty solution and waits until it has loaded.
    ///
    /// # Errors
    ///
    /// Returns why the solution's file could not be written.
    pub(crate) fn open_solution(&mut self) -> Result<(), String> {
        let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
        self.open_solution_in(folder.path())?;
        self.folders.push(folder);
        Ok(())
    }

    /// Opens an empty solution in `folder`, whose files an agent may then use (MCPOPTIONS-059), and waits until it has loaded.
    ///
    /// # Errors
    ///
    /// Returns why the solution's file could not be written.
    pub(crate) fn open_solution_in(&self, folder: &Path) -> Result<(), String> {
        self.open_solution_by(folder, |path| {
            self.run("file.open-project-solution", &[("path", &path.to_string_lossy())]);
        })
    }

    /// Opens an empty solution in `folder` beside the documents that are open, which stay, as the start of Rustide does (RECENTSLN-008), and waits until it has
    /// loaded.
    ///
    /// # Errors
    ///
    /// Returns why the solution's file could not be written.
    pub(crate) fn start_with_solution_in(&self, folder: &Path) -> Result<(), String> {
        self.open_solution_by(folder, |path| {
            self.context.update(|app| self.solution.update(app, |service, context| service.open(path.to_path_buf(), context)));
        })
    }

    /// Writes an empty solution in `folder`, lets `open` open it and waits until it has loaded.
    ///
    /// # Errors
    ///
    /// Returns why the solution's file could not be written.
    fn open_solution_by(&self, folder: &Path, open: impl FnOnce(&Path)) -> Result<(), String> {
        let path = folder.join("Sample.slnx");
        fs::write(&path, "<Solution />").map_err(|error| error.to_string())?;
        let (signal, loaded) = async_channel::bounded::<()>(1);
        let _subscription = self.context.update(|app| {
            app.observe(&self.solution, move |service, observer_app| {
                if service.read(observer_app).session().is_some() && !service.read(observer_app).is_loading() {
                    signal.close();
                }
            })
        });
        open(&path);
        self.context.executor().allow_parking();
        let _closed = self.context.foreground_executor().block_test(loaded.recv());
        self.context.run_until_parked();
        Ok(())
    }

    /// Closes the open solution.
    pub(crate) fn close_solution(&self) {
        self.context.update(|app| self.solution.update(app, SolutionService::close));
        self.context.run_until_parked();
    }

    /// Returns the value of the state `state`, or `null` when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Shows `text` in the status bar.
    pub(crate) fn set_status(&self, text: &'static str) {
        self.context.update(|app| StatusMessage::set(app, text));
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns the main toolbar's button that runs `command`, as the `shell.toolbar` state lists it.
    pub(crate) fn toolbar_button(&self, command: &str) -> Value {
        entry_of(&self.state("shell.toolbar"), command)
    }

    /// Returns the rows of the File menu, as the `shell.menus` state lists them.
    pub(crate) fn file_menu(&self) -> Value {
        self.state("shell.menus").pointer("/0/rows").cloned().unwrap_or_default()
    }

    /// Returns the label of the File menu's row that runs `command`, and whether the row is enabled.
    pub(crate) fn file_menu_row(&self, command: &str) -> (Option<String>, Option<bool>) {
        let row = entry_of(&self.file_menu(), command);
        (row.get("label").and_then(Value::as_str).map(str::to_owned), row.get("isEnabled").and_then(Value::as_bool))
    }

    /// Returns whether the command `id` can run now.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Returns the paths of the open documents in tab order, and the active one.
    pub(crate) fn tabs(&self) -> (Vec<PathBuf>, Option<PathBuf>) {
        self.context.read(|app| {
            let well = self.documents.read(app);
            (well.documents().iter().map(|entry| entry.path().to_path_buf()).collect(), well.active().map(|entry| entry.path().to_path_buf()))
        })
    }

    /// Returns the fake editor's view of the document at `path`.
    fn view(&self, path: &Path) -> Option<Entity<FakeDocumentView>> {
        let created = self.created.borrow();
        self.context.read(|app| created.iter().rev().find(|view| view.read(app).path == path).cloned())
    }

    /// Runs `change` on the fake editor's view of the document at `path`, as an edit would change it.
    fn update_document(&self, path: &Path, change: impl FnOnce(&mut FakeDocumentView)) {
        if let Some(view) = self.view(path) {
            self.context.update(|app| {
                view.update(app, |document, context| {
                    change(document);
                    context.notify();
                });
            });
            self.context.run_until_parked();
        }
    }
}

/// Returns the selection of a single item called `name`.
pub(crate) fn one(name: &str) -> SelectedItems {
    SelectedItems::One { name: name.to_owned().into() }
}

/// Returns the entry of `entries`, a list of toolbar buttons or menu rows, that runs `command`.
pub(crate) fn entry_of(entries: &Value, command: &str) -> Value {
    entries.as_array().and_then(|all| all.iter().find(|entry| entry.get("command") == Some(&json!(command)))).cloned().unwrap_or_default()
}

/// Registers the tool window `id` in `docking`. Its selected items can be saved when `can_save`.
fn add_tool_window(app: &mut App, docking: &Entity<DockingService>, id: ToolWindowId, can_save: bool) -> Result<Entity<FakeToolWindow>, String> {
    let view = app.new(|view_context| FakeToolWindow {
        focus_handle: view_context.focus_handle(),
        selector: id.as_str(),
        selected: SelectedItems::Nothing,
        covered: Vec::new(),
    });
    let mut registered = tool_window(ToolWindowEntry::new(id.as_str(), &view, app), DockSide::Right);
    if can_save {
        let selected_view = view.clone();
        let covering_view = view.clone();
        registered = registered.with_saving(ToolWindowSaving {
            selected_items: Rc::new(move |reader_app| selected_view.read(reader_app).selected.clone()),
            saves_file: Rc::new(move |path, reader_app| covering_view.read(reader_app).covered.iter().any(|covered| covered == path)),
        });
    }
    let show = Command::new(CommandId::new(if can_save { "test.show-explorer" } else { "test.show-output" }), id.as_str());
    register_tool_window(app, docking, id, registered, show).map_err(|error| error.to_string())?;
    Ok(view)
}
