//! [`PanelShell`]: the main window of a desktop that does not tell a program the places of its windows, where floating tool windows are panels inside the main
//! window (DOCK-070), with the mouse and the keyboard to use them.

use std::{cell::Cell, path::Path, rc::Rc};

use gpui::{
    App, AppContext as _, Bounds, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, MouseButton, Pixels, Point,
    Render, ScrollDelta, ScrollEvent, Styled as _, VisualTestContext, Window, div, point, px, size,
};
use rustide_commands::{Command, CommandId, CommandOutcome};
use rustide_user_interface::{
    DockSide, DockTarget, FLOAT, FloatingHost, SHOW_TOOL_WINDOW, ToolWindowArrangement, ToolWindowEntry, ToolWindowId, UNDOCK_TO_WINDOW, WindowLayout,
    register_tool_window, tool_window,
};
use serde_json::Value;

use crate::{document_well::bounds_of, feature_dialogs::windows_besides, file_command_shell::FileCommandShell};

/// A tool window that counts what reaches it, docked at the left at first.
pub(crate) const PAD: ToolWindowId = ToolWindowId::new("pad");

/// A plate that shows with every guide.
const EDGE_PLATE: &str = "dock-edge-plate-left";

/// How often the user has pressed the mouse, turned the wheel and pressed a key in a tool window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Heard {
    /// The presses of the mouse.
    pub(crate) presses: usize,
    /// The turns of the wheel.
    pub(crate) turns: usize,
    /// The keys.
    pub(crate) keys: usize,
}

/// The content of [`PAD`].
struct Pad {
    /// Its focus handle.
    focus_handle: FocusHandle,
    /// What has reached it.
    heard: Rc<Cell<Heard>>,
}

impl Pad {
    /// Returns what takes note of `change` in what has reached the pad.
    fn note<Event>(&self, change: fn(&mut Heard)) -> impl Fn(&Event, &mut Window, &mut App) + 'static {
        let heard = Rc::clone(&self.heard);
        move |_, _, _| {
            let mut now = heard.get();
            change(&mut now);
            heard.set(now);
        }
    }
}

impl Focusable for Pad {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Pad {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div()
            .size_full()
            .debug_selector(|| PAD.as_str().to_owned())
            .track_focus(&self.focus_handle)
            .on_mouse_down(MouseButton::Left, self.note(|heard| heard.presses += 1))
            .on_scroll(self.note(|heard| heard.turns += 1))
            .on_key_down(self.note::<KeyDownEvent>(|heard| heard.keys += 1))
    }
}

/// The main window with the explorer and the output docked at the right and the pad at the left.
pub(crate) struct PanelShell {
    /// The shell.
    pub(crate) shell: FileCommandShell,
    /// The main window.
    pub(crate) window: VisualTestContext,
    /// What has reached the pad.
    heard: Rc<Cell<Heard>>,
}

impl PanelShell {
    /// Opens the main window.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    pub(crate) fn new() -> Result<Self, String> {
        Self::with_layout(None)
    }

    /// Opens the main window with the tool windows where the layout in `folder` has them, which is kept there from then on.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    pub(crate) fn with_layout(folder: Option<&Path>) -> Result<Self, String> {
        let mut shell = FileCommandShell::with_floating_host(FloatingHost::MainWindow)?;
        let heard = Rc::new(Cell::new(Heard::default()));
        let pad_heard = Rc::clone(&heard);
        let docking = shell.docking.clone();
        shell
            .context
            .update(|app| {
                let view = app.new(|view_context| Pad { focus_handle: view_context.focus_handle(), heard: pad_heard });
                let registration = tool_window(ToolWindowEntry::new("Pad", &view, app), DockSide::Left);
                register_tool_window(app, &docking, PAD, registration, Command::new(CommandId::new("test.show-pad"), "Pad"))
            })
            .map_err(|error| error.to_string())?;
        if folder.is_some() {
            shell.context.update(|app| {
                WindowLayout::start(app, folder.map(Path::to_path_buf));
                WindowLayout::follow(app, &shell.docking);
            });
            shell.settle();
        }
        let mut window = shell.open_window();
        window.update(|opened, _| opened.activate_window());
        window.simulate_resize(size(px(1_400.0), px(900.0)));
        window.run_until_parked();
        Ok(Self { shell, window, heard })
    }

    /// Runs `command` for the tool window `id` with more arguments, as automation does.
    pub(crate) fn run(&self, command: CommandId, id: ToolWindowId, arguments: &[(&str, &str)]) -> CommandOutcome {
        let all: Vec<(&str, &str)> = [("toolWindow", id.as_str())].into_iter().chain(arguments.iter().copied()).collect();
        self.shell.run(command.as_str(), &all)
    }

    /// Shows the tool window `id` with the focus and makes it float with its left upper corner at `(x, y)`, 300 pixels wide and 200 high.
    ///
    /// # Panics
    ///
    /// Panics when that is refused, which makes the test fail.
    pub(crate) fn float(&self, id: ToolWindowId, (x, y): (&str, &str)) {
        self.run(SHOW_TOOL_WINDOW, id, &[]);
        assert_eq!(self.run(FLOAT, id, &[("x", x), ("y", y), ("width", "300"), ("height", "200")]), CommandOutcome::Completed);
    }

    /// Returns where the panel that shows the tool window `id` is drawn, if it is.
    pub(crate) fn panel(&mut self, id: ToolWindowId) -> Option<Bounds<Pixels>> {
        let group = self.shell.context.read(|app| self.shell.docking.read(app).layout().group_of(id).map(|group| group.id))?;
        self.drawn(&format!("floating-panel-{}", group.0))
    }

    /// Returns the left and upper edge, the width and the height of the panel that shows the tool window `id`, or `None` when it is not drawn.
    pub(crate) fn place(&mut self, id: ToolWindowId) -> Option<[f32; 4]> {
        self.panel(id).map(|bounds| [bounds.left(), bounds.top(), bounds.size.width, bounds.size.height].map(f32::from))
    }

    /// Returns a place on the title bar of the panel of `id`, left of its buttons.
    ///
    /// # Panics
    ///
    /// Panics when there is no panel, which makes the test fail.
    #[expect(clippy::panic, reason = "a panel that is not drawn must fail the test that uses its title bar")]
    pub(crate) fn title(&mut self, id: ToolWindowId) -> Point<Pixels> {
        self.panel(id).unwrap_or_else(|| panic!("{id} has no panel")).origin + point(px(40.0), px(12.0))
    }

    /// Returns where the element with the debug selector `selector` is drawn in the main window, if it is.
    pub(crate) fn drawn(&mut self, selector: &str) -> Option<Bounds<Pixels>> {
        bounds_of(&mut self.window, selector.to_owned())
    }

    /// Returns whether the dock guides are drawn in the main window.
    pub(crate) fn has_guides(&mut self) -> bool {
        self.drawn(EDGE_PLATE).is_some()
    }

    /// Returns where `target` is drawn.
    ///
    /// # Panics
    ///
    /// Panics when it is not, which makes the test fail.
    #[expect(clippy::panic, reason = "a target that is not drawn must fail the test that drops something on it")]
    pub(crate) fn target(&mut self, target: DockTarget) -> Point<Pixels> {
        self.drawn(&format!("dock-target-{target}")).unwrap_or_else(|| panic!("{target} is not drawn")).center()
    }

    /// Presses the left button at `position`.
    pub(crate) fn press(&mut self, position: Point<Pixels>) {
        self.window.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Moves the pointer to `position` with the left button down.
    pub(crate) fn move_to(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.window.simulate_mouse_move(position, Some(MouseButton::Left), modifiers);
        self.window.run_until_parked();
    }

    /// Lets the left button go at `position`.
    pub(crate) fn release(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.window.simulate_mouse_up(position, MouseButton::Left, modifiers);
        self.window.run_until_parked();
    }

    /// Drags from `start` to `end`.
    pub(crate) fn drag(&mut self, start: Point<Pixels>, end: Point<Pixels>) {
        self.press(start);
        self.move_to(end, Modifiers::none());
        self.release(end, Modifiers::none());
    }

    /// Clicks at `position`.
    pub(crate) fn click(&mut self, position: Point<Pixels>) {
        self.window.simulate_click(position, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Turns the wheel at `position`.
    pub(crate) fn turn_wheel(&mut self, position: Point<Pixels>) {
        self.window.simulate_event(ScrollEvent { position, delta: ScrollDelta::Pixels(point(px(0.0), px(-40.0))), ..ScrollEvent::default() });
        self.window.run_until_parked();
    }

    /// Presses `keys`.
    pub(crate) fn press_keys(&mut self, keys: &str) {
        self.window.simulate_keystrokes(keys);
        self.window.run_until_parked();
    }

    /// Makes the main window `width` pixels wide and `height` high.
    pub(crate) fn resize(&mut self, width: f32, height: f32) {
        self.window.simulate_resize(size(px(width), px(height)));
        self.window.run_until_parked();
    }

    /// Returns what has reached the pad.
    pub(crate) fn heard(&self) -> Heard {
        self.heard.get()
    }

    /// Returns whether the tool window `id` floats.
    pub(crate) fn is_floating(&self, id: ToolWindowId) -> bool {
        self.shell.context.read(|app| self.shell.docking.read(app).layout().is_floating(id))
    }

    /// Returns whether the keyboard focus of the main window is in the tool window `id`.
    pub(crate) fn has_focus(&mut self, id: ToolWindowId) -> bool {
        let docking = self.shell.docking.clone();
        self.window
            .update(|window, app| docking.read(app).tool_window(id).is_some_and(|registered| registered.entry.focus_handle().contains_focused(window, app)))
    }

    /// Returns the tool windows that the floating groups show, from the back to the front.
    pub(crate) fn order(&self) -> Vec<ToolWindowId> {
        self.shell.context.read(|app| {
            let layout = self.shell.docking.read(app).layout();
            layout.floating().iter().filter_map(|floating| layout.shown_window(&floating.group)).collect()
        })
    }

    /// Switches to `arrangement`, or from it to the usual one (DOCK-064).
    pub(crate) fn switch(&mut self, arrangement: ToolWindowArrangement, is_in_force: bool) {
        let docking = self.shell.docking.clone();
        self.shell.context.update(|app| {
            docking.update(
                app,
                |service, context| {
                    if is_in_force { service.use_arrangement(arrangement, context) } else { service.leave_arrangement(arrangement, context) }
                },
            );
        });
        self.window.run_until_parked();
    }

    /// Returns the part of the state `shell.docking` at the JSON pointer `pointer`.
    pub(crate) fn state(&self, pointer: &str) -> Value {
        self.shell.state("shell.docking").pointer(pointer).cloned().unwrap_or_default()
    }

    /// Returns the windows of the desktop that Rustide has besides the main one, in the order in which they opened.
    pub(crate) fn own_windows(&mut self) -> Vec<VisualTestContext> {
        let main_window = self.window.update(|window, _| window.window_handle());
        windows_besides(&[main_window], &self.shell.context)
    }

    /// Makes the group of the tool window `id` a window of the desktop (DOCK-071) and returns that window, which has the keys.
    ///
    /// # Panics
    ///
    /// Panics when that is refused or no window opens, which makes the test fail.
    #[expect(clippy::panic, reason = "a tool window without a window of its own must fail the test that uses it")]
    pub(crate) fn undock(&mut self, id: ToolWindowId) -> VisualTestContext {
        assert_eq!(self.run(UNDOCK_TO_WINDOW, id, &[]), CommandOutcome::Completed);
        self.new_window().unwrap_or_else(|| panic!("{id} has no window of its own"))
    }

    /// Returns the window that opened last besides the main one, once it has the keys, which a desktop gives to a new window by itself.
    pub(crate) fn new_window(&mut self) -> Option<VisualTestContext> {
        let mut opened = self.own_windows().pop()?;
        opened.update(|window, _| window.activate_window());
        opened.run_until_parked();
        Some(opened)
    }

    /// Returns how many windows of the desktop Rustide has.
    pub(crate) fn window_count(&self) -> usize {
        self.shell.context.windows().len()
    }
}
