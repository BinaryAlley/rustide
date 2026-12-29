//! Integration tests for the title bar of the active tool window in the real [`rustide::Workbench`] (DOCK-003, DOCK-018, DOCK-072): with every registered tool
//! window among the tabs at the bottom, however the user goes to it.

use std::error::Error;

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, point, px, size};
use rustide_theme::Theme;
use rustide_user_interface::{ErrorListService, OutputService, ToolWindowId, ToolWindowInUse, to_color};
use rustide_workspace::{EntryPlace, ErrorListEntry, OutputEntry, Severity, SourcePosition};
use serde_json::json;

use crate::{
    edit_shell::{EditShell, Place},
    workbench::git_that_reads_nothing,
};

/// The solution, which lists the document.
const SOLUTION: &str = "<Solution><Folder Name=\"/docs/\"><File Path=\"Notes.txt\" /></Folder></Solution>";

/// The tool window that the others are docked beside.
const OUTPUT: ToolWindowId = ToolWindowId::new("output");

/// The tool window that Output is docked beside.
const ERROR_LIST: ToolWindowId = ToolWindowId::new("error-list");

/// Where the content of a tool window is pressed, as parts of its width and its height: its first control or row, its middle, and near its corners.
const CONTENT_PLACES: [(f32, f32); 6] = [(0.02, 0.05), (0.5, 0.1), (0.1, 0.4), (0.5, 0.5), (0.03, 0.95), (0.95, 0.95)];

/// The rows of the View menu that show a tool window, with that window.
const VIEW_ROWS: [(&str, &str); 6] = [
    ("view.solution-explorer", "solution-explorer"),
    ("view.git-changes", "git-changes"),
    ("view.test-explorer", "test-explorer"),
    ("view.error-list", "error-list"),
    ("view.output", "output"),
    ("view.task-list", "task-list"),
];

/// A way to go to a tool window whose tab is not selected: its name, and what does it.
type WayToActivate = (&'static str, fn(&mut PanelShell, ToolWindowId));

/// Every way to go to a tool window by what its frame shows, or by its command.
const WAYS_TO_ACTIVATE: [WayToActivate; 4] = [
    ("its tab", |panels, id| panels.click(&format!("tool-window-tab-{id}"))),
    ("its title bar", |panels, id| {
        panels.bring_forward(id);
        panels.click(&format!("tool-window-title-{id}"));
    }),
    ("the right button on its title bar, and Esc", |panels, id| {
        panels.bring_forward(id);
        let title = panels.bounds(&format!("tool-window-title-{id}")).center();
        panels.press(title, MouseButton::Right);
        panels.shell.press("escape");
    }),
    ("its command", |panels, id| drop(panels.shell.run("window.show-tool-window", &[("toolWindow", id.as_str())]))),
];

/// The workbench with a document, something in the tool windows, and one of them docked at the bottom beside another.
struct PanelShell {
    /// The workbench.
    shell: EditShell,
}

impl PanelShell {
    /// Opens the workbench with the focus in the document, in a window that is high enough for all tool windows in rows.
    ///
    /// # Errors
    ///
    /// Returns why it could not be set up.
    fn new() -> Result<Self, Box<dyn Error>> {
        let shell = EditShell::with_solution(SOLUTION, git_that_reads_nothing())?;
        let path = shell.open("Notes.txt", "one cart\ntwo cart\n")?;
        let output = shell.context.update(|app| OutputService::register(app, "Example"))?;
        output.append(["first cart", "second"].map(|text| OutputEntry { text: text.to_owned(), project_number: None, message: None }));
        let source = shell.context.update(|app| ErrorListService::source(app, "Example"))?;
        source.add(ErrorListEntry {
            severity: Severity::Error,
            code: None,
            description: "one".to_owned(),
            project: None,
            place: Some(EntryPlace { path: path.into(), start: Some(SourcePosition { line: 1, column: Some(1) }), end: None }),
            tool: None,
            help_address: None,
            explanation: None,
        });
        source.publish();
        shell.run("find-in-files.find-all", &[("text", "cart"), ("lookIn", "current-document")]);
        shell.window.simulate_resize(size(px(1_280.0), px(2_400.0)));
        shell.settle();
        Ok(Self { shell })
    }

    /// Returns every registered tool window.
    fn tool_windows(&self) -> Vec<ToolWindowId> {
        self.shell.context.read(|app| self.shell.workbench.docking.read(app).tool_window_ids())
    }

    /// Docks `id` at the bottom of the main window, among the tabs of one other window whose tab is selected, and goes to the document.
    ///
    /// # Panics
    ///
    /// Panics when that is not how it is then, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a tool window that cannot be docked must fail the test that goes to it")]
    fn put_behind_another(&mut self, id: ToolWindowId) {
        let other = if id == OUTPUT { ERROR_LIST } else { OUTPUT };
        self.shell.run("window.dock-tool-window", &[("toolWindow", other.as_str()), ("target", "edge:bottom")]);
        let docking = self.shell.workbench.docking.clone();
        let group = self.shell.context.read(|app| docking.read(app).layout().group_of(other).map(|group| group.id.0)).expect("the other window is docked");
        self.shell.run("window.dock-tool-window", &[("toolWindow", id.as_str()), ("target", &format!("group:{group}:center"))]);
        self.go_to_document(other);
    }

    /// Selects the tab of `other` and goes to the document.
    fn go_to_document(&mut self, other: ToolWindowId) {
        self.shell.run("window.show-tool-window", &[("toolWindow", other.as_str())]);
        self.shell.focus(Place::Document);
        self.shell.settle();
    }

    /// Selects the tab of `id` while the user goes on in the document.
    ///
    /// # Panics
    ///
    /// Panics when it is not registered, which makes the test fail.
    #[expect(clippy::expect_used, reason = "a tool window that is not there must fail the test that shows it")]
    fn bring_forward(&mut self, id: ToolWindowId) {
        let docking = self.shell.workbench.docking.clone();
        self.shell.context.update(|app| docking.update(app, |service, context| service.bring_forward(id, context))).expect("the tool window is registered");
        self.shell.settle();
    }

    /// Returns where the element with the debug selector `selector` is drawn, if it is. gpui looks elements up by static text, so a test leaks a few short
    /// strings.
    fn drawn(&mut self, selector: &str) -> Option<Bounds<Pixels>> {
        self.shell.window.debug_bounds(Box::leak(selector.to_owned().into_boxed_str()))
    }

    /// Returns where the element with the debug selector `selector` is drawn.
    ///
    /// # Panics
    ///
    /// Panics when it is not drawn, which makes the test fail.
    #[expect(clippy::panic, reason = "an element that is not drawn must fail the test that needs it")]
    fn bounds(&mut self, selector: &str) -> Bounds<Pixels> {
        self.drawn(selector).unwrap_or_else(|| panic!("{selector} is not drawn"))
    }

    /// Presses and releases `button` at `position`.
    fn press(&mut self, position: Point<Pixels>, button: MouseButton) {
        self.shell.window.simulate_mouse_down(position, button, Modifiers::none());
        self.shell.window.simulate_mouse_up(position, button, Modifiers::none());
        self.shell.settle();
    }

    /// Clicks the middle of the element with the debug selector `selector`.
    fn click(&mut self, selector: &str) {
        let position = self.bounds(selector).center();
        self.press(position, MouseButton::Left);
    }

    /// Returns the tool windows whose title bar is that of the active one, with the grip dots.
    fn marked(&mut self) -> Vec<ToolWindowId> {
        self.tool_windows().into_iter().filter(|id| self.drawn(&format!("tool-window-active-grip-{id}")).is_some()).collect()
    }

    /// Returns whether something in the accent color is drawn on the title bar of `id` or in the room above it.
    fn has_accent(&mut self, id: ToolWindowId) -> bool {
        let mut title = self.bounds(&format!("tool-window-title-{id}"));
        let theme = Theme::dark();
        let room = px(theme.metrics.accent_line_height.get());
        title.origin.y -= room;
        title.size.height += room;
        let accent = to_color(theme.colors.accent);
        let scale_factor = self.shell.window.update(|window, _| window.scale_factor());
        let area = title.scale(scale_factor);
        let quads = self.shell.window.update(|window, _| window.painted_quads());
        quads.iter().any(|quad| {
            let drawn = quad.bounds.intersect(&quad.content_mask.bounds).intersect(&area);
            quad.background.as_solid() == Some(accent) && !drawn.is_empty()
        })
    }

    /// Returns the tool window that the user works in.
    fn in_use(&self) -> Option<ToolWindowId> {
        self.shell.context.read(ToolWindowInUse::current)
    }

    /// Returns what is wrong when the user should work in `id` after `way`, or nothing.
    fn mistake(&mut self, id: ToolWindowId, way: &str) -> Option<String> {
        let (marked, in_use) = (self.marked(), self.in_use());
        if marked != [id] || in_use != Some(id) {
            return Some(format!("{id} by {way}: marked is {marked:?}, in use is {in_use:?}"));
        }
        self.has_accent(id).then(|| format!("{id} by {way}: its title bar has the accent color"))
    }
}

/// Covers DOCK-003, DOCK-018 and DOCK-072: whichever tool window at the bottom the user goes to, and however, it alone has the grip dots, and no
/// title bar has the accent color; none is marked in a document.
#[test]
fn activate_when_a_tool_window_is_docked_at_the_bottom_should_mark_its_title_bar_alone() {
    // Arrange
    let mut panels = PanelShell::new().expect("the workbench opens");
    let mut mistakes = Vec::new();
    for id in panels.tool_windows() {
        panels.put_behind_another(id);
        let other = if id == OUTPUT { ERROR_LIST } else { OUTPUT };
        for (way, activate) in WAYS_TO_ACTIVATE {
            // Act
            activate(&mut panels, id);

            // Assert
            mistakes.extend(panels.mistake(id, way));
            panels.go_to_document(other);
            let left = panels.marked();
            if !left.is_empty() {
                mistakes.push(format!("{id} by {way}: in the document marked is {left:?}"));
            }
        }
    }
    assert!(mistakes.is_empty(), "{}", mistakes.join("\n"));
}

/// Covers DOCK-003, DOCK-018 and DOCK-072: a press anywhere in the content of a tool window makes it the active one, with either button, also on a control.
#[test]
fn activate_when_the_content_is_pressed_should_mark_the_title_bar() {
    // Arrange
    let mut mistakes = Vec::new();
    let ids = PanelShell::new().expect("the workbench opens").tool_windows();
    for id in ids {
        let other = if id == OUTPUT { ERROR_LIST } else { OUTPUT };
        let mut panels = PanelShell::new().expect("the workbench opens");
        panels.put_behind_another(id);
        for (across, down) in CONTENT_PLACES {
            for button in [MouseButton::Left, MouseButton::Right] {
                // What the press before has opened is closed.
                panels.shell.press("escape");
                panels.go_to_document(other);
                panels.bring_forward(id);
                let content = panels.bounds(&format!("tool-window-content-{id}"));
                let position = content.origin + point(content.size.width * across, content.size.height * down);

                // Act
                panels.press(position, button);

                // Assert
                mistakes.extend(panels.mistake(id, &format!("{button:?} at {across}, {down}")));
            }
        }
    }
    assert!(mistakes.is_empty(), "{}", mistakes.join("\n"));
}

/// Covers DOCK-003, DOCK-018 and DOCK-072: the row of the View menu that shows a tool window makes it the active one.
#[test]
fn activate_when_a_row_of_the_view_menu_is_chosen_should_mark_the_title_bar() {
    // Arrange
    let mut panels = PanelShell::new().expect("the workbench opens");
    for (command, name) in VIEW_ROWS {
        let id = ToolWindowId::new(name);
        panels.put_behind_another(id);
        let row = panels.shell.menu("View").iter().position(|row| row.get("command") == Some(&json!(command))).expect("the menu has the row");

        // Act
        panels.click("menu-strip-View");
        panels.click(&format!("menu-0-row-{row}"));

        // Assert
        assert_eq!(panels.mistake(id, "the View menu"), None);
    }
}

/// Covers DOCK-061 and DOCK-072: the marks of the active tool window stay while a menu holds the keyboard, and a menu that opens over a document gives them to
/// none.
#[test]
fn open_menu_when_a_tool_window_is_active_should_keep_its_marks() {
    // Arrange
    let mut panels = PanelShell::new().expect("the workbench opens");
    let mut mistakes = Vec::new();
    for id in panels.tool_windows() {
        panels.put_behind_another(id);
        panels.click("menu-strip-File");
        let from_the_document = panels.marked();
        panels.shell.press("escape");
        panels.shell.run("window.show-tool-window", &[("toolWindow", id.as_str())]);

        // Act
        panels.click("menu-strip-File");

        // Assert
        assert!(panels.drawn("menu-0").is_some(), "{id}: the menu is open");
        assert!(from_the_document.is_empty(), "{id}: {from_the_document:?}");
        mistakes.extend(panels.mistake(id, "a menu that is open"));
        panels.shell.press("escape");
        mistakes.extend(panels.mistake(id, "a menu that was closed"));
    }
    assert!(mistakes.is_empty(), "{}", mistakes.join("\n"));
}
