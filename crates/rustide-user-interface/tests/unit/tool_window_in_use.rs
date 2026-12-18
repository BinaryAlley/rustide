//! Unit tests for [`ToolWindowInUse`].

use std::{cell::Cell, rc::Rc};

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, TestAppContext, Window, div};

use crate::{DockSide, DockingError, DockingService, ToolWindowEntry, ToolWindowId, tool_window, tool_window_in_use::ToolWindowInUse};

/// A tool window that can be hidden or closed.
const FILES: ToolWindowId = ToolWindowId::new("files");

/// Another tool window.
const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// Something done with the tool windows.
type DockingAction = dyn Fn(&mut DockingService, &mut Context<'_, DockingService>) -> Result<(), DockingError>;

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

/// Returns a docking service with both tool windows registered.
fn docking(context: &TestAppContext) -> Entity<DockingService> {
    context.update(|app| {
        let docking = app.new(|_| DockingService::new(0.25));
        for (id, side) in [(FILES, DockSide::Right), (OUTPUT, DockSide::Bottom)] {
            let view = app.new(|view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
            let entry = ToolWindowEntry::new(id.as_str(), &view, app);
            docking.update(app, |service, docking_context| service.register(id, tool_window(entry, side), docking_context));
        }
        docking
    })
}

#[test]
fn enter_when_the_tool_window_is_in_use_already_should_not_notify_again() {
    // Arrange
    let context = TestAppContext::single();
    let notifications = Rc::new(Cell::new(0));
    let counter = Rc::clone(&notifications);
    context.update(|app| app.observe_global::<ToolWindowInUse>(move |_| counter.set(counter.get() + 1)).detach());

    // Act
    context.update(|app| ToolWindowInUse::enter(app, FILES));
    context.update(|app| ToolWindowInUse::enter(app, FILES));

    // Assert
    assert_eq!(context.read(ToolWindowInUse::current), Some(FILES));
    assert_eq!(notifications.get(), 1);
}

#[test]
fn leave_tool_window_when_another_tool_window_is_in_use_should_change_nothing() {
    // Arrange
    let context = TestAppContext::single();
    context.update(|app| ToolWindowInUse::enter(app, FILES));

    // Act
    context.update(|app| ToolWindowInUse::leave_tool_window(app, OUTPUT));
    let after_other = context.read(ToolWindowInUse::current);
    context.update(|app| ToolWindowInUse::leave_tool_window(app, FILES));

    // Assert
    assert_eq!(after_other, Some(FILES));
    assert_eq!(context.read(ToolWindowInUse::current), None);
}

/// Covers FILECMD-020: a tool window that is closed or hidden along the edge is no longer where the user works; one that is
/// shown, pinned back or docked is.
#[test]
fn current_when_tool_windows_are_shown_hidden_and_closed_should_follow_the_one_that_takes_the_focus() {
    // Arrange
    let context = TestAppContext::single();
    let docking = docking(&context);
    let run = |action: &DockingAction| {
        let outcome = context.update(|app| docking.update(app, |service, docking_context| action(service, docking_context)));
        (outcome, context.read(ToolWindowInUse::current))
    };

    // Act
    let shown = run(&|service, docking_context| service.show(FILES, docking_context));
    let other_closed = run(&|service, docking_context| service.close(OUTPUT, docking_context));
    let hidden = run(&|service, docking_context| service.toggle_auto_hide(FILES, docking_context));
    let slid_out = run(&|service, docking_context| service.show(FILES, docking_context));
    let closed = run(&|service, docking_context| service.close(FILES, docking_context));

    // Assert
    assert_eq!(shown, (Ok(()), Some(FILES)));
    assert_eq!(other_closed, (Ok(()), Some(FILES)));
    assert_eq!(hidden, (Ok(()), None));
    assert_eq!(slid_out, (Ok(()), Some(FILES)));
    assert_eq!(closed, (Ok(()), None));
}
