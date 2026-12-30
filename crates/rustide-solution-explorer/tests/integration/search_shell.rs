//! [`SearchShell`]: the shell with the Solution Explorer showing the sample solution, for the tests of its search (specs/solution-explorer/search.md).

use std::{
    cell::RefCell,
    fs,
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use async_channel::{Receiver, Sender};
use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, Hsla, InteractiveElement as _, IntoElement, Modifiers, Pixels, Point, Render,
    SharedString, Styled as _, Task, TestAppContext, TestDispatcher, VisualTestContext, Window, div, point, px,
};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_platform::PathDestination;
use rustide_solution_explorer::{SOLUTION_EXPLORER_WINDOW, SolutionExplorer};
use rustide_user_interface::{
    CommandDispatcher, DockingService, DocumentEditorFactory, DocumentEntry, DocumentView, DocumentWell, MainWindow, Setting, SettingsRegistry,
    SolutionService, StatePart, StateRegistry, StatusMessage, ToolWindowSaving, install_key_bindings, register_docking_commands, register_document_editor,
    register_shell_commands,
};
use rustide_workspace::{HostLaunchOptions, fixtures::SampleSolutionLoad};
use serde_json::{Value, json};

/// How long the search waits after the last change to a text of four or five characters (SESEARCH-030). A tooltip needs less to show.
pub(crate) const PAUSE: Duration = Duration::from_secs(1);

/// A part of [`PAUSE`] that is too short for a search to start, though two of them are not.
pub(crate) const PART_OF_PAUSE: Duration = Duration::from_millis(600);

/// The command that focuses the search box: Ctrl+; (SESEARCH-020).
pub(crate) const FOCUS_SEARCH: &str = "solution-explorer.search";

/// The command that searches for the text it is given (SESEARCH-080).
pub(crate) const SEARCH_FOR: &str = "solution-explorer.search-for";

/// The command that clears the search (SESEARCH-060).
pub(crate) const CLEAR_SEARCH: &str = "solution-explorer.clear-search";

/// The command that opens the option list, or closes it when it is open (SESEARCH-011, SESEARCH-016).
pub(crate) const SEARCH_OPTIONS: &str = "solution-explorer.search-options";

/// The command that closes the option list (SESEARCH-016).
pub(crate) const CLOSE_SEARCH_OPTIONS: &str = "solution-explorer.close-search-options";

/// The command of the option "Search within file contents" (SESEARCH-070).
pub(crate) const SEARCH_FILE_CONTENTS: &str = "solution-explorer.search-within-file-contents";

/// The command of the option "Search within external items" (SESEARCH-071).
pub(crate) const SEARCH_EXTERNAL_ITEMS: &str = "solution-explorer.search-within-external-items";

/// The row of the solution once everything is loaded.
pub(crate) const SOLUTION_ROW: &str = "Solution 'SampleSolution' (3 of 3 projects)";

/// What holds the keyboard focus, as far as the tests of the search tell it apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Focus {
    /// The search box.
    SearchBox,
    /// The tree.
    Tree,
    /// The open document with this file name.
    Document(String),
    /// Anything else, or nothing.
    Elsewhere,
}

/// How a box is painted. A box without a border has the same color at its edge as inside.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct BoxLook {
    /// The color inside it.
    pub(crate) fill: Option<Hsla>,
    /// The color at its edge.
    pub(crate) border: Option<Hsla>,
}

/// What the saves of the documents wait for, while a test holds them: the end of the channel.
type SaveGate = Rc<RefCell<Option<Receiver<()>>>>;

/// A document view for any file, which shows nothing.
struct SampleDocument {
    /// The document's file.
    path: PathBuf,
    /// The text that saving it writes, while it has unsaved edits.
    unsaved_text: Option<String>,
    /// What saving it waits for.
    save_gate: SaveGate,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl SampleDocument {
    /// Writes `text`, after which nothing is unsaved. When that fails, the document keeps its unsaved edits.
    ///
    /// # Errors
    ///
    /// Returns why the file could not be written.
    fn write(&mut self, text: &str) -> Result<(), String> {
        fs::write(&self.path, text).map_err(|error| error.to_string())?;
        self.unsaved_text = None;
        Ok(())
    }
}

impl Focusable for SampleDocument {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for SampleDocument {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle)
    }
}

impl DocumentView for SampleDocument {
    fn title(&self) -> SharedString {
        file_name(&self.path).into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_dirty(&self) -> bool {
        self.unsaved_text.is_some()
    }

    fn save(&mut self, context: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        let Some(text) = self.unsaved_text.clone() else { return Task::ready(Ok(())) };
        let Some(gate) = self.save_gate.borrow().clone() else { return Task::ready(self.write(&text)) };
        context.spawn(async move |document, spawned| {
            let _closed = gate.recv().await;
            document.update(spawned, |saved, _| saved.write(&text)).map_err(|error| error.to_string())?
        })
    }

    fn can_follow_rename(&self) -> bool {
        true
    }

    fn follow_rename(&mut self, (path, _destination): (PathBuf, PathDestination), context: &mut Context<'_, Self>) {
        self.path = path;
        context.notify();
    }

    fn state(&self, _app: &App) -> Value {
        Value::Null
    }
}

/// The shell with the Solution Explorer docked in it, and an editor for any file that shows nothing.
pub(crate) struct SearchShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The sample solution, whose events the test sends.
    pub(crate) load: SampleSolutionLoad,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The Solution Explorer.
    explorer: Entity<SolutionExplorer>,
    /// The documents opened so far: their files and focus handles.
    opened: Rc<RefCell<Vec<(PathBuf, FocusHandle)>>>,
    /// Their views, in the same order.
    views: Rc<RefCell<Vec<Entity<SampleDocument>>>>,
    /// What the saves of the documents wait for.
    save_gate: SaveGate,
}

impl SearchShell {
    /// Sets up the shell with no solution open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_seed(0)
    }

    /// Sets up the shell with no solution open. Work that waits at the same time runs in an order that depends on `seed`.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_seed(seed: u64) -> Result<Self, String> {
        let context = TestAppContext::build(TestDispatcher::new(seed), None);
        let opened: Rc<RefCell<Vec<(PathBuf, FocusHandle)>>> = Rc::default();
        let editor_opened = Rc::clone(&opened);
        let views: Rc<RefCell<Vec<Entity<SampleDocument>>>> = Rc::default();
        let editor_views = Rc::clone(&views);
        let save_gate = SaveGate::default();
        let editor_save_gate = Rc::clone(&save_gate);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, docking, explorer) = context
            .update(|app| {
                app.set_global(StatusMessage::default());
                let solution = app.new(|_| SolutionService::new(options));
                let documents = app.new(|_| DocumentWell::new());
                let docking = app.new(|_| DockingService::new(0.25));
                register_shell_commands(app, &solution, &documents)?;
                register_docking_commands(app, &docking)?;
                register_document_editor(
                    app,
                    DocumentEditorFactory {
                        id: "sample",
                        can_open: |_| true,
                        open: Rc::new(move |path, open_app| {
                            let focus_handle = open_app.focus_handle();
                            editor_opened.borrow_mut().push((path.clone(), focus_handle.clone()));
                            let view = open_app.new(|_| SampleDocument { path, unsaved_text: None, save_gate: Rc::clone(&editor_save_gate), focus_handle });
                            editor_views.borrow_mut().push(view.clone());
                            DocumentEntry::new(&view, open_app)
                        }),
                    },
                );
                let explorer = SolutionExplorer::create(&solution, app)?;
                SolutionExplorer::register_tool_window(&explorer, &docking, app)?;
                Ok((solution, documents, docking, explorer))
            })
            .map_err(|error: rustide_commands::CommandError| error.to_string())?;
        Ok(Self { context, load: SampleSolutionLoad::new(), solution, documents, docking, explorer, opened, views, save_gate })
    }

    /// Sets up the shell with the sample solution open and loaded.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_solution() -> Result<Self, String> {
        let mut shell = Self::new()?;
        shell.open_solution();
        shell.load.finish_everything();
        shell.context.run_until_parked();
        Ok(shell)
    }

    /// Opens the sample solution, of which nothing arrives until the test sends it.
    pub(crate) fn open_solution(&mut self) {
        let load = self.load.load();
        self.solution.update(&mut self.context, |service, service_context| service.open_load(load, service_context));
        self.context.run_until_parked();
    }

    /// Opens the main window as the application does, with every command's shortcut bound and the focus in the Solution Explorer's tree, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let tree_focus = self.context.read(|app| self.explorer.focus_handle(app));
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.update(|opened, app| opened.focus(&tree_focus, app));
        window.run_until_parked();
        window.clone()
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as automation does, and lets nothing else happen yet.
    pub(crate) fn start(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, and lets what it started finish.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start(id, pairs);
        self.context.run_until_parked();
        outcome
    }

    /// Runs the command `id` on the row whose text is `text`, and lets what it started finish.
    pub(crate) fn run_on(&self, id: &'static str, text: &str) -> CommandOutcome {
        let key = self.key(text);
        self.run(id, &[("node", &key)])
    }

    /// Gives the setting `name` the value `value`, as the user chose it, and lets everything happen that follows from it.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.context.run_until_parked();
    }

    /// Searches for `text` by command, and lets the search finish.
    pub(crate) fn search_for(&self, text: &str) -> CommandOutcome {
        self.run(SEARCH_FOR, &[("text", text)])
    }

    /// Lets everything that waits run one step at a time, without moving the clock, and calls `check` with the Solution Explorer's state before the first step
    /// and after each one.
    pub(crate) fn at_each_step(&self, mut check: impl FnMut(&Value)) {
        check(&self.state());
        while self.context.executor().tick() {
            check(&self.state());
        }
    }

    /// Returns the Solution Explorer's state.
    pub(crate) fn state(&self) -> Value {
        self.context.read(|app| StateRegistry::read(app, "solution-explorer.tree")).unwrap_or_default()
    }

    /// Returns the part of the Solution Explorer's state about the search.
    pub(crate) fn search(&self) -> Value {
        self.state().get("search").cloned().unwrap_or_default()
    }

    /// Returns the part of the Solution Explorer's state that begins at row `start` and holds up to `count` rows; the usual start or count when left out.
    pub(crate) fn part(&self, start: Option<usize>, count: Option<usize>) -> Value {
        self.context.read(|app| StateRegistry::read_part(app, "solution-explorer.tree", StatePart::new(start, count))).unwrap_or_default()
    }

    /// Returns every row of the tree, read in parts of up to `count` rows until there are as many as the state says.
    pub(crate) fn rows_in_parts_of(&self, count: usize) -> Vec<Value> {
        let mut rows = Vec::new();
        loop {
            let state = self.part(Some(rows.len()), Some(count));
            let part = rows_of(&state);
            let is_last = part.is_empty() || state.get("rowCount").and_then(Value::as_u64) <= u64::try_from(rows.len() + part.len()).ok();
            rows.extend(part);
            if is_last {
                return rows;
            }
        }
    }

    /// Returns every row of the tree, however many there are.
    fn all_rows(&self) -> Vec<Value> {
        self.rows_in_parts_of(StatePart::MAXIMUM_COUNT)
    }

    /// Returns all rows of the tree as [`outline`] shows them.
    pub(crate) fn rows(&self) -> Vec<String> {
        self.all_rows().iter().map(outline_row).collect()
    }

    /// Returns the first row whose text is `text`, as the state shows it.
    pub(crate) fn row(&self, text: &str) -> Option<Value> {
        self.all_rows().into_iter().find(|row| row.get("text") == Some(&json!(text)))
    }

    /// Returns the key of the first row whose text is `text`, or an empty text when there is none.
    pub(crate) fn key(&self, text: &str) -> String {
        self.row(text).and_then(|row| row.get("key").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default()
    }

    /// Returns the expansion of the first row whose text is `text`.
    pub(crate) fn expansion(&self, text: &str) -> Option<String> {
        self.row(text).and_then(|row| row.get("expansion").and_then(Value::as_str).map(str::to_owned))
    }

    /// Returns the text of the row that is selected, or `None` when no row is.
    pub(crate) fn selected(&self) -> Option<String> {
        let mut state = self.state();
        if let Some(fields) = state.as_object_mut() {
            fields.insert("rows".to_owned(), Value::Array(self.all_rows()));
        }
        selected_text(&state)
    }

    /// Gives the open document of the file at `path` the unsaved text `text`, as if the user had typed it.
    pub(crate) fn edit(&self, path: &str, text: &str) {
        self.context.update(|app| {
            for view in self.views.borrow().iter() {
                view.update(app, |document, context| {
                    if document.path == Path::new(path) {
                        document.unsaved_text = Some(text.to_owned());
                        context.notify();
                    }
                });
            }
        });
    }

    /// Lets every document that is saved from now on wait until what this returns is dropped, and write its file only then.
    pub(crate) fn hold_saving(&self) -> Sender<()> {
        let (sender, receiver) = async_channel::bounded(1);
        *self.save_gate.borrow_mut() = Some(receiver);
        sender
    }

    /// Returns the file names of the documents opened so far, in order.
    pub(crate) fn opened(&self) -> Vec<String> {
        self.opened.borrow().iter().map(|(path, _)| file_name(path)).collect()
    }

    /// Returns the message the status bar shows.
    pub(crate) fn status(&self) -> String {
        self.context.read(StatusMessage::text).to_string()
    }

    /// Returns what saving the selected item saves, as the Solution Explorer tells the shell.
    pub(crate) fn saving(&self) -> Option<ToolWindowSaving> {
        self.context.read(|app| self.docking.read(app).tool_window(SOLUTION_EXPLORER_WINDOW).and_then(|window| window.saving.clone()))
    }

    /// Returns what holds the keyboard focus in `window`. The Solution Explorer's own focus handle is the tree's; the search box's is inside it.
    pub(crate) fn focus(&self, window: &mut VisualTestContext) -> Focus {
        let opened = self.opened.borrow().clone();
        let explorer = self.explorer.clone();
        window.update(|window, app| {
            let handle = explorer.read(app).focus_handle(app);
            if handle.is_focused(window) {
                return Focus::Tree;
            }
            if handle.contains_focused(window, app) {
                return Focus::SearchBox;
            }
            let document = opened.iter().find(|(_, document_focus)| document_focus.is_focused(window));
            document.map_or(Focus::Elsewhere, |(path, _)| Focus::Document(file_name(path)))
        })
    }
}

/// Returns the rows of the Solution Explorer's state `state`.
pub(crate) fn rows_of(state: &Value) -> Vec<Value> {
    state.get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the rows of the Solution Explorer's state `state`, one line each: two spaces per level, then the text with its highlighted parts in square brackets.
/// A match with nothing highlighted ends in ` (match)`, and a row with a highlight that is not a match in ` (no match)`.
pub(crate) fn outline(state: &Value) -> Vec<String> {
    rows_of(state).iter().map(outline_row).collect()
}

/// Returns the line of [`outline`] for `row`.
fn outline_row(row: &Value) -> String {
    let text = row.get("text").and_then(Value::as_str).unwrap_or_default();
    let depth = row.get("depth").and_then(Value::as_u64).and_then(|depth| usize::try_from(depth).ok()).unwrap_or_default();
    let highlights = row.get("highlights").and_then(Value::as_array).cloned().unwrap_or_default();
    let offset = |highlight: &Value, end: &str| highlight.get(end).and_then(Value::as_u64).and_then(|offset| usize::try_from(offset).ok());
    let mut marked = text.to_owned();
    for highlight in highlights.iter().rev() {
        let (Some(start), Some(end)) = (offset(highlight, "start"), offset(highlight, "end")) else { return format!("{text}: invalid highlight {highlight}") };
        marked.insert(end, ']');
        marked.insert(start, '[');
    }
    let is_match = row.get("isMatch") == Some(&json!(true));
    let note = match (is_match, highlights.is_empty()) {
        (true, true) => " (match)",
        (false, false) => " (no match)",
        (true, false) | (false, true) => "",
    };
    format!("{}{marked}{note}", "  ".repeat(depth))
}

/// Returns the text of the selected row in the Solution Explorer's state `state`, or `None` when no row is selected or the state names another node as
/// selected.
pub(crate) fn selected_text(state: &Value) -> Option<String> {
    let rows = rows_of(state);
    let selected = rows.iter().find(|row| row.get("isSelected") == Some(&json!(true)))?;
    (selected.get("key") == state.get("selectedNode")).then(|| selected.get("text").and_then(Value::as_str).map(str::to_owned)).flatten()
}

/// Returns the file name of `path`.
fn file_name(path: &Path) -> String {
    path.file_name().map_or_else(String::new, |name| name.to_string_lossy().into_owned())
}

/// Lets `time` pass in `window`, and everything that waits for it or for the background happen.
pub(crate) fn wait(window: &VisualTestContext, time: Duration) {
    window.executor().advance_clock(time);
    window.run_until_parked();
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

/// Moves the pointer over the middle of the element with the debug selector `selector`.
pub(crate) fn point_at(window: &mut VisualTestContext, selector: &'static str) {
    let position = bounds_of(window, selector).center();
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.run_until_parked();
}

/// Returns the debug selector of the tree's row `index`, counted from 0 at the top.
pub(crate) fn row_selector(index: usize) -> &'static str {
    Box::leak(format!("tree-row-{index}").into_boxed_str())
}

/// Returns how the element with the debug selector `selector` is painted: the colors on the screen at its top edge, and inside it, left of what it holds.
pub(crate) fn look_of(window: &mut VisualTestContext, selector: &'static str) -> BoxLook {
    let bounds = bounds_of(window, selector);
    let inside = point(bounds.left() + px(2.0), bounds.center().y);
    let edge = point(bounds.center().x, bounds.top() + px(0.5));
    BoxLook { fill: color_at(window, inside), border: color_at(window, edge) }
}

/// Returns the color of the box painted last at `position`, or `None` when none is.
fn color_at(window: &mut VisualTestContext, position: Point<Pixels>) -> Option<Hsla> {
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let position = position.scale(scale_factor);
    let shown = quads.iter().filter(|quad| quad.bounds.contains(&position) && quad.content_mask.bounds.contains(&position));
    shown.filter_map(|quad| quad.background.as_solid()).rfind(|color| color.a > 0.0)
}
