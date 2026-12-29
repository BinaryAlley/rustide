//! [`ErrorListShell`]: the shell with the Error List's window in it, for the tests of specs/build/error-list.md.
//!
//! The commands are those of ERRORLIST-061 and the window's state is that of ERRORLIST-064, whose fields are named here: see [`WINDOW_STATE`]. The debug
//! selectors are fixed here as well; only tests use them.

use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, Hsla, InteractiveElement as _, IntoElement, Modifiers, MouseButton, MouseDownEvent,
    MouseUpEvent, Pixels, Point, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_error_list_window::register_error_list_window;
use rustide_testkit::Override;
use rustide_text::{TextChange, TextSnapshot, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockSide, DockingService, DocumentEditorFactory, DocumentEntry, DocumentWell, ErrorListService, ErrorListSource,
    MainWindow, NavigationService, SolutionService, StatePart, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId, install_key_bindings,
    register_docking_commands, register_document_editor, register_shell_commands, register_shell_states, register_tool_window, tool_window,
};
use rustide_workspace::{
    EntryPlace, EntryProject, ErrorListEntry, HostLaunchOptions, Severity, SourcePosition,
    fixtures::{ErrorListEntryFixture, ErrorListEntryOverrides, SampleSolutionLoad},
};
use serde_json::{Value, json};

use crate::sample_document::SampleDocument;

/// The long state with the entries (ERRORLIST-060).
pub(crate) const ENTRIES_STATE: &str = "error-list.entries";

/// The state of the window. It has the fields `toolbar`, `columns`, `rows`, `message`, `notice`, `contextMenu` and `isContextMenuOpen`.
pub(crate) const WINDOW_STATE: &str = "error-list.window";

/// The command that selects an entry.
pub(crate) const SELECT: &str = "error-list.select-entry";

/// The optional argument of [`SELECT`] that says what becomes of the other selected entries: `only`, which is meant when it is left out, unselects them;
/// `toggle` keeps them and turns the entry itself around, as Ctrl does; `range` selects from the entry selected last up to this one, as Shift does.
pub(crate) const SELECTION: &str = "selection";

/// The command that selects all entries shown, as Ctrl+A does.
pub(crate) const SELECT_ALL: &str = "error-list.select-all";

/// The command of the context menu's row "Copy".
pub(crate) const COPY: &str = "error-list.copy";

/// The debug selector of the part of the window that the rows scroll in.
pub(crate) const ROWS: &str = "error-list-rows";

/// The debug selector of the text shown instead of entries.
pub(crate) const MESSAGE: &str = "error-list-message";

/// The debug selector of the line that says that entries were left out.
pub(crate) const NOTICE: &str = "error-list-notice";

/// The names of the columns in the debug selectors and the state, left to right (ERRORLIST-003).
pub(crate) const COLUMNS: [&str; 6] = ["severity", "code", "description", "project", "file", "line"];

/// The file that most entries of these tests are in. It does not exist, and the editor of the shell opens it all the same. Only an absolute path can be opened.
pub(crate) const ORDERS: &str = if cfg!(windows) { "C:/shop/Orders.cs" } else { "/shop/Orders.cs" };

/// A tool window along the right edge, where Solution Explorer is in the application.
pub(crate) const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

/// Longer than a tooltip takes to show, and than the list takes to follow an edit.
const PAUSE: Duration = Duration::from_secs(2);

/// The size of the main window.
const WINDOW_SIZE: (f32, f32) = (1600.0, 1000.0);

/// A tool window with nothing in it.
struct EmptyToolWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for EmptyToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for EmptyToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().track_focus(&self.focus_handle).debug_selector(|| EXPLORER.as_str().to_owned())
    }
}

/// Which of the two tool windows registers first. A feature must not depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegisteredFirst {
    /// The tool window along the right edge.
    Explorer,
    /// The Error List.
    ErrorList,
}

/// The shell with the Error List's window, an empty tool window along the right edge, and an editor for any file that only has a caret.
pub(crate) struct ErrorListShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// What the tests add entries with, as a build does.
    pub(crate) source: ErrorListSource,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The tool windows.
    pub(crate) docking: Entity<DockingService>,
    /// The open documents.
    documents: Entity<DocumentWell>,
    /// The views of the documents opened so far.
    opened: Rc<RefCell<Vec<Entity<SampleDocument>>>>,
}

impl ErrorListShell {
    /// Sets up the shell with no solution and no document open, and no entries.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_order(RegisteredFirst::Explorer)
    }

    /// Sets up the shell as [`Self::new`] does, with the tool windows registered in the order `first` says.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_order(first: RegisteredFirst) -> Result<Self, String> {
        let context = TestAppContext::single();
        let opened: Rc<RefCell<Vec<Entity<SampleDocument>>>> = Rc::default();
        let editor_opened = Rc::clone(&opened);
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, docking, source) = context.update(|app| {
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
                    id: "sample",
                    can_open: |_| true,
                    open: Rc::new(move |path, open_app| {
                        let view = open_app.new(|view_context| SampleDocument::new(path, view_context));
                        editor_opened.borrow_mut().push(view.clone());
                        DocumentEntry::new(&view, open_app)
                    }),
                },
            );
            if first == RegisteredFirst::Explorer {
                add_explorer(app, &docking)?;
            }
            register_error_list_window(app, &solution, &docking).map_err(|error| error.to_string())?;
            if first == RegisteredFirst::ErrorList {
                add_explorer(app, &docking)?;
            }
            let source = ErrorListService::source(app, "Build").map_err(str::to_owned)?;
            Ok::<_, String>((solution, documents, docking, source))
        })?;
        Ok(Self { context, source, solution, docking, documents, opened })
    }

    /// Sets up the shell with a solution open and the entries `added` in the list, as one build reports them.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_entries(added: impl IntoIterator<Item = ErrorListEntry>) -> Result<Self, String> {
        let mut shell = Self::new()?;
        shell.open_solution();
        shell.source.begin_run(1);
        shell.publish(added);
        Ok(shell)
    }

    /// Opens a solution. Nothing is read from disk.
    pub(crate) fn open_solution(&mut self) {
        let load = SampleSolutionLoad::new();
        let events = load.load();
        self.solution.update(&mut self.context, |service, service_context| service.open_load(events, service_context));
        load.finish_everything();
        self.context.run_until_parked();
    }

    /// Adds the entries `added` and lets the window show them.
    pub(crate) fn publish(&self, added: impl IntoIterator<Item = ErrorListEntry>) {
        for entry in added {
            self.source.add(entry);
        }
        self.source.publish();
        self.settle();
    }

    /// Lets work that waits for a moment, such as following an edit, be done.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(PAUSE);
        self.context.run_until_parked();
    }

    /// Opens the main window, with every command's shortcut bound, goes to the Error List in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run("view.error-list", &[]);
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        window
    }

    /// Runs the command `id` with the arguments `pairs` of names and values, as automation does, and lets what it started settle.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        let outcome = self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app));
        self.context.run_until_parked();
        outcome
    }

    /// Selects the entry that says `text` by command, in the way `selection` names.
    pub(crate) fn select(&self, text: &str, selection: &str) -> CommandOutcome {
        self.run(SELECT, &[("entry", &self.id_of(text)), (SELECTION, selection)])
    }

    /// Returns the value of the state `state`, or `null` when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the field `field` of the window's state, or `null`.
    pub(crate) fn window_state(&self, field: &str) -> Value {
        self.state(WINDOW_STATE).get(field).cloned().unwrap_or_default()
    }

    /// Returns up to `count` entries shown from the position `start` on.
    pub(crate) fn part(&self, start: usize, count: usize) -> Vec<Value> {
        let part = self.context.read(|app| StateRegistry::read_part(app, ENTRIES_STATE, StatePart::new(Some(start), Some(count))));
        part.and_then(|state| state.get("entries").and_then(Value::as_array).cloned()).unwrap_or_default()
    }

    /// Returns the first entries shown, more than any test with a window looks at.
    pub(crate) fn entries(&self) -> Vec<Value> {
        self.part(0, StatePart::MAXIMUM_COUNT)
    }

    /// Returns the descriptions of the first entries shown, in order.
    pub(crate) fn descriptions(&self) -> Vec<String> {
        self.entries().iter().map(|entry| text_in(entry, "description")).collect()
    }

    /// Returns the descriptions of the entries that are selected, in order.
    pub(crate) fn selected(&self) -> Vec<String> {
        self.entries().iter().filter(|entry| entry.get("isSelected") == Some(&json!(true))).map(|entry| text_in(entry, "description")).collect()
    }

    /// Returns the id of the entry that says `text`, as a command takes it, or an empty text when it is not shown.
    pub(crate) fn id_of(&self, text: &str) -> String {
        let entry = self.entries().into_iter().find(|entry| text_in(entry, "description") == text);
        entry.and_then(|entry| entry.get("id").map(Value::to_string)).unwrap_or_default()
    }

    /// Returns the debug selector of the row of the entry that says `text`.
    ///
    /// # Panics
    ///
    /// Panics when the list does not show it, which makes the test fail.
    #[expect(clippy::panic, reason = "an entry that is not shown must fail the test that looks for it")]
    pub(crate) fn row_of(&self, text: &str) -> &'static str {
        let position = self.descriptions().iter().position(|description| description == text);
        row_selector(position.unwrap_or_else(|| panic!("no entry says {text:?}")))
    }

    /// Returns the control of the toolbar that runs `command`, as the window's state lists it.
    pub(crate) fn control(&self, command: &str) -> Value {
        let controls = self.window_state("toolbar");
        controls.as_array().and_then(|all| all.iter().find(|control| text_in(control, "command") == command)).cloned().unwrap_or_default()
    }

    /// Returns the text of the column `column` in every row on the screen, top down.
    pub(crate) fn cells(&self, column: &str) -> Vec<String> {
        let rows = self.window_state("rows").as_array().cloned().unwrap_or_default();
        rows.iter().map(|row| text_in(row, column)).collect()
    }

    /// Opens a document for the file at `path`, which need not exist, and gives it the focus.
    pub(crate) fn open_document(&self, path: &str) {
        self.run("file.open-file", &[("path", path)]);
    }

    /// Reports that `count` lines were inserted before the line `line`, counted from 0, of the document at `path`, as its editor does, and lets the list
    /// follow.
    pub(crate) fn insert_lines(&self, path: &str, line: usize, count: usize) {
        let [before, after] = [line, line + count].map(|line_count| TextSnapshot::new(&"\n".repeat(line_count), TextVersion::default()));
        let change = TextChange { start: before.length(), old_end: before.length(), new_end: after.length() };
        let caret = after.position_of(after.length());
        self.context.update(|app| NavigationService::report_edit(app, &PathBuf::from(path), &before, &after, change, caret));
        self.settle();
    }

    /// Returns the path of the active document, and the line and the bytes before the caret in it, both counted from 0.
    pub(crate) fn active_document(&self) -> Option<(PathBuf, usize, usize)> {
        self.context.read(|app| {
            let active = self.documents.read(app).active()?.path().to_path_buf();
            let opened = self.opened.borrow();
            let view = opened.iter().rev().find(|view| view.read(app).path == active)?.read(app);
            Some((active, view.caret.line.get(), view.caret.offset_in_line.get()))
        })
    }

    /// Returns whether a document has the keyboard focus in `window`.
    pub(crate) fn is_document_focused(&self, window: &mut VisualTestContext) -> bool {
        let opened = self.opened.borrow().clone();
        window.update(|drawn, app| opened.iter().any(|view| view.read(app).focus_handle.is_focused(drawn)))
    }
}

/// Registers the tool window [`EXPLORER`] along the right edge of `docking`.
fn add_explorer(app: &mut App, docking: &Entity<DockingService>) -> Result<(), String> {
    let view = app.new(|view_context| EmptyToolWindow { focus_handle: view_context.focus_handle() });
    let registered = tool_window(ToolWindowEntry::new("Explorer", &view, app), DockSide::Right);
    register_tool_window(app, docking, EXPLORER, registered, Command::new(CommandId::new("test.show-explorer"), "Explorer")).map_err(|error| error.to_string())
}

/// Returns an entry of `severity` that says `description` and belongs to no project and no file.
pub(crate) fn homeless(severity: Severity, description: &str) -> ErrorListEntry {
    ErrorListEntryFixture::default().create_with(ErrorListEntryOverrides {
        severity: Override::Fixed(severity),
        code: Override::Fixed(None),
        description: Override::Fixed(description.to_owned()),
        project: Override::Fixed(None),
        place: Override::Fixed(None),
        explanation: Override::Fixed(None),
        ..ErrorListEntryOverrides::default()
    })
}

/// Returns an entry of `severity` that says `description`, of the project `project`, at the column 1 of the line `line` of the file at `path`.
pub(crate) fn located(severity: Severity, project: &str, path: &str, line: u32, description: &str) -> ErrorListEntry {
    ErrorListEntry {
        code: Some("CS0103".to_owned()),
        project: Some(EntryProject { path: project_file(project), name: project.to_owned() }),
        place: Some(EntryPlace { path: PathBuf::from(path), start: Some(SourcePosition { line, column: Some(1) }), end: None }),
        ..homeless(severity, description)
    }
}

/// Returns the entries `error 1` to `error <count>`, which are in this order in the list, one for each line of a file of the project `Shop`.
pub(crate) fn numbered(count: u32) -> impl Iterator<Item = ErrorListEntry> {
    (1..=count).map(|line| located(Severity::Error, "Shop", ORDERS, line, &format!("error {line}")))
}

/// Returns the project file of the project `name`.
pub(crate) fn project_file(name: &str) -> PathBuf {
    PathBuf::from(format!("/shop/{name}.csproj"))
}

/// Returns the text in the field `field` of `value`, the empty text when there is none, or any other value as JSON.
pub(crate) fn text_in(value: &Value, field: &str) -> String {
    match value.get(field) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other @ (Value::Bool(_) | Value::Number(_) | Value::Array(_) | Value::Object(_))) => other.to_string(),
    }
}

/// Returns `text` as a debug selector, which gpui only takes when it lives as long as the program.
pub(crate) fn selector(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Returns the debug selector of the row `index`, counted from 0 at the top of the list.
pub(crate) fn row_selector(index: usize) -> &'static str {
    selector(format!("error-list-row-{index}"))
}

/// Returns the debug selector of the text in the column `column` of the row `index`.
pub(crate) fn cell_selector(index: usize, column: &str) -> &'static str {
    selector(format!("error-list-row-{index}-{column}"))
}

/// Returns the debug selector of the heading of the column `column`.
pub(crate) fn heading_selector(column: &str) -> &'static str {
    selector(format!("error-list-heading-{column}"))
}

/// Returns the debug selector of the toolbar's control that runs `command`.
pub(crate) fn control_selector(command: &str) -> &'static str {
    selector(format!("{command}-button"))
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

/// Returns whether the element with the debug selector `selector` is drawn and can be seen whole in the part that the rows scroll in.
pub(crate) fn is_in_view(window: &mut VisualTestContext, selector: &'static str) -> bool {
    let rows = bounds_of(window, ROWS);
    // A pixel's worth of rounding does not hide anything.
    let tolerance = px(1.0);
    window.debug_bounds(selector).is_some_and(|row| row.top() >= rows.top() - tolerance && row.bottom() <= rows.bottom() + tolerance)
}

/// Clicks the middle of the element with the debug selector `selector` with `button`, for the `click_count`th time in a row, while `modifiers` are held.
pub(crate) fn press_on(window: &mut VisualTestContext, selector: &'static str, button: MouseButton, modifiers: Modifiers, click_count: usize) {
    let position = bounds_of(window, selector).center();
    window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    window.run_until_parked();
}

/// Clicks the middle of the element with the debug selector `selector`, while `modifiers` are held.
pub(crate) fn click_with(window: &mut VisualTestContext, selector: &'static str, modifiers: Modifiers) {
    press_on(window, selector, MouseButton::Left, modifiers, 1);
}

/// Clicks the middle of the element with the debug selector `selector`.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str) {
    click_with(window, selector, Modifiers::none());
}

/// Double-clicks the middle of the element with the debug selector `selector`.
pub(crate) fn double_click(window: &mut VisualTestContext, selector: &'static str) {
    click(window, selector);
    press_on(window, selector, MouseButton::Left, Modifiers::none(), 2);
}

/// Presses `keys` one after the other, and lets what they started settle.
pub(crate) fn press(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
}

/// Moves the pointer away from everything, and then rests it on the element with the debug selector `selector` for longer than a tooltip takes to show.
pub(crate) fn rest_on(window: &mut VisualTestContext, selector: &'static str) {
    window.simulate_mouse_move(point(px(1.0), px(1.0)), None, Modifiers::none());
    window.executor().advance_clock(PAUSE);
    window.run_until_parked();
    let position = bounds_of(window, selector).center();
    window.simulate_mouse_move(position, None, Modifiers::none());
    window.executor().advance_clock(PAUSE);
    window.run_until_parked();
}

/// Returns the colors that the element with the debug selector `selector` has on the screen: inside it, left of what it holds, and at its top edge. Without a
/// border they are the same.
pub(crate) fn look_of(window: &mut VisualTestContext, selector: &'static str) -> (Option<Hsla>, Option<Hsla>) {
    let bounds = bounds_of(window, selector);
    let inside = point(bounds.left() + px(2.0), bounds.center().y);
    let edge = point(bounds.center().x, bounds.top() + px(0.5));
    (color_at(window, inside), color_at(window, edge))
}

/// Returns the color of the box painted last at `position`, or `None` when none is.
fn color_at(window: &mut VisualTestContext, position: Point<Pixels>) -> Option<Hsla> {
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let position = position.scale(scale_factor);
    let shown = quads.iter().filter(|quad| quad.bounds.contains(&position) && quad.content_mask.bounds.contains(&position));
    shown.filter_map(|quad| quad.background.as_solid()).rfind(|color| color.a > 0.0)
}
