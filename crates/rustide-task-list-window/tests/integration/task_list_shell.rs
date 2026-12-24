//! [`TaskListShell`]: the shell with the Task List's window and the text editor in it, for the tests of specs/task-list/task-list.md.
//!
//! The commands are those of TASKLIST-061 and the states those of TASKLIST-060 and TASKLIST-062, whose fields are named here. The debug selectors are fixed
//! here as well; only tests use them. Files whose names end in `.cs` have comments: what follows two slashes in a line.

use std::{
    ops::Range,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use gpui::{AppContext as _, Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, TestAppContext, VisualTestContext, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_editor::fixtures::FakeStructureProvider;
use rustide_editor_view::{LanguageSupport, register_language, register_text_editor};
use rustide_task_list_window::register_task_list_window;
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, DockingService, DocumentWell, MainWindow, Setting, SettingsRegistry, SolutionService, StatePart, StateRegistry,
    StatusMessage, install_key_bindings, register_docking_commands, register_shell_commands, register_shell_states,
};
use rustide_workspace::{HostLaunchOptions, fixtures::SolutionOnDisk};
use serde_json::{Value, json};

/// The long state with every task (TASKLIST-060): `entries` from `firstEntry` on out of `entryCount`, each with its `id`, `priority`, `token`,
/// `description`, `project`, `file`, `line`, `column` and whether it `isSelected`; `hasBegun`, `isLooking`, `unreadFiles`, `filesLeftOut`, `isCutOff` and
/// the `tokens`, each with `name` and `priority`.
pub(crate) const ENTRIES_STATE: &str = "task-list.entries";

/// The state of the window (TASKLIST-062). It has the fields `title`, `toolbar`, `scope`, `search`, `columns`, `sorting`, `grouping`, `rows`, `message`,
/// `contextMenu` and `isContextMenuOpen`. A row is of the `kind` `task`, with its `id`, its `priority` as a word and the text of each column shown, or of
/// the kind `group`, with its `group`, its `text`, its `level`, its `count` and whether it `isExpanded`; both say whether they are selected, as
/// `isSelected`.
pub(crate) const WINDOW_STATE: &str = "task-list.window";

/// Shows the window (TASKLIST-001).
pub(crate) const SHOW: &str = "view.task-list";

/// Selects the task whose id is the argument `entry`, or the group that the argument `group` names, in the way the argument `selection` says.
pub(crate) const SELECT: &str = "task-list.select-entry";

/// Goes to the task whose id is the argument `entry` (TASKLIST-041).
pub(crate) const OPEN: &str = "task-list.open-entry";

/// Puts the selected tasks on the clipboard (TASKLIST-043).
pub(crate) const COPY: &str = "task-list.copy";

/// Longer than the list waits after an edit before it looks at the document again.
const PAUSE: Duration = Duration::from_secs(2);

/// The size of the main window.
const WINDOW_SIZE: (f32, f32) = (1600.0, 2000.0);

/// More rows than the main window has room for.
const MOST_DRAWN_ROWS: usize = 1_000;

/// The shell with the Task List's window and the text editor.
pub(crate) struct TaskListShell {
    /// The application.
    pub(crate) context: TestAppContext,
    /// The open solution.
    pub(crate) solution: Entity<SolutionService>,
    /// The tool windows.
    pub(crate) docking: Entity<DockingService>,
    /// The open documents.
    pub(crate) documents: Entity<DocumentWell>,
}

impl TaskListShell {
    /// Sets up the shell with the solution `files` open. Nobody has asked for the Task List yet.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(files: &SolutionOnDisk) -> Result<Self, String> {
        let shell = Self::with_nothing_open()?;
        shell.open_solution(files);
        Ok(shell)
    }

    /// Sets up the shell with the solution `files` open and the Task List shown, so that its files are looked through.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn shown(files: &SolutionOnDisk) -> Result<Self, String> {
        let shell = Self::new(files)?;
        shell.run(SHOW, &[]);
        Ok(shell)
    }

    /// Sets up the shell with no solution and no document open.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_nothing_open() -> Result<Self, String> {
        let context = TestAppContext::single();
        let options = HostLaunchOptions::new(PathBuf::from("this-program-does-not-exist-anywhere"), PathBuf::from("Rustide.Host.dll"));
        let (solution, documents, docking) = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let solution = app.new(|_| SolutionService::new(options));
            let documents = app.new(|_| DocumentWell::new());
            let docking = app.new(|_| DockingService::new(0.25));
            register_shell_commands(app, &solution, &documents).map_err(|error| error.to_string())?;
            register_shell_states(app, &solution).map_err(str::to_owned)?;
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_text_editor(app).map_err(|error| error.to_string())?;
            register_language(
                app,
                LanguageSupport {
                    can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
                    structure_provider: Some(Arc::new(FakeStructureProvider)),
                    line_comment: Some("//"),
                    classifier: None,
                    language_service: None,
                    indentation_provider: None,
                    bracket_pairs: None,
                    opening_brace_style: None,
                    new_file_contents: None,
                },
            );
            register_task_list_window(app, &solution, &documents, &docking).map_err(|error| error.to_string())?;
            Ok::<_, String>((solution, documents, docking))
        })?;
        let shell = Self { context, solution, docking, documents };
        shell.settle();
        Ok(shell)
    }

    /// Opens the solution `files` and waits until it has loaded.
    pub(crate) fn open_solution(&self, files: &SolutionOnDisk) {
        let load = files.load();
        self.context.update(|app| self.solution.update(app, |service, context| service.open_load(load, context)));
        self.settle();
    }

    /// Closes the open solution.
    pub(crate) fn close_solution(&self) {
        self.context.update(|app| self.solution.update(app, SolutionService::close));
        self.settle();
    }

    /// Runs the command `id` with the arguments `pairs` of names and values. What it starts in the background has not run yet.
    pub(crate) fn start(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let arguments = pairs.iter().fold(CommandArguments::default(), |arguments, (name, value)| arguments.with(*name, *value));
        self.context.update(|app| CommandDispatcher::run(CommandId::new(id), &arguments, app))
    }

    /// Runs the command `id` as [`Self::start`] does, and lets everything it started come to its end.
    pub(crate) fn run(&self, id: &'static str, pairs: &[(&str, &str)]) -> CommandOutcome {
        let outcome = self.start(id, pairs);
        self.settle();
        outcome
    }

    /// Lets everything that waits happen, also what waits for a moment, such as the list looking at an edited document again.
    pub(crate) fn settle(&self) {
        self.context.run_until_parked();
        self.context.executor().advance_clock(PAUSE);
        self.context.run_until_parked();
    }

    /// Returns whether the command `id` is enabled.
    pub(crate) fn is_enabled(&self, id: &'static str) -> bool {
        self.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(id)))
    }

    /// Gives the setting `name` the value `value`, as the user chose it, and lets the list follow.
    pub(crate) fn choose_setting(&self, name: &'static str, value: Value) {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.update(|app| SettingsRegistry::set(app, &setting, value));
        self.settle();
    }

    /// Returns the value of the setting `name` as the settings hold it, or null while the user has chosen nothing.
    pub(crate) fn setting(&self, name: &'static str) -> Value {
        let setting = Setting { name, default: Value::Null, description: "" };
        self.context.read(|app| SettingsRegistry::get(app, &setting))
    }

    /// Returns the value of the state `state`, or null when it is not registered.
    pub(crate) fn state(&self, state: &str) -> Value {
        self.context.read(|app| StateRegistry::read(app, state)).unwrap_or_default()
    }

    /// Returns the state of the tasks with up to `count` tasks from the one at `start` on, or null when there is no such long state.
    pub(crate) fn entries_part(&self, start: usize, count: usize) -> Value {
        self.context.read(|app| StateRegistry::read_part(app, ENTRIES_STATE, StatePart::new(Some(start), Some(count)))).unwrap_or_default()
    }

    /// Returns the field `field` of the state of the tasks, or null.
    pub(crate) fn entries_field(&self, field: &str) -> Value {
        self.entries_part(0, 1).get(field).cloned().unwrap_or_default()
    }

    /// Returns the first tasks, as many as an answer holds at most.
    pub(crate) fn tasks(&self) -> Vec<Value> {
        self.entries_part(0, StatePart::MAXIMUM_COUNT).get("entries").and_then(Value::as_array).cloned().unwrap_or_default()
    }

    /// Returns the descriptions of the first tasks, in the order of the state.
    pub(crate) fn descriptions(&self) -> Vec<String> {
        self.tasks().iter().map(|task| text_in(task, "description")).collect()
    }

    /// Returns the descriptions of the tasks that are selected.
    pub(crate) fn selected(&self) -> Vec<String> {
        self.tasks().iter().filter(|task| task.get("isSelected") == Some(&json!(true))).map(|task| text_in(task, "description")).collect()
    }

    /// Returns the id of the task that says `description`, as a command takes it, or an empty text when there is none.
    pub(crate) fn id_of(&self, description: &str) -> String {
        self.tasks().iter().find(|task| text_in(task, "description") == description).map_or_else(String::new, |task| text_in(task, "id"))
    }

    /// Selects the task that says `description` by command, in the way `selection` names.
    pub(crate) fn select(&self, description: &str, selection: &str) -> CommandOutcome {
        self.run(SELECT, &[("entry", &self.id_of(description)), ("selection", selection)])
    }

    /// Goes to the task that says `description` by command.
    pub(crate) fn go_to(&self, description: &str) -> CommandOutcome {
        self.run(OPEN, &[("entry", &self.id_of(description))])
    }

    /// Returns the field `field` of the window's state, or null.
    pub(crate) fn window_state(&self, field: &str) -> Value {
        self.state(WINDOW_STATE).get(field).cloned().unwrap_or_default()
    }

    /// Returns the rows that the state of the window gives, top down.
    pub(crate) fn rows(&self) -> Vec<Value> {
        self.window_state("rows").as_array().cloned().unwrap_or_default()
    }

    /// Returns what each row on the screen says, top down: the description of a task, and the text of a group.
    pub(crate) fn row_texts(&self) -> Vec<String> {
        self.rows().iter().map(|row| if text_in(row, "kind") == "group" { text_in(row, "text") } else { text_in(row, "description") }).collect()
    }

    /// Returns the text of the column `column` in every row of a task on the screen, top down.
    pub(crate) fn cells(&self, column: &str) -> Vec<String> {
        self.rows().iter().filter(|row| text_in(row, "kind") == "task").map(|row| text_in(row, column)).collect()
    }

    /// Returns the ids of the columns shown, left to right.
    pub(crate) fn columns(&self) -> Vec<String> {
        self.window_state("columns").as_array().into_iter().flatten().map(|column| text_in(column, "column")).collect()
    }

    /// Returns the control of the toolbar that runs `command`, as the window's state lists it.
    pub(crate) fn control(&self, command: &str) -> Value {
        let controls = self.window_state("toolbar");
        controls.as_array().and_then(|all| all.iter().find(|control| text_in(control, "command") == command)).cloned().unwrap_or_default()
    }

    /// Returns the text of the status bar.
    pub(crate) fn status(&self) -> String {
        self.context.read(|app| StatusMessage::text(app).to_string())
    }

    /// Opens the file at `path` in the text editor and waits until it was read.
    pub(crate) fn open(&self, path: &Path) {
        self.run("file.open-file", &[("path", &path.to_string_lossy())]);
    }

    /// Replaces the bytes from `start` to `end` of the open document at `path` by `text`, as typing does. What follows the edit has not run yet.
    pub(crate) fn edit(&self, path: &Path, (start, end): (usize, usize), text: &str) {
        let path = path.to_string_lossy();
        let selected = self.start("editor.set-selection", &[("path", &path), ("anchor", &start.to_string()), ("head", &end.to_string())]);
        let typed = self.start("editor.insert-text", &[("path", &path), ("text", text)]);
        assert_eq!((selected, typed), (CommandOutcome::Completed, CommandOutcome::Completed), "{path} cannot be edited");
    }

    /// Saves the active document and waits until its file is written.
    pub(crate) fn save(&self) {
        assert_eq!(self.run("file.save", &[]), CommandOutcome::Completed, "the active document cannot be saved");
    }

    /// Closes the document at `path`. What was not saved is gone then.
    pub(crate) fn close(&self, path: &Path) {
        self.run("window.close-document", &[("path", &path.to_string_lossy())]);
        let question = self.state("shell.question").get("id").cloned().unwrap_or_default();
        if !question.is_null() {
            self.run("window.answer-question", &[("question", &question.to_string()), ("answer", "dont-save")]);
        }
    }

    /// Returns the editor's state of the active document, or null when no document is open.
    pub(crate) fn active_document(&self) -> Value {
        let documents = self.state("shell.documents");
        let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
        all.iter().find(|document| document.get("isActive") == Some(&json!(true))).and_then(|active| active.get("state")).cloned().unwrap_or_default()
    }

    /// Returns the path of the active document and the offset of its caret, or `None` when no document is open.
    pub(crate) fn caret(&self) -> Option<(PathBuf, u64)> {
        let active = self.context.read(|app| self.documents.read(app).active().map(|entry| entry.path().to_path_buf()))?;
        Some((active, self.active_document().pointer("/selection/head").and_then(Value::as_u64)?))
    }

    /// Returns what a person sees in `window`, which automation does not give for files that are not open to agents (TASKLIST-064): the lines that Copy
    /// writes after the person has selected every row that is drawn, by a click on the first and a click with Shift on the last. Each line has the cells
    /// of the columns shown, with tabs between them.
    pub(crate) fn copied_by_a_person(&self, window: &mut VisualTestContext) -> Vec<String> {
        self.settle();
        window.run_until_parked();
        let drawn = (0..MOST_DRAWN_ROWS).take_while(|index| window.debug_bounds(row_selector(*index)).is_some()).count();
        let Some(last) = drawn.checked_sub(1) else { return Vec::new() };
        click(window, row_selector(0));
        press_on(window, row_selector(last), MouseButton::Left, Modifiers::shift(), 1);
        self.run(COPY, &[]);
        let copied = window.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default();
        copied.lines().map(str::to_owned).collect()
    }

    /// Opens the main window, with every command's shortcut bound, shows the Task List in it, and lets it draw.
    pub(crate) fn open_window(&mut self) -> VisualTestContext {
        let (solution, docking, documents) = (self.solution.clone(), self.docking.clone(), self.documents.clone());
        self.context.update(install_key_bindings);
        let (_main_window, window) =
            self.context.add_window_view(move |window, window_context| MainWindow::new(solution, docking, documents, window, window_context));
        window.simulate_resize(size(px(WINDOW_SIZE.0), px(WINDOW_SIZE.1)));
        window.run_until_parked();
        let mut window = window.clone();
        self.run(SHOW, &[]);
        window.update(|opened, _| opened.activate_window());
        self.settle();
        window.run_until_parked();
        window
    }
}

/// Returns a solution with tasks in two projects, in a file of no project and in a file that both projects hold:
///
/// ```text
/// Shop/Shop.App/Program.cs     line 2: TODO: greet the customer
/// Shop/Shop.App/Cart.cs        line 1: HACK the total is rounded here; line 3: todo: empty the cart
/// Shop/Shop.App/notes.txt      a text file, which has no comments
/// Shop/Shop.Core/Orders.cs     line 2: UNDONE: cancel an order; line 4: UnresolvedMergeConflict in the totals
/// Shop/Shop.Core/Empty.cs      no comment
/// Shop/Common/Shared.cs      line 1: TODO: share the prices; held by both projects
/// Shop/docs/Sample.cs          line 1: TODO: write the sample; in a solution folder
/// ```
pub(crate) fn shop() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Shop.App/Program.cs", "class Program {\n    // TODO: greet the customer\n}\n");
    files.write("Shop/Shop.App/Cart.cs", "// HACK the total is rounded here\nclass Cart { }\n// todo: empty the cart\n");
    files.write("Shop/Shop.App/notes.txt", "// TODO: this is no code\n");
    files
        .write("Shop/Shop.Core/Orders.cs", "class Orders {\n    // UNDONE: cancel an order\n    int total;\n    // UnresolvedMergeConflict in the totals\n}\n");
    files.write("Shop/Shop.Core/Empty.cs", "class Empty { }\n");
    files.write("Shop/Common/Shared.cs", "// TODO: share the prices\n");
    files.write("Shop/docs/Sample.cs", "// TODO: write the sample\n");
    files.add_project("Shop.Core", &["Shop/Shop.Core/Orders.cs", "Shop/Shop.Core/Empty.cs", "Shop/Common/Shared.cs"]);
    files.add_project("Shop.App", &["Shop/Shop.App/Program.cs", "Shop/Shop.App/Cart.cs", "Shop/Shop.App/notes.txt", "Shop/Common/Shared.cs"]);
    files.add_solution_item("Shop/docs/Sample.cs");
    files
}

/// The descriptions of the tasks of [`shop`], in the order of TASKLIST-030: the one of the priority High first, then those of the priority Normal by
/// project, then by path, then by line, and those without a project last.
pub(crate) const SHOP_TASKS: [&str; 7] = [
    "UnresolvedMergeConflict in the totals",
    "TODO: share the prices",
    "HACK the total is rounded here",
    "todo: empty the cart",
    "TODO: greet the customer",
    "UNDONE: cancel an order",
    "TODO: write the sample",
];

/// Returns the descriptions of [`SHOP_TASKS`] at the positions `range`.
pub(crate) fn shop_tasks(range: Range<usize>) -> impl Iterator<Item = &'static str> {
    SHOP_TASKS.get(range).unwrap_or_default().iter().copied()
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
    selector(format!("task-list-row-{index}"))
}

/// Returns the debug selector of the heading of the column `column`.
pub(crate) fn heading_selector(column: &str) -> &'static str {
    selector(format!("task-list-heading-{column}"))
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

/// Clicks the middle of the element with the debug selector `selector` with `button`, for the `click_count`th time in a row, while `modifiers` are held.
pub(crate) fn press_on(window: &mut VisualTestContext, selector: &'static str, button: MouseButton, modifiers: Modifiers, click_count: usize) {
    let position = bounds_of(window, selector).center();
    window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    window.run_until_parked();
}

/// Clicks the middle of the element with the debug selector `selector`.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str) {
    press_on(window, selector, MouseButton::Left, Modifiers::none(), 1);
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
