//! [`StatusBarShell`]: the main window with the status bar items of a test, for the tests of what features show in the status bar.

use std::{cell::Cell, rc::Rc, time::Duration};

use gpui::{App, Bounds, Modifiers, Pixels, Point, Quad, ScaledPixels, VisualTestContext, point, px, size};
use rustide_commands::{Command, CommandId};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, GroupPlace, StatusBarGroup, StatusBarItem, StatusBarSide, register_status_bar_group, to_color,
};
use serde_json::Value;

use crate::file_command_shell::FileCommandShell;

/// A command that counts its runs.
pub(crate) const WORKS: CommandId = CommandId::new("test.works");

/// A command that would count its runs but is disabled.
pub(crate) const DISABLED: CommandId = CommandId::new("test.disabled");

/// A command that is not registered, as one of a later stage is not.
pub(crate) const PLANNED: CommandId = CommandId::new("test.planned");

/// The main window with the items of a test in its status bar, and the commands [`WORKS`] and [`DISABLED`].
pub(crate) struct StatusBarShell {
    /// The shell.
    pub(crate) shell: FileCommandShell,
    /// The main window.
    pub(crate) window: VisualTestContext,
    /// How often [`WORKS`] and [`DISABLED`] ran.
    runs: Rc<Cell<usize>>,
}

impl StatusBarShell {
    /// Opens the main window with what `running` returns in the place for what runs, and what `right` returns at the right end of the status bar.
    ///
    /// # Errors
    ///
    /// Returns why the shell could not be set up.
    pub(crate) fn new(running: impl Fn(&App) -> Vec<StatusBarItem> + 'static, right: impl Fn(&App) -> Vec<StatusBarItem> + 'static) -> Result<Self, String> {
        let mut shell = FileCommandShell::new()?;
        let runs = Rc::new(Cell::new(0));
        let handler_runs = Rc::clone(&runs);
        let handler: CommandHandler = Rc::new(move |_, _| {
            handler_runs.set(handler_runs.get() + 1);
            Ok(())
        });
        let place = GroupPlace::new(100);
        shell.context.update(|app| {
            for id in [WORKS, DISABLED] {
                CommandDispatcher::register(app, Command::new(id, id.as_str()), Some(Rc::clone(&handler))).map_err(|error| error.to_string())?;
            }
            CommandDispatcher::set_enablement(app, DISABLED, Rc::new(|_| false));
            register_status_bar_group(app, StatusBarGroup { id: "test.running", side: StatusBarSide::Running, place, items: Rc::new(running) })
                .and_then(|()| register_status_bar_group(app, StatusBarGroup { id: "test.right", side: StatusBarSide::Right, place, items: Rc::new(right) }))
                .map_err(|error| error.to_string())
        })?;
        let window = shell.open_window();
        Ok(Self { shell, window, runs })
    }

    /// Returns the `shell.status-bar` state.
    pub(crate) fn state(&self) -> Value {
        self.shell.state("shell.status-bar")
    }

    /// Returns how often [`WORKS`] and [`DISABLED`] ran.
    pub(crate) fn runs(&self) -> usize {
        self.runs.get()
    }

    /// Returns where the status bar is drawn.
    pub(crate) fn bar(&mut self) -> Bounds<Pixels> {
        let window_size = self.window.update(|window, _| window.viewport_size());
        let height = px(Theme::dark().metrics.status_bar_height.get());
        Bounds::new(point(px(0.0), window_size.height - height), size(window_size.width, height))
    }

    /// Makes the window `width` wide.
    pub(crate) fn resize(&mut self, width: Pixels) {
        let height = self.window.update(|window, _| window.viewport_size().height);
        self.window.simulate_resize(size(width, height));
        self.window.run_until_parked();
    }

    /// Clicks at `position`.
    pub(crate) fn click(&mut self, position: Point<Pixels>) {
        self.window.simulate_click(position, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Moves the pointer to `position`, lets it rest there for longer than the pause before a tooltip, and returns where the tooltip is drawn, or `None` when
    /// none shows.
    pub(crate) fn tooltip_after_resting_at(&mut self, position: Point<Pixels>) -> Option<Bounds<Pixels>> {
        self.window.simulate_mouse_move(position, None, Modifiers::none());
        self.window.executor().advance_clock(Duration::from_secs(1));
        self.window.run_until_parked();
        self.window.debug_bounds("tooltip")
    }

    /// Returns where boxes filled with `color` are painted in the status bar, in the order they are painted. A box that is dimmed counts too.
    pub(crate) fn boxes_painted(&mut self, color: ThemeColor) -> Vec<Bounds<Pixels>> {
        self.painted(color, |quad| quad.bounds)
    }

    /// Returns what can be seen of the boxes that [`boxes_painted`](Self::boxes_painted) returns, without what is clipped off. A border is painted as a box for
    /// each edge, clipped to that edge.
    pub(crate) fn visible_boxes_painted(&mut self, color: ThemeColor) -> Vec<Bounds<Pixels>> {
        self.painted(color, |quad| quad.bounds.intersect(&quad.content_mask.bounds))
    }

    /// Returns the part `part` of each box filled with `color` that is in the status bar.
    fn painted(&mut self, color: ThemeColor, part: fn(&Quad) -> Bounds<ScaledPixels>) -> Vec<Bounds<Pixels>> {
        let bar = self.bar();
        let (quads, scale_factor) = self.window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let wanted = to_color(color).alpha(1.0);
        let filled = quads.iter().filter(|quad| quad.background.as_solid().is_some_and(|fill| fill.a > 0.0 && fill.alpha(1.0) == wanted));
        filled.map(|quad| part(quad).map(|length| px(length.as_f32() / scale_factor))).filter(|bounds| bar.intersects(bounds)).collect()
    }

    /// Draws the window again, as a change of what the items show does.
    pub(crate) fn redraw(&mut self) {
        self.window.update(|window, _| window.refresh());
        self.window.run_until_parked();
    }
}
