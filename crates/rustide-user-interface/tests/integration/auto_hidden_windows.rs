//! Integration tests for tool windows that are auto-hidden, alone and in groups: the pin in the title bar shows whether a window is docked (DOCK-002,
//! DOCK-034), and one that is slid into view is alone in its pane (DOCK-048).

use std::{cmp::Ordering, error::Error, path::Path, time::Duration};

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, MouseButton, Pixels, Point, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    AUTO_HIDE, ActiveTheme, CommandDispatcher, DockArea, DockSide, DockTarget, DockingService, DocumentWell, GroupPosition, RESET_WINDOW_LAYOUT,
    RESIZE_SLID_OUT_WINDOW, SHOW_TOOL_WINDOW, SLIDE_IN, StateRegistry, StatusMessage, ToolWindowEntry, ToolWindowId, register_docking_commands,
    register_tool_window, to_color, tool_window,
};
use serde_json::{Value, json};

use crate::{docking::run_for, main_window::tooltip_after_resting_at};

/// Where the icon of an upright pin is drawn: every icon can be found by `icon-` and its name.
const PIN: &str = "icon-pin";

/// Where the icon of a pin that lies on its side is drawn.
const PIN_LYING: &str = "icon-pin-lying";

/// The tool windows, in the order of their tabs, with their titles and the commands that show them.
pub(crate) const TOOL_WINDOWS: [(ToolWindowId, &str, CommandId); 3] = [
    (ToolWindowId::new("explorer"), "Explorer", CommandId::new("test.show-explorer")),
    (ToolWindowId::new("changes"), "Changes", CommandId::new("test.show-changes")),
    (ToolWindowId::new("notes"), "Notes", CommandId::new("test.show-notes")),
];

/// The first of the [`TOOL_WINDOWS`].
pub(crate) const FIRST: ToolWindowId = TOOL_WINDOWS[0].0;

/// Where the splitter beside a window that is slid into view is drawn (DOCK-060).
const SPLITTER: &str = "slid-out-splitter";

/// A tool window whose content fills the room it gets, which is found by the window's identifier.
struct FillingToolWindow {
    /// The window's identifier.
    id: ToolWindowId,
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for FillingToolWindow {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for FillingToolWindow {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let id = self.id;
        div().size_full().track_focus(&self.focus_handle).debug_selector(|| id.as_str().to_owned())
    }
}

/// The main window with one tab group of tool windows.
pub(crate) struct GroupShell {
    /// The service that holds the group.
    pub(crate) docking: Entity<DockingService>,
    /// The window that shows it.
    pub(crate) window: VisualTestContext,
}

impl GroupShell {
    /// Docks the first `count` of the [`TOOL_WINDOWS`] as one group along `side`, with the first one in front, and opens the window.
    ///
    /// # Errors
    ///
    /// Returns why they could not be registered or docked.
    pub(crate) fn new(context: &mut TestAppContext, side: DockSide, count: usize) -> Result<Self, Box<dyn Error>> {
        let docking = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            let docking = app.new(|_| DockingService::new(0.25));
            register_docking_commands(app, &docking)?;
            for (id, title, show) in TOOL_WINDOWS.into_iter().take(count) {
                let view = app.new(|view_context| FillingToolWindow { id, focus_handle: view_context.focus_handle() });
                let entry = ToolWindowEntry::new(title, &view, app);
                register_tool_window(app, &docking, id, tool_window(entry, side), Command::new(show, title))?;
                let group = docking.read(app).layout().group_of(FIRST).ok_or("the first window has no group")?.id;
                if id != FIRST {
                    docking.update(app, |service, service_context| {
                        service.dock(id, DockTarget::Group { group, position: GroupPosition::Center }, service_context)
                    })?;
                }
            }
            Ok::<_, Box<dyn Error>>(docking)
        })?;
        run_for(context, SHOW_TOOL_WINDOW, FIRST);
        let area_docking = docking.clone();
        let (_area, window) =
            context.add_window_view(move |window, area_context| DockArea::new(area_docking, area_context.new(|_| DocumentWell::new()), window, area_context));
        window.run_until_parked();
        Ok(Self { docking, window: window.clone() })
    }

    /// Runs `command` for the window `id` and lets the window draw what comes of it.
    pub(crate) fn run(&self, command: CommandId, id: ToolWindowId) -> CommandOutcome {
        let outcome = run_for(&self.window, command, id);
        self.window.run_until_parked();
        outcome
    }

    /// Clicks at `position`.
    pub(crate) fn click(&mut self, position: Point<Pixels>) {
        self.window.simulate_click(position, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Returns the pins that are drawn, each with its middle.
    fn pins(&mut self) -> Vec<(&'static str, Point<Pixels>)> {
        [PIN, PIN_LYING].into_iter().filter_map(|icon| Some((icon, self.window.debug_bounds(icon)?.center()))).collect()
    }

    /// Returns the middle of each name on the window's edges, along the edge: each name has a bar of its own color (DOCK-039).
    fn edge_names(&mut self) -> Vec<Point<Pixels>> {
        let bar = to_color(Theme::dark().colors.auto_hide_bar);
        let (quads, scale_factor) = self.window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let bars = quads.iter().filter(|quad| quad.background.as_solid() == Some(bar)).map(|quad| quad.bounds.center());
        let mut middles: Vec<Point<Pixels>> = bars.map(|middle| point(px(middle.x.0 / scale_factor), px(middle.y.0 / scale_factor))).collect();
        middles.sort_by(|one, other| (one.x + one.y).partial_cmp(&(other.x + other.y)).unwrap_or(Ordering::Equal));
        middles
    }

    /// Returns the tool windows whose content is drawn, each with where it is.
    fn contents(&mut self) -> Vec<(ToolWindowId, Bounds<Pixels>)> {
        TOOL_WINDOWS.into_iter().filter_map(|(id, ..)| Some((id, self.window.debug_bounds(id.as_str())?))).collect()
    }

    /// Returns the window that is slid into view.
    pub(crate) fn slid_out(&self) -> Option<ToolWindowId> {
        self.window.read(|app| self.docking.read(app).slid_out())
    }

    /// Returns where the splitter beside the window slid into view and the content of that window are drawn, when there is one of each.
    fn splitter_and_content(&mut self) -> Option<[Bounds<Pixels>; 2]> {
        let splitter = self.window.debug_bounds(SPLITTER)?;
        match self.contents().as_slice() {
            [(_, content)] => Some([splitter, *content]),
            _ => None,
        }
    }

    /// Returns whether the content of the window `id` has the focus.
    fn has_focus(&mut self, id: ToolWindowId) -> bool {
        let docking = self.docking.clone();
        self.window.update(|drawn, app| docking.read(app).tool_window(id).is_some_and(|registered| registered.entry.focus_handle().is_focused(drawn)))
    }

    /// Presses the left button at `position`.
    fn press(&mut self, position: Point<Pixels>) {
        self.window.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Moves the pointer to `position` with the left button down.
    fn drag_to(&mut self, position: Point<Pixels>) {
        self.window.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::none());
        self.window.run_until_parked();
    }

    /// Lets the left button go at `position`.
    fn release(&mut self, position: Point<Pixels>) {
        self.window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Presses the left button at `from`, moves the pointer to `to` in two steps and lets go there.
    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        self.press(from);
        self.drag_to(point((from.x + to.x) / 2.0, (from.y + to.y) / 2.0));
        self.drag_to(to);
        self.release(to);
    }

    /// Returns the window in front of the group.
    fn in_front(&self) -> Option<ToolWindowId> {
        self.window.read(|app| {
            let layout = self.docking.read(app).layout();
            layout.group_of(FIRST).and_then(|group| layout.shown_window(group))
        })
    }

    /// Returns the names of the auto-hidden windows and of the one slid into view, as agents read them.
    fn hidden_state(&self) -> (Value, Value) {
        let state = self.docking_state();
        let at = |pointer: &str| state.pointer(pointer).cloned().unwrap_or_default();
        (at("/layout/autoHidden"), at("/slidOut"))
    }

    /// Returns where the tool windows are, as agents read it.
    fn docking_state(&self) -> Value {
        self.window.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default()
    }

    /// Returns the share of the area of the panes that the window slid into view was resized to, as agents read it.
    fn slid_out_share(&self) -> Value {
        self.docking_state().pointer("/slidOutShare").cloned().unwrap_or_default()
    }

    /// Runs `command` with `arguments`, as agents do, and lets the window draw what comes of it.
    fn run_with(&mut self, command: CommandId, arguments: &CommandArguments) -> CommandOutcome {
        let outcome = self.window.update(|_, app| CommandDispatcher::run(command, arguments, app));
        self.window.run_until_parked();
        outcome
    }

    /// Gives the window slid into view `share` of the area of the panes, with the command as agents write it.
    fn resize_slid_out(&mut self, share: &str) -> CommandOutcome {
        self.run_with(RESIZE_SLID_OUT_WINDOW, &CommandArguments::default().with("share", share))
    }
}

/// Returns where the first tab of a group is whose only window would fill `alone`.
fn first_tab(alone: Bounds<Pixels>) -> Point<Pixels> {
    point(alone.left() + px(12.0), alone.bottom() - px(10.0))
}

/// Returns where the content of a window is that is alone at `side`, docked and slid into view.
///
/// # Errors
///
/// Returns why the window could not be set up, or that its content is not drawn.
fn content_alone(side: DockSide) -> Result<[Bounds<Pixels>; 2], Box<dyn Error>> {
    let mut context = TestAppContext::single();
    let mut shell = GroupShell::new(&mut context, side, 1)?;
    let docked = shell.contents();
    for command in [AUTO_HIDE, SHOW_TOOL_WINDOW] {
        shell.run(command, FIRST);
    }
    let slid_out = shell.contents();
    match (docked.as_slice(), slid_out.as_slice()) {
        ([(_, docked)], [(_, slid_out)]) => Ok([*docked, *slid_out]),
        _ => Err(format!("the window is not drawn: {docked:?}, {slid_out:?}").into()),
    }
}

/// Opens a main window in which the first tool window is auto-hidden at `side` and slid into view.
///
/// # Errors
///
/// Returns why the window could not be set up.
fn slid_into_view(context: &mut TestAppContext, side: DockSide) -> Result<GroupShell, Box<dyn Error>> {
    let shell = GroupShell::new(context, side, 1)?;
    for command in [AUTO_HIDE, SHOW_TOOL_WINDOW] {
        shell.run(command, FIRST);
    }
    Ok(shell)
}

/// Returns how long `bounds` is the way a window at `side` grows and shrinks, and how long along that side.
fn lengths(side: DockSide, bounds: Bounds<Pixels>) -> [Pixels; 2] {
    match side {
        DockSide::Left | DockSide::Right => [bounds.size.width, bounds.size.height],
        DockSide::Top | DockSide::Bottom => [bounds.size.height, bounds.size.width],
    }
}

/// Returns the step of `distance` pixels from a window at `side` toward the documents.
fn toward_documents(side: DockSide, distance: f32) -> Point<Pixels> {
    match side {
        DockSide::Left => point(px(distance), px(0.0)),
        DockSide::Right => point(px(-distance), px(0.0)),
        DockSide::Top => point(px(0.0), px(distance)),
        DockSide::Bottom => point(px(0.0), px(-distance)),
    }
}

/// Returns how far `splitter` is from `content`, the content of a window at `side`, toward the documents: nothing or more when it lies wholly on that side.
fn gap_toward_documents(side: DockSide, splitter: Bounds<Pixels>, content: Bounds<Pixels>) -> Pixels {
    match side {
        DockSide::Left => splitter.left() - content.right(),
        DockSide::Right => content.left() - splitter.right(),
        DockSide::Top => splitter.top() - content.bottom(),
        DockSide::Bottom => content.top() - splitter.bottom(),
    }
}

/// Returns the share of `area`, where the panes are, that a window slid into view at `side` takes: it reaches from that edge of the area to its `splitter`.
fn share_of_area(side: DockSide, splitter: Bounds<Pixels>, area: Bounds<Pixels>) -> f32 {
    let [room, _] = lengths(side, area);
    let taken = match side {
        DockSide::Left => splitter.left() - area.left(),
        DockSide::Right => area.right() - splitter.right(),
        DockSide::Top => splitter.top() - area.top(),
        DockSide::Bottom => area.bottom() - splitter.bottom(),
    };
    taken / room
}

/// Covers DOCK-002 and DOCK-034: the pin stands upright while the window is docked and lies while it is only slid into view, from the moment it is clicked or
/// its command runs, and agents read the same in the state.
#[test]
fn render_when_a_tool_window_is_pinned_and_unpinned_should_show_it_with_the_pin() {
    for is_clicked in [false, true] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, DockSide::Right, 1).expect("the windows can be docked");
        let mut seen = Vec::new();
        let mut toggle = |shown: &mut GroupShell| {
            let pins = shown.pins();
            seen.push((pins.iter().map(|(icon, _)| *icon).collect::<Vec<_>>(), shown.hidden_state()));
            match pins.first().filter(|_| is_clicked) {
                Some((_, middle)) => shown.click(*middle),
                None => assert_eq!(shown.run(AUTO_HIDE, FIRST), CommandOutcome::Completed),
            }
        };

        // Act
        toggle(&mut shell);
        let while_hidden = (shell.pins(), shell.hidden_state());
        shell.run(SHOW_TOOL_WINDOW, FIRST);
        toggle(&mut shell);
        toggle(&mut shell);

        // Assert
        let (docked, slid_out) = ((json!({}), Value::Null), (json!({ "right": ["explorer"] }), json!("explorer")));
        assert_eq!(seen, [(vec![PIN], docked.clone()), (vec![PIN_LYING], slid_out), (vec![PIN], docked)], "with the mouse: {is_clicked}");
        assert_eq!(while_hidden, (Vec::new(), (json!({ "right": ["explorer"] }), Value::Null)), "with the mouse: {is_clicked}");
    }
}

/// Covers DOCK-002 and AGENTS.md rule 16: the lying pin is a drawing of its own.
#[test]
fn icon_when_the_pin_lies_should_have_been_drawn() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    for icon in [PIN, PIN_LYING] {
        // Act
        let name = icon.trim_start_matches("icon-");

        // Assert
        assert!(sources.join(format!("{name}.pcraft")).is_file(), "{name} was not drawn");
    }
}

/// Covers DOCK-033, DOCK-034, DOCK-041 and DOCK-048: whichever window of a hidden group the user chooses on the edge, it fills its pane as one that was hidden
/// alone. Where its group had the first tab, there is none to click.
#[test]
fn render_when_a_window_of_a_hidden_group_slides_into_view_should_show_it_without_tabs() {
    for side in [DockSide::Right, DockSide::Bottom, DockSide::Left] {
        let [_, alone] = content_alone(side).expect("a window alone can be drawn");
        for count in 1..=TOOL_WINDOWS.len() {
            // Arrange
            let mut context = TestAppContext::single();
            let mut shell = GroupShell::new(&mut context, side, count).expect("the windows can be docked");
            shell.run(AUTO_HIDE, FIRST);
            let names = shell.edge_names();
            assert_eq!(names.len(), count, "each window has its name on the edge: {side:?}");

            for ((id, ..), name) in TOOL_WINDOWS.into_iter().zip(names) {
                // Act
                shell.click(name);
                let contents = shell.contents();
                shell.click(first_tab(alone));

                // Assert
                let case = format!("{id} of {count} at {side:?}");
                assert_eq!(contents, [(id, alone)], "{case}: it has the whole pane");
                assert_eq!(shell.slid_out(), Some(id), "{case}: no tab can be clicked");
            }
        }
    }
}

/// Covers DOCK-002 and DOCK-034: the pin of a whole group lies for each of its windows while it is hidden, and stands upright again for the one that is docked.
#[test]
fn render_when_a_group_is_pinned_and_unpinned_should_show_it_with_the_pin_of_each_window() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = GroupShell::new(&mut context, DockSide::Bottom, TOOL_WINDOWS.len()).expect("the windows can be docked");
    let pin_of = |shown: &mut GroupShell| shown.pins().iter().map(|(icon, _)| *icon).collect::<Vec<_>>();
    let before = pin_of(&mut shell);
    shell.run(AUTO_HIDE, FIRST);

    // Act
    let mut slid_out = Vec::new();
    for name in shell.edge_names() {
        shell.click(name);
        slid_out.push(pin_of(&mut shell));
    }
    let (_, middle) = shell.pins().first().copied().expect("the window in view has a pin");
    shell.click(middle);

    // Assert
    assert_eq!((before, pin_of(&mut shell)), (vec![PIN], vec![PIN]), "docked, before and after");
    assert_eq!(slid_out, vec![vec![PIN_LYING]; TOOL_WINDOWS.len()], "in view");
}

/// Covers DOCK-005, DOCK-034 and DOCK-048: docked again, the group has its tabs, and the window that was in view is selected.
#[test]
fn render_when_a_hidden_group_is_docked_again_should_show_its_tabs_with_the_window_that_was_in_view() {
    for side in [DockSide::Right, DockSide::Bottom] {
        let [alone, _] = content_alone(side).expect("a window alone can be drawn");
        for count in 2..=TOOL_WINDOWS.len() {
            for (index, (id, ..)) in TOOL_WINDOWS.into_iter().take(count).enumerate() {
                // Arrange
                let mut context = TestAppContext::single();
                let mut shell = GroupShell::new(&mut context, side, count).expect("the windows can be docked");
                shell.run(AUTO_HIDE, FIRST);
                let name = shell.edge_names().get(index).copied().expect("each window has its name on the edge");
                shell.click(name);
                let in_view = shell.slid_out();

                // Act
                shell.run(AUTO_HIDE, id);
                let (in_front, contents, hidden) = (shell.in_front(), shell.contents(), shell.hidden_state().0);
                shell.click(first_tab(alone));

                // Assert
                let case = format!("{id} of {count} at {side:?}");
                let [(drawn, bounds)] = contents.as_slice() else { panic!("{case}: not one window is drawn, but {contents:?}") };
                assert_eq!((in_view, in_front, *drawn, hidden), (Some(id), Some(id), id, json!({})), "{case}");
                assert!(bounds.bottom() < alone.bottom() && bounds.top() == alone.top(), "{case}: the tabs are below it: {bounds:?}, alone {alone:?}");
                assert_eq!(shell.in_front(), Some(FIRST), "{case}: the first tab can be clicked");
            }
        }
    }
}

/// Covers DOCK-034 and MAINWIN-042: a press on the pin of a window that is slid into view takes its tooltip away. Once the pointer rests on the pin of the
/// window, which is docked now, the tooltip names what a press does now.
#[test]
fn render_when_the_pin_has_docked_the_window_should_not_show_its_old_tooltip() {
    let sides = [DockSide::Right, DockSide::Bottom, DockSide::Left];
    for (side, is_shown_before) in sides.into_iter().flat_map(|side| [(side, false), (side, true)]) {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, side, 1).expect("the windows can be docked");
        for command in [AUTO_HIDE, SHOW_TOOL_WINDOW] {
            shell.run(command, FIRST);
        }
        let lying = shell.window.debug_bounds(PIN_LYING).expect("the pin lies").center();
        let to_dock = tooltip_after_resting_at(&mut shell.window, lying).expect("the pin has a tooltip");
        if !is_shown_before {
            assert_eq!(tooltip_after_resting_at(&mut shell.window, point(px(1.0), px(1.0))), None, "no tooltip shows away from the pin");
            shell.window.simulate_mouse_move(lying, None, Modifiers::none());
        }

        // Act
        shell.click(lying);
        shell.window.executor().advance_clock(Duration::from_secs(1));
        shell.window.run_until_parked();

        // Assert
        let case = format!("{side:?}, shown before the press: {is_shown_before}, to dock: {to_dock:?}");
        assert_eq!(shell.window.debug_bounds("tooltip"), None, "{case}: after the press");
        assert_eq!(tooltip_after_resting_at(&mut shell.window, point(px(1.0), px(1.0))), None, "{case}: the pointer left");
        let upright = shell.window.debug_bounds(PIN).expect("the pin stands").center();
        let to_hide = tooltip_after_resting_at(&mut shell.window, upright).expect("the pin has a tooltip");
        assert!(to_hide.size.width > to_dock.size.width, "{case}: the longer text to hide, {to_hide:?}");
    }
}

/// Covers DOCK-060: beside the inner edge of a window that is slid into view lies a splitter, as wide as the one beside a docked pane and along the whole
/// edge. A window that is hidden has none.
#[test]
fn render_when_a_window_is_slid_into_view_should_have_a_splitter_beside_its_inner_edge() {
    let width = px(Theme::dark().metrics.splitter_width.get());
    for side in DockSide::ALL {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, side, 1).expect("the windows can be docked");
        shell.run(AUTO_HIDE, FIRST);
        let while_hidden = shell.window.debug_bounds(SPLITTER);

        // Act
        shell.run(SHOW_TOOL_WINDOW, FIRST);

        // Assert
        let case = format!("{side:?}");
        let Some([splitter, pane]) = shell.splitter_and_content() else { panic!("{case}: the splitter or the window is not drawn") };
        let ([across, along], [_, edge]) = (lengths(side, splitter), lengths(side, pane));
        assert_eq!(while_hidden, None, "{case}: a hidden window has no splitter");
        assert_eq!(across, width, "{case}: it is as wide as a splitter between panes: {splitter:?}");
        assert!(along >= edge, "{case}: it lies along the whole edge: {splitter:?}, window {pane:?}");
        assert!(gap_toward_documents(side, splitter, pane) >= px(0.0), "{case}: it lies toward the documents: {splitter:?}, window {pane:?}");
    }
}

/// Covers DOCK-060: dragging the splitter moves the inner edge of the window with the pointer, toward the documents and back. The window stays in view and
/// keeps the focus.
#[test]
fn render_when_the_splitter_beside_a_window_slid_into_view_is_dragged_should_resize_the_window() {
    let cases = DockSide::ALL.into_iter().flat_map(|side| [(side, 60.0_f32), (side, -30.0_f32)]);
    for (side, distance) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = slid_into_view(&mut context, side).expect("the window can be hidden and shown");
        let [splitter, pane] = shell.splitter_and_content().expect("the splitter and the window are drawn");
        let from = splitter.center();
        let to = from + toward_documents(side, distance);

        // Act
        shell.drag(from, to);

        // Assert
        let case = format!("{side:?} by {distance}");
        let Some([moved, resized]) = shell.splitter_and_content() else { panic!("{case}: the splitter or the window is not drawn any more") };
        let ([before, _], [after, _]) = (lengths(side, pane), lengths(side, resized));
        let off = moved.center() - to;
        assert!((after - before - px(distance)).abs() <= px(1.0), "{case}: the window is {after:?} after {before:?}");
        assert!(off.x.abs() <= px(1.0) && off.y.abs() <= px(1.0), "{case}: the splitter is where the pointer is: {moved:?}, pointer {to:?}");
        assert_eq!((shell.slid_out(), shell.has_focus(FIRST)), (Some(FIRST), true), "{case}: the window stays in view with the focus");
    }
}

/// Covers DOCK-060 with DOCK-059: Esc during the drag ends it. The window keeps the size that it has by then, wherever the pointer goes afterwards, and stays
/// in view.
#[test]
fn render_when_escape_is_pressed_while_the_splitter_is_dragged_should_leave_the_window_as_large_as_it_is_by_then() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = slid_into_view(&mut context, DockSide::Bottom).expect("the window can be hidden and shown");
    let [splitter, pane] = shell.splitter_and_content().expect("the splitter and the window are drawn");
    let from = splitter.center();
    shell.press(from);
    shell.drag_to(from + toward_documents(DockSide::Bottom, 40.0));
    let by_then = shell.splitter_and_content();

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.drag_to(from + toward_documents(DockSide::Bottom, 90.0));
    shell.release(from + toward_documents(DockSide::Bottom, 90.0));

    // Assert
    let [_, taller] = by_then.expect("the window is in view during the drag");
    assert!(taller.size.height > pane.size.height, "the drag made it taller: {taller:?} after {pane:?}");
    assert_eq!(shell.splitter_and_content(), by_then, "Esc leaves it as it is");
    assert_eq!(shell.slid_out(), Some(FIRST), "it stays in view");
}

/// Covers DOCK-060: the command gives the window slid into view a share of the width or height of the area of the panes, and agents read that share.
#[test]
fn resize_slid_out_window_when_run_should_give_the_window_that_share_of_the_area() {
    for side in DockSide::ALL {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = slid_into_view(&mut context, side).expect("the window can be hidden and shown");
        let area = shell.window.debug_bounds("document-area").expect("the documents are drawn");
        let at_first = shell.slid_out_share();

        // Act
        let outcome = shell.resize_slid_out("0.5");

        // Assert
        let case = format!("{side:?}");
        let Some([splitter, _]) = shell.splitter_and_content() else { panic!("{case}: the splitter or the window is not drawn") };
        let share = share_of_area(side, splitter, area);
        assert_eq!((outcome, at_first, shell.slid_out_share()), (CommandOutcome::Completed, Value::Null, json!(0.5)), "{case}");
        assert!((share - 0.5).abs() < 0.01, "{case}: the window takes {share} of the area");
    }
}

/// Covers DOCK-060: the share stays between 5% and 95%, as for a splitter between panes.
#[test]
fn resize_slid_out_window_when_the_share_is_beyond_a_limit_should_stop_at_the_limit() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = slid_into_view(&mut context, DockSide::Bottom).expect("the window can be hidden and shown");
    let cases = [("0.05", 0.05_f32), ("0.95", 0.95), ("0.01", 0.05), ("0", 0.05), ("-3", 0.05), ("0.99", 0.95), ("1e30", 0.95)];

    for (written, kept) in cases {
        // Act
        let outcome = shell.resize_slid_out(written);

        // Assert
        assert_eq!((outcome, shell.slid_out_share()), (CommandOutcome::Completed, json!(kept)), "{written}");
    }
}

/// Covers DOCK-060 and AGENTS.md rule 30: without a window slid into view, or with a share that is no number, the command refuses and nothing changes.
#[test]
fn resize_slid_out_window_when_it_cannot_run_should_refuse_and_change_nothing() {
    let cases = [
        ("no window is slid into view", false, Some("0.5")),
        ("no share", true, None),
        ("a word", true, Some("wide")),
        ("not a number", true, Some("NaN")),
        ("without end", true, Some("inf")),
    ];
    for (case, is_in_view, share) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let mut shell = GroupShell::new(&mut context, DockSide::Bottom, 1).expect("the windows can be docked");
        shell.run(AUTO_HIDE, FIRST);
        if is_in_view {
            shell.run(SHOW_TOOL_WINDOW, FIRST);
        }
        let before = (shell.docking_state(), shell.contents());
        let arguments = share.map_or_else(CommandArguments::default, |written| CommandArguments::default().with("share", written));

        // Act
        let outcome = shell.run_with(RESIZE_SLID_OUT_WINDOW, &arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{case}: {outcome:?}");
        assert_eq!((shell.docking_state(), shell.contents()), before, "{case}");
    }
}

/// Covers DOCK-060 with DOCK-048: the size belongs to the hidden group. Each of its windows slides into view at that size, also after one was slid back.
#[test]
fn resize_slid_out_window_when_the_hidden_group_has_several_windows_should_resize_each_of_them() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = GroupShell::new(&mut context, DockSide::Bottom, TOOL_WINDOWS.len()).expect("the windows can be docked");
    for command in [AUTO_HIDE, SHOW_TOOL_WINDOW] {
        shell.run(command, FIRST);
    }
    let at_first = shell.contents();

    // Act
    let outcome = shell.resize_slid_out("0.5");

    // Assert
    let resized = shell.contents();
    let ([(_, small)], [(_, large)]) = (at_first.as_slice(), resized.as_slice()) else { panic!("not one window is drawn: {at_first:?}, {resized:?}") };
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(large.size.height > small.size.height, "half of the area is more than it had: {large:?} after {small:?}");
    assert_eq!(shell.run_with(SLIDE_IN, &CommandArguments::default()), CommandOutcome::Completed);
    for (id, ..) in TOOL_WINDOWS {
        shell.run(SHOW_TOOL_WINDOW, id);
        assert_eq!(shell.contents(), [(id, *large)], "{id} slides into view as large");
    }
}

/// Covers DOCK-060 with DOCK-036: Reset Window Layout forgets the size that the window slid into view was given.
#[test]
fn reset_window_layout_when_a_window_slid_into_view_was_resized_should_forget_its_size() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut shell = slid_into_view(&mut context, DockSide::Right).expect("the window can be hidden and shown");
    let at_first = shell.contents();
    let resized = shell.resize_slid_out("0.5");
    let larger = shell.contents();

    // Act
    let reset = shell.run_with(RESET_WINDOW_LAYOUT, &CommandArguments::default());
    for command in [AUTO_HIDE, SHOW_TOOL_WINDOW] {
        shell.run(command, FIRST);
    }

    // Assert
    assert_eq!((resized, reset), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_ne!(larger, at_first, "the command had resized it");
    assert_eq!((shell.contents(), shell.slid_out_share()), (at_first, Value::Null), "it is as large as at first again");
}
