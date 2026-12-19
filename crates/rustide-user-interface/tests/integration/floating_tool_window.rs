//! Integration tests for [`rustide_user_interface::FloatingToolWindow`]: where the keys go when its group or its focus changes (DOCK-044, DOCK-045).

use gpui::{AnyWindowHandle, VisualTestContext, Window};
use rustide_user_interface::{CLOSE_TOOL_WINDOW, DOCK, DOCK_TOOL_WINDOW, FLOAT, ToolWindowId};

use crate::file_command_shell::{EXPLORER, FileCommandShell, OUTPUT};

/// The shell with the explorer in a window of its own, which has the keys.
struct FloatingExplorer {
    /// The shell.
    shell: FileCommandShell,
    /// The main window.
    main: VisualTestContext,
    /// The floating window.
    floating: VisualTestContext,
}

impl FloatingExplorer {
    /// Opens a document, makes the explorer float from the main window, and activates its window.
    ///
    /// # Errors
    ///
    /// Returns why there is no such window.
    fn new() -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        let mut main = shell.open_window();
        main.update(|window, _| window.activate_window());
        shell.open("first.txt");
        shell.show(EXPLORER);
        run_for(&shell, FLOAT.as_str(), EXPLORER);
        let main_window = main.update(|window, _| window.window_handle());
        let handle = shell.context.windows().into_iter().find(|handle| *handle != main_window).ok_or("the explorer does not float")?;
        let mut floating = VisualTestContext::from_window(handle, &shell.context);
        floating.update(|window, _| window.activate_window());
        floating.run_until_parked();
        Ok(Self { shell, main, floating })
    }

    /// Returns the window that the operating system gives the keys to.
    fn active_window(&self) -> Option<AnyWindowHandle> {
        self.shell.context.update(|app| app.active_window())
    }

    /// Returns whether the explorer has the focus of the window `window`.
    fn is_explorer_focused(&self, window: &mut VisualTestContext) -> bool {
        let focus_handle = self.shell.explorer_focus();
        window.update(|focused_window, _| focus_handle.is_focused(focused_window))
    }
}

/// Runs the command `id` for the tool window `tool_window`.
fn run_for(shell: &FileCommandShell, id: &'static str, tool_window: ToolWindowId) {
    shell.run(id, &[("toolWindow", tool_window.as_str())]);
}

#[test]
fn new_when_the_window_opens_in_front_should_focus_the_tool_window() {
    // Act
    let mut explorer = FloatingExplorer::new().expect("the explorer floats");

    // Assert
    let mut floating = explorer.floating.clone();
    assert!(explorer.is_explorer_focused(&mut floating));
    let document = explorer.shell.documents.clone();
    let is_document_focused = explorer.main.update(|window, app| document.read(app).active().is_some_and(|entry| entry.focus_handle().is_focused(window)));
    assert!(is_document_focused, "the place of the explorer's focus in the main window is gone");
}

/// Covers DOCK-045: a window that is brought forward without having the focus anywhere gives it to what it shows.
#[test]
fn activate_window_when_nothing_has_the_focus_should_focus_the_tool_window() {
    // Arrange
    let mut explorer = FloatingExplorer::new().expect("the explorer floats");
    explorer.main.update(|window, _| window.activate_window());
    explorer.main.run_until_parked();
    let mut floating = explorer.floating.clone();
    floating.update(Window::blur);
    floating.run_until_parked();
    let was_focused = explorer.is_explorer_focused(&mut floating);

    // Act
    floating.update(|window, _| window.activate_window());
    floating.run_until_parked();

    // Assert
    assert_eq!((was_focused, explorer.is_explorer_focused(&mut floating)), (false, true));
}

/// Covers DOCK-044: the window stays for the other tab of its group, but the user goes on in the document.
#[test]
fn close_tool_window_when_another_tab_stays_should_activate_the_main_window() {
    // Arrange
    let mut explorer = FloatingExplorer::new().expect("the explorer floats");
    let group = explorer.shell.context.read(|app| explorer.shell.docking.read(app).layout().group_of(EXPLORER).map(|group| group.id.0));
    let target = format!("group:{}:center", group.expect("the explorer is open"));
    explorer.shell.run(DOCK_TOOL_WINDOW.as_str(), &[("toolWindow", OUTPUT.as_str()), ("target", &target)]);
    explorer.shell.show(EXPLORER);
    explorer.floating.update(|window, _| window.activate_window());
    explorer.floating.run_until_parked();
    let main_window = explorer.main.update(|window, _| window.window_handle());
    let before = (explorer.active_window() == Some(main_window), explorer.shell.context.windows().len());

    // Act
    run_for(&explorer.shell, CLOSE_TOOL_WINDOW.as_str(), EXPLORER);

    // Assert
    assert_eq!(before, (false, 2));
    assert_eq!((explorer.active_window(), explorer.shell.context.windows().len()), (Some(main_window), 2));
    let document = explorer.shell.documents.clone();
    assert!(explorer.main.update(|window, app| document.read(app).active().is_some_and(|entry| entry.focus_handle().is_focused(window))));
}

/// Covers DOCK-044: the tool window that docks again keeps the focus, in the main window.
#[test]
fn dock_when_the_window_floats_should_activate_the_main_window_and_keep_the_focus() {
    // Arrange
    let mut explorer = FloatingExplorer::new().expect("the explorer floats");
    let main_window = explorer.main.update(|window, _| window.window_handle());

    // Act
    run_for(&explorer.shell, DOCK.as_str(), EXPLORER);

    // Assert
    assert_eq!((explorer.active_window(), explorer.shell.context.windows()), (Some(main_window), vec![main_window]));
    let mut main = explorer.main.clone();
    assert!(explorer.is_explorer_focused(&mut main));
}
