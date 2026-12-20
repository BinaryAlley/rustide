//! Integration tests for where the real tool windows are when the desktop app starts again (DOCK-035, DOCK-049 to DOCK-054).

use std::{cell::RefCell, fs, io, path::Path, rc::Rc, time::Duration};

use gpui::TestAppContext;
use rustide::{Workbench, main_window_bounds, start_desktop};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, MainWindow, StateRegistry, WindowLayout, exit_rustide};
use serde_json::{Value, json};

use crate::workbench::git_that_reads_nothing;

/// The file that the layout is kept in.
const FILE: &str = "window-layout.json";

/// Longer than it takes until a change is written.
const LONG_ENOUGH: Duration = Duration::from_secs(5);

/// Starts the desktop app with the layout in `folder`, as the program does. The window is not open yet.
///
/// # Errors
///
/// Returns why it could not be started.
fn start(context: &TestAppContext, folder: &Path) -> Result<Workbench, String> {
    let started = context.update(|app| {
        WindowLayout::start(app, Some(folder.to_path_buf()));
        let bounds = main_window_bounds(app, false);
        start_desktop(app, None, &folder.join("endpoint.json"), bounds, git_that_reads_nothing())
    });
    started.map_err(|error| error.to_string())
}

/// Runs the command `id` with `arguments`, and lets what it changes be written.
fn run(context: &TestAppContext, id: &'static str, arguments: &[(&'static str, &str)]) -> CommandOutcome {
    let all = arguments.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
    let outcome = context.update(|app| CommandDispatcher::run(CommandId::new(id), &all, app));
    context.run_until_parked();
    context.executor().advance_clock(LONG_ENOUGH);
    context.run_until_parked();
    outcome
}

/// Writes a layout in `folder` with the Solution Explorer at the left and Find and Replace floating at 300 and 200.
///
/// # Errors
///
/// Returns why it could not be written.
fn write_layout(folder: &Path) -> io::Result<()> {
    let explorer = json!({ "kind": "group", "windows": ["solution-explorer"], "selected": "solution-explorer" });
    let children = json!([{ "share": 0.3, "node": explorer }, { "share": 0.7, "node": { "kind": "documents" } }]);
    let finder = json!({ "windows": ["find-in-files"], "selected": "find-in-files", "x": 300, "y": 200, "width": 600, "height": 580 });
    let tool_windows = json!({ "docked": { "kind": "split", "axis": "row", "children": children }, "floating": [finder] });
    fs::write(folder.join(FILE), json!({ "format": 1, "toolWindows": tool_windows }).to_string())
}

/// Returns the names of the tool windows that float and can be seen, in the state `docking` that automation reads.
fn floating(docking: &Value) -> Vec<String> {
    let groups = docking.pointer("/layout/floating").and_then(Value::as_array).into_iter().flatten();
    groups.filter_map(|group| group.pointer("/group/shownWindow")?.as_str().map(str::to_owned)).collect()
}

/// Covers DOCK-054: the window never shows another layout first, and the floating window opens with it.
#[test]
fn start_desktop_when_a_layout_was_kept_should_open_the_main_window_with_it() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    write_layout(folder.path()).expect("the layout can be written");
    let context = TestAppContext::single();
    let seen: Rc<RefCell<Vec<Value>>> = Rc::default();
    let first_seen = Rc::clone(&seen);
    let _subscription = context.update(|app| {
        app.observe_new::<MainWindow>(move |_, _, window_context| first_seen.borrow_mut().extend(StateRegistry::read(window_context, "shell.docking")))
    });

    // Act
    let workbench = start(&context, folder.path()).expect("the desktop starts");

    // Assert
    context.run_until_parked();
    let at_first = seen.borrow().first().cloned().unwrap_or_default();
    let axis = at_first.pointer("/layout/docked/children/0/node/windows").cloned();
    assert_eq!(floating(&at_first), ["find-in-files"], "{at_first}");
    assert!(axis.is_some_and(|windows| windows.to_string().contains("solution-explorer")), "{at_first}");
    assert_eq!(context.windows().len(), 2, "the main window and Find and Replace");
    assert_eq!(context.read(|app| workbench.docking.read(app).slid_out()), None);
}

/// Covers DOCK-035 and DOCK-049 with the usual case: Find and Replace is moved and closed, Rustide ends, and its command opens it at its place.
#[test]
fn start_desktop_when_find_and_replace_was_moved_and_closed_should_have_it_at_its_place() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let first = TestAppContext::single();
    start(&first, folder.path()).expect("the desktop starts");
    first.run_until_parked();
    run(&first, "edit.find-in-files", &[]);
    let place = [("toolWindow", "find-in-files"), ("x", "310"), ("y", "120"), ("width", "620"), ("height", "600")];
    let floated = run(&first, "window.float", &place);
    run(&first, "window.close-tool-window", &[("toolWindow", "find-in-files")]);
    first.update(exit_rustide);
    first.run_until_parked();

    // Act
    let second = TestAppContext::single();
    start(&second, folder.path()).expect("the desktop starts");

    // Assert
    second.run_until_parked();
    let count_at_first = second.windows().len();
    run(&second, "edit.find-in-files", &[]);
    let docking = second.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default();
    assert_eq!(floated, CommandOutcome::Completed);
    assert_eq!((count_at_first, second.windows().len()), (1, 2));
    assert_eq!(floating(&docking), ["find-in-files"], "{docking}");
    assert_eq!(docking.pointer("/layout/floating/0/bounds"), Some(&json!({ "x": 310.0, "y": 120.0, "width": 620.0, "height": 600.0 })));
}
