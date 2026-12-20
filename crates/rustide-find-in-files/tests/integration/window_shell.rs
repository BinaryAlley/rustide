//! [`WindowShell`]: the shell of [`FindShell`] with the main window and the windows of Find in Files. What the tests had to settle is named here:
//!
//! - The states [`WINDOW`] and [`RESULTS_WINDOW`] with their fields, and the debug selectors, which only tests use.
//! - The identifiers of the commands that the spec gives no name.

use std::path::Path;

use gpui::{AppContext as _, Bounds, InputEvent as _, Modifiers, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, VisualTestContext, px, size};
use rustide_commands::CommandOutcome;
use rustide_find_in_files::{FIND_WINDOW, register_find_windows};
use rustide_user_interface::{DockingService, MainWindow, ToolWindowId, install_key_bindings, register_docking_commands};
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::Value;

use crate::{
    find_shell::{FindShell, value_at},
    stand_ins::register_stand_ins,
};

/// Opens the window "Find and Replace" (FINDFILES-001).
pub(crate) const SHOW: &str = "edit.find-in-files";

/// Changes one choice of the window without searching (FINDFILES-061).
pub(crate) const SET_CHOICE: &str = "find-in-files.set-choice";

/// Opens the window with the text and the options of the search of the results (FINDFILES-038).
pub(crate) const MODIFY: &str = "find-in-files.modify-find";

/// Shows only the results in the files that the argument `filter` names: `all-files`, `current-document`, `changed-documents` or `open-documents`
/// (FINDFILES-078).
pub(crate) const FILTER_RESULTS: &str = "find-in-files.filter-results";

/// Shows only the results with the argument `text` in their code or path (FINDFILES-072).
pub(crate) const SEARCH_RESULTS: &str = "find-in-files.search-results";

/// Takes back both of them (FINDFILES-072).
pub(crate) const CLEAR_ALL_FILTERS: &str = "find-in-files.clear-all-filters";

/// Groups the results as the argument `grouping` says: the levels `path`, `file` and `extension` joined by `-then-`, or `none`. The setting that keeps it has
/// the same name (FINDFILES-078, FINDFILES-088).
pub(crate) const GROUP_BY: &str = "find-in-files.group-by";

/// Keeps the results of the window that was used last, or gives them free again (FINDFILES-073).
pub(crate) const KEEP_RESULTS: &str = "find-in-files.keep-results";

/// Shows the window with results that the argument `window` names by its number, from 1 to 6 (FINDFILES-078). All other commands act on it then.
pub(crate) const SHOW_RESULTS: &str = "find-in-files.show-results";

/// The state of the windows with results that are open (FINDFILES-078): its `windows` in the order of their numbers, each with its number as `window`, the name
/// of the tool window as `toolWindow`, its `title`, whether it `isKept` and whether it `isUsedLast`. The states [`RESULTS_WINDOW`] and
/// `find-in-files.results` are those of the window that was used last.
const RESULTS_WINDOWS: &str = "find-in-files.results-windows";

/// The state of the window "Find and Replace": the chosen `page`, `find` or `replace`; the `text` in the box and the `selectedText` in it; `lookIn`;
/// `fileTypes`; the `openList`, `text`, `lookIn`, `fileTypes` or null; the `message` under the box or null; and its `controls` from top to bottom, each with
/// its `kind`, its `id`, its `text` and whether it `isImplemented` and `isEnabled`. The id of a button is its command. A check box also says whether it
/// `isChecked`.
pub(crate) const WINDOW: &str = "find-in-files.window";

/// The state of the window with the results: its `toolbar`, the `description` of the search above the list, its `columns` from left to right, each with its
/// `heading`, the `rows` on the screen, the `summary` below the list, and the `filter`, the `grouping` and the `searchText` that decide what is shown. A row
/// has a `kind`: a `group` has its `text` and its number of matching lines as `count`, a `result` has its `id` and the text of each column, `code`, `file`,
/// `line`, `column`, `path` and `extension`, and both have their `level`, counted from 0, and whether they are selected, `isSelected`.
pub(crate) const RESULTS_WINDOW: &str = "find-in-files.results-window";

/// The debug selector of the box with the search text.
pub(crate) const TEXT_BOX: &str = "find-window-text";

/// The debug selector of the button that opens the list of earlier texts.
pub(crate) const TEXT_LIST_BUTTON: &str = "find-window-text-list-button";

/// The debug selector of the box Look in.
pub(crate) const LOOK_IN_BOX: &str = "find-window-look-in";

/// The debug selector of the box File types.
pub(crate) const FILE_TYPES_BOX: &str = "find-window-file-types";

/// The debug selector of the button that opens the list of File types.
pub(crate) const FILE_TYPES_LIST_BUTTON: &str = "find-window-file-types-list-button";

/// The debug selector of the part of the results' window that the rows scroll in.
pub(crate) const ROWS: &str = "find-results-rows";

/// The shell with both windows of Find in Files registered and the main window open.
pub(crate) struct WindowShell {
    /// The shell, with the open solution and its documents.
    pub(crate) shell: FindShell,
    /// The main window.
    pub(crate) main: VisualTestContext,
}

impl WindowShell {
    /// Sets up the shell with the solution `files` open, or none, and opens the main window. Nothing that the user chooses is kept.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(files: Option<&SolutionOnDisk>) -> Result<Self, String> {
        Self::with_settings(files, None)
    }

    /// Sets up the shell as [`Self::new`] does, with the settings file in `settings_folder`, if there is one.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn with_settings(files: Option<&SolutionOnDisk>, settings_folder: Option<&Path>) -> Result<Self, String> {
        let mut shell = FindShell::with_settings(settings_folder, 0)?;
        let service = shell.service.upgrade().ok_or("nothing keeps Find in Files")?;
        let docking = shell.context.update(|app| {
            let docking = app.new(|_| DockingService::new(0.25));
            register_docking_commands(app, &docking).map_err(|error| error.to_string())?;
            register_stand_ins(app, &docking).map_err(|error| error.to_string())?;
            register_find_windows(&service, &docking, app).map_err(|error| error.to_string())?;
            install_key_bindings(app);
            Ok::<_, String>(docking)
        })?;
        if let Some(solution) = files {
            shell.open_solution(solution);
        }
        let (solution, documents) = (shell.solution.clone(), shell.documents.clone());
        let (_, window) = shell.context.add_window_view(move |window, context| MainWindow::new(solution, docking, documents, window, context));
        window.simulate_resize(size(px(1_600.0), px(1_000.0)));
        let mut main = window.clone();
        main.update(|opened, _| opened.activate_window());
        main.run_until_parked();
        Ok(Self { shell, main })
    }

    /// Opens the window "Find and Replace" by its command and returns it.
    ///
    /// # Panics
    ///
    /// Panics when it does not open in a window of its own, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a window that does not open must fail the test that works in it")]
    pub(crate) fn open_find_window(&mut self) -> VisualTestContext {
        self.shell.run(SHOW, &[]);
        self.floating_window().expect("the window Find and Replace does not float")
    }

    /// Returns the window that floats, activated as the operating system does, or `None` when there is none.
    pub(crate) fn floating_window(&mut self) -> Option<VisualTestContext> {
        let main_window = self.main.update(|window, _| window.window_handle());
        let handle = self.shell.context.windows().into_iter().find(|handle| *handle != main_window)?;
        let mut floating = VisualTestContext::from_window(handle, &self.shell.context);
        floating.update(|window, _| window.activate_window());
        floating.run_until_parked();
        Some(floating)
    }

    /// Returns whether the tool window `id` is open.
    pub(crate) fn is_open(&self, id: ToolWindowId) -> bool {
        value_at(&self.tool_window(id), "/isOpen") == true
    }

    /// Returns the title of the tool window `id`.
    pub(crate) fn title_of(&self, id: ToolWindowId) -> String {
        value_at(&self.tool_window(id), "/title").as_str().unwrap_or_default().to_owned()
    }

    /// Returns where the window "Find and Replace" floats, or null when it does not.
    pub(crate) fn floating_bounds(&self) -> Value {
        let docking = self.shell.state("shell.docking");
        let floating = value_at(&docking, "/layout/floating").as_array().cloned().unwrap_or_default();
        let holds_window = |group: &&Value| value_at(group, "/group/openWindows").as_array().is_some_and(|all| all.iter().any(|id| id == FIND_WINDOW.as_str()));
        floating.iter().find(holds_window).map_or(Value::Null, |group| value_at(group, "/bounds").clone())
    }

    /// Returns the open tabs of the docked group that the tool window `id` is in, from left to right.
    pub(crate) fn tabs_beside(&self, id: ToolWindowId) -> Vec<String> {
        let docking = self.shell.state("shell.docking");
        let mut nodes = vec![value_at(&docking, "/layout/docked").clone()];
        while let Some(node) = nodes.pop() {
            let tabs: Vec<String> = value_at(&node, "/openWindows").as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
            if tabs.iter().any(|tab| tab == id.as_str()) {
                return tabs;
            }
            nodes.extend(value_at(&node, "/children").as_array().into_iter().flatten().map(|child| value_at(child, "/node").clone()));
        }
        Vec::new()
    }

    /// Returns the field `field` of the state of the window "Find and Replace".
    pub(crate) fn find_window(&self, field: &str) -> Value {
        self.shell.state(WINDOW).get(field).cloned().unwrap_or_default()
    }

    /// Returns the control `id` of the window "Find and Replace", or null when it has none.
    pub(crate) fn control(&self, id: &str) -> Value {
        self.find_window("controls").as_array().and_then(|all| all.iter().find(|control| value_at(control, "/id") == id)).cloned().unwrap_or_default()
    }

    /// Returns the field `field` of the state of the results' window.
    pub(crate) fn results_window(&self, field: &str) -> Value {
        self.shell.state(RESULTS_WINDOW).get(field).cloned().unwrap_or_default()
    }

    /// Returns the windows with results that are open.
    pub(crate) fn results_windows(&self) -> Vec<Value> {
        value_at(&self.shell.state(RESULTS_WINDOWS), "/windows").as_array().cloned().unwrap_or_default()
    }

    /// Returns the title of each window with results and whether it is kept.
    pub(crate) fn titles(&self) -> Vec<(String, bool)> {
        let windows = self.results_windows();
        windows.iter().map(|window| (value_at(window, "/title").as_str().unwrap_or_default().to_owned(), value_at(window, "/isKept") == true)).collect()
    }

    /// Returns the tool window of the window with results that has the number `window`.
    ///
    /// # Panics
    ///
    /// Panics when there is none, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a window that is not open must fail the test that looks for it")]
    pub(crate) fn results_tool_window(&self, window: u64) -> ToolWindowId {
        let windows = self.results_windows();
        let found = windows.iter().find(|listed| value_at(listed, "/window") == window).and_then(|listed| value_at(listed, "/toolWindow").as_str());
        ToolWindowId::new(selector(found.expect("the window is not open").to_owned()))
    }

    /// Shows the window with results that has the number `window`.
    pub(crate) fn show_results(&self, window: u64) -> CommandOutcome {
        self.shell.run(SHOW_RESULTS, &[("window", &window.to_string())])
    }

    /// Returns the rows of the results' window that are on the screen.
    pub(crate) fn rows(&self) -> Vec<Value> {
        self.results_window("rows").as_array().cloned().unwrap_or_default()
    }

    /// Returns the results on the screen from top to bottom, each as its file and its line, such as `Cart.cs:3`.
    pub(crate) fn shown(&self) -> Vec<String> {
        let cell = |row: &Value, name: &str| value_at(row, name).as_str().unwrap_or_default().to_owned();
        let rows = self.rows();
        rows.iter().filter(|row| value_at(row, "/kind") == "result").map(|row| format!("{}:{}", cell(row, "/file"), cell(row, "/line"))).collect()
    }

    /// Returns the debug selector of the row of the result at `position` among the results on the screen.
    ///
    /// # Panics
    ///
    /// Panics when it is not on the screen, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a row that is not on the screen must fail the test that looks for it")]
    pub(crate) fn result_row(&self, position: usize) -> &'static str {
        let rows = self.rows();
        let mut results = rows.iter().enumerate().filter(|(_, row)| value_at(row, "/kind") == "result");
        let (index, _) = results.nth(position).expect("the result is not on the screen");
        row_selector(index)
    }

    /// Returns whether the active document has the focus of the main window.
    pub(crate) fn is_document_focused(&mut self) -> bool {
        let documents = self.shell.documents.clone();
        self.main.update(|window, app| documents.read(app).active().is_some_and(|entry| entry.focus_handle().is_focused(window)))
    }

    /// Returns what the docking state says of the tool window `id`.
    fn tool_window(&self, id: ToolWindowId) -> Value {
        let docking = self.shell.state("shell.docking");
        let windows = value_at(&docking, "/toolWindows").as_array().cloned().unwrap_or_default();
        windows.into_iter().find(|window| value_at(window, "/id") == id.as_str()).unwrap_or_default()
    }
}

/// Returns `text` as a debug selector, which gpui only takes when it lives as long as the program.
pub(crate) fn selector(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

/// Returns the debug selector of the row `index` of the results' window, counted from 0 at the top of the list, groups included.
pub(crate) fn row_selector(index: usize) -> &'static str {
    selector(format!("find-results-row-{index}"))
}

/// Returns the debug selector of the button that runs `command`, in either window.
pub(crate) fn button(command: &str) -> &'static str {
    selector(format!("{command}-button"))
}

/// Returns the debug selector of the check box `id`.
pub(crate) fn check_box(id: &str) -> &'static str {
    selector(format!("find-window-check-box-{id}"))
}

/// Returns the debug selector of the row `index` of the list that is open in the window "Find and Replace".
pub(crate) fn list_row(index: usize) -> &'static str {
    selector(format!("find-window-list-row-{index}"))
}

/// Returns the debug selector of the row `index` of the list that a drop-down box of the results' toolbar has open.
pub(crate) fn choice_row(index: usize) -> &'static str {
    selector(format!("menu-choice-{index}"))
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

/// Clicks the middle of the element with the debug selector `selector` for the `click_count`th time in a row.
fn press_on(window: &mut VisualTestContext, selector: &'static str, click_count: usize) {
    let position = bounds_of(window, selector).center();
    let (button, modifiers) = (MouseButton::Left, Modifiers::none());
    window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
    window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
    window.run_until_parked();
}

/// Clicks the middle of the element with the debug selector `selector`.
pub(crate) fn click(window: &mut VisualTestContext, selector: &'static str) {
    press_on(window, selector, 1);
}

/// Clicks the middle of the element with the debug selector `selector` while the key is held that adds a row to the selected ones.
pub(crate) fn click_to_add(window: &mut VisualTestContext, selector: &'static str) {
    let position = bounds_of(window, selector).center();
    let modifiers = window.update(|_, app| Modifiers::secondary_key(app));
    window.simulate_click(position, modifiers);
    window.run_until_parked();
}

/// Clicks the middle of the element with the debug selector `selector` and lets nothing else happen between pressing and releasing the button, so that what
/// runs in the background still runs when the click arrives.
pub(crate) fn click_at_once(window: &mut VisualTestContext, selector: &'static str) {
    let position = bounds_of(window, selector).center();
    let (button, modifiers, click_count) = (MouseButton::Left, Modifiers::none(), 1);
    let pressed = MouseDownEvent { button, position, modifiers, click_count, first_mouse: false }.to_platform_input();
    let released = MouseUpEvent { button, position, modifiers, click_count }.to_platform_input();
    window.update(|clicked, app| {
        clicked.dispatch_event(pressed, app);
        clicked.dispatch_event(released, app);
    });
}

/// Double-clicks the middle of the element with the debug selector `selector`.
pub(crate) fn double_click(window: &mut VisualTestContext, selector: &'static str) {
    press_on(window, selector, 1);
    press_on(window, selector, 2);
}

/// Presses `keys` one after the other, and lets what they started settle.
pub(crate) fn press(window: &mut VisualTestContext, keys: &str) {
    window.simulate_keystrokes(keys);
    window.run_until_parked();
}

/// Types `text` where the focus is.
pub(crate) fn type_text(window: &mut VisualTestContext, text: &str) {
    window.simulate_input(text);
    window.run_until_parked();
}
