//! Integration tests for the dock guides, [`cross_guides`](rustide_user_interface::cross_guides) and [`edge_guides`](rustide_user_interface::edge_guides), as
//! they are drawn and dropped on while the title bar of a docked tool window is dragged (DOCK-013 to DOCK-016, DOCK-026, DOCK-027, DOCK-043, DOCK-056,
//! DOCK-057).

use gpui::{Bounds, Entity, Hsla, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};
use rustide_commands::{CommandArguments, CommandError, CommandOutcome};
use rustide_theme::{Theme, ThemeColor, ThemeMetrics};
use rustide_user_interface::{
    AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DOCK_AS_TABBED_DOCUMENT, DOCK_TOOL_WINDOW, DockArea, DockNode, DockSide, DockTarget, DockingService,
    DocumentWell, FLOAT, GroupPosition, OPEN_FILE, SHOW_TOOL_WINDOW, SplitAxis, StateRegistry, StatusMessage, to_color,
};
use serde_json::{Value, json};

use crate::{
    docking::{EXPLORER, OUTPUT, docked_tool_windows, refusal, run_for},
    document_well::{bounds_of, file, many_names, run, shell},
};

/// The four sides.
const SIDES: [DockSide; 4] = [DockSide::Left, DockSide::Top, DockSide::Right, DockSide::Bottom];

/// The plate behind the cross of targets.
const CROSS_PLATE: &str = "dock-cross-plate";

/// The area that the dragged window would take.
const PREVIEW: &str = "drop-preview";

/// The whole pane of the documents, with the row of their tabs.
const DOCUMENTS: &str = "document-area";

/// A window with the document area and one pane of tool windows at its right. The pane has the explorer and the output as tabs, and shows the output. So the
/// pane stays when the output is dragged out of it, and no other pane gets room from that.
struct GuideShell {
    /// The window that shows the dock area.
    window: VisualTestContext,
    /// The tool windows.
    docking: Entity<DockingService>,
    /// The documents.
    documents: Entity<DocumentWell>,
}

impl GuideShell {
    /// Opens the window with `document_count` documents.
    ///
    /// # Errors
    ///
    /// Returns that a command was already registered.
    fn new(context: &mut TestAppContext, document_count: usize) -> Result<Self, CommandError> {
        let (_solution, documents, _views) = shell(context, |path| path.extension().is_some_and(|extension| extension == "txt"))?;
        let docking = docked_tool_windows(context)?;
        for name in many_names(document_count) {
            run(context, OPEN_FILE, Some(&file(&name)));
        }
        let (area_docking, area_documents) = (docking.clone(), documents.clone());
        let (_area, window) = context.add_window_view(move |window, window_context| DockArea::new(area_docking, area_documents, window, window_context));
        let mut guide_shell = Self { window: window.clone(), docking, documents };
        let group = guide_shell.group_number();
        guide_shell.dock_output(&format!("group:{group}:center"));
        Ok(guide_shell)
    }

    /// Returns the number of the explorer's group.
    fn group_number(&mut self) -> u32 {
        self.window.read(|app| self.docking.read(app).layout().group_of(EXPLORER).map_or(0, |group| group.id.0))
    }

    /// Docks the output to `target`, as automation does.
    fn dock_output(&mut self, target: &str) -> CommandOutcome {
        let arguments = CommandArguments::default().with("toolWindow", OUTPUT.as_str()).with("target", target);
        let outcome = self.window.update(|_, app| CommandDispatcher::run(DOCK_TOOL_WINDOW, &arguments, app));
        self.window.run_until_parked();
        outcome
    }

    /// Returns where the element with the debug selector `selector` is drawn in the window, if it is. Every place in these tests comes from here.
    fn place(&mut self, selector: &str) -> Option<Bounds<Pixels>> {
        bounds_of(&mut self.window, selector.to_owned())
    }

    /// Returns where `target` is drawn, if it is.
    fn target(&mut self, target: DockTarget) -> Option<Bounds<Pixels>> {
        self.place(&format!("dock-target-{target}"))
    }

    /// Presses the left button on the title bar of the pane, which shows the output.
    ///
    /// # Errors
    ///
    /// Returns that no title bar is drawn.
    fn press_title(&mut self) -> Result<Point<Pixels>, String> {
        let title = self.place("tool-window-title-text").ok_or("no title bar is drawn")?.center();
        self.window.simulate_mouse_down(title, MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
        Ok(title)
    }

    /// Moves the pointer to `position` with the left button down and `modifiers` held.
    fn move_to(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.window.simulate_mouse_move(position, Some(MouseButton::Left), modifiers);
        self.window.run_until_parked();
    }

    /// Starts to drag the output, and moves it over the document area, away from its middle.
    ///
    /// # Errors
    ///
    /// Returns what is not drawn.
    fn drag_over_documents(&mut self) -> Result<Bounds<Pixels>, String> {
        let documents = self.place(DOCUMENTS).ok_or("the document area has no selector")?;
        self.press_title()?;
        let aside = documents.origin + point(px(10.0), px(10.0));
        // The first move begins the drag, and the second one is part of it.
        self.move_to(aside, Modifiers::none());
        self.move_to(aside, Modifiers::none());
        Ok(documents)
    }

    /// Starts to drag the output, moves it over the document area and then onto `target`.
    ///
    /// # Errors
    ///
    /// Returns what is not drawn.
    fn drag_onto(&mut self, target: DockTarget) -> Result<Point<Pixels>, String> {
        self.drag_over_documents()?;
        let position = self.target(target).ok_or_else(|| format!("{target} is not drawn"))?.center();
        self.move_to(position, Modifiers::none());
        Ok(position)
    }

    /// Lets the left button go at `position` with `modifiers` held.
    fn release(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.window.simulate_mouse_up(position, MouseButton::Left, modifiers);
        self.window.run_until_parked();
    }

    /// Returns the state `shell.docking`.
    fn state(&mut self) -> Value {
        self.window.read(|app| StateRegistry::read(app, "shell.docking")).unwrap_or_default()
    }

    /// Returns the text of the status bar.
    fn status(&mut self) -> String {
        self.window.read(|app| StatusMessage::text(app).to_string())
    }

    /// Returns where the output is beside the documents: the side, when both are neighbors in a split.
    fn side_of_output(&mut self) -> Option<DockSide> {
        self.window.read(|app| side_beside_documents(self.docking.read(app).layout().root()))
    }

    /// Returns whether anything of the guides or of the preview is drawn.
    fn is_anything_drawn(&mut self) -> bool {
        let group = self.group_number();
        let names: Vec<String> = [CROSS_PLATE, PREVIEW, "dock-target-documents:center", "dock-target-documents:outside:left", "dock-target-edge:top"]
            .into_iter()
            .map(str::to_owned)
            .chain([format!("dock-target-group:{group}:center")])
            .chain(SIDES.map(|side| format!("dock-edge-plate-{}", side.name())))
            .collect();
        names.iter().any(|name| self.place(name).is_some())
    }

    /// Returns the colors that fill or frame something inside `area`, without those that cannot be seen. How strong they are does not count.
    fn colors_in(&mut self, area: Bounds<Pixels>) -> Vec<Hsla> {
        let (quads, scale_factor) = self.window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let mut colors = Vec::new();
        for quad in quads {
            let bounds = quad.bounds.map(|length| px(length.as_f32() / scale_factor));
            if !area.contains(&bounds.origin) || !area.contains(&bounds.center()) {
                continue;
            }
            let widths = quad.border_widths;
            let has_border = [widths.top, widths.right, widths.bottom, widths.left].iter().any(|width| width.as_f32() > 0.0);
            colors.extend(quad.background.as_solid().into_iter().chain(has_border.then_some(quad.border_color)).filter(|color| color.a > 0.0));
        }
        colors.into_iter().map(|color| color.alpha(1.0)).collect()
    }
}

/// Returns the value at the JSON pointer `pointer` in `value`, or `null`.
fn at(value: &Value, pointer: &str) -> Value {
    value.pointer(pointer).cloned().unwrap_or_default()
}

/// Returns on which side of the documents a pane with only the output stands, when the two are neighbors in a split under `node`.
fn side_beside_documents(node: &DockNode) -> Option<DockSide> {
    let DockNode::Split(split) = node else { return None };
    let is_output = |child: &DockNode| matches!(child, DockNode::Group(group) if group.windows == [OUTPUT]);
    let is_documents = |child: &DockNode| matches!(child, DockNode::DocumentWell);
    let neighbors = split.children.windows(2).find_map(|pair| match pair {
        [first, second] if is_output(&first.node) && is_documents(&second.node) => Some(true),
        [first, second] if is_documents(&first.node) && is_output(&second.node) => Some(false),
        _ => None,
    });
    let side = neighbors.map(|is_before| match (split.axis, is_before) {
        (SplitAxis::Row, true) => DockSide::Left,
        (SplitAxis::Row, false) => DockSide::Right,
        (SplitAxis::Column, true) => DockSide::Top,
        (SplitAxis::Column, false) => DockSide::Bottom,
    });
    side.or_else(|| split.children.iter().find_map(|child| side_beside_documents(&child.node)))
}

/// Returns every target over the document area.
fn targets_over_documents() -> Vec<DockTarget> {
    let around = SIDES.into_iter().flat_map(|side| [GroupPosition::Inside(side), GroupPosition::Outside(side)]);
    [GroupPosition::Center].into_iter().chain(around).map(DockTarget::Documents).collect()
}

/// Returns the targets over the document area that are not implemented.
fn targets_without_function() -> Vec<DockTarget> {
    [GroupPosition::Center].into_iter().chain(SIDES.map(GroupPosition::Inside)).map(DockTarget::Documents).collect()
}

/// Returns the words with which docking to `target`, which is not implemented, is refused.
pub(crate) const fn refusal_of(target: DockTarget) -> &'static str {
    if matches!(target, DockTarget::Documents(GroupPosition::Center)) {
        "Docking as a tab among the documents is not available in Rustide yet."
    } else {
        "Splitting the documents is not available in Rustide yet."
    }
}

/// Returns the sizes that the guides are drawn with.
fn metrics() -> ThemeMetrics {
    Theme::dark().metrics
}

/// Returns `color` as [`GuideShell::colors_in`] does.
fn opaque(color: ThemeColor) -> Hsla {
    to_color(color).alpha(1.0)
}

/// Returns whether `one` and `other` are the same place, apart from `tolerance`.
fn is_near(one: Pixels, other: Pixels, tolerance: f32) -> bool {
    (one - other).abs() <= px(tolerance)
}

/// Returns whether `inner` lies in `outer`, apart from rounding.
fn is_inside(inner: Bounds<Pixels>, outer: Bounds<Pixels>) -> bool {
    let slack = px(0.5);
    inner.left() >= outer.left() - slack
        && inner.top() >= outer.top() - slack
        && inner.right() <= outer.right() + slack
        && inner.bottom() <= outer.bottom() + slack
}

/// Covers DOCK-013: over the document area the cross stands exactly in the middle of the whole pane, with and without documents.
#[test]
fn render_when_a_window_is_dragged_over_the_documents_should_show_the_cross_in_their_middle() {
    for document_count in [0, 1, 60] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut guide_shell = GuideShell::new(&mut context, document_count).expect("the commands are new");
        let is_drawn_before = guide_shell.is_anything_drawn();

        // Act
        let documents = guide_shell.drag_over_documents().expect("the drag begins");

        // Assert
        assert!(!is_drawn_before, "{document_count} documents: there are guides without a drag");
        let plate = guide_shell.place(CROSS_PLATE).expect("the plate of the cross is drawn");
        assert!(
            is_near(plate.center().x, documents.center().x, 1.0) && is_near(plate.center().y, documents.center().y, 1.0),
            "{document_count} documents: the plate is at {plate:?} over {documents:?}"
        );
        for target in targets_over_documents() {
            let bounds = guide_shell.target(target);
            assert!(bounds.is_some_and(|drawn| is_inside(drawn, plate)), "{document_count} documents: {target} is at {bounds:?}, the plate at {plate:?}");
        }
    }
}

/// The document area begins above the tabs of the documents, so that the cross is in the middle of both together.
#[test]
fn render_when_documents_are_open_should_count_their_tabs_to_the_document_area() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 3).expect("the commands are new");

    // Act
    let documents = guide_shell.place(DOCUMENTS).expect("the document area has a selector");

    // Assert
    let tab = guide_shell.place("document-tab-tab00.txt").expect("the first tab is drawn");
    assert!(is_inside(tab, documents), "the tab is at {tab:?}, the document area at {documents:?}");
    assert_eq!(guide_shell.window.read(|app| guide_shell.documents.read(app).documents().len()), 3);
}

/// Covers DOCK-013: there is one cross, and it goes with the pointer from pane to pane.
#[test]
fn render_when_the_pointer_goes_to_another_pane_should_move_the_cross_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    let group = guide_shell.group_number();
    let over_group = format!("dock-target-group:{group}:center");
    let documents = guide_shell.drag_over_documents().expect("the drag begins");
    let first = guide_shell.place(CROSS_PLATE);
    let was_over_group = guide_shell.place(&over_group).is_some();

    // Act
    let beyond_splitter = point(documents.right() + px(metrics().splitter_width.get() + 20.0), documents.top() + px(60.0));
    guide_shell.move_to(beyond_splitter, Modifiers::none());

    // Assert
    let second = guide_shell.place(CROSS_PLATE);
    assert!(!was_over_group, "the cross is over two panes");
    assert!(guide_shell.place(&over_group).is_some(), "there is no cross over the tool windows");
    assert_eq!(guide_shell.target(DockTarget::Documents(GroupPosition::Center)), None, "the cross over the documents stayed");
    assert!(first.zip(second).is_some_and(|(before, after)| before.right() < after.right()), "{first:?}, {second:?}");
}

/// Covers DOCK-015: the edge targets stand inside the area of the panes, which ends at the strips of hidden windows, all at the same distance from its edges.
#[test]
fn render_when_windows_are_hidden_at_two_edges_should_show_the_edge_targets_between_their_strips() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    guide_shell.dock_output("edge:left");
    run_for(&guide_shell.window, AUTO_HIDE, EXPLORER);
    guide_shell.window.run_until_parked();
    let window_size = guide_shell.window.update(|drawn, _| drawn.viewport_size());
    let documents = guide_shell.place(DOCUMENTS).expect("the document area has a selector");

    // Act
    guide_shell.drag_over_documents().expect("the drag begins");

    // Assert
    let plates = SIDES.map(|side| guide_shell.place(&format!("dock-edge-plate-{}", side.name())).expect("each edge target has a plate"));
    let [left, top, right, bottom] = plates;
    for (plate, side) in plates.iter().zip(SIDES) {
        let target = guide_shell.target(DockTarget::MainWindowEdge(side)).expect("each edge has a target");
        assert!(is_inside(target, *plate) && target.center() == plate.center(), "{side:?}: {target:?} on {plate:?}");
    }
    // The explorer is hidden at the right, so the documents reach the strip there; the output is docked at the left.
    let strip = px(metrics().auto_hide_strip.get());
    assert!(is_near(documents.right(), window_size.width - strip, 1.0), "DOCK-042: {documents:?} in {window_size:?}");
    let distance = documents.right() - right.right();
    let frame_margin = px(metrics().frame_margin.get());
    let others = [left.left() - frame_margin, top.top() - documents.top(), documents.bottom() - bottom.bottom()];
    assert!(distance > px(0.0) && others.iter().all(|other| is_near(*other, distance, 1.0)), "right: {distance:?}, the others: {others:?}");
    assert!(is_near(left.center().y, documents.center().y, 1.0) && is_near(right.center().y, documents.center().y, 1.0), "{plates:?}");
    let middle = (frame_margin + documents.right()) / 2.0;
    assert!(is_near(top.center().x, middle, 1.0) && is_near(bottom.center().x, middle, 1.0), "{plates:?}");
}

/// Covers DOCK-056: on each outer target the preview shows a part of the document area, and the window gets that part and nothing else.
#[test]
fn drop_when_the_target_is_beside_the_documents_should_dock_the_window_where_the_preview_was() {
    for document_count in [0, 3] {
        for side in SIDES {
            // Arrange
            let case = format!("{document_count} documents, {side:?}");
            let mut context = TestAppContext::single();
            let mut guide_shell = GuideShell::new(&mut context, document_count).expect("the commands are new");
            let before = guide_shell.place(DOCUMENTS).expect("the document area has a selector");
            let target = DockTarget::Documents(GroupPosition::Outside(side));
            let position = guide_shell.drag_onto(target).expect("the target is drawn");
            let preview = guide_shell.place(PREVIEW).unwrap_or_else(|| panic!("{case}: there is no preview"));

            // Act
            guide_shell.release(position, Modifiers::none());

            // Assert
            assert_eq!(guide_shell.side_of_output(), Some(side), "{case}: {}", guide_shell.state());
            let after = guide_shell.place(DOCUMENTS).expect("the document area is still there");
            // The new pane is what the documents lost, with the splitter between the two.
            let splitter = metrics().splitter_width.get() + 1.0;
            let (boundary, expected) = match side {
                DockSide::Left => (preview.right(), after.left()),
                DockSide::Top => (preview.bottom(), after.top()),
                DockSide::Right => (preview.left(), after.right()),
                DockSide::Bottom => (preview.top(), after.bottom()),
            };
            // The other edges stay, but for the room of the new splitter, which comes from all panes beside it.
            let edges = |bounds: Bounds<Pixels>| {
                [(DockSide::Left, bounds.left()), (DockSide::Top, bounds.top()), (DockSide::Right, bounds.right()), (DockSide::Bottom, bounds.bottom())]
            };
            let others_stay = edges(before).iter().zip(edges(after)).all(|((edge, old), (_, new))| *edge == side || is_near(*old, new, splitter));
            assert!(is_inside(preview, before), "{case}: the preview {preview:?} is not inside {before:?}");
            assert!(is_near(boundary, expected, splitter), "{case}: the preview was {preview:?}, the documents are at {after:?}");
            assert!(others_stay, "{case}: other panes have changed, {before:?} became {after:?}");
            assert!(!guide_shell.is_anything_drawn(), "{case}: the guides are still there");
            assert_eq!(guide_shell.window.read(|app| guide_shell.documents.read(app).documents().len()), document_count, "{case}");
        }
    }
}

/// Covers DOCK-057: only the window in view leaves its tab group, on whichever kind of target it is dropped, and also when it floats.
#[test]
fn drop_when_the_pane_has_several_tabs_should_take_out_only_the_window_in_view() {
    let targets = [Some(DockTarget::Documents(GroupPosition::Outside(DockSide::Left))), Some(DockTarget::MainWindowEdge(DockSide::Left)), None];
    for target in targets {
        // Arrange
        let mut context = TestAppContext::single();
        let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
        let group = guide_shell.group_number();

        // Act
        let position = match target {
            Some(chosen) => guide_shell.drag_onto(chosen).expect("the target is drawn"),
            None => guide_shell.drag_over_documents().expect("the drag begins").origin + point(px(10.0), px(10.0)),
        };
        guide_shell.release(position, Modifiers::none());

        // Assert
        let (stayed, left_alone, is_floating) = guide_shell.window.read(|app| {
            let layout = guide_shell.docking.read(app).layout();
            let windows_with = |id| layout.group_of(id).map(|found| (found.id.0, layout.open_windows(found)));
            (windows_with(EXPLORER), windows_with(OUTPUT).map(|(_, windows)| windows), layout.is_floating(OUTPUT))
        });
        assert_eq!(stayed, Some((group, vec![EXPLORER])), "{target:?}: the other tab did not stay");
        assert_eq!((left_alone, is_floating), (Some(vec![OUTPUT]), target.is_none()), "{target:?}");
    }
}

/// Covers DOCK-056 and AGENTS.md rule 30: what does not work yet is red from the moment it shows, and nothing else is.
#[test]
fn render_when_targets_are_not_implemented_should_draw_only_them_in_red() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    let colors = Theme::dark().colors;
    let red = [opaque(colors.not_implemented_text), opaque(colors.not_implemented_icon_wash)];

    // Act
    guide_shell.drag_over_documents().expect("the drag begins");

    // Assert
    let without_function = targets_without_function();
    for target in targets_over_documents().into_iter().chain(SIDES.map(DockTarget::MainWindowEdge)) {
        let bounds = guide_shell.target(target).unwrap_or_else(|| panic!("{target} is not drawn"));
        let is_red = guide_shell.colors_in(bounds).iter().any(|color| red.contains(color));
        assert_eq!(is_red, without_function.contains(&target), "{target}");
    }
}

/// Covers DOCK-056: over a target that is not implemented there is no preview. A drop says so in the status bar, in words for people,
/// and changes nothing: the window is still docked where it was.
#[test]
fn drop_when_the_target_is_not_implemented_should_say_so_and_change_nothing() {
    for target in targets_without_function() {
        // Arrange
        let mut context = TestAppContext::single();
        let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
        let (state_before, documents_before) = (guide_shell.state(), guide_shell.place(DOCUMENTS));
        let windows_before = guide_shell.window.windows().len();
        let position = guide_shell.drag_onto(target).expect("the target is drawn");
        let preview = guide_shell.place(PREVIEW);

        // Act
        guide_shell.release(position, Modifiers::none());

        // Assert
        let status = guide_shell.status();
        assert_eq!(preview, None, "{target}: there is a preview");
        assert_eq!(status, refusal_of(target), "{target}");
        assert_eq!((at(&guide_shell.state(), "/layout"), guide_shell.place(DOCUMENTS)), (at(&state_before, "/layout"), documents_before), "{target}");
        assert_eq!(guide_shell.window.windows().len(), windows_before, "{target}: a window was opened");
        assert!(!guide_shell.is_anything_drawn(), "{target}: the guides are still there");
    }
}

/// Covers DOCK-016: the preview is there while the pointer is on a target, over the panes, and shows the right part of them, full height, for the right edge.
#[test]
fn render_when_the_pointer_is_on_an_edge_target_should_preview_the_part_at_that_edge() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    let colors = Theme::dark().colors;
    let documents = guide_shell.drag_over_documents().expect("the drag begins");
    let beside_targets = guide_shell.place(PREVIEW);
    let target = guide_shell.target(DockTarget::MainWindowEdge(DockSide::Right)).expect("the target is drawn").center();

    // Act
    guide_shell.move_to(target, Modifiers::none());
    let preview = guide_shell.place(PREVIEW).expect("the preview has a selector");
    let painted = guide_shell.colors_in(preview);
    guide_shell.move_to(documents.origin + point(px(10.0), px(10.0)), Modifiers::none());

    // Assert
    assert_eq!((beside_targets, guide_shell.place(PREVIEW)), (None, None), "there is a preview beside the targets");
    assert!(is_near(preview.top(), documents.top(), 1.0) && is_near(preview.bottom(), documents.bottom(), 1.0), "{preview:?}, {documents:?}");
    assert!(preview.right() > documents.right() && preview.contains(&target), "{preview:?}, {documents:?}");
    for color in [colors.drop_preview_fill, colors.drop_preview_border] {
        assert!(painted.contains(&opaque(color)), "{color:?} is not in the preview");
    }
}

/// Covers DOCK-014: on every target something is drawn in the color of the glyphs, unless it is red.
#[test]
fn render_when_the_guides_show_should_draw_a_glyph_on_each_target() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    let glyph = opaque(Theme::dark().colors.dock_target_glyph);

    // Act
    guide_shell.drag_over_documents().expect("the drag begins");

    // Assert
    let without_function = targets_without_function();
    for target in targets_over_documents().into_iter().chain(SIDES.map(DockTarget::MainWindowEdge)) {
        let bounds = guide_shell.target(target).unwrap_or_else(|| panic!("{target} is not drawn"));
        assert!(without_function.contains(&target) || guide_shell.colors_in(bounds).contains(&glyph), "{target} has no glyph");
    }
}

/// Covers DOCK-043: the cross is not one large target. Between two of its targets a window floats, at the size its pane had.
#[test]
fn drop_when_the_pointer_is_between_two_targets_should_float_the_window_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    let documents = guide_shell.drag_over_documents().expect("the drag begins");
    let window_size = guide_shell.window.update(|drawn, _| drawn.viewport_size());
    let center = guide_shell.target(DockTarget::Documents(GroupPosition::Center)).expect("the center is drawn");
    let inner = guide_shell.target(DockTarget::Documents(GroupPosition::Inside(DockSide::Right))).expect("the inner target is drawn");
    let between = point((center.right() + inner.left()) / 2.0, center.center().y);

    // Act
    guide_shell.move_to(between, Modifiers::none());
    let preview = guide_shell.place(PREVIEW);
    guide_shell.release(between, Modifiers::none());

    // Assert
    let bounds = guide_shell.window.read(|app| guide_shell.docking.read(app).layout().floating().first().map(|floating| floating.bounds));
    let pane_width = window_size.width - documents.right() - px(metrics().splitter_width.get() + metrics().frame_margin.get());
    assert!(center.right() < inner.left() && preview.is_none(), "{center:?}, {inner:?}, {preview:?}");
    assert!(bounds.is_some_and(|floating| is_near(px(floating.width), pane_width, 1.0)), "{bounds:?} instead of a width of {pane_width:?}");
    assert!(!guide_shell.is_anything_drawn(), "the guides are still there");
}

/// Covers DOCK-027: with Ctrl held there is nothing to drop on, so nothing of the guides is drawn, not even a plate.
#[test]
fn render_when_control_is_held_should_draw_nothing_of_the_guides() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    let position = guide_shell.drag_onto(DockTarget::Documents(GroupPosition::Outside(DockSide::Left))).expect("the target is drawn");
    let is_drawn_without = guide_shell.is_anything_drawn();

    // Act
    guide_shell.move_to(position, Modifiers::control());

    // Assert
    assert!(is_drawn_without);
    assert!(!guide_shell.is_anything_drawn(), "something is drawn with Ctrl held");
}

/// Covers DOCK-027 for a key that is pressed and let go on the way, while the pointer rests: the guides go and come back, and what is held at the end decides.
#[test]
fn drop_when_control_changes_while_the_pointer_rests_should_go_by_what_is_held_at_the_end() {
    for is_held_at_the_end in [true, false] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
        let position = guide_shell.drag_onto(DockTarget::Documents(GroupPosition::Outside(DockSide::Left))).expect("the target is drawn");

        // Act
        guide_shell.window.simulate_modifiers_change(Modifiers::control());
        guide_shell.window.run_until_parked();
        let is_drawn_while_held = guide_shell.is_anything_drawn();
        if !is_held_at_the_end {
            guide_shell.window.simulate_modifiers_change(Modifiers::none());
            guide_shell.window.run_until_parked();
        }
        let is_preview_drawn_at_the_end = guide_shell.place(PREVIEW).is_some();
        guide_shell.release(position, if is_held_at_the_end { Modifiers::control() } else { Modifiers::none() });

        // Assert
        let is_floating = guide_shell.window.read(|app| guide_shell.docking.read(app).layout().is_floating(OUTPUT));
        assert!(!is_drawn_while_held, "pressing Ctrl was not noticed");
        assert_eq!(is_preview_drawn_at_the_end, !is_held_at_the_end, "Ctrl held at the end: {is_held_at_the_end}");
        assert_eq!((is_floating, guide_shell.side_of_output()), (is_held_at_the_end, (!is_held_at_the_end).then_some(DockSide::Left)));
    }
}

/// Covers DOCK-013 and DOCK-056 for a document area with hardly any room: the cross stays in its middle and its targets work as far as they are in the area,
/// and a window too small for anything does no harm. The window gets smaller during the drag, as it does when the desktop changes.
#[test]
fn drop_when_the_document_area_is_very_small_should_still_dock_or_float_the_window() {
    let cross = 5.0 * metrics().dock_target_size.get();
    for (width, height) in [(cross, 6.0 * cross), (6.0 * cross, cross), (60.0, 40.0)] {
        // Arrange
        let case = format!("{width} x {height}");
        let mut context = TestAppContext::single();
        let mut guide_shell = GuideShell::new(&mut context, 2).expect("the commands are new");
        guide_shell.drag_over_documents().expect("the drag begins");

        // Act
        guide_shell.window.simulate_resize(size(px(width), px(height)));
        guide_shell.window.run_until_parked();
        let documents = guide_shell.place(DOCUMENTS).expect("the document area is drawn");
        guide_shell.move_to(documents.center(), Modifiers::none());
        let plate = guide_shell.place(CROSS_PLATE);
        let reachable = SIDES.into_iter().find_map(|side| {
            let target = guide_shell.target(DockTarget::Documents(GroupPosition::Outside(side)))?;
            documents.contains(&target.center()).then_some((side, target.center()))
        });
        let position = reachable.map_or_else(|| documents.center(), |(_, center)| center);
        guide_shell.move_to(position, Modifiers::none());
        guide_shell.release(position, Modifiers::none());

        // Assert
        let is_centered =
            plate.is_some_and(|drawn| is_near(drawn.center().x, documents.center().x, 1.0) && is_near(drawn.center().y, documents.center().y, 1.0));
        assert!(is_centered, "{case}: the plate is at {plate:?} over {documents:?}");
        assert_eq!(reachable.is_some(), width > 60.0, "{case}: no target can be reached in {documents:?}");
        if let Some((side, _)) = reachable {
            assert_eq!(guide_shell.side_of_output(), Some(side), "{case}");
        }
        assert!(guide_shell.window.read(|app| guide_shell.docking.read(app).layout().is_open(OUTPUT)), "{case}: the window is gone");
    }
}

/// Covers DOCK-056 with DOCK-023, DOCK-025 and DOCK-043: the place beside the documents is kept like every other one.
#[test]
fn dock_when_the_window_was_dropped_beside_the_documents_should_bring_it_back_there() {
    for side in SIDES {
        // Arrange
        let mut context = TestAppContext::single();
        let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
        let position = guide_shell.drag_onto(DockTarget::Documents(GroupPosition::Outside(side))).expect("the target is drawn");
        guide_shell.release(position, Modifiers::none());
        let docked = guide_shell.place(DOCUMENTS);

        // Act
        let mut outcomes = Vec::new();
        let mut places = Vec::new();
        for command in [CLOSE_TOOL_WINDOW, SHOW_TOOL_WINDOW, FLOAT, DOCK] {
            outcomes.push(run_for(&guide_shell.window, command, OUTPUT));
            guide_shell.window.run_until_parked();
            places.push((guide_shell.place(DOCUMENTS), guide_shell.side_of_output()));
        }

        // Assert
        assert!(outcomes.iter().all(|outcome| *outcome == CommandOutcome::Completed), "{side:?}: {outcomes:?}");
        let [closed, shown, floating, docked_again] = places.as_slice() else { panic!("{side:?}: {places:?}") };
        assert_eq!((shown, docked_again), (&(docked, Some(side)), &(docked, Some(side))), "{side:?}");
        assert!(closed.0 != docked && floating.0 == closed.0, "{side:?}: the documents do not get the room meanwhile: {places:?}");
    }
}

/// Covers DOCK-056 for automation: the names of the targets work in the command as a drop does, and the refusal says why.
#[test]
fn dock_tool_window_when_the_target_is_over_the_documents_should_do_what_a_drop_does() {
    for target in targets_over_documents() {
        // Arrange
        let mut context = TestAppContext::single();
        let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
        let before = guide_shell.state();

        // Act
        let outcome = guide_shell.dock_output(&target.to_string());

        // Assert
        if let DockTarget::Documents(GroupPosition::Outside(side)) = target {
            assert_eq!((outcome, guide_shell.side_of_output()), (CommandOutcome::Completed, Some(side)), "{target}");
        } else {
            assert!(refusal(&outcome).is_some_and(|reason| reason.contains(refusal_of(target))), "{target}: {:?}", refusal(&outcome));
            assert_eq!(at(&guide_shell.state(), "/layout"), at(&before, "/layout"), "{target}");
        }
    }
}

/// Covers DOCK-056 for a window that is not docked: the refusal opens, moves and docks nothing.
#[test]
fn dock_tool_window_when_the_target_is_not_implemented_should_leave_closed_and_floating_windows_as_they_are() {
    for command in [CLOSE_TOOL_WINDOW, FLOAT, AUTO_HIDE] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
        run_for(&guide_shell.window, command, OUTPUT);
        guide_shell.window.run_until_parked();
        let before = guide_shell.state();

        // Act
        let outcome = guide_shell.dock_output("documents:center");

        // Assert
        let expected = refusal_of(DockTarget::Documents(GroupPosition::Center));
        assert!(refusal(&outcome).is_some_and(|reason| reason.contains(expected)), "{command}: {:?}", refusal(&outcome));
        assert_eq!(guide_shell.state(), before, "{command}");
    }
}

/// Covers DOCK-056 and AGENTS.md rules 30 and 61: the state names every target over the documents and says which work.
#[test]
fn read_when_called_should_list_the_targets_over_the_documents_with_what_is_implemented() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 0).expect("the commands are new");

    // Act
    let state = guide_shell.state();

    // Assert
    let children = at(&state, "/layout/docked/children").as_array().cloned().unwrap_or_default();
    let listed = children.iter().map(|child| at(child, "/node")).find(|node| at(node, "/kind") == "documentWell").map(|node| at(&node, "/targets"));
    let without_function = targets_without_function();
    let expected: Vec<(String, bool)> = targets_over_documents().iter().map(|target| (target.to_string(), !without_function.contains(target))).collect();
    let names = |targets: &Value| {
        let entries = targets.as_array().cloned().unwrap_or_default();
        let mut found: Vec<(String, bool)> =
            entries.iter().map(|entry| (at(entry, "/name").as_str().unwrap_or_default().to_owned(), at(entry, "/isImplemented") == json!(true))).collect();
        found.sort();
        found
    };
    let mut sorted = expected;
    sorted.sort();
    assert_eq!(listed.as_ref().map(names), Some(sorted), "{state}");
}

/// Covers DOCK-024, DOCK-056 and AGENTS.md rule 30: the center target and the command that does the same are implemented together or not at all, so that
/// neither is red while the other works.
#[test]
fn is_implemented_when_the_target_is_the_center_of_the_documents_should_follow_the_command_that_does_the_same() {
    // Arrange
    let mut context = TestAppContext::single();
    let guide_shell = GuideShell::new(&mut context, 0).expect("the commands are new");

    // Act
    let is_command_implemented = guide_shell.window.read(|app| CommandDispatcher::is_implemented(app, DOCK_AS_TABBED_DOCUMENT));

    // Assert
    assert_eq!(DockTarget::Documents(GroupPosition::Center).is_implemented(), is_command_implemented);
}

/// Covers AGENTS.md rule 61: whoever reads what the command takes learns the names of the new targets.
#[test]
fn register_docking_commands_when_called_should_describe_the_targets_over_the_documents() {
    // Arrange
    let mut context = TestAppContext::single();
    let guide_shell = GuideShell::new(&mut context, 0).expect("the commands are new");

    // Act
    let command = guide_shell.window.read(|app| CommandDispatcher::command(app, DOCK_TOOL_WINDOW)).expect("the command is registered");

    // Assert
    let description = command.parameters.iter().find(|parameter| parameter.name == "target").map(|parameter| parameter.description);
    assert!(description.is_some_and(|text| text.contains("documents:outside:<side>")), "{description:?}");
}

/// Covers DOCK-058: in a document area narrower than the cross, the pointer reaches the outer target beyond the area, and the cross waits for it. Only off the
/// plate it goes to the pane under the pointer.
#[test]
fn drop_when_the_target_is_beyond_its_pane_should_still_reach_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    let cross = 5.0 * metrics().dock_target_size.get();
    guide_shell.window.simulate_resize(size(px(cross), px(4.0 * cross)));
    guide_shell.window.run_until_parked();
    let documents = guide_shell.drag_over_documents().expect("the drag begins");
    let target = DockTarget::Documents(GroupPosition::Outside(DockSide::Right));
    let bounds = guide_shell.target(target).expect("the target is drawn");
    let plate = guide_shell.place(CROSS_PLATE);
    let over_group = format!("dock-target-group:{}:center", guide_shell.group_number());

    // Act
    guide_shell.move_to(documents.center(), Modifiers::none());
    guide_shell.move_to(bounds.center(), Modifiers::none());
    let plate_on_target = guide_shell.place(CROSS_PLATE);
    guide_shell.move_to(point(bounds.center().x, documents.top() + px(60.0)), Modifiers::none());
    let is_over_group_off_the_plate = guide_shell.place(&over_group).is_some();
    // Back over the documents beside both crosses, because the one over the other pane waits for the pointer too.
    for position in [documents.origin + point(px(10.0), px(10.0)), documents.center(), bounds.center()] {
        guide_shell.move_to(position, Modifiers::none());
    }
    guide_shell.release(bounds.center(), Modifiers::none());

    // Assert
    assert!(bounds.center().x > documents.right() + px(metrics().splitter_width.get()), "{bounds:?} is not over the other pane, {documents:?}");
    assert_eq!(plate_on_target, plate, "the cross went away from the pointer");
    assert!(is_over_group_off_the_plate, "the cross stays although the pointer left its plate");
    assert_eq!(guide_shell.side_of_output(), Some(DockSide::Right), "{}", guide_shell.state());
}

/// Covers DOCK-058: where a target of the cross covers an edge target, the drop goes to the one of the cross. An edge target would take its room from all
/// panes, so that the documents would not end where they did.
#[test]
fn drop_when_the_cross_covers_an_edge_target_should_go_to_the_cross() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut guide_shell = GuideShell::new(&mut context, 1).expect("the commands are new");
    let cross = 5.0 * metrics().dock_target_size.get();
    guide_shell.window.simulate_resize(size(px(300.0), px(4.0 * cross)));
    guide_shell.window.run_until_parked();
    let documents = guide_shell.drag_over_documents().expect("the drag begins");
    let of_cross = guide_shell.target(DockTarget::Documents(GroupPosition::Outside(DockSide::Left))).expect("the target is drawn");
    let at_edge = guide_shell.target(DockTarget::MainWindowEdge(DockSide::Left)).expect("the edge target is drawn");
    let both = of_cross.intersect(&at_edge);

    // Act
    guide_shell.move_to(both.center(), Modifiers::none());
    guide_shell.release(both.center(), Modifiers::none());

    // Assert
    assert!(of_cross.contains(&both.center()) && at_edge.contains(&both.center()), "{of_cross:?} does not cover {at_edge:?}");
    assert_eq!(guide_shell.side_of_output(), Some(DockSide::Left), "{}", guide_shell.state());
    let after = guide_shell.place(DOCUMENTS).expect("the document area is still there");
    assert!(is_near(after.right(), documents.right(), metrics().splitter_width.get() + 1.0), "the other pane gave room: {documents:?} became {after:?}");
}
