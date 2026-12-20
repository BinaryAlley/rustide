//! Unit tests for [`WindowLayoutStore`], for what depends on how long reading the file takes.

use std::{fs, path::Path};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, Task, TestAppContext, Window, div};
use rustide_workspace::WindowLayoutFile;
use serde_json::{Value, json};

use super::{READING_PATIENCE, StoredLayout, WRITE_DELAY, WindowLayoutStore};
use crate::{DockSide, DockingService, ToolWindowEntry, ToolWindowId, stored_tool_windows::StoredToolWindows, tool_window};

/// The tool window of the tests.
const EXPLORER: ToolWindowId = ToolWindowId::new("explorer");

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
    Ok(StoredLayout { tool_windows: Some(tool_windows) })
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
