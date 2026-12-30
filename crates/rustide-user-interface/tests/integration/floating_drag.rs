//! Integration tests for dragging a floating tool window onto the dock guides, [`DockArea::floating_window_moved`] (DOCK-055 with DOCK-027, DOCK-028, DOCK-043,
//! DOCK-056 and DOCK-058). The system moves the window, so the tests say where the pointer is, as the watch of the platform does. Places are those in the main
//! window.

use gpui::{
    AnyWindowHandle, AppContext as _, Bounds, Entity, Modifiers, MouseButton, MouseDownEvent, Pixels, Point, TestAppContext, VisualTestContext, point, px, size,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK_TOOL_WINDOW, DockArea, DockSide, DockTarget, DockingService, FLOAT, FloatingMove, GroupId, GroupPosition,
    OPEN_FILE, POSITION_MENU, SHOW_TOOL_WINDOW, StateRegistry, StatusMessage, ToolWindowArrangement, ToolWindowEntry, ToolWindowId, register_tool_window,
    tool_window,
};
use serde_json::{Value, json};

use crate::{
    dock_guides::refusal_of,
    docking::{BlankToolWindow, EXPLORER, OUTPUT, docked_tool_windows, refusal, run_for},
    document_well::{bounds_of, file, run, shell},
    tool_window_arrangement::begin,
};

/// A third tool window, which stays docked at the right.
const PROPERTIES: ToolWindowId = ToolWindowId::new("properties");

/// The four sides.
const SIDES: [DockSide; 4] = [DockSide::Left, DockSide::Top, DockSide::Right, DockSide::Bottom];

/// The plate behind the cross of targets.
const CROSS_PLATE: &str = "dock-cross-plate";

/// The area that the dragged window would take.
const PREVIEW: &str = "drop-preview";

/// The piece of the preview that shows the place of the tab.
const PREVIEW_TAB: &str = "drop-preview-tab";

/// A plate that shows with every guide.
const EDGE_PLATE: &str = "dock-edge-plate-left";

/// What people see of a tab group: its open tabs in their order, the one in view, and whether the group floats.
type Tabs = (Vec<ToolWindowId>, Option<ToolWindowId>, bool);

/// The main window with one document and the properties docked at the right, and a floating window with the explorer and the output as tabs, which shows the
/// explorer.
struct FloatingShell {
    /// The main window.
    main: VisualTestContext,
    /// Its dock area.
    area: Entity<DockArea>,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The floating window.
    floating: AnyWindowHandle,
    /// The floating group.
    group: GroupId,
}

impl FloatingShell {
    /// Opens both windows.
    ///
    /// # Errors
    ///
    /// Returns what could not be set up.
    fn new(context: &mut TestAppContext) -> Result<Self, String> {
        let (_solution, documents, _views) =
            shell(context, |path| path.extension().is_some_and(|extension| extension == "txt")).map_err(|error| error.to_string())?;
        let docking = docked_tool_windows(context).map_err(|error| error.to_string())?;
        context
            .update(|app| {
                let view = app.new(|view_context| BlankToolWindow::new(view_context));
                let registration = tool_window(ToolWindowEntry::new("Properties", &view, app), DockSide::Right);
                register_tool_window(app, &docking, PROPERTIES, registration, Command::new(CommandId::new("test.show-properties"), "Properties"))
            })
            .map_err(|error| error.to_string())?;
        run(context, OPEN_FILE, Some(&file("first.txt")));
        let area_docking = docking.clone();
        let (area, window) = context.add_window_view(move |window, window_context| DockArea::new(area_docking, documents, window, window_context));
        let mut main = window.clone();
        let main_window = main.update(|drawn, _| drawn.window_handle());
        run_for(&main, FLOAT, EXPLORER);
        let group = main.read(|app| docking.read(app).layout().group_of(EXPLORER).map(|found| found.id)).ok_or("the explorer is not there")?;
        dock(&mut main, OUTPUT, &format!("group:{}:center", group.0), None);
        run_for(&main, SHOW_TOOL_WINDOW, EXPLORER);
        main.run_until_parked();
        let floating = main.windows().into_iter().find(|handle| *handle != main_window).ok_or("the explorer has no window")?;
        Ok(Self { main, area, docking, floating, group })
    }

    /// Tells the dock area of `step`, without letting anything else happen.
    fn tell(&mut self, step: FloatingMove) {
        let (area, group) = (self.area.clone(), self.group);
        self.main.update(|_, app| area.update(app, |dock_area, area_context| dock_area.floating_window_moved(group, step, area_context)));
    }

    /// Moves the pointer to `position` with the button down, and lets everything draw.
    fn move_to(&mut self, position: Option<Point<Pixels>>) {
        self.tell(FloatingMove::Moved { position, is_control_held: false });
        self.main.run_until_parked();
    }

    /// Tells that Ctrl is held or not while the pointer is at `position`, and lets everything draw.
    fn hold_control(&mut self, position: Point<Pixels>, is_control_held: bool) {
        self.tell(FloatingMove::Moved { position: Some(position), is_control_held });
        self.main.run_until_parked();
    }

    /// Lets the window go with the pointer at `position`, and lets everything draw.
    fn release(&mut self, position: Option<Point<Pixels>>) {
        self.tell(FloatingMove::Ended { position, is_control_held: false });
        self.main.run_until_parked();
    }

    /// Returns where the document area is. Its corner is that of the area of all panes, because it is the first one.
    fn document_area(&mut self) -> Bounds<Pixels> {
        bounds_of(&mut self.main, "document-area".to_owned()).unwrap_or_default()
    }

    /// Returns a place in the document area that is on no target.
    fn aside(&mut self) -> Point<Pixels> {
        self.document_area().origin + point(px(10.0), px(10.0))
    }

    /// Returns a place in the pane of the properties that is on no target.
    fn over_properties(&mut self) -> Point<Pixels> {
        let documents = self.document_area();
        point(documents.right() + px(40.0), documents.top() + px(60.0))
    }

    /// Returns the windows that are open now.
    fn windows(&self) -> Vec<VisualTestContext> {
        self.main.windows().into_iter().map(|handle| VisualTestContext::from_window(handle, &self.main)).collect()
    }

    /// Returns the window in which the guides are drawn, if there are any, whichever window that is.
    fn guide_window(&self) -> Option<VisualTestContext> {
        self.windows().into_iter().find_map(|mut window| bounds_of(&mut window, EDGE_PLATE.to_owned()).is_some().then_some(window))
    }

    /// Returns where the part `selector` of the guides is drawn, in the places of the main window. The guides have a window of their own over the panes, and
    /// count from its corner.
    fn guide(&mut self, selector: &str) -> Option<Bounds<Pixels>> {
        let corner = self.document_area().origin;
        let mut window = self.guide_window()?;
        bounds_of(&mut window, selector.to_owned()).map(|bounds| bounds + corner)
    }

    /// Returns where `target` is drawn, if it is.
    fn target(&mut self, target: DockTarget) -> Option<Bounds<Pixels>> {
        self.guide(&format!("dock-target-{target}"))
    }

    /// Returns whether any window draws something of the guides or of the preview.
    fn is_anything_drawn(&self) -> bool {
        let is_in = |mut window: VisualTestContext| {
            [EDGE_PLATE, CROSS_PLATE, PREVIEW].into_iter().any(|selector| bounds_of(&mut window, selector.to_owned()).is_some())
        };
        self.windows().into_iter().any(is_in)
    }

    /// Drags the window over the document area and onto `target`, where it stays.
    ///
    /// # Errors
    ///
    /// Returns that the target is not drawn.
    fn drag_onto(&mut self, target: DockTarget) -> Result<Point<Pixels>, String> {
        let aside = self.aside();
        self.move_to(Some(aside));
        let position = self.target(target).ok_or_else(|| format!("{target} is not drawn"))?.center();
        self.move_to(Some(position));
        Ok(position)
    }

    /// Returns the part `layout` of the state `shell.docking`.
    fn layout(&self) -> Value {
        let state = self.main.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default();
        state.get("layout").cloned().unwrap_or_default()
    }

    /// Returns what people see of the group of `id`; nothing at all when it is in none.
    fn tabs_with(&self, id: ToolWindowId) -> Tabs {
        self.main.read(|app| {
            let layout = self.docking.read(app).layout();
            layout.group_of(id).map_or_default(|group| (layout.open_windows(group), layout.shown_window(group), layout.is_floating(id)))
        })
    }

    /// Returns the number of the group of the properties.
    fn neighbor(&self) -> GroupId {
        self.main.read(|app| self.docking.read(app).layout().group_of(PROPERTIES).map_or(GroupId(0), |group| group.id))
    }

    /// Returns where the tab of `id` is drawn in the main window.
    fn docked_tab(&mut self, id: ToolWindowId) -> Option<Bounds<Pixels>> {
        bounds_of(&mut self.main, format!("tool-window-tab-{id}"))
    }

    /// Returns the part `drag` of the state `shell.docking`.
    fn drag_state(&self) -> Value {
        let state = self.main.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default();
        state.get("drag").cloned().unwrap_or_default()
    }

    /// Returns the text of the status bar.
    fn status(&self) -> String {
        self.main.read(|app| StatusMessage::text(app).to_string())
    }
}

/// Docks `id` to `target` as automation does, with the argument `wholeGroup` when there is a value for it.
fn dock(window: &mut VisualTestContext, id: ToolWindowId, target: &str, whole_group: Option<&str>) -> CommandOutcome {
    let arguments = CommandArguments::default().with("toolWindow", id.as_str()).with("target", target);
    let arguments = whole_group.iter().fold(arguments, |given, value| given.with("wholeGroup", *value));
    let outcome = window.update(|_, app| CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app));
    window.run_until_parked();
    outcome
}

/// Returns the tabs of the floating window as they are from the start, in a group that floats or is docked.
fn both_tabs(is_floating: bool) -> Tabs {
    (vec![EXPLORER, OUTPUT], Some(EXPLORER), is_floating)
}

/// Returns whether `one` and `other` are the same place, apart from one pixel.
fn is_near(one: Pixels, other: Pixels) -> bool {
    (one - other).abs() <= px(1.0)
}

/// Covers DOCK-055: the guides are in a window of their own, since the dragged window lies over the main one. It covers the panes and takes the keys from
/// nobody.
#[test]
fn floating_window_moved_when_the_pointer_is_over_the_main_window_should_show_the_guides_in_a_window_over_the_panes() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let floating = floating_shell.floating;
    let mut dragged = VisualTestContext::from_window(floating, &floating_shell.main);
    dragged.update(|window, _| window.activate_window());
    dragged.run_until_parked();
    let was_drawn = floating_shell.is_anything_drawn();
    let (documents, aside) = (floating_shell.document_area(), floating_shell.aside());

    // Act
    floating_shell.move_to(Some(aside));

    // Assert
    let (main_window, active) = floating_shell.main.update(|window, app| (window.window_handle(), app.active_window()));
    let mut guides = floating_shell.guide_window().expect("the guides are drawn");
    let (guide_window, guide_size) = guides.update(|window, _| (window.window_handle(), window.viewport_size()));
    let plate = floating_shell.guide(CROSS_PLATE).expect("the cross is drawn");
    assert!(!was_drawn && guide_window != main_window && guide_window != floating, "the guides have no window of their own");
    assert!(bounds_of(&mut floating_shell.main, EDGE_PLATE.to_owned()).is_none(), "the main window draws guides, too");
    assert!(is_near(plate.center().x, documents.center().x) && is_near(plate.center().y, documents.center().y), "{plate:?}, {documents:?}");
    assert!(is_near(guide_size.height, documents.size.height) && guide_size.width > documents.size.width, "{guide_size:?}, {documents:?}");
    assert_eq!((active, floating_shell.tabs_with(EXPLORER)), (Some(floating), both_tabs(true)));
}

/// Covers DOCK-055: the cross goes from pane to pane with the pointer, and there is nothing while the pointer is elsewhere or over another window.
#[test]
fn floating_window_moved_when_the_pointer_leaves_the_main_window_should_hide_the_guides_until_it_is_back() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let (aside, over_properties) = (floating_shell.aside(), floating_shell.over_properties());
    let over_group = DockTarget::Group { group: floating_shell.neighbor(), position: GroupPosition::Center };
    let over_documents = DockTarget::Documents(GroupPosition::Center);

    // Act
    floating_shell.move_to(None);
    let is_drawn_at_first = floating_shell.is_anything_drawn();
    floating_shell.move_to(Some(aside));
    let at_the_documents = (floating_shell.target(over_documents).is_some(), floating_shell.target(over_group).is_some());
    floating_shell.move_to(Some(over_properties));
    let at_the_group = (floating_shell.target(over_documents).is_some(), floating_shell.target(over_group).is_some());
    floating_shell.move_to(None);
    let is_drawn_outside = floating_shell.is_anything_drawn();
    floating_shell.move_to(Some(aside));

    // Assert
    assert_eq!((is_drawn_at_first, is_drawn_outside), (false, false));
    assert_eq!((at_the_documents, at_the_group), ((true, false), (false, true)));
    assert!(floating_shell.is_anything_drawn(), "the guides did not come back");
}

/// Covers DOCK-028 and DOCK-055: the whole window docks where the preview was, with its tabs in their order and the same one in view, and then has the focus.
#[test]
fn floating_window_moved_when_it_ends_on_a_target_should_dock_the_whole_window_there() {
    let beside_documents = SIDES.map(|side| DockTarget::Documents(GroupPosition::Outside(side)));
    for target in beside_documents.into_iter().chain(SIDES.map(DockTarget::MainWindowEdge)) {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let windows_before = floating_shell.windows().len();
        let position = floating_shell.drag_onto(target).expect("the target is drawn");
        let preview = floating_shell.guide(PREVIEW).unwrap_or_else(|| panic!("{target}: there is no preview"));

        // Act
        floating_shell.release(Some(position));

        // Assert
        let tab = bounds_of(&mut floating_shell.main, "tool-window-tab-explorer".to_owned()).unwrap_or_else(|| panic!("{target}: no tab in the main window"));
        assert_eq!(floating_shell.tabs_with(EXPLORER), both_tabs(false), "{target}");
        // The service of the test gives an edge a little more room than the theme that the preview goes by.
        assert!(preview.dilate(px(40.0)).contains(&tab.center()), "{target}: the tab is at {tab:?}, the preview was at {preview:?}");
        assert_eq!(floating_shell.windows().len(), windows_before - 1, "{target}: the window of the group or of the guides is still there");
        assert!(!floating_shell.is_anything_drawn(), "{target}: the guides are still there");
        let docking = floating_shell.docking.clone();
        let (active, is_focused) = floating_shell.main.update(|window, app| {
            let service = docking.read(app);
            let handle = service.tool_window(EXPLORER).map(|registered| registered.entry.focus_handle().clone());
            (service.to_json().get("active").cloned(), handle.is_some_and(|focus| focus.is_focused(window)))
        });
        assert_eq!((active, is_focused), (Some(Value::from("explorer")), true), "{target}");
    }
}

/// Covers DOCK-028 and DOCK-055 for the targets over a pane of tool windows.
#[test]
fn floating_window_moved_when_it_ends_over_tool_windows_should_join_or_split_their_pane() {
    for position in [GroupPosition::Center, GroupPosition::Inside(DockSide::Top), GroupPosition::Outside(DockSide::Bottom)] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let over_properties = floating_shell.over_properties();
        let target = DockTarget::Group { group: floating_shell.neighbor(), position };
        floating_shell.move_to(Some(over_properties));
        let place = floating_shell.target(target).expect("the target is drawn").center();

        // Act
        floating_shell.release(Some(place));

        // Assert
        let joined = (vec![PROPERTIES, EXPLORER, OUTPUT], Some(EXPLORER), false);
        let expected = if position == GroupPosition::Center { joined } else { both_tabs(false) };
        assert_eq!(floating_shell.tabs_with(EXPLORER), expected, "{position:?}");
        assert!(!floating_shell.is_anything_drawn(), "{position:?}: the guides are still there");
    }
}

/// Covers DOCK-043 and DOCK-055: away from every guide the window stays where the system put it. Where it ends counts, not where it was last told to be.
#[test]
fn floating_window_moved_when_it_ends_on_no_target_should_leave_the_window_where_it_is() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let aside = floating_shell.aside();
    let (before, windows_before, status) = (floating_shell.layout(), floating_shell.windows().len(), floating_shell.status());

    for end in [Some(aside), None] {
        floating_shell.drag_onto(DockTarget::MainWindowEdge(DockSide::Left)).expect("the target is drawn");

        // Act
        floating_shell.release(end);

        // Assert
        assert_eq!(floating_shell.layout(), before, "{end:?}");
        assert_eq!((floating_shell.windows().len(), floating_shell.status()), (windows_before, status.clone()), "{end:?}");
        assert!(!floating_shell.is_anything_drawn(), "{end:?}: the guides are still there");
    }
}

/// The last step may be at another place than the one before, and then this place counts.
#[test]
fn floating_window_moved_when_it_ends_on_a_target_it_was_not_told_to_be_on_should_dock_it_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let aside = floating_shell.aside();
    floating_shell.move_to(Some(aside));
    let target = floating_shell.target(DockTarget::Documents(GroupPosition::Outside(DockSide::Left))).expect("the target is drawn");

    // Act
    floating_shell.release(Some(target.center()));

    // Assert
    assert_eq!(floating_shell.tabs_with(EXPLORER), both_tabs(false));
}

/// Covers DOCK-055 and DOCK-056: a target that is not implemented has no preview. A drop says so in words for people, and the window goes on floating.
#[test]
fn floating_window_moved_when_it_ends_on_a_target_that_is_not_implemented_should_say_so_and_stay() {
    for position in [GroupPosition::Center, GroupPosition::Inside(DockSide::Right)] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let (target, before) = (DockTarget::Documents(position), floating_shell.layout());
        let place = floating_shell.drag_onto(target).expect("the target is drawn");
        let preview = floating_shell.guide(PREVIEW);

        // Act
        floating_shell.release(Some(place));

        // Assert
        assert_eq!(preview, None, "{target}");
        assert_eq!((floating_shell.status().as_str(), floating_shell.layout()), (refusal_of(target), before), "{target}");
        assert!(!floating_shell.is_anything_drawn(), "{target}: the guides are still there");
    }
}

/// Covers DOCK-027 and DOCK-055: with Ctrl there is nothing to see and nothing docks. What is held at the end decides, also when it was not told before.
#[test]
fn floating_window_moved_when_control_is_held_should_show_nothing_and_dock_nothing() {
    for (is_held_before, is_held_at_the_end) in [(true, true), (true, false), (false, true)] {
        // Arrange
        let case = format!("held before: {is_held_before}, at the end: {is_held_at_the_end}");
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let before = floating_shell.layout();
        let position = floating_shell.drag_onto(DockTarget::MainWindowEdge(DockSide::Left)).expect("the target is drawn");

        // Act
        floating_shell.hold_control(position, true);
        let is_drawn_while_held = floating_shell.is_anything_drawn();
        floating_shell.hold_control(position, false);
        let is_drawn_again = floating_shell.guide(PREVIEW).is_some();
        floating_shell.hold_control(position, is_held_before);
        floating_shell.tell(FloatingMove::Ended { position: Some(position), is_control_held: is_held_at_the_end });
        floating_shell.main.run_until_parked();

        // Assert
        assert_eq!((is_drawn_while_held, is_drawn_again), (false, true), "{case}");
        assert_eq!(floating_shell.tabs_with(EXPLORER), both_tabs(is_held_at_the_end), "{case}");
        assert_eq!(floating_shell.layout() == before, is_held_at_the_end, "{case}");
        assert!(!floating_shell.is_anything_drawn(), "{case}: the guides are still there");
    }
}

/// Covers DOCK-055: Esc ends the drag on a target, and nothing docks, also when an end is told after it.
#[test]
fn floating_window_moved_when_it_is_cancelled_should_dock_nothing_and_hide_the_guides() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let (before, windows_before) = (floating_shell.layout(), floating_shell.windows().len());
    let position = floating_shell.drag_onto(DockTarget::MainWindowEdge(DockSide::Left)).expect("the target is drawn");

    // Act
    floating_shell.tell(FloatingMove::Cancelled);
    floating_shell.main.run_until_parked();
    let is_drawn = floating_shell.is_anything_drawn();
    floating_shell.release(Some(position));

    // Assert
    assert!(!is_drawn, "the guides are still there");
    assert_eq!((floating_shell.layout(), floating_shell.windows().len()), (before, windows_before));
}

/// The window of the guides opens a little after the first step. A drag that is over before that leaves none behind.
#[test]
fn floating_window_moved_when_it_ends_at_once_should_leave_no_window_of_the_guides() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let (aside, windows_before) = (floating_shell.aside(), floating_shell.windows().len());
    floating_shell.move_to(Some(aside));
    let was_drawn = floating_shell.is_anything_drawn();
    floating_shell.release(Some(aside));

    for end in [FloatingMove::Ended { position: Some(aside), is_control_held: false }, FloatingMove::Cancelled] {
        // Act
        floating_shell.tell(FloatingMove::Moved { position: Some(aside), is_control_held: false });
        floating_shell.tell(end);
        floating_shell.main.run_until_parked();

        // Assert
        assert_eq!((floating_shell.windows().len(), floating_shell.is_anything_drawn()), (windows_before, false), "{end:?}");
    }
    assert!(was_drawn, "a drag that goes on shows no guides");
}

/// Two drags in a row: the second one begins with nothing of the first, and the cross is over the pane under the pointer at once.
#[test]
fn floating_window_moved_when_it_is_dragged_again_should_begin_anew() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let (aside, over_properties) = (floating_shell.aside(), floating_shell.over_properties());
    floating_shell.drag_onto(DockTarget::Documents(GroupPosition::Outside(DockSide::Left))).expect("the target is drawn");
    floating_shell.tell(FloatingMove::Ended { position: Some(aside), is_control_held: true });
    floating_shell.main.run_until_parked();
    let is_drawn_between = floating_shell.is_anything_drawn();

    // Act
    floating_shell.move_to(Some(over_properties));
    let neighbor = floating_shell.neighbor();
    let center = floating_shell.target(DockTarget::Group { group: neighbor, position: GroupPosition::Center });
    floating_shell.release(center.map(|bounds| bounds.center()));

    // Assert
    assert!(!is_drawn_between, "the guides of the first drag stayed");
    assert_eq!(floating_shell.tabs_with(EXPLORER), (vec![PROPERTIES, EXPLORER, OUTPUT], Some(EXPLORER), false));
}

/// Covers DOCK-058 for a floating window: the cross waits while the pointer is on its plate, also where that reaches beyond its pane.
#[test]
fn floating_window_moved_when_the_pointer_is_on_the_plate_beyond_the_pane_should_keep_the_cross() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let cross = 5.0 * Theme::dark().metrics.dock_target_size.get();
    floating_shell.main.simulate_resize(size(px(cross), px(4.0 * cross)));
    floating_shell.main.run_until_parked();
    let documents = floating_shell.document_area();
    let target = DockTarget::Documents(GroupPosition::Outside(DockSide::Right));
    floating_shell.move_to(Some(documents.center()));
    let bounds = floating_shell.target(target).expect("the target is drawn");

    // Act
    floating_shell.move_to(Some(bounds.center()));
    let stays = floating_shell.target(target) == Some(bounds);
    floating_shell.release(Some(bounds.center()));

    // Assert
    assert!(bounds.center().x > documents.right(), "{bounds:?} is inside {documents:?}");
    assert!(stays, "the cross went away from the pointer");
    assert_eq!(floating_shell.tabs_with(EXPLORER), both_tabs(false));
}

/// The group may close or dock while it is dragged, for example by an agent. The drag is over then: the guides go, and its end does nothing.
#[test]
fn floating_window_moved_when_the_group_is_gone_should_end_the_drag() {
    for way in ["closed", "docked"] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let position = floating_shell.drag_onto(DockTarget::MainWindowEdge(DockSide::Left)).expect("the target is drawn");
        let was_drawn = floating_shell.is_anything_drawn();

        // Act
        for id in [EXPLORER, OUTPUT] {
            if way == "closed" {
                run_for(&floating_shell.main, CLOSE_TOOL_WINDOW, id);
            } else {
                dock(&mut floating_shell.main, id, "edge:right", None);
            }
        }
        floating_shell.main.run_until_parked();
        let (after, is_drawn, window_count) = (floating_shell.layout(), floating_shell.is_anything_drawn(), floating_shell.windows().len());
        floating_shell.move_to(Some(position));
        let is_drawn_by_a_late_step = floating_shell.is_anything_drawn();
        floating_shell.release(Some(position));

        // Assert
        assert!(was_drawn, "{way}: the drag showed no guides");
        assert_eq!((is_drawn, is_drawn_by_a_late_step, window_count), (false, false, 1), "{way}");
        assert_eq!(floating_shell.layout(), after, "{way}: the end of the drag changed something");
    }
}

/// Covers DOCK-064: the drag is over when a feature switches to another arrangement, although the window stays where it is. The system goes on moving it, but
/// there are no guides, and letting go docks nothing. The next drag is as every other one.
#[test]
fn floating_window_moved_when_the_arrangement_changes_should_end_the_drag_until_the_next_one() {
    // Arrange
    let comparing = ToolWindowArrangement { name: "comparing", opens: &[] };
    let edge = DockTarget::MainWindowEdge(DockSide::Left);
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let position = floating_shell.drag_onto(edge).expect("the target is drawn");
    let was_drawn = floating_shell.is_anything_drawn();
    let docking = floating_shell.docking.clone();

    // Act
    floating_shell.main.update(|_, app| begin(&docking, comparing, app));
    floating_shell.main.run_until_parked();
    let is_drawn = floating_shell.is_anything_drawn();
    floating_shell.move_to(Some(position));
    let is_drawn_by_a_late_step = floating_shell.is_anything_drawn();
    floating_shell.release(Some(position));
    let (after, handles) = (floating_shell.tabs_with(EXPLORER), floating_shell.main.windows());
    let next = floating_shell.drag_onto(edge);
    floating_shell.release(next.as_ref().ok().copied());

    // Assert
    assert_eq!((was_drawn, is_drawn, is_drawn_by_a_late_step), (true, false, false));
    assert_eq!((after, handles.contains(&floating_shell.floating)), (both_tabs(true), true));
    assert!(next.is_ok(), "{next:?}");
    assert_eq!(floating_shell.tabs_with(EXPLORER), both_tabs(false));
}

/// Covers DOCK-064: the window position menu closes with the switch in a floating window that stays, too.
#[test]
fn request_position_menu_when_the_arrangement_changes_should_close_the_menu_of_a_floating_window() {
    // Arrange
    let comparing = ToolWindowArrangement { name: "comparing", opens: &[] };
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let mut floating = VisualTestContext::from_window(floating_shell.floating, &floating_shell.main);
    run_for(&floating_shell.main, POSITION_MENU, EXPLORER);
    floating.run_until_parked();
    let was_open = floating.debug_bounds("menu-0").is_some();
    let docking = floating_shell.docking.clone();

    // Act
    floating_shell.main.update(|_, app| begin(&docking, comparing, app));
    floating.run_until_parked();

    // Assert
    assert_eq!((was_open, floating.debug_bounds("menu-0").is_some()), (true, false));
}

/// Covers EXITING-002 for a drag: closing the solution does not disturb it, and closing Rustide leaves no window of the guides behind.
#[test]
fn floating_window_moved_when_the_solution_or_rustide_closes_should_leave_no_guides() {
    for (command, windows_left) in [("file.close-solution", 2), ("file.exit", 0)] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let position = floating_shell.drag_onto(DockTarget::MainWindowEdge(DockSide::Left)).expect("the target is drawn");
        let was_drawn = floating_shell.is_anything_drawn();

        // Act
        context.update(|app| CommandDispatcher::run(CommandId::new(command), &CommandArguments::default(), app));
        context.run_until_parked();
        let is_open = !context.windows().is_empty();
        if is_open {
            floating_shell.tell(FloatingMove::Ended { position: Some(position), is_control_held: true });
            context.run_until_parked();
        }

        // Assert
        assert!(was_drawn, "{command}: the drag showed no guides");
        assert_eq!(context.windows().len(), windows_left, "{command}");
    }
}

/// The system has the pointer during the move. What the main window hears of it meanwhile neither moves nor ends the drag.
#[test]
fn floating_window_moved_when_the_main_window_hears_the_mouse_should_go_by_the_steps_alone() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let target = DockTarget::Documents(GroupPosition::Outside(DockSide::Left));
    let position = floating_shell.drag_onto(target).expect("the target is drawn");
    let (aside, preview) = (floating_shell.aside(), floating_shell.guide(PREVIEW));

    // Act
    floating_shell.main.simulate_mouse_move(aside, None, Modifiers::control());
    floating_shell.main.simulate_mouse_up(aside, MouseButton::Left, Modifiers::none());
    floating_shell.main.run_until_parked();
    let preview_after = floating_shell.guide(PREVIEW);
    floating_shell.release(Some(position));

    // Assert
    assert!(preview.is_some() && preview_after == preview, "{preview:?} became {preview_after:?}");
    assert_eq!(floating_shell.tabs_with(EXPLORER), both_tabs(false));
}

/// Covers DOCK-055 for a desktop that does not tell where windows and pointer are: no guides show when the window changes, and Ctrl + double-click (DOCK-029)
/// and the window position menu (DOCK-021) still dock it.
#[test]
fn render_when_nothing_tells_of_moves_should_show_no_guides_and_still_dock_by_menu_and_double_click() {
    for way in ["the double click", "the menu"] {
        // Arrange
        let mut context = TestAppContext::single();
        let floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let mut floating = VisualTestContext::from_window(floating_shell.floating, &floating_shell.main);
        floating.simulate_resize(size(px(420.0), px(480.0)));
        floating.run_until_parked();
        let is_drawn = floating_shell.is_anything_drawn();

        // Act
        if way == "the menu" {
            run_for(&floating_shell.main, POSITION_MENU, EXPLORER);
            floating.run_until_parked();
            let row = bounds_of(&mut floating, "menu-0-row-1".to_owned()).expect("the menu has the row Dock");
            floating.simulate_click(row.center(), Modifiers::none());
        } else {
            let position = bounds_of(&mut floating, "tool-window-title-text".to_owned()).expect("the title is drawn").center();
            // The window closes with the press, so nothing hears the release.
            floating.simulate_event(MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::control(),
                click_count: 2,
                first_mouse: false,
            });
        }
        context.run_until_parked();

        // Assert
        assert!(!is_drawn, "{way}: there are guides");
        let (tabs, _, is_floating) = floating_shell.tabs_with(EXPLORER);
        assert!(tabs.contains(&EXPLORER) && !is_floating, "{way}: the window still floats");
    }
}

/// Covers DOCK-028 and DOCK-055 for automation: `wholeGroup` docks the window with all its tabs as a drop does. Without it only the named one goes.
#[test]
fn dock_tool_window_when_the_whole_group_is_asked_for_should_dock_all_its_tabs() {
    for (whole_group, is_whole) in [(Some("true"), true), (Some("false"), false), (None, false)] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");

        // Act
        let outcome = dock(&mut floating_shell.main, EXPLORER, "documents:outside:left", whole_group);

        // Assert
        let only_the_explorer = (vec![EXPLORER], Some(EXPLORER), false);
        assert_eq!(outcome, CommandOutcome::Completed, "{whole_group:?}");
        assert_eq!(floating_shell.tabs_with(EXPLORER), if is_whole { both_tabs(false) } else { only_the_explorer }, "{whole_group:?}");
        assert_eq!(floating_shell.tabs_with(OUTPUT).2, !is_whole, "{whole_group:?}");
    }
}

/// A wrong value is refused, and so is a target that is not implemented, for the whole group as for one window.
#[test]
fn dock_tool_window_when_the_whole_group_cannot_be_docked_should_fail_and_change_nothing() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let before = floating_shell.layout();
    let of_center = refusal_of(DockTarget::Documents(GroupPosition::Center));

    for (target, whole_group, reason) in [("edge:left", "yes", "wholeGroup"), ("documents:center", "true", of_center)] {
        // Act
        let outcome = dock(&mut floating_shell.main, EXPLORER, target, Some(whole_group));

        // Assert
        assert!(refusal(&outcome).is_some_and(|told| told.contains(reason)), "{target}, {whole_group}: {:?}", refusal(&outcome));
        assert_eq!(floating_shell.layout(), before, "{target}, {whole_group}");
    }
}

/// Covers AGENTS.md rule 61: whoever reads what the command takes learns of the whole group.
#[test]
fn register_docking_commands_when_called_should_describe_the_argument_for_the_whole_group() {
    // Arrange
    let mut context = TestAppContext::single();
    let floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");

    // Act
    let command = floating_shell.main.read(|app| CommandDispatcher::command(app, DOCK_TOOL_WINDOW)).expect("the command is registered");

    // Assert
    let is_required = command.parameters.iter().find(|parameter| parameter.name == "wholeGroup").map(|parameter| parameter.is_required);
    assert_eq!(is_required, Some(false));
}

/// Covers DOCK-074 and DOCK-076: over the row of tabs of a docked pane the preview shows the page and the place of the tab, and the window docks at that place.
/// Agents read the same, and nothing of it is left afterwards.
#[test]
fn floating_window_moved_when_it_ends_on_the_tabs_of_a_pane_should_join_it_at_the_place_shown() {
    let cases = [(0, [EXPLORER, PROPERTIES, OUTPUT]), (1, [PROPERTIES, EXPLORER, OUTPUT]), (2, [PROPERTIES, OUTPUT, EXPLORER])];
    for (place, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let neighbor = floating_shell.neighbor().0;
        dock(&mut floating_shell.main, OUTPUT, &format!("group:{neighbor}:center"), None);
        let first = floating_shell.docked_tab(PROPERTIES).expect("the first tab is drawn");
        let last = floating_shell.docked_tab(OUTPUT).expect("the last tab is drawn");
        let (x, left) = match place {
            0 => (first.left() + px(1.0), first.left()),
            1 => (first.right() - px(1.0), first.right()),
            _ => (last.right() + px(20.0), last.right()),
        };

        // Act
        floating_shell.move_to(Some(point(x, first.center().y)));
        let (page, tab) = (floating_shell.guide(PREVIEW), floating_shell.guide(PREVIEW_TAB));
        let has_cross = floating_shell.guide(CROSS_PLATE).is_some();
        let during = floating_shell.drag_state();
        floating_shell.release(Some(point(x, first.center().y)));

        // Assert
        let (page, tab) = page.zip(tab).unwrap_or_else(|| panic!("{place}: there is no preview"));
        assert!(is_near(tab.left(), left) && is_near(tab.top(), first.top()) && is_near(tab.bottom(), first.bottom()), "{place}: {tab:?}, {first:?}");
        assert!(is_near(page.bottom(), tab.top()) && page.top() < tab.top() - px(100.0) && has_cross, "{place}: {page:?}, {tab:?}");
        assert_eq!(during.get("toolWindows"), Some(&json!(["explorer"])), "{place}");
        assert_eq!(during.get("target"), Some(&json!(format!("group:{neighbor}:tab:{place}"))), "{place}");
        assert!(during.pointer("/preview/tab/width").is_some_and(Value::is_number), "{place}: {during}");
        assert_eq!(floating_shell.tabs_with(EXPLORER), (expected.to_vec(), Some(EXPLORER), false), "{place}");
        assert_eq!((floating_shell.is_anything_drawn(), floating_shell.drag_state()), (false, Value::Null), "{place}");
    }
}

/// Covers DOCK-075 with DOCK-028: the title bar of a pane with a single window is the target there, and a floating group joins it with all its tabs.
#[test]
fn floating_window_moved_when_it_ends_on_the_title_bar_of_a_single_window_should_become_its_last_tabs() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
    let title = bounds_of(&mut floating_shell.main, "tool-window-title-properties".to_owned()).expect("the title bar is drawn");
    let over_title = Some(title.center());
    let below_title = floating_shell.over_properties();

    // Act
    floating_shell.move_to(over_title);
    let tab = floating_shell.guide(PREVIEW_TAB);
    floating_shell.move_to(Some(below_title));
    let after_leaving = (floating_shell.guide(PREVIEW), floating_shell.guide(PREVIEW_TAB));
    floating_shell.release(over_title);

    // Assert
    assert!(tab.is_some_and(|drawn| drawn.left() > title.left() && drawn.top() > title.bottom()), "{tab:?}, {title:?}");
    assert_eq!(after_leaving, (None, None), "the preview stayed");
    assert_eq!(floating_shell.tabs_with(EXPLORER), (vec![PROPERTIES, EXPLORER, OUTPUT], Some(EXPLORER), false));
}

/// Covers DOCK-074 with DOCK-027 and DOCK-055: with Ctrl the tabs are no target, Esc ends the drag on them, and nothing docks.
#[test]
fn floating_window_moved_when_control_or_escape_is_pressed_on_the_tabs_should_dock_nothing() {
    for is_escape in [true, false] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let title = bounds_of(&mut floating_shell.main, "tool-window-title-properties".to_owned()).expect("the title bar is drawn").center();
        let before = floating_shell.layout();
        floating_shell.move_to(Some(title));
        let was_drawn = floating_shell.guide(PREVIEW_TAB).is_some();

        // Act
        if is_escape {
            floating_shell.tell(FloatingMove::Cancelled);
        } else {
            floating_shell.hold_control(title, true);
        }
        floating_shell.main.run_until_parked();
        let is_drawn = floating_shell.is_anything_drawn();
        floating_shell.tell(FloatingMove::Ended { position: Some(title), is_control_held: !is_escape });
        floating_shell.main.run_until_parked();

        // Assert
        assert_eq!((was_drawn, is_drawn), (true, false), "Esc: {is_escape}");
        assert_eq!((floating_shell.layout(), floating_shell.drag_state()), (before, Value::Null), "Esc: {is_escape}");
    }
}

/// Covers DOCK-076: the command puts one window or the whole group at the place, as a drop does.
#[test]
fn dock_tool_window_when_the_target_is_a_place_among_tabs_should_do_what_a_drop_does() {
    let cases = [(None, vec![EXPLORER, PROPERTIES]), (Some("true"), vec![EXPLORER, OUTPUT, PROPERTIES])];
    for (whole_group, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let mut floating_shell = FloatingShell::new(&mut context).expect("the windows can be opened");
        let target = format!("group:{}:tab:0", floating_shell.neighbor().0);

        // Act
        let outcome = dock(&mut floating_shell.main, EXPLORER, &target, whole_group);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{whole_group:?}");
        assert_eq!(floating_shell.tabs_with(EXPLORER), (expected, Some(EXPLORER), false), "{whole_group:?}");
    }
}
