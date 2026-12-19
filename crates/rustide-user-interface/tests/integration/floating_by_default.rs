//! Integration tests for tool windows that float by default, [`DefaultPlace::Floating`] (DOCK-023, DOCK-036, FINDFILES-001).

use gpui::{App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, Render, TestAppContext, Window, div};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome};
use rustide_user_interface::{
    CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DefaultPlace, DockTarget, DockingService, FLOAT, FloatingBounds, GroupPosition, RESET_WINDOW_LAYOUT,
    SHOW_TOOL_WINDOW, ToolWindowEntry, ToolWindowId, register_tool_window, tool_window,
};

use crate::docking::{EXPLORER, OUTPUT, docked_tool_windows, run_for};

/// The tool window that floats by default.
const FINDER: ToolWindowId = ToolWindowId::new("finder");

/// The size it floats with.
const SIZE: (u32, u32) = (538, 569);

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

/// The explorer and the output, docked, and the finder, which floats by default and docks beside the explorer.
struct FinderShell {
    /// The application.
    context: TestAppContext,
    /// The tool windows.
    docking: Entity<DockingService>,
}

impl FinderShell {
    /// Registers the tool windows. The finder goes beside `dock_beside` when it is docked.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when one of their commands is already registered.
    fn new(dock_beside: ToolWindowId) -> Result<Self, CommandError> {
        let context = TestAppContext::single();
        let docking = docked_tool_windows(&context)?;
        context.update(|app| {
            let view = app.new(|view_context| BlankToolWindow { focus_handle: view_context.focus_handle() });
            let entry = ToolWindowEntry::new("Finder", &view, app);
            let place = DefaultPlace::Floating { width: SIZE.0, height: SIZE.1, dock_beside };
            register_tool_window(app, &docking, FINDER, tool_window(entry, place), Command::new(CommandId::new("test.show-finder"), "Finder"))
        })?;
        Ok(Self { context, docking })
    }

    /// Runs `command` for the finder.
    fn run(&self, command: CommandId) -> CommandOutcome {
        run_for(&self.context, command, FINDER)
    }

    /// Runs Reset Window Layout.
    fn reset(&self) -> CommandOutcome {
        self.context.update(|app| CommandDispatcher::run(RESET_WINDOW_LAYOUT, &CommandArguments::default(), app))
    }

    /// Returns whether the tool window `id` is open.
    fn is_open(&self, id: ToolWindowId) -> bool {
        self.context.read(|app| self.docking.read(app).layout().is_open(id))
    }

    /// Returns where the finder floats, or `None` when it does not.
    fn bounds(&self) -> Option<FloatingBounds> {
        self.context.read(|app| {
            let layout = self.docking.read(app).layout();
            layout.floating().iter().find(|floating| floating.group.windows.contains(&FINDER) && layout.is_open(FINDER)).map(|floating| floating.bounds)
        })
    }

    /// Returns the tabs of the group of the tool window `id`, with the one that the group shows.
    fn group_of(&self, id: ToolWindowId) -> (Vec<ToolWindowId>, Option<ToolWindowId>) {
        self.context.read(|app| {
            let layout = self.docking.read(app).layout();
            layout.group_of(id).map_or_default(|group| (layout.open_windows(group), layout.shown_window(group)))
        })
    }
}

/// Returns the width and the height of `bounds`.
fn size_of(bounds: Option<FloatingBounds>) -> Option<(f32, f32)> {
    bounds.map(|floating| (floating.width, floating.height))
}

/// Covers FINDFILES-001: the window is closed until the user wants it, and then floats with its size. Showing it again opens no second one.
#[test]
fn show_when_the_window_floats_by_default_should_open_it_in_a_window_of_its_own() {
    // Arrange
    let shell = FinderShell::new(EXPLORER).expect("the commands are new");
    let at_first = (shell.is_open(FINDER), shell.bounds());

    // Act
    let outcome = shell.run(SHOW_TOOL_WINDOW);
    let shown = shell.bounds();
    shell.run(SHOW_TOOL_WINDOW);

    // Assert
    assert_eq!(at_first, (false, None));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(size_of(shown), Some((538.0, 569.0)));
    assert_eq!(shell.bounds(), shown);
    assert_eq!(shell.context.read(|app| shell.docking.read(app).layout().floating().len()), 1);
    assert_eq!(shell.group_of(EXPLORER).0, [EXPLORER], "the docked windows stay as they are");
}

/// Covers DOCK-023: a window that was never docked goes into the group of the tool window that it names, as the last tab, and that is shown.
#[test]
fn dock_when_the_window_was_never_docked_should_add_it_as_the_last_tab_of_its_neighbor() {
    // Arrange
    let shell = FinderShell::new(EXPLORER).expect("the commands are new");
    let group = shell.context.read(|app| shell.docking.read(app).layout().group_of(EXPLORER).map(|group| group.id)).expect("the explorer is docked");
    let target = DockTarget::Group { group, position: GroupPosition::Center };
    let docked = shell.context.update(|app| shell.docking.update(app, |service, context| service.dock(OUTPUT, target, context)));
    shell.run(SHOW_TOOL_WINDOW);

    // Act
    let outcome = shell.run(DOCK);

    // Assert
    assert_eq!((docked, outcome), (Ok(()), CommandOutcome::Completed));
    assert_eq!(shell.group_of(FINDER), (vec![EXPLORER, OUTPUT, FINDER], Some(FINDER)));
    assert_eq!(shell.bounds(), None);
}

/// Covers DOCK-023: only the tab of the window itself opens when its neighbor is closed.
#[test]
fn dock_when_the_neighbor_is_closed_should_open_only_the_window_itself() {
    // Arrange
    let shell = FinderShell::new(EXPLORER).expect("the commands are new");
    shell.run(SHOW_TOOL_WINDOW);
    run_for(&shell.context, CLOSE_TOOL_WINDOW, EXPLORER);

    // Act
    shell.run(DOCK);

    // Assert
    assert_eq!((shell.is_open(FINDER), shell.bounds(), shell.is_open(EXPLORER)), (true, None, false));
    run_for(&shell.context, SHOW_TOOL_WINDOW, EXPLORER);
    assert_eq!(shell.group_of(FINDER).0, [EXPLORER, FINDER]);
}

/// Covers DOCK-023 and AGENTS.md rule 60: Dock docks the window also when there is no docked neighbor to join.
#[test]
fn dock_when_there_is_no_docked_neighbor_should_still_dock_the_window() {
    for (case, neighbor, is_floating) in [("there is no such window", ToolWindowId::new("nobody"), false), ("the neighbor floats too", EXPLORER, true)] {
        // Arrange
        let shell = FinderShell::new(neighbor).expect("the commands are new");
        if is_floating {
            run_for(&shell.context, FLOAT, EXPLORER);
        }
        shell.run(SHOW_TOOL_WINDOW);

        // Act
        let outcome = shell.run(DOCK);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{case}");
        let is_docked = shell.context.read(|app| !shell.docking.read(app).layout().is_floating(FINDER));
        assert_eq!((shell.is_open(FINDER), is_docked), (true, true), "{case}");
    }
}

/// Covers DOCK-023: a closed window comes back where it was last, floating or docked.
#[test]
fn show_when_the_window_was_closed_should_open_it_where_it_was() {
    // Arrange
    let shell = FinderShell::new(EXPLORER).expect("the commands are new");
    shell.run(SHOW_TOOL_WINDOW);
    let moved = FloatingBounds { x: 300.0, y: 200.0, width: 700.0, height: 600.0 };
    let group = shell.context.read(|app| shell.docking.read(app).layout().group_of(FINDER).map(|group| group.id)).expect("the finder is open");
    shell.context.update(|app| shell.docking.update(app, |service, _| service.move_floating(group, moved))).expect("the finder floats");

    // Act
    shell.run(CLOSE_TOOL_WINDOW);
    let while_closed = (shell.is_open(FINDER), shell.bounds());
    shell.run(SHOW_TOOL_WINDOW);
    let floating = shell.bounds();
    shell.run(DOCK);
    shell.run(CLOSE_TOOL_WINDOW);
    shell.run(SHOW_TOOL_WINDOW);

    // Assert
    assert_eq!(while_closed, (false, None));
    assert_eq!(floating, Some(moved));
    assert_eq!((shell.is_open(FINDER), shell.bounds()), (true, None));
    assert_eq!(shell.group_of(FINDER).0, [EXPLORER, FINDER]);
}

/// Covers DOCK-023 and DOCK-036: Reset Window Layout closes the window, wherever it is, and it floats again with its size when it is opened the next time.
#[test]
fn reset_window_layout_when_run_should_close_the_window_and_let_it_float_the_next_time() {
    for is_docked in [false, true] {
        // Arrange
        let shell = FinderShell::new(EXPLORER).expect("the commands are new");
        shell.run(SHOW_TOOL_WINDOW);
        if is_docked {
            shell.run(DOCK);
        }

        // Act
        let outcome = shell.reset();

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "docked: {is_docked}");
        let after_reset = [FINDER, EXPLORER, OUTPUT].map(|id| shell.is_open(id));
        assert_eq!((after_reset, shell.bounds()), ([false, true, true], None), "docked: {is_docked}");
        assert_eq!(shell.group_of(EXPLORER).0, [EXPLORER], "docked: {is_docked}");
        shell.run(SHOW_TOOL_WINDOW);
        assert_eq!(size_of(shell.bounds()), Some((538.0, 569.0)), "docked: {is_docked}");
        shell.run(DOCK);
        assert_eq!(shell.group_of(FINDER).0, [EXPLORER, FINDER], "docked: {is_docked}");
    }
}
