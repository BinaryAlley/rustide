//! Integration tests for reordering the tabs of floating tool windows by dragging, in panels inside the main window and in windows of the desktop (DOCK-077).

use gpui::{Bounds, Modifiers, MouseButton, Pixels, Point, VisualTestContext, point, px};
use rustide_user_interface::{CLOSE_TOOL_WINDOW, DOCK_TOOL_WINDOW, GroupId, SHOW_TOOL_WINDOW, ToolWindowId};
use serde_json::{Value, json};

use crate::{
    document_well::bounds_of,
    file_command_shell::{EXPLORER, OUTPUT},
    panel_shell::{PAD, PanelShell},
};

/// Where the floating group is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// In a panel inside the main window.
    Panel,
    /// In a window of the desktop.
    OwnWindow,
}

/// A floating group with the tabs of the pad, which is in view, and of the output.
struct FloatingTabs {
    /// The main window with the tool windows.
    shell: PanelShell,
    /// The window that the group is drawn in.
    window: VisualTestContext,
    /// The group.
    group: GroupId,
}

impl FloatingTabs {
    /// Makes the group float at `place`.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(place: Place) -> Result<Self, String> {
        let mut shell = PanelShell::new()?;
        shell.float(PAD, ("400", "200"));
        let group = shell.shell.context.read(|app| shell.shell.docking.read(app).layout().group_of(PAD).map(|found| found.id)).ok_or("the pad is nowhere")?;
        shell.run(DOCK_TOOL_WINDOW, OUTPUT, &[("target", &format!("group:{}:center", group.0))]);
        shell.run(SHOW_TOOL_WINDOW, PAD, &[]);
        shell.window.run_until_parked();
        let window = match place {
            Place::Panel => shell.window.clone(),
            Place::OwnWindow => shell.undock(PAD),
        };
        Ok(Self { shell, window, group })
    }

    /// Returns where the tab of `id` is drawn, or nothing at all.
    fn tab(&mut self, id: ToolWindowId) -> Bounds<Pixels> {
        bounds_of(&mut self.window, format!("tool-window-tab-{id}")).unwrap_or_default()
    }

    /// Returns whether the tab of the output is drawn before that of the pad.
    fn is_output_first(&mut self) -> bool {
        self.tab(OUTPUT).left() < self.tab(PAD).left()
    }

    /// Presses the left button at `position`.
    fn press(&mut self, position: Point<Pixels>) {
        self.window.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Moves the pointer to `position` with the left button down.
    fn move_to(&mut self, position: Point<Pixels>) {
        self.window.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::none());
        self.window.run_until_parked();
    }

    /// Lets the left button go at `position`.
    fn release(&mut self, position: Point<Pixels>) {
        self.window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Returns the open tabs of the group in the layout, and the one in view.
    fn tabs(&self) -> (Vec<ToolWindowId>, Option<ToolWindowId>) {
        self.shell.shell.context.read(|app| {
            let layout = self.shell.shell.docking.read(app).layout();
            layout.group(self.group).map(|group| (layout.open_windows(group), layout.shown_window(group))).unwrap_or_default()
        })
    }
}

/// Covers DOCK-077: a tab in the back comes into view and changes places while the pointer moves, the state says so, and the layout has the order once the tab
/// is let go. The group stays where it is.
#[test]
fn drag_moved_when_a_tab_comes_onto_another_should_change_places_with_it() {
    for place in [Place::Panel, Place::OwnWindow] {
        // Arrange
        let mut floating = FloatingTabs::new(place).expect("the group can float");
        let (start, goal) = (floating.tab(OUTPUT).center(), floating.tab(PAD).center());

        // Act
        floating.press(start);
        floating.move_to(goal);
        let during = (floating.is_output_first(), floating.tabs(), floating.shell.state("/drag"));
        floating.release(goal);

        // Assert
        let drag = json!({ "toolWindows": [OUTPUT.as_str()], "target": format!("group:{}:tab:0", floating.group.0), "preview": null });
        assert_eq!(during, (true, (vec![PAD, OUTPUT], Some(OUTPUT)), drag), "{place:?}");
        assert_eq!((floating.tabs(), floating.is_output_first()), ((vec![OUTPUT, PAD], Some(OUTPUT)), true), "{place:?}");
        assert_eq!((floating.shell.state("/drag"), floating.shell.is_floating(PAD)), (Value::Null, true), "{place:?}");
    }
}

/// Covers DOCK-077: Esc puts the tab back, and so does the pointer far away from the row, where the window is not taken out of the group. Back on the row the
/// tab is moved again.
#[test]
fn drag_moved_when_the_tab_is_pulled_away_or_given_up_should_put_it_back() {
    for place in [Place::Panel, Place::OwnWindow] {
        // Arrange
        let mut floating = FloatingTabs::new(place).expect("the group can float");
        let (start, goal) = (floating.tab(PAD).center(), floating.tab(OUTPUT).center());
        let away = goal - point(px(0.0), px(60.0));

        // Act
        floating.press(start);
        let mut orders = Vec::new();
        for position in [goal, away, goal] {
            floating.move_to(position);
            orders.push(floating.is_output_first());
        }
        floating.window.simulate_keystrokes("escape");
        floating.window.run_until_parked();
        orders.push(floating.is_output_first());
        floating.release(goal);
        let after_escape = floating.tabs();
        floating.press(start);
        floating.move_to(goal);
        floating.move_to(away);
        floating.release(away);

        // Assert
        assert_eq!(orders, [true, false, true, false], "{place:?}");
        let unchanged = vec![PAD, OUTPUT];
        assert_eq!((after_escape.0, floating.tabs().0), (unchanged.clone(), unchanged), "{place:?}");
        assert!(floating.shell.is_floating(PAD), "{place:?}");
    }
}

/// Covers DOCK-077: a click selects the tab as before, and the drag is over when a window of the group goes meanwhile.
#[test]
fn drag_ended_when_nothing_was_dragged_or_a_tab_has_gone_should_change_no_order() {
    for place in [Place::Panel, Place::OwnWindow] {
        // Arrange
        let mut floating = FloatingTabs::new(place).expect("the group can float");
        floating.shell.run(DOCK_TOOL_WINDOW, EXPLORER, &[("target", &format!("group:{}:center", floating.group.0))]);
        floating.window.run_until_parked();
        let (start, goal) = (floating.tab(PAD).center(), floating.tab(EXPLORER).center());

        // Act
        floating.press(start);
        floating.release(start);
        let after_a_click = floating.tabs();
        floating.press(start);
        floating.move_to(goal);
        floating.shell.run(CLOSE_TOOL_WINDOW, OUTPUT, &[]);
        floating.window.run_until_parked();
        let drag = floating.shell.state("/drag");
        floating.release(goal);

        // Assert
        assert_eq!(after_a_click, (vec![PAD, OUTPUT, EXPLORER], Some(PAD)), "{place:?}");
        assert_eq!((drag, floating.tabs().0), (Value::Null, vec![PAD, EXPLORER]), "{place:?}");
    }
}
