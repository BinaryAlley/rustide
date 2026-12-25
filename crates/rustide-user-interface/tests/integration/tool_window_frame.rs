//! Integration tests for the frame of a tool window group: its title bar, its tab strip and the borders around them (specs/shell/docking.md DOCK-005 to
//! DOCK-007).

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Focusable, InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _,
    Pixels, Render, Styled as _, TestAppContext, VisualTestContext, Window, div, px, size,
};
use rustide_commands::{Command, CommandError, CommandId, CommandOutcome};
use rustide_theme::Theme;
use rustide_user_interface::{
    ActiveTheme, DefaultPlace, DockArea, DockSide, DockingService, DocumentWell, SHOW_TOOL_WINDOW, StatusMessage, ToolWindowEntry, ToolWindowId,
    ToolWindowInUse, register_docking_commands, register_tool_window, to_color, tool_window,
};

use crate::docking::{BlankToolWindow, EXPLORER, run_for};

/// The tool window that shares the pane with [`EXPLORER`] as its second tab.
const CHANGES: ToolWindowId = ToolWindowId::new("changes");

/// A tool window with a control that keeps every press to itself, as the thumb of a scroll bar and the check box of a row do.
struct ToolWindowWithControl {
    /// Its focus handle.
    focus_handle: FocusHandle,
}

impl Focusable for ToolWindowWithControl {
    fn focus_handle(&self, _app: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ToolWindowWithControl {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let control = div().debug_selector(|| "control".to_owned()).size(px(40.0)).on_mouse_down(MouseButton::Left, |_, _, app| app.stop_propagation());
        div().track_focus(&self.focus_handle).size_full().child(control)
    }
}

/// Creates a docking service with [`EXPLORER`] on the right and [`CHANGES`] as a tab after it.
///
/// # Errors
///
/// Returns why a command could not be registered.
fn docking_with_shared_pane(context: &TestAppContext) -> Result<Entity<DockingService>, CommandError> {
    context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let docking = app.new(|_| DockingService::new(0.25));
        register_docking_commands(app, &docking)?;
        let windows = [
            (EXPLORER, "Explorer", DefaultPlace::Edge(DockSide::Right), "test.show-explorer"),
            (CHANGES, "Changes", DefaultPlace::TabAfter(EXPLORER), "test.show-changes"),
        ];
        for (id, title, place, show) in windows {
            let view = app.new(|view_context| BlankToolWindow::new(view_context));
            let entry = ToolWindowEntry::new(title, &view, app);
            register_tool_window(app, &docking, id, tool_window(entry, place), Command::new(CommandId::new(show), title))?;
        }
        Ok(docking)
    })
}

/// Draws the dock area of `docking` in a window.
fn draw(context: &mut TestAppContext, docking: &Entity<DockingService>) -> VisualTestContext {
    let shown = docking.clone();
    let window_handle =
        context.add_window(move |window, window_context| DockArea::new(shown, window_context.new(|_| DocumentWell::new()), window, window_context));
    let window = VisualTestContext::from_window(window_handle.into(), context);
    window.simulate_resize(size(px(1200.0), px(800.0)));
    window.run_until_parked();
    window
}

/// Returns whether a line in the accent color runs along the bottom of `tab` (DOCK-073).
fn has_accent_line_at_bottom(window: &mut VisualTestContext, tab: Bounds<Pixels>) -> bool {
    let accent = to_color(Theme::dark().colors.accent);
    let lines = lines_painted(window, accent);
    lines.iter().any(|bounds| bounds.size.height < tab.size.height / 4.0 && (bounds.bottom() - tab.bottom()).abs() <= px(1.0) && spans_width(*bounds, tab))
}

/// Returns the visible parts of the lines painted in `color`, in logical pixels. A plain border is painted as one strip per edge, clipped to that edge.
fn lines_painted(window: &mut VisualTestContext, color: gpui::Hsla) -> Vec<Bounds<Pixels>> {
    let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    quads
        .iter()
        .filter(|quad| quad.background.as_solid() == Some(color))
        .map(|quad| quad.bounds.intersect(&quad.content_mask.bounds).map(|length| px(length.as_f32() / scale_factor)))
        .filter(|bounds| bounds.size.width > px(0.0) && bounds.size.height > px(0.0))
        .collect()
}

/// Returns whether `outer` spans `inner` vertically to within a pixel.
fn spans_height(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    outer.top() <= inner.top() + px(1.0) && outer.bottom() >= inner.bottom() - px(1.0)
}

/// Returns whether `outer` spans `inner` horizontally to within a pixel.
fn spans_width(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    outer.left() <= inner.left() + px(1.0) && outer.right() >= inner.right() - px(1.0)
}

/// Covers DOCK-005, DOCK-006 and DOCK-007: tabs of one pane are set off from each other by vertical lines, the selected tab is joined to the content and
/// outlined at its sides and bottom, and an unselected tab sits below the line between the content and the strip.
#[test]
fn render_when_two_windows_share_a_pane_should_draw_them_as_tabs() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docking_with_shared_pane(&context).expect("the commands are new");
    let mut window = draw(&mut context, &docking);
    assert_eq!(run_for(&context, SHOW_TOOL_WINDOW, CHANGES), CommandOutcome::Completed);
    window.run_until_parked();
    let explorer = window.debug_bounds("tool-window-tab-explorer").expect("the unselected tab is drawn");
    let changes = window.debug_bounds("tool-window-tab-changes").expect("the selected tab is drawn");
    let border = to_color(Theme::dark().colors.pane_border);

    // Act
    let borders = lines_painted(&mut window, border);

    // Assert
    let divider = borders.iter().any(|bounds| {
        bounds.size.width <= px(1.5)
            && (bounds.center().x - changes.left()).abs() <= px(1.0)
            && spans_height(*bounds, explorer)
            && spans_height(*bounds, changes)
    });
    assert!(divider, "a vertical line sets the tabs apart: tabs {explorer:?} and {changes:?}, borders {borders:?}");
    let bottom = has_accent_line_at_bottom(&mut window, changes);
    assert!(bottom, "the selected tab has the accent line along its bottom: {changes:?}, borders {borders:?}");
    let top_over_selected = borders.iter().any(|bounds| {
        bounds.size.height <= px(1.5)
            && (bounds.center().y - (changes.top() + px(0.5))).abs() <= px(1.0)
            && bounds.left() <= changes.center().x
            && changes.center().x <= bounds.right()
    });
    assert!(!top_over_selected, "the selected tab is joined to the content above it: {changes:?}, borders {borders:?}");
    let top_over_unselected = borders.iter().any(|bounds| {
        bounds.size.height <= px(1.5)
            && (bounds.center().y - (explorer.top() + px(0.5))).abs() <= px(1.0)
            && bounds.left() <= explorer.center().x
            && explorer.center().x <= bounds.right()
    });
    assert!(top_over_unselected, "an unselected tab sits below the line under the content: {explorer:?}, borders {borders:?}");
    let bottom_border = borders.iter().any(|bounds| {
        bounds.size.height <= px(1.5)
            && bounds.center().y >= explorer.bottom() - px(1.5)
            && bounds.center().y <= explorer.bottom() + px(2.0)
            && bounds.left() <= explorer.center().x
            && explorer.center().x <= bounds.right()
    });
    assert!(!bottom_border, "no line runs under an unselected tab: {explorer:?}, borders {borders:?}");
    let strip_middle = explorer.center().y;
    let pane_start = explorer.left() - px(2.0);
    let side_line_beside_tabs = borders.iter().any(|bounds| {
        bounds.size.width <= px(1.5)
            && bounds.left() >= pane_start
            && bounds.size.height > explorer.size.height + px(1.5)
            && bounds.top() < strip_middle
            && bounds.bottom() > strip_middle
    });
    assert!(!side_line_beside_tabs, "no pane side border runs beside the tab strip: tabs {explorer:?}/{changes:?}, borders {borders:?}");
}

/// Covers DOCK-006: a selected tab header is outlined on both sides and its bottom, also when it is the first tab, while an unselected tab has no side
/// border of its own.
#[test]
fn render_when_the_first_tab_is_selected_should_outline_it_on_both_sides() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docking_with_shared_pane(&context).expect("the commands are new");
    let mut window = draw(&mut context, &docking);
    assert_eq!(run_for(&context, SHOW_TOOL_WINDOW, CHANGES), CommandOutcome::Completed);
    assert_eq!(run_for(&context, SHOW_TOOL_WINDOW, EXPLORER), CommandOutcome::Completed);
    window.run_until_parked();
    let explorer = window.debug_bounds("tool-window-tab-explorer").expect("the selected first tab is drawn");
    let changes = window.debug_bounds("tool-window-tab-changes").expect("the unselected second tab is drawn");
    let border = to_color(Theme::dark().colors.pane_border);

    // Act
    let borders = lines_painted(&mut window, border);

    // Assert
    let outline_at = |edge: Pixels| {
        borders.iter().any(|bounds| {
            bounds.size.width <= px(1.5)
                && (bounds.center().x - edge).abs() <= px(1.0)
                && spans_height(*bounds, explorer)
                && bounds.size.height <= explorer.size.height + px(1.5)
        })
    };
    assert!(outline_at(explorer.left() + px(0.5)), "the selected first tab has a left outline: {explorer:?}, borders {borders:?}");
    assert!(outline_at(explorer.right() - px(0.5)), "the selected first tab has a right outline: {explorer:?}, borders {borders:?}");
    let bottom = has_accent_line_at_bottom(&mut window, explorer);
    assert!(bottom, "the selected first tab has the accent line along its bottom: {explorer:?}, borders {borders:?}");
    let unselected_right = borders
        .iter()
        .any(|bounds| bounds.size.width <= px(1.5) && (bounds.center().x - (changes.right() - px(0.5))).abs() <= px(1.0) && spans_height(*bounds, changes));
    assert!(!unselected_right, "an unselected tab has no side border of its own: {changes:?}, borders {borders:?}");
}

/// Covers DOCK-073: in a pane with tabs the line under the selected one is marked, under no other, and it goes along when another is selected.
#[test]
fn render_when_another_tab_is_selected_should_mark_only_that_one() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docking_with_shared_pane(&context).expect("the commands can be registered");
    let mut window = draw(&mut context, &docking);
    let mut marked = Vec::new();

    // Act
    for shown in [EXPLORER, CHANGES] {
        let outcome = run_for(&context, SHOW_TOOL_WINDOW, shown);
        window.run_until_parked();
        let marks = ["tool-window-shown-mark-explorer", "tool-window-shown-mark-changes"].map(|selector| window.debug_bounds(selector));
        let tabs = ["tool-window-tab-explorer", "tool-window-tab-changes"].map(|selector| window.debug_bounds(selector));
        marked.push((outcome, marks, tabs));
    }

    // Assert
    for (index, (outcome, marks, tabs)) in marked.into_iter().enumerate() {
        assert_eq!(outcome, CommandOutcome::Completed);
        assert_eq!(marks.map(|mark| mark.is_some()), [index == 0, index == 1]);
        let mark = marks.into_iter().flatten().next().expect("one tab is marked");
        let tab = tabs.into_iter().nth(index).flatten().expect("the selected tab is drawn");
        assert_eq!((mark.center().x, mark.bottom()), (tab.center().x, tab.bottom()));
        // The borders at the sides of the tab go down to its lower edge.
        assert!(mark.size.width < tab.size.width && mark.size.width > tab.size.width * 0.8, "{mark:?} under {tab:?}");
    }
}

/// Covers DOCK-072: a press on a control that keeps it to itself makes the tool window around it the active one all the same, and gives it the focus.
#[test]
fn press_when_a_control_keeps_it_to_itself_should_make_the_tool_window_the_active_one() {
    // Arrange
    let mut context = TestAppContext::single();
    let docking = docking_with_shared_pane(&context).expect("the commands are new");
    let id = ToolWindowId::new("with-control");
    let focus_handle = context.update(|app| {
        let view = app.new(|view_context| ToolWindowWithControl { focus_handle: view_context.focus_handle() });
        let entry = ToolWindowEntry::new("With control", &view, app);
        let show = Command::new(CommandId::new("test.show-with-control"), "With control");
        register_tool_window(app, &docking, id, tool_window(entry, DefaultPlace::Edge(DockSide::Bottom)), show).expect("the tool window is new");
        view.focus_handle(app)
    });
    assert_eq!(run_for(&context, SHOW_TOOL_WINDOW, id), CommandOutcome::Completed);
    assert_eq!(run_for(&context, SHOW_TOOL_WINDOW, EXPLORER), CommandOutcome::Completed);
    let mut window = draw(&mut context, &docking);
    let before = window.update(|shown, app| (ToolWindowInUse::current(app) == Some(id), focus_handle.is_focused(shown)));
    let control = window.debug_bounds("control").expect("the control is drawn").center();

    // Act
    window.simulate_mouse_down(control, MouseButton::Left, Modifiers::none());

    // Assert
    let after = window.update(|shown, app| (ToolWindowInUse::current(app) == Some(id), focus_handle.is_focused(shown)));
    assert_eq!((before, after), ((false, false), (true, true)));
}
