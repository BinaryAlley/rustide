//! Integration tests for where the keyboard focus goes when what holds it closes or slides away (DOCK-044): to the active document, and without one to the main
//! window, so that every global shortcut works without a click. A floating window runs the shortcuts itself (DOCK-045).

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
};

use gpui::{Modifiers, VisualTestContext, Window, point, px};
use rustide_commands::{Command, CommandId};
use rustide_theme::Theme;
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_DOCUMENT, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK_TOOL_WINDOW, FLOAT, POSITION_MENU, RESET_WINDOW_LAYOUT, SLIDE_IN, ToolWindowId,
};

use crate::file_command_shell::{EXPLORER, FileCommandShell, OUTPUT};

/// The keys of the global shortcut that the tests press.
const SHORTCUT: &str = "ctrl-alt-f11";

/// The shell with its main window and a global shortcut that counts how often it ran.
pub(crate) struct FocusShell {
    /// The shell.
    pub(crate) shell: FileCommandShell,
    /// The main window.
    pub(crate) window: VisualTestContext,
    /// How often the shortcut's command ran.
    run_count: Rc<Cell<usize>>,
}

/// What holds the keyboard focus of the main window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Holder {
    /// The document at this path.
    Document(PathBuf),
    /// This tool window.
    ToolWindow(ToolWindowId),
    /// Something else, or nothing.
    Other,
}

/// A way to close or hide the explorer, which has the focus.
type WayToClose = (&'static str, fn(&mut FocusShell));

/// A way to slide a window in: its name, whether the window is auto-hidden before, and what does it.
type WayToSlideIn = (&'static str, bool, fn(&mut FocusShell));

/// Every way to close a docked tool window.
const WAYS_TO_CLOSE: [WayToClose; 4] = [
    ("its command", |focus_shell| focus_shell.run_for(CLOSE_TOOL_WINDOW, EXPLORER)),
    ("Shift+Esc", |focus_shell| focus_shell.press("shift-escape")),
    ("its cross", FocusShell::click_cross),
    ("its window position menu", |focus_shell| {
        focus_shell.run_for(POSITION_MENU, EXPLORER);
        focus_shell.click("menu-0-row-4");
    }),
];

impl FocusShell {
    /// Opens the main window with the tool windows docked side by side and no document.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        let run_count = Rc::new(Cell::new(0_usize));
        let counted = Rc::clone(&run_count);
        shell
            .context
            .update(|app| {
                let command = Command::new(CommandId::new("test.count"), "Count").with_shortcut("Ctrl+Alt+F11");
                let count = move |_: &_, _: &mut _| {
                    counted.set(counted.get() + 1);
                    Ok(())
                };
                CommandDispatcher::register(app, command, Some(Rc::new(count)))
            })
            .map_err(|error| error.to_string())?;
        let mut window = shell.open_window();
        window.update(|opened, _| opened.activate_window());
        window.run_until_parked();
        Ok(Self { shell, window, run_count })
    }

    /// Runs the command `id` for the tool window `tool_window`.
    pub(crate) fn run_for(&self, id: CommandId, tool_window: ToolWindowId) {
        self.shell.run(id.as_str(), &[("toolWindow", tool_window.as_str())]);
    }

    /// Presses `keys`.
    pub(crate) fn press(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.window.run_until_parked();
    }

    /// Clicks the middle of the element with the debug selector `selector`.
    ///
    /// # Panics
    ///
    /// Panics when it is not drawn, which makes the test fail.
    #[expect(clippy::panic, reason = "an element that is not drawn must fail the test that clicks it")]
    pub(crate) fn click(&mut self, selector: &'static str) {
        let bounds = self.window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"));
        self.window.simulate_click(bounds.center(), Modifiers::none());
        self.window.run_until_parked();
    }

    /// Clicks the cross at the right end of the explorer's title bar, which is right above its content.
    ///
    /// # Panics
    ///
    /// Panics when the explorer is not drawn, which makes the test fail.
    #[expect(clippy::panic, reason = "a tool window that is not drawn must fail the test that closes it")]
    fn click_cross(&mut self) {
        let content = self.window.debug_bounds(EXPLORER.as_str()).unwrap_or_else(|| panic!("the explorer is not drawn"));
        let half_title = px(Theme::dark().metrics.tool_window_title_height.get() / 2.0);
        self.window.simulate_click(point(content.right() - px(10.0), content.top() - half_title), Modifiers::none());
        self.window.run_until_parked();
    }

    /// Makes the explorer float and gives it the focus, and returns its window.
    ///
    /// # Panics
    ///
    /// Panics when it has no window of its own, which makes the test fail.
    #[expect(clippy::panic, reason = "a tool window that does not float must fail the test that works in its window")]
    fn float_explorer(&mut self) -> VisualTestContext {
        let main_window = self.window.update(|window, _| window.window_handle());
        self.shell.show(EXPLORER);
        self.run_for(FLOAT, EXPLORER);
        let mut windows = self.shell.context.windows().into_iter();
        let handle = windows.find(|handle| *handle != main_window).unwrap_or_else(|| panic!("the explorer does not float"));
        let mut floating = VisualTestContext::from_window(handle, &self.shell.context);
        let focus_handle = self.shell.explorer_focus();
        floating.update(|window, app| {
            window.activate_window();
            window.focus(&focus_handle, app);
        });
        floating.run_until_parked();
        floating
    }

    /// Returns whether the tool window `id` is open.
    pub(crate) fn is_open(&self, id: ToolWindowId) -> bool {
        self.shell.context.read(|app| self.shell.docking.read(app).layout().is_open(id))
    }

    /// Returns what holds the keyboard focus of the main window.
    pub(crate) fn holder(&mut self) -> Holder {
        let (documents, docking) = (self.shell.documents.clone(), self.shell.docking.clone());
        self.window.update(|window, app| {
            let document = documents.read(app).documents().iter().find(|entry| entry.focus_handle().is_focused(window)).map(|entry| entry.path().to_path_buf());
            let service = docking.read(app);
            let mut tool_windows = [EXPLORER, OUTPUT].into_iter();
            let tool_window =
                tool_windows.find(|id| service.tool_window(*id).is_some_and(|registered| registered.entry.focus_handle().contains_focused(window, app)));
            match (document, tool_window) {
                (Some(path), _) => Holder::Document(path),
                (None, Some(id)) => Holder::ToolWindow(id),
                (None, None) => Holder::Other,
            }
        })
    }

    /// Returns whether a press of the global shortcut runs its command.
    fn does_shortcut_run(&mut self) -> bool {
        let before = self.run_count.get();
        self.press(SHORTCUT);
        self.run_count.get() == before + 1
    }

    /// Checks that the focus is in the document at `document`, or in the main window when there is none, and that the global shortcut works. `case` says which
    /// check this is.
    pub(crate) fn check(&mut self, document: Option<&Path>, case: &str) {
        let expected = document.map_or(Holder::Other, |path| Holder::Document(path.to_path_buf()));
        assert_eq!(self.holder(), expected, "{case}: the focus is elsewhere");
        assert!(self.does_shortcut_run(), "{case}: the global shortcut does nothing");
    }
}

/// Covers DOCK-044: the document that is active gets the focus, not the one that was opened first or last.
#[test]
fn close_tool_window_when_it_has_the_focus_should_give_it_to_the_active_document() {
    for (name, close) in WAYS_TO_CLOSE {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        let _first = focus_shell.shell.open("first.txt");
        let active = focus_shell.shell.open("second.txt");
        let _last = focus_shell.shell.open("third.txt");
        focus_shell.shell.open("second.txt");
        focus_shell.shell.show(EXPLORER);
        let holder_before = focus_shell.holder();

        // Act
        close(&mut focus_shell);

        // Assert
        assert_eq!((holder_before, focus_shell.is_open(EXPLORER)), (Holder::ToolWindow(EXPLORER), false), "{name}");
        focus_shell.check(Some(&active), name);
    }
}

/// Covers DOCK-044: without a document, the main window gets the focus, and the shortcut that shows a tool window brings this one back.
#[test]
fn close_tool_window_when_no_document_is_open_should_give_the_focus_to_the_main_window() {
    for (name, close) in WAYS_TO_CLOSE {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        focus_shell.shell.show(EXPLORER);

        // Act
        close(&mut focus_shell);

        // Assert
        assert!(!focus_shell.is_open(EXPLORER), "{name}");
        focus_shell.check(None, name);
        focus_shell.shell.show(EXPLORER);
        assert_eq!(focus_shell.holder(), Holder::ToolWindow(EXPLORER), "{name}: shown again");
    }
}

/// Covers DOCK-005 and DOCK-044: the other window of the same pane comes to the front there, and does not take the focus.
#[test]
fn close_tool_window_when_it_shares_its_pane_should_show_the_other_and_focus_the_document() {
    for (name, close) in WAYS_TO_CLOSE {
        for has_document in [true, false] {
            // Arrange
            let mut focus_shell = FocusShell::new().expect("the shell can be set up");
            let path = has_document.then(|| focus_shell.shell.open("first.txt"));
            let group = focus_shell.shell.context.read(|app| focus_shell.shell.docking.read(app).layout().group_of(OUTPUT).map(|group| group.id.0));
            let target = format!("group:{}:center", group.expect("the output is docked"));
            focus_shell.shell.run(DOCK_TOOL_WINDOW.as_str(), &[("toolWindow", EXPLORER.as_str()), ("target", &target)]);
            let is_other_drawn_before = focus_shell.window.debug_bounds(OUTPUT.as_str()).is_some();

            // Act
            close(&mut focus_shell);

            // Assert
            let case = format!("{name}, with a document: {has_document}");
            assert_eq!((is_other_drawn_before, focus_shell.window.debug_bounds(OUTPUT.as_str()).is_some()), (false, true), "{case}");
            focus_shell.check(path.as_deref(), &case);
        }
    }
}

/// Covers DOCK-033 and DOCK-044: an auto-hidden window that is out and has the focus slides back, and so does one that is docked when it is auto-hidden.
#[test]
fn slide_in_when_the_window_has_the_focus_should_give_it_to_the_document_or_the_main_window() {
    let ways: [WayToSlideIn; 5] = [
        ("slid in by its command", true, |focus_shell| drop(focus_shell.shell.run(SLIDE_IN.as_str(), &[]))),
        ("closed by its command", true, |focus_shell| focus_shell.run_for(CLOSE_TOOL_WINDOW, EXPLORER)),
        ("closed by Shift+Esc", true, |focus_shell| focus_shell.press("shift-escape")),
        ("closed by its cross", true, FocusShell::click_cross),
        ("auto-hidden", false, |focus_shell| focus_shell.run_for(AUTO_HIDE, EXPLORER)),
    ];
    for (name, is_hidden_before, hide) in ways {
        for has_document in [true, false] {
            // Arrange
            let mut focus_shell = FocusShell::new().expect("the shell can be set up");
            let path = has_document.then(|| focus_shell.shell.open("first.txt"));
            if is_hidden_before {
                focus_shell.run_for(AUTO_HIDE, EXPLORER);
            }
            focus_shell.shell.show(EXPLORER);
            let holder_before = focus_shell.holder();

            // Act
            hide(&mut focus_shell);

            // Assert
            let case = format!("{name}, with a document: {has_document}");
            assert_eq!(holder_before, Holder::ToolWindow(EXPLORER), "{case}");
            assert!(focus_shell.window.debug_bounds(EXPLORER.as_str()).is_none(), "{case}: the window is still drawn");
            focus_shell.check(path.as_deref(), &case);
        }
    }
}

/// Covers DOCK-033 and DOCK-044: a click beside an auto-hidden window slides it back; on the empty document area nothing takes the focus itself.
#[test]
fn slide_in_when_the_empty_document_area_is_clicked_should_give_the_focus_to_the_main_window() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.run_for(AUTO_HIDE, EXPLORER);
    focus_shell.shell.show(EXPLORER);
    let middle = focus_shell.window.update(|window, _| point(window.viewport_size().width / 4.0, window.viewport_size().height / 2.0));

    // Act
    focus_shell.window.simulate_click(middle, Modifiers::none());
    focus_shell.window.run_until_parked();

    // Assert
    assert!(focus_shell.window.debug_bounds(EXPLORER.as_str()).is_none(), "the window is still out");
    focus_shell.check(None, "click on the empty document area");
}

/// Covers DOCK-033, DOCK-044 and DOCK-061: in the main window, a click on the tab of the auto-hidden window that is out and has the focus slides it back and
/// leaves it in, with the focus in the main window also when a document is open. The next click on the tab shows it again with the focus.
#[test]
fn click_when_the_tab_of_the_window_that_is_out_is_clicked_should_slide_it_in_until_the_next_click() {
    for has_document in [true, false] {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        let _path = has_document.then(|| focus_shell.shell.open("first.txt"));
        focus_shell.run_for(AUTO_HIDE, EXPLORER);
        focus_shell.shell.show(EXPLORER);
        let holder_before = focus_shell.holder();

        // Act
        focus_shell.click("auto-hide-tab-explorer");
        let is_drawn_after_one_click = focus_shell.window.debug_bounds(EXPLORER.as_str()).is_some();
        let holder_after_one_click = focus_shell.holder();
        focus_shell.click("auto-hide-tab-explorer");

        // Assert
        let case = format!("with a document: {has_document}");

        assert_eq!(holder_before, Holder::ToolWindow(EXPLORER), "{case}");
        assert!(!is_drawn_after_one_click, "{case}: the click on the tab of the window that is out showed it again");
        assert_eq!(holder_after_one_click, Holder::Other, "{case}: the main window has no focus");
        assert!(focus_shell.window.debug_bounds(EXPLORER.as_str()).is_some(), "{case}: the second click did not show the window");
        assert_eq!(focus_shell.holder(), Holder::ToolWindow(EXPLORER), "{case}: the window that is shown again has no focus");
    }
}

/// Covers DOCK-009 and DOCK-044: the window that floats is the one the system gives the keys to; when it closes, the main window is, with the focus in the
/// active document or in the window itself.
#[test]
fn close_tool_window_when_it_floats_should_activate_the_main_window_and_focus_the_document() {
    for has_document in [true, false] {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        let path = has_document.then(|| focus_shell.shell.open("first.txt"));
        let main_window = focus_shell.window.update(|window, _| window.window_handle());
        let _floating = focus_shell.float_explorer();
        let active_before = focus_shell.shell.context.update(|app| app.active_window());

        // Act
        focus_shell.run_for(CLOSE_TOOL_WINDOW, EXPLORER);

        // Assert
        let case = format!("with a document: {has_document}");
        assert_ne!(active_before, Some(main_window), "{case}");
        assert_eq!(focus_shell.shell.context.windows(), [main_window], "{case}");
        assert_eq!(focus_shell.shell.context.update(|app| app.active_window()), Some(main_window), "{case}: the main window does not get the keys");
        focus_shell.check(path.as_deref(), &case);
    }
}

/// Covers DOCK-044: a document closes by its command, its shortcut or the cross on its tab. While others are open the next one gets the focus, as before.
#[test]
fn close_document_when_it_has_the_focus_should_give_it_to_the_next_document_and_at_last_to_the_main_window() {
    let ways: [WayToClose; 3] = [
        ("its command", |focus_shell| drop(focus_shell.shell.run(CLOSE_DOCUMENT.as_str(), &[]))),
        ("Ctrl+F4", |focus_shell| focus_shell.press("ctrl-f4")),
        ("the cross on its tab", |focus_shell| {
            let is_second_open = focus_shell.window.debug_bounds("document-tab-close-second.txt").is_some();
            focus_shell.click(if is_second_open { "document-tab-close-second.txt" } else { "document-tab-close-first.txt" });
        }),
    ];
    for (name, close) in ways {
        // Arrange
        let mut focus_shell = FocusShell::new().expect("the shell can be set up");
        let first = focus_shell.shell.open("first.txt");
        let second = focus_shell.shell.open("second.txt");
        focus_shell.check(Some(&second), name);

        // Act
        close(&mut focus_shell);

        // Assert
        focus_shell.check(Some(&first), &format!("{name}, one of two"));

        // Act
        close(&mut focus_shell);

        // Assert
        assert_eq!(focus_shell.shell.tabs().0, Vec::<PathBuf>::new(), "{name}");
        focus_shell.check(None, &format!("{name}, the last one"));
    }
}

/// Covers DOCK-044: what does not have the focus takes nothing with it when it closes: the focus stays in the document, or in the other tool window.
#[test]
fn close_when_something_else_has_the_focus_should_leave_it_there() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    let path = focus_shell.shell.open("first.txt");

    // Act
    focus_shell.run_for(CLOSE_TOOL_WINDOW, EXPLORER);
    let after_the_explorer = focus_shell.holder();
    focus_shell.shell.show(OUTPUT);
    focus_shell.shell.run(CLOSE_DOCUMENT.as_str(), &[]);
    let after_the_document = focus_shell.holder();
    focus_shell.shell.show(EXPLORER);
    focus_shell.run_for(AUTO_HIDE, EXPLORER);
    focus_shell.shell.show(EXPLORER);
    focus_shell.shell.show(OUTPUT);
    let after_sliding_back = focus_shell.holder();

    // Assert
    assert_eq!(after_the_explorer, Holder::Document(path));
    assert_eq!((after_the_document, after_sliding_back), (Holder::ToolWindow(OUTPUT), Holder::ToolWindow(OUTPUT)));
    assert!(focus_shell.does_shortcut_run());
}

/// Covers DOCK-036 and DOCK-044: the window is open in the default layout too, so nothing takes the focus from it.
#[test]
fn reset_window_layout_when_a_tool_window_has_the_focus_should_leave_it_there() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.open("first.txt");
    focus_shell.shell.show(EXPLORER);

    // Act
    focus_shell.shell.run(RESET_WINDOW_LAYOUT.as_str(), &[]);

    // Assert
    assert_eq!(focus_shell.holder(), Holder::ToolWindow(EXPLORER));
    assert!(focus_shell.does_shortcut_run());
}

/// Covers DOCK-044: nothing had the focus, so closing a tool window gives it to nothing either.
#[test]
fn close_tool_window_when_nothing_has_the_focus_should_give_it_to_nothing() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.open("first.txt");
    focus_shell.window.update(Window::blur);
    focus_shell.window.run_until_parked();

    // Act
    focus_shell.run_for(CLOSE_TOOL_WINDOW, EXPLORER);

    // Assert
    assert!(!focus_shell.is_open(EXPLORER));
    assert!(focus_shell.window.update(|window, app| window.focused(app).is_none()));
}

/// Covers DOCK-045: a global shortcut pressed in a floating window runs its command, once, and the window keeps the focus.
#[test]
fn press_when_a_floating_window_has_the_focus_should_run_the_shortcut_once() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.open("first.txt");
    let mut floating = focus_shell.float_explorer();
    let focus_handle = focus_shell.shell.explorer_focus();
    let mut run_counts = Vec::new();

    // Act
    for _ in 0..2 {
        floating.simulate_keystrokes(SHORTCUT);
        floating.run_until_parked();
        run_counts.push(focus_shell.run_count.get());
    }

    // Assert
    assert_eq!(run_counts, [1, 2]);
    assert!(floating.update(|window, _| window.is_window_active() && focus_handle.is_focused(window)), "the floating window lost the focus");
}
