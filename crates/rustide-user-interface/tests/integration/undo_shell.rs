//! [`UndoShell`]: the shell with documents whose steps a test makes and a tool window that holds a text field, for the tests of Undo and Redo
//! (specs/shell/undo-redo.md).

use std::{
    cell::RefCell,
    env,
    ops::Range,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, ParentElement as _, Pixels, Render,
    SharedString, Styled as _, Task, TestAppContext, VisualTestContext, Window, div, point, px, white,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockSide, DockingService, DocumentEditorFactory, DocumentEntry, DocumentView, DocumentWell, MainWindow, SolutionService,
    StateRegistry, StatusMessage, TextField, TextFieldStyle, ToolWindowEntry, ToolWindowId, UndoDirection, install_key_bindings, register_docking_commands,
    register_document_editor, register_shell_commands, register_shell_states, register_tool_window, tool_window,
};
use rustide_workspace::HostLaunchOptions;
use serde_json::{Value, json};

use crate::file_command_shell::entry_of;

/// Undo, which the toolbar button, the Edit menu row and the keys run.
pub(crate) const UNDO: &str = "edit.undo";

/// Redo.
pub(crate) const REDO: &str = "edit.redo";

/// Undoes as many steps as its `count` says.
pub(crate) const UNDO_STEPS: &str = "edit.undo-steps";

/// Redoes as many steps as its `count` says.
pub(crate) const REDO_STEPS: &str = "edit.redo-steps";

/// The text the text field shows before a test types in it.
pub(crate) const FIELD_TEXT: &str = "old";

/// A document whose history is the names of its steps.
struct SteppedDocument {
    /// The document's file.
    path: PathBuf,
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// The steps that can be undone, oldest first.
    done: Vec<SharedString>,
    /// The steps that can be redone, the one redone next last.
    undone: Vec<SharedString>,
    /// Every request to take steps, in order.
    taken: Vec<(UndoDirection, usize)>,
    /// Every request for the names of steps, in order.
    asked: RefCell<Vec<Range<usize>>>,
}

impl Focusable for SteppedDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SteppedDocument {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle).debug_selector(|| "stepped-document".to_owned())
    }
}

impl DocumentView for SteppedDocument {
    fn title(&self) -> SharedString {
        self.path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned()).into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        context.notify();
        Task::ready(Ok(()))
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }

    fn step_count(&self, direction: UndoDirection) -> usize {
        match direction {
            UndoDirection::Undo => self.done.len(),
            UndoDirection::Redo => self.undone.len(),
        }
    }

    fn step_names(&self, direction: UndoDirection, range: Range<usize>) -> Vec<SharedString> {
        self.asked.borrow_mut().push(range.clone());
        let steps = match direction {
            UndoDirection::Undo => &self.done,
            UndoDirection::Redo => &self.undone,
        };
        steps.iter().rev().skip(range.start).take(range.len()).cloned().collect()
    }

    fn take_steps(&mut self, direction: UndoDirection, count: usize, context: &mut Context<'_, Self>) -> Result<(), String> {
        self.taken.push((direction, count));
        let (from, to) = match direction {
            UndoDirection::Undo => (&mut self.done, &mut self.undone),
            UndoDirection::Redo => (&mut self.undone, &mut self.done),
        };
        let kept = from.len().checked_sub(count).ok_or("the shell asked for more steps than there are")?;
        to.extend(from.drain(kept..).rev());
        context.notify();
        Ok(())
    }
}

/// A tool window with a text field above an area that can hold the focus itself, as Solution Explorer has its search box above its tree.
struct NotesWindow {
    /// The focus of the area, which is also the tool window's.
    focus_handle: FocusHandle,
    /// The text field.
    field: Entity<TextField>,
}

impl Focusable for NotesWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for NotesWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .track_focus(&self.focus_handle)
            .child(div().h(px(20.0)).debug_selector(|| "notes-field".to_owned()).child(self.field.clone()))
            .child(div().h(px(100.0)).debug_selector(|| "notes-area".to_owned()))
    }
}

/// A place in the main window that can hold the keyboard focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// The document opened last.
    Document,
    /// The text field of the tool window.
    Field,
    /// The tool window, outside its text field.
    ToolWindow,
    /// Nothing holds it.
    Nowhere,
}

/// The shell with an editor for `.txt` files and a tool window with a text field.
pub(crate) struct UndoShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The open solution.
    solution: Entity<SolutionService>,
    /// The tool window's content.
    notes: Entity<NotesWindow>,
    /// The documents opened so far, in order.
    created: Rc<RefCell<Vec<Entity<SteppedDocument>>>>,
}

impl UndoShell {
    /// Sets up the shell with nothing open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let context = TestAppContext::single();
        let created: Rc<RefCell<Vec<Entity<SteppedDocument>>>> = Rc::default();
        let factory_created = Rc::clone(&created);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (documents, docking, solution, notes) = context.update(|app| {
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
                    id: "stepped",
                    can_open: |path| path.extension().is_some_and(|extension| extension == "txt"),
                    open: Rc::new(move |path, open_app| {
                        let view = open_app.new(|view_context| SteppedDocument {
                            path,
                            focus_handle: view_context.focus_handle(),
                            done: Vec::new(),
                            undone: Vec::new(),
                            taken: Vec::new(),
                            asked: RefCell::default(),
                        });
                        factory_created.borrow_mut().push(view.clone());
                        DocumentEntry::new(&view, open_app)
                    }),
                },
            );
            let notes = app.new(|view_context| {
                let style = TextFieldStyle { caret: white(), caret_width: px(1.0), selection: white() };
                NotesWindow {
                    focus_handle: view_context.focus_handle(),
                    field: view_context.new(|field_context| TextField::new(FIELD_TEXT, style, field_context)),
                }
            });
            let registered = tool_window(ToolWindowEntry::new("Notes", &notes, app), DockSide::Right);
            let show = Command::new(CommandId::new("test.show-notes"), "Notes");
            register_tool_window(app, &docking, ToolWindowId::new("notes"), registered, show).map_err(|error| error.to_string())?;
            Ok::<_, String>((documents, docking, solution, notes))
        })?;
        Ok(Self { context, documents, docking, solution, notes, created })
    }

    /// Opens the main window, with every command's shortcuts bound, makes it the active window, which only then reports where the focus goes, and lets it
    /// draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window.clone()
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as automation does, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Opens the document `name`, which need not exist, and returns its path.
    pub(crate) fn open(&self, name: &str) -> String {
        let path = env::temp_dir().join(name).to_string_lossy().into_owned();
        self.run("file.open-file", &[("path", &path)]);
        path
    }

    /// Edits the document at `path` once for each of `names`, as a user's actions with those names do.
    pub(crate) fn edit(&self, path: &str, names: &[&'static str]) {
        let Some(view) = self.view(path) else { return };
        self.context.update(|app| {
            view.update(app, |document, context| {
                document.undone.clear();
                document.done.extend(names.iter().map(|name| SharedString::from(*name)));
                context.notify();
            });
        });
        self.context.run_until_parked();
    }

    /// Returns the names of the steps of the document at `path` that can be undone and that can be redone, each list starting with the step that comes first.
    pub(crate) fn steps(&self, path: &str) -> (Vec<String>, Vec<String>) {
        let names = |steps: &[SharedString]| steps.iter().rev().map(ToString::to_string).collect();
        self.view(path).map_or_else(Default::default, |view| self.context.read(|app| (names(&view.read(app).done), names(&view.read(app).undone))))
    }

    /// Returns how many steps of the document at `path` the shell took each time, in order.
    pub(crate) fn taken(&self, path: &str) -> Vec<(UndoDirection, usize)> {
        self.view(path).map_or_else(Vec::new, |view| self.context.read(|app| view.read(app).taken.clone()))
    }

    /// Returns which names of steps of the document at `path` the shell asked for, in order.
    pub(crate) fn asked(&self, path: &str) -> Vec<Range<usize>> {
        self.view(path).map_or_else(Vec::new, |view| self.context.read(|app| view.read(app).asked.borrow().clone()))
    }

    /// Returns the text of the text field and the byte range selected in it.
    pub(crate) fn field(&self) -> (String, Range<usize>) {
        self.context.read(|app| {
            let field = self.notes.read(app).field.read(app);
            (field.text().to_owned(), field.selection())
        })
    }

    /// Replaces the text of the text field with `text`, as its owner does.
    pub(crate) fn set_field_text(&self, text: &str) {
        self.context.update(|app| {
            let field = self.notes.read(app).field.clone();
            field.update(app, |field, context| field.set_text(text, context));
        });
        self.context.run_until_parked();
    }

    /// Types `text` into the text field, wherever the focus is.
    pub(crate) fn type_in_field(&self, text: &str) {
        self.context.update(|app| {
            let field = self.notes.read(app).field.clone();
            field.update(app, |field, context| field.type_text(text, context));
        });
        self.context.run_until_parked();
    }

    /// Moves the keyboard focus in `window` to `place`.
    pub(crate) fn focus(&self, window: &mut VisualTestContext, place: Place) {
        let handle = self.focus_handle_of(place);
        window.update(|opened, app| match &handle {
            Some(handle) => opened.focus(handle, app),
            None => opened.blur(app),
        });
        window.run_until_parked();
    }

    /// Returns where the keyboard focus is in `window`.
    pub(crate) fn focused(&self, window: &mut VisualTestContext) -> Place {
        let places = [Place::Document, Place::Field, Place::ToolWindow];
        let handles = places.map(|place| (place, self.focus_handle_of(place)));
        window.update(|opened, _| {
            handles.into_iter().find(|(_, handle)| handle.as_ref().is_some_and(|handle| handle.is_focused(opened))).map_or(Place::Nowhere, |(place, _)| place)
        })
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

    /// Returns the Edit menu's row that runs `command`, as the `shell.menus` state lists it.
    pub(crate) fn edit_menu_row(&self, command: &str) -> Value {
        entry_of(&self.state("shell.menus").pointer("/1/rows").cloned().unwrap_or_default(), command)
    }

    /// Returns whether `command` is enabled, or `None` when its toolbar button, its Edit menu row and the command itself do not agree or one of them is
    /// missing.
    pub(crate) fn is_enabled_everywhere(&self, command: &'static str) -> Option<bool> {
        let button = entry_of(&self.state("shell.toolbar"), command).get("isEnabled").and_then(Value::as_bool)?;
        let row = self.edit_menu_row(command).get("isEnabled").and_then(Value::as_bool)?;
        let is_enabled = self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(command)));
        (button == row && row == is_enabled).then_some(is_enabled)
    }

    /// Returns whether Undo and Redo are enabled, as [`Self::is_enabled_everywhere`] does.
    pub(crate) fn enabled(&self) -> (Option<bool>, Option<bool>) {
        (self.is_enabled_everywhere(UNDO), self.is_enabled_everywhere(REDO))
    }

    /// Returns the view of the document at `path` that was opened last.
    fn view(&self, path: &str) -> Option<Entity<SteppedDocument>> {
        let created = self.created.borrow();
        self.context.read(|app| created.iter().rev().find(|view| view.read(app).path == Path::new(path)).cloned())
    }

    /// Returns the focus handle of `place`, or `None` for nowhere and while no document was opened.
    fn focus_handle_of(&self, place: Place) -> Option<FocusHandle> {
        let last = self.created.borrow().last().cloned();
        self.context.read(|app| match place {
            Place::Document => last.map(|view| view.read(app).focus_handle.clone()),
            Place::Field => Some(self.notes.read(app).field.focus_handle(app)),
            Place::ToolWindow => Some(self.notes.read(app).focus_handle.clone()),
            Place::Nowhere => None,
        })
    }
}

/// Returns the texts of `names` as owned strings, as [`UndoShell::steps`] returns them.
pub(crate) fn texts(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// Returns the names in the list of steps `state`, in order.
pub(crate) fn names_in(state: &Value) -> Vec<String> {
    let steps = state.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
    steps.iter().map(|step| step.get("name").and_then(Value::as_str).unwrap_or_default().to_owned()).collect()
}

/// Returns what the list of steps `state` shows besides its steps: whether it is open, how many rows are selected and the count line.
pub(crate) fn list_of(state: &Value) -> Value {
    json!({ "isListOpen": state.get("isListOpen"), "selectedCount": state.get("selectedCount"), "countLine": state.get("countLine") })
}

/// Returns where the element with the debug selector `selector` is drawn.
///
/// # Panics
///
/// Panics when it is not drawn, which makes the test fail.
#[expect(clippy::panic, reason = "an element that is not drawn must fail the test that looks for it")]
pub(crate) fn bounds_of(window: &mut VisualTestContext, selector: &'static str) -> Bounds<Pixels> {
    window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
}

/// Clicks the middle of the element with the debug selector `selector`.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str) {
    let position = bounds_of(window, selector).center();
    window.simulate_click(position, Modifiers::none());
    window.run_until_parked();
}

/// Clicks the glyph of the toolbar's split button with the debug selector `selector`, left of its drop-down part.
pub(crate) fn click_glyph(window: &mut VisualTestContext, selector: &'static str) {
    let button = bounds_of(window, selector);
    window.simulate_click(point(button.left() + px(8.0), button.center().y), Modifiers::none());
    window.run_until_parked();
}

/// Moves the pointer over the middle of the element with the debug selector `selector`.
pub(crate) fn point_at(window: &mut VisualTestContext, selector: &'static str) {
    let position = bounds_of(window, selector).center();
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.run_until_parked();
}
