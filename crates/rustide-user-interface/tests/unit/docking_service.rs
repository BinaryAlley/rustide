//! Unit tests for [`DockingService`].

use gpui::{App, AppContext as _, Context, FocusHandle, Focusable, IntoElement, Render, TestAppContext, Window, div};

use crate::{DockSide, DockingError, DockingService, FloatingBounds, ToolWindowEntry, ToolWindowId, tool_window};

/// The tool window that floats.
const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// The tool window the user works in.
const FILES: ToolWindowId = ToolWindowId::new("files");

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

/// Covers BUILD-052 for a floating window that opens: it is in front of the others only when the user asked for it.
#[test]
fn takes_focus_when_opened_when_a_floating_window_opens_should_be_so_only_when_the_user_asked_for_it() {
    let cases: [(&str, &DockingAction, bool); 2] = [
        ("shown by the user", &|service, context| service.show(OUTPUT, context), true),
        ("brought forward", &|service, context| service.bring_forward(OUTPUT, context), false),
    ];
    for (name, action, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        let docking = context.update(|app| {
            let docking = app.new(|_| DockingService::new(0.25));
            for (id, side) in [(FILES, DockSide::Right), (OUTPUT, DockSide::Bottom)] {
                let view = app.new(|view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
                let entry = ToolWindowEntry::new(id.as_str(), &view, app);
                docking.update(app, |service, docking_context| service.register(id, tool_window(entry, side), docking_context));
            }
            docking
        });
        let bounds = FloatingBounds { x: 10.0, y: 10.0, width: 300.0, height: 200.0 };

        // Act
        let result = context.update(|app| {
            docking.update(app, |service, docking_context| {
                service.float(OUTPUT, bounds, docking_context)?;
                service.close(OUTPUT, docking_context)?;
                service.show(FILES, docking_context)?;
                action(service, docking_context)
            })
        });

        // Assert
        let takes_focus = context.read(|app| {
            let service = docking.read(app);
            service.layout().group_of(OUTPUT).map(|group| service.takes_focus_when_opened(group.id))
        });
        assert_eq!(result, Ok(()), "{name}");
        assert_eq!(takes_focus, Some(expected), "{name}");
    }
}
