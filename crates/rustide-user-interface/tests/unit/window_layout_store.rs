//! Unit tests for [`WindowLayoutStore`], for what depends on how long reading the file takes.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::Duration,
};

use gpui::{App, AppContext as _, Context, DisplayId, Entity, FocusHandle, Focusable, IntoElement, Render, Task, TestAppContext, Window, div, px, size};
use rustide_commands::CommandId;
use rustide_workspace::WindowLayoutFile;
use serde_json::{Value, json};

use super::{MAIN_WINDOW, READING_PATIENCE, StoredLayout, WRITE_DELAY, WindowLayoutStore, keeps_places, tool_windows_section};
use crate::{
    DockSide, DockingService, FloatingBounds, FloatingHost, ToolWindowArrangement, ToolWindowEntry, ToolWindowId, shown_toolbars::ShownToolbars,
    stored_main_window::StoredMainWindow, stored_tool_windows::StoredToolWindows, stored_toolbars::StoredToolbars, tool_window, window_placing::Placing,
};

/// The tool window of the tests.
const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

/// What the user does before the file was read.
type Change = fn(&mut App);

/// A case with a kept toolbar: its name, the change, whether the file is read too late, the toolbars that are hidden then, and those that are written.
type ToolbarCase<'case> = (&'case str, Option<Change>, bool, &'case [CommandId], Value);

/// A tool window with nothing in it.
struct BlankToolWindow {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for BlankToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for BlankToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

/// Returns tool windows with the explorer docked at the right, and a store that follows them and whose file in `folder` is never read to its end.
fn endlessly_reading(folder: &Path, context: &TestAppContext) -> (Entity<DockingService>, Entity<WindowLayoutStore>) {
    context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        let view = app.new(|view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
        let registered = tool_window(ToolWindowEntry::new("Explorer", &view, app), DockSide::Right);
        docking.update(app, |service, docking_context| service.register(EXPLORER, registered, docking_context));
        let store = app.new(|store_context| {
            let mut store = WindowLayoutStore::new(WindowLayoutFile::new(folder), store_context);
            store.reading = Some(Task::ready(()));
            store.follow(&docking, store_context);
            store
        });
        (docking, store)
    })
}

/// Returns a stored layout with the explorer at the left.
fn at_the_left() -> Result<StoredLayout, String> {
    let group = json!({ "kind": "group", "windows": ["explorer"] });
    let children = json!([{ "share": 0.5, "node": group }, { "share": 0.5, "node": { "kind": "documents" } }]);
    let tool_windows = StoredToolWindows::read(&json!({ "docked": { "kind": "split", "axis": "row", "children": children } }))?;
    Ok(StoredLayout { tool_windows: Some(tool_windows), ..StoredLayout::default() })
}

/// Returns the side that the explorer is docked at.
fn side(docking: &Entity<DockingService>, context: &TestAppContext) -> Option<DockSide> {
    context.read(|app| docking.read(app).layout().group_of(EXPLORER).map(|group| docking.read(app).layout().auto_hide_side(group.id)))
}

/// Covers DOCK-054: the window waits for half a second at most. What is read after that stays for the next start, unless the user changes something.
#[test]
fn loaded_when_reading_takes_too_long_should_end_and_leave_the_default_layout() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = TestAppContext::single();
    let (docking, store) = endlessly_reading(folder.path(), &context);
    let path = folder.path().join("window-layout.json");

    // Act
    let loaded = context.update(|app| store.update(app, WindowLayoutStore::loaded));

    // Assert
    context.run_until_parked();
    let is_ready_at_once = loaded.is_ready();
    context.executor().advance_clock(READING_PATIENCE);
    context.run_until_parked();
    assert_eq!((is_ready_at_once, loaded.is_ready()), (false, true));
    let stored = at_the_left().expect("the layout can be");
    context.update(|app| store.update(app, |layout, store_context| layout.take_over(stored, store_context)));
    context.executor().advance_clock(WRITE_DELAY);
    context.run_until_parked();
    assert_eq!(side(&docking, &context), Some(DockSide::Right));
    assert!(!path.exists(), "nothing was changed");
    context.update(|app| docking.update(app, |service, docking_context| service.close(EXPLORER, docking_context))).expect("the explorer is there");
    context.executor().advance_clock(WRITE_DELAY);
    context.run_until_parked();
    let file: Value = fs::read(&path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    assert_eq!(file.pointer("/toolWindows/closed"), Some(&json!(["explorer"])));
}

/// Covers DOCK-054: what was changed and taken back before the file was read is no change, even if it was written meanwhile. The stored layout is in force
/// then, and in the file again.
#[test]
fn take_over_when_a_change_was_written_and_taken_back_should_use_and_write_the_stored_layout() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = TestAppContext::single();
    let (docking, store) = endlessly_reading(folder.path(), &context);
    let hide_or_pin = || {
        let toggled = context.update(|app| docking.update(app, |service, docking_context| service.toggle_auto_hide(EXPLORER, docking_context)));
        context.run_until_parked();
        toggled
    };
    let toggled = (hide_or_pin(), context.executor().advance_clock(WRITE_DELAY), context.run_until_parked(), hide_or_pin());
    let stored = at_the_left().expect("the layout can be");

    // Act
    context.update(|app| store.update(app, |layout, store_context| layout.take_over(stored, store_context)));

    // Assert
    context.executor().advance_clock(WRITE_DELAY);
    context.run_until_parked();
    let file: Value = fs::read(folder.path().join("window-layout.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    assert_eq!((toggled.0, toggled.3), (Ok(()), Ok(())));
    assert_eq!(side(&docking, &context), Some(DockSide::Left));
    assert_eq!(file.pointer("/toolWindows/docked/children/0/node/windows"), Some(&json!(["explorer"])));
}

/// Covers DOCK-064 with DOCK-054: while the file is still being read, nobody knows which arrangements are in it, so none is written that would replace them.
/// Once it was read, the ones that it has are kept, and the one that is in use already replaces its own.
#[test]
fn take_over_when_an_arrangement_was_used_before_should_write_it_beside_the_stored_ones() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let context = TestAppContext::single();
    let (docking, store) = endlessly_reading(folder.path(), &context);
    let debugging = ToolWindowArrangement { name: "debugging", opens: &[] };
    let closed = context.update(|app| {
        docking.update(app, |service, docking_context| {
            service.use_arrangement(debugging, docking_context);
            service.close(EXPLORER, docking_context)
        })
    });
    let file =
        || -> Value { fs::read(folder.path().join("window-layout.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default() };
    let pass = || {
        context.run_until_parked();
        context.executor().advance_clock(WRITE_DELAY);
        context.run_until_parked();
    };
    pass();
    let before = file();

    // Act
    let [comparing, stale] = [at_the_left(), at_the_left()].map(|stored| stored.ok().and_then(|layout| layout.tool_windows).expect("the layout can be"));
    let arrangements = BTreeMap::from([("comparing".to_owned(), comparing), ("debugging".to_owned(), stale)]);
    let stored = StoredLayout { arrangements, ..StoredLayout::default() };
    context.update(|app| store.update(app, |layout, store_context| layout.take_over(stored, store_context)));
    pass();

    // Assert
    let after = file();
    assert_eq!((closed, before.get("toolWindowArrangements")), (Ok(()), None), "{before}");
    assert_eq!(after.pointer("/toolWindowArrangements/debugging/closed"), Some(&json!(["explorer"])), "{after}");
    assert_eq!(after.pointer("/toolWindowArrangements/comparing/docked/children/0/node/windows"), Some(&json!(["explorer"])), "{after}");
    assert_eq!(after.get("toolWindows"), None, "the usual one has not changed");
}

/// Covers MAINWIN-051 with DOCK-054: the main window opens where it was if that was read in time, and as at the first start otherwise.
#[test]
fn main_window_opening_when_the_file_is_read_in_time_or_not_should_be_known_only_in_time() {
    for is_in_time in [true, false] {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let context = TestAppContext::single();
        let (_docking, store) = endlessly_reading(folder.path(), &context);
        let loaded = context.update(|app| store.update(app, WindowLayoutStore::loaded));
        if !is_in_time {
            context.executor().advance_clock(READING_PATIENCE);
        }
        context.run_until_parked();
        let main_window = StoredMainWindow::read(&json!({ "x": 100, "y": 60, "width": 900, "height": 700 })).expect("the place can be");

        // Act
        let stored = StoredLayout { main_window: Some(main_window), ..StoredLayout::default() };
        context.update(|app| store.update(app, |layout, store_context| layout.take_over(stored, store_context)));

        // Assert
        context.run_until_parked();
        assert!(loaded.is_ready());
        assert_eq!(context.read(|app| store.read(app).main_window_opening(app)).is_some(), is_in_time);
    }
}

/// Covers MAINWIN-051 with DOCK-051: while the user has not moved the main window, it keeps the place that it had, whatever happens to the monitors or while it
/// is put at its place.
#[test]
fn follow_main_window_when_the_user_has_not_moved_it_should_keep_the_stored_place() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let mut context = TestAppContext::single();
    let (_docking, store) = endlessly_reading(folder.path(), &context);
    let stored_place = json!({ "x": 9000, "y": 60, "width": 900, "height": 700, "monitor": "gone", "isMaximized": false });
    let stored = StoredLayout { main_window: StoredMainWindow::read(&stored_place).ok(), ..StoredLayout::default() };
    context.update(|app| store.update(app, |layout, store_context| layout.take_over(stored, store_context)));
    let window = context.add_window(|_, view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
    let with_window = |step: &dyn Fn(&mut WindowLayoutStore, &mut Window, &mut Context<'_, WindowLayoutStore>)| {
        let done = window.update(&mut context.clone(), |_, shown, app| store.update(app, |layout, store_context| step(layout, shown, store_context)));
        done.expect("the window is open");
        context.run_until_parked();
    };
    let kept = || context.read(|app| store.read(app).sections.get(MAIN_WINDOW).map(|section| section.current.clone())).unwrap_or_default();
    with_window(&|layout, shown, store_context| layout.follow_main_window(shown, shown.window_bounds(), store_context));
    let change_monitor = |milliseconds| {
        context.simulate_display_refresh_interval_change(DisplayId::new(1), Some(Duration::from_millis(milliseconds)));
        context.run_until_parked();
    };

    // Act
    change_monitor(7);
    with_window(&|layout, shown, _| layout.main_window_placed(Placing::Begins, shown));
    context.simulate_window_resize(window.into(), size(px(800.0), px(600.0)));
    with_window(&|layout, shown, _| layout.main_window_placed(Placing::Ended, shown));
    change_monitor(9);
    let untouched = kept();
    context.simulate_window_resize(window.into(), size(px(810.0), px(610.0)));
    context.run_until_parked();

    // Assert
    assert_eq!(untouched, stored_place);
    assert_eq!((&kept()["width"], &kept()["height"]), (&json!(810), &json!(610)));
    assert_ne!(kept()["monitor"], json!("gone"));
}

/// Covers DOCK-051 and DOCK-070: where a program cannot choose places, the place of a floating window is only kept when it is one inside the main window.
#[test]
fn tool_windows_section_when_places_cannot_be_chosen_should_keep_those_inside_the_main_window() {
    for (host, expected) in [(FloatingHost::MainWindow, Some(json!(40))), (FloatingHost::OwnWindow, None)] {
        // Arrange
        let context = TestAppContext::single();
        let docking = context.update(|app| {
            let docking = app.new(|_| DockingService::new(0.25).with_floating_host(host));
            let view = app.new(|view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
            let registered = tool_window(ToolWindowEntry::new("Explorer", &view, app), DockSide::Right);
            docking.update(app, |service, docking_context| service.register(EXPLORER, registered, docking_context));
            docking
        });
        let bounds = FloatingBounds { x: 40.0, y: 50.0, width: 300.0, height: 200.0 };
        context.update(|app| docking.update(app, |service, docking_context| service.float(EXPLORER, bounds, docking_context))).expect("the explorer is there");

        // Act
        let section = context.read(|app| tool_windows_section(&docking, false, app));
        let is_place_kept = context.read(|app| keeps_places(docking.read(app), false));

        // Assert
        assert_eq!(section.pointer("/floating/0/x").cloned(), expected, "{host:?}");
        assert_eq!(section.pointer("/floating/0/width"), Some(&json!(300)), "{host:?}");
        assert_eq!(is_place_kept, expected.is_some(), "{host:?}: what the arrangements of features go by");
    }
}

/// Covers MENUBAR-054 with DOCK-054: what the user does with the toolbars before the file was read counts, also a reset or a change that was taken back, and is
/// written. Without a change the stored toolbars are in force, unless they come too late, and nothing is written.
#[test]
fn take_over_when_toolbars_were_kept_should_use_them_unless_the_user_changed_something_or_it_is_too_late() {
    let (standard, debug) = (CommandId::new("view.toolbar-standard"), CommandId::new("view.toolbar-debug"));
    let hide: Change = |app| ShownToolbars::toggle(app, CommandId::new("view.toolbar-debug"));
    let hide_and_show: Change = |app| (0..2).for_each(|_| ShownToolbars::toggle(app, CommandId::new("view.toolbar-debug")));
    let cases: [ToolbarCase<'_>; 5] = [
        ("untouched", None, false, &[standard], Value::Null),
        ("too late", None, true, &[], Value::Null),
        ("another one is hidden", Some(hide), false, &[debug], json!([debug.as_str()])),
        ("a change is taken back", Some(hide_and_show), false, &[], json!([])),
        ("reset", Some(ShownToolbars::show_all), false, &[], json!([])),
    ];

    for (case, change, is_too_late, hidden, written) in cases {
        // Arrange
        let folder = tempfile::tempdir().expect("a temporary folder can be created");
        let context = TestAppContext::single();
        let (_docking, store) = endlessly_reading(folder.path(), &context);
        let _loaded = context.update(|app| store.update(app, WindowLayoutStore::loaded));
        if is_too_late {
            context.executor().advance_clock(READING_PATIENCE);
            context.run_until_parked();
        }
        if let Some(change) = change {
            context.update(change);
            context.run_until_parked();
        }
        let toolbars = StoredToolbars::read(&json!({ "hidden": [standard.as_str()] })).expect("the toolbars can be");

        // Act
        let stored = StoredLayout { toolbars: Some(toolbars), ..StoredLayout::default() };
        context.update(|app| store.update(app, |layout, store_context| layout.take_over(stored, store_context)));

        // Assert
        context.executor().advance_clock(WRITE_DELAY);
        context.run_until_parked();
        let file: Value = fs::read(folder.path().join("window-layout.json")).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
        let expected: BTreeSet<String> = hidden.iter().map(|id| id.as_str().to_owned()).collect();
        assert_eq!(context.read(ShownToolbars::hidden), expected, "case: {case}");
        assert_eq!(file.pointer("/toolbars/hidden").cloned().unwrap_or_default(), written, "case: {case}");
    }
}
