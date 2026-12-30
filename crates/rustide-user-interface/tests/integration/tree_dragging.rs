//! Integration tests for dragging the rows of a [`TreeView`], drawn in a headless window (specs/solution-explorer/file-operations.md, FILEOP-150 to
//! FILEOP-154).

use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

use gpui::{Entity, ExternalPaths, FileDropEvent, InputEvent as _, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px};
use rustide_theme::Theme;
use rustide_user_interface::{DRAG_THRESHOLD, DropEffect, SelectionChange, TreeDragEvent, TreeRow, TreeRowMark, TreeView, TreeViewEvent, to_color};

/// What a tree view told.
#[derive(Debug, Clone, PartialEq)]
enum Told {
    /// A click.
    Click(TreeViewEvent),
    /// A part of a drag.
    Drag(TreeDragEvent),
}

/// A tree view in a window, with what it told.
struct DraggedTree {
    /// The tree view.
    tree_view: Entity<TreeView>,
    /// The window.
    window: VisualTestContext,
    /// What it told since the test looked last.
    told: Rc<RefCell<Vec<Told>>>,
}

impl DraggedTree {
    /// Shows `tree_view` with `count` rows, of which those at `selected` are selected together.
    fn new(tree_view: TreeView, count: usize, selected: &[usize]) -> Self {
        let mut context = TestAppContext::single();
        let (tree_view, window) = context.add_window_view(|_, _| tree_view);
        let told = Rc::new(RefCell::new(Vec::new()));
        let (clicks, drags) = (Rc::clone(&told), Rc::clone(&told));
        let mark = |index: usize| selected.contains(&index).then_some(TreeRowMark::Selected);
        let rows = (0..count).map(|index| TreeRow { mark: mark(index), ..TreeRow::new(0, format!("Row {index}"), "file") }).collect();
        window.update(|_, app| {
            app.subscribe(&tree_view, move |_, event: &TreeViewEvent, _| clicks.borrow_mut().push(Told::Click(*event))).detach();
            app.subscribe(&tree_view, move |_, event: &TreeDragEvent, _| drags.borrow_mut().push(Told::Drag(event.clone()))).detach();
            tree_view.update(app, |view, view_context| view.set_rows(rows, None, view_context));
        });
        window.run_until_parked();
        Self { tree_view, window: window.clone(), told }
    }

    /// Presses the button in the middle of the row `index`.
    fn press(&mut self, index: u16, modifiers: Modifiers) {
        self.window.simulate_mouse_down(middle_of(index), MouseButton::Left, modifiers);
        self.window.run_until_parked();
    }

    /// Moves the pointer to `position` with the button down.
    fn drag_to(&mut self, position: Point<Pixels>, modifiers: Modifiers) {
        self.window.simulate_mouse_move(position, MouseButton::Left, modifiers);
        self.window.run_until_parked();
    }

    /// Releases the button in the middle of the row `index`.
    fn release(&mut self, index: u16) {
        self.window.simulate_mouse_up(middle_of(index), MouseButton::Left, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Returns what was told since this was called last.
    fn take_told(&self) -> Vec<Told> {
        self.told.take()
    }

    /// Returns the index of the row that was told last to be under the pointer.
    fn last_row(&self) -> Option<usize> {
        self.told.borrow().iter().rev().find_map(|told| match told {
            Told::Drag(TreeDragEvent::Moved { row, .. }) => Some(*row),
            Told::Click(_)
            | Told::Drag(
                TreeDragEvent::Pressed(_) | TreeDragEvent::Began | TreeDragEvent::FilesEntered(_) | TreeDragEvent::Dropped | TreeDragEvent::Cancelled,
            ) => None,
        })?
    }
}

/// Returns the middle of the row `index` in window coordinates, when the tree is not scrolled.
fn middle_of(index: u16) -> Point<Pixels> {
    let height = Theme::dark().metrics.tree_row_height.get();
    point(px(120.0), px(f32::from(index).mul_add(height, height / 2.0)))
}

/// Returns what a tree tells when the pointer is over the row `row` without keys.
fn moved_to(row: usize) -> Told {
    Told::Drag(TreeDragEvent::Moved { row: Some(row), modifiers: Modifiers::none() })
}

/// Returns a tree whose rows can be dragged and selected together.
fn dragging_tree() -> TreeView {
    TreeView::new().with_several_selected().with_row_dragging()
}

/// Covers FILEOP-150: a press becomes a drag only once the pointer has moved far enough, and every row on the way is told once.
#[test]
fn drag_when_the_pointer_moves_far_enough_should_tell_each_row_on_the_way() {
    // Arrange
    let mut tree = DraggedTree::new(dragging_tree(), 10, &[]);
    let start = middle_of(1);

    // Act
    tree.press(1, Modifiers::none());
    let pressed = tree.take_told();
    tree.drag_to(start + point(px(DRAG_THRESHOLD / 2.0), px(0.0)), Modifiers::none());
    let hardly_moved = tree.take_told();
    tree.drag_to(middle_of(3), Modifiers::none());
    tree.drag_to(middle_of(3) + point(px(9.0), px(0.0)), Modifiers::none());
    tree.drag_to(middle_of(4), Modifiers::none());
    tree.release(4);

    // Assert
    assert_eq!(pressed, [Told::Drag(TreeDragEvent::Pressed(1)), Told::Click(TreeViewEvent::Selected(1))]);
    assert_eq!(hardly_moved, []);
    assert_eq!(tree.take_told(), [Told::Drag(TreeDragEvent::Began), moved_to(3), moved_to(4), Told::Drag(TreeDragEvent::Dropped)]);
}

/// Covers FILEOP-150: a click that would change which rows are dragged is told when the button is released, and not at all after a drag.
#[test]
fn press_when_the_row_is_one_of_several_should_wait_with_the_click() {
    let control = DraggedTree::new(dragging_tree(), 1, &[]).window.update(|_, app| Modifiers::secondary_key(app));
    let cases = [(Modifiers::none(), TreeViewEvent::Selected(2)), (control, TreeViewEvent::SelectionChanged { index: 2, change: SelectionChange::Toggle })];
    for (modifiers, click) in cases {
        // Arrange
        let mut tree = DraggedTree::new(dragging_tree(), 10, &[2, 3]);

        // Act
        tree.press(2, modifiers);
        let pressed = tree.take_told();
        tree.release(2);
        let released = tree.take_told();
        tree.press(2, modifiers);
        tree.drag_to(middle_of(5), Modifiers::none());
        tree.release(5);

        // Assert
        assert_eq!(pressed, [Told::Drag(TreeDragEvent::Pressed(2))], "{click:?}");
        assert_eq!(released, [Told::Click(click)], "{click:?}");
        assert!(!tree.take_told().contains(&Told::Click(click)), "{click:?}");
    }
}

/// Covers FILEOP-154: Esc ends the drag without a drop, and so does a button that was released where nobody heard it.
#[test]
fn drag_when_it_is_cancelled_should_tell_no_drop() {
    for is_escape in [true, false] {
        // Arrange
        let mut tree = DraggedTree::new(dragging_tree(), 10, &[]);
        tree.press(1, Modifiers::none());
        tree.drag_to(middle_of(3), Modifiers::none());
        tree.take_told();

        // Act
        if is_escape {
            tree.window.simulate_keystrokes("escape");
        } else {
            tree.window.simulate_mouse_move(middle_of(5), None, Modifiers::none());
        }
        tree.window.run_until_parked();
        tree.release(5);

        // Assert
        assert_eq!(tree.take_told(), [Told::Drag(TreeDragEvent::Cancelled)], "Esc: {is_escape}");
    }
}

/// Covers FILEOP-152: keys that change while the pointer rests are told.
#[test]
fn change_drag_keys_when_a_row_is_dragged_should_tell_them() {
    // Arrange
    let mut tree = DraggedTree::new(dragging_tree(), 10, &[]);
    let change = |dragged: &mut DraggedTree| {
        let tree_view = dragged.tree_view.clone();
        dragged.window.update(|_, app| tree_view.update(app, |view, view_context| view.change_drag_keys(Modifiers::shift(), view_context)));
        dragged.take_told()
    };
    let before = change(&mut tree);
    tree.press(1, Modifiers::none());
    tree.drag_to(middle_of(3), Modifiers::none());
    tree.take_told();

    // Act
    let told = change(&mut tree);

    // Assert
    assert_eq!(before, []);
    assert_eq!(told, [Told::Drag(TreeDragEvent::Moved { row: Some(3), modifiers: Modifiers::shift() })]);
}

/// Covers FILEOP-151: near the lower edge the tree scrolls down as long as the pointer rests there, near the upper one back up to the first row, and in the
/// middle it stays.
#[test]
fn drag_when_the_pointer_is_near_an_edge_should_scroll() {
    // Arrange
    let mut tree = DraggedTree::new(dragging_tree(), 1_000, &[]);
    let height = tree.window.update(|window, _| window.viewport_size().height);
    let offset = |scrolled: &mut DraggedTree| {
        for _ in 0..5 {
            scrolled.window.executor().advance_clock(Duration::from_millis(100));
            scrolled.window.run_until_parked();
        }
        let tree_view = scrolled.tree_view.clone();
        scrolled.window.update(|_, app| tree_view.read(app).scroll_offset().y)
    };
    tree.press(1, Modifiers::none());

    // Act
    tree.drag_to(middle_of(4), Modifiers::none());
    let in_the_middle = offset(&mut tree);
    tree.drag_to(point(px(120.0), height - px(2.0)), Modifiers::none());
    let first_row = tree.last_row();
    let at_the_lower_edge = offset(&mut tree);
    let last_row = tree.last_row();
    tree.drag_to(middle_of(4), Modifiers::none());
    let resting = (offset(&mut tree), offset(&mut tree));
    tree.drag_to(middle_of(0), Modifiers::none());
    offset(&mut tree);
    offset(&mut tree);
    let at_the_upper_edge = offset(&mut tree);

    // Assert
    assert_eq!(in_the_middle, px(0.0));
    assert!(at_the_lower_edge < px(0.0), "{at_the_lower_edge}");
    assert!(last_row > first_row, "{first_row:?}, {last_row:?}");
    assert_eq!(resting.0, resting.1);
    assert_eq!(at_the_upper_edge, px(0.0));
}

/// Covers FILEOP-150 and THEMEDARK-281: the target has its fill over the whole width, and a box beside the pointer says what a drop does, until it ends.
#[test]
fn set_drop_look_when_a_row_is_dragged_should_show_the_target_and_the_effect() {
    // Arrange
    let mut tree = DraggedTree::new(dragging_tree(), 10, &[]);
    let fill = to_color(Theme::dark().colors.drop_target_fill);
    let look = |shown: &mut DraggedTree, row: Option<usize>, effect: Option<DropEffect>| {
        let tree_view = shown.tree_view.clone();
        shown.window.update(|_, app| tree_view.update(app, |view, view_context| view.set_drop_look(row, effect, view_context)));
        shown.window.run_until_parked();
        let marked = shown.window.update(|drawn, _| {
            let scale_factor = drawn.scale_factor();
            let filled = drawn.painted_quads().into_iter().filter(|quad| quad.background.as_solid() == Some(fill));
            filled.map(|quad| quad.bounds.contains(&middle_of(3).scale(scale_factor))).collect::<Vec<bool>>()
        });
        let badges = ["tree-drag-copy-badge", "tree-drag-link-badge"].map(|selector| shown.window.debug_bounds(selector).is_some());
        (marked, badges)
    };
    let before = look(&mut tree, Some(3), Some(DropEffect::Copy));
    tree.press(1, Modifiers::none());
    tree.drag_to(middle_of(4), Modifiers::none());

    // Act
    let looks = [Some(DropEffect::Copy), Some(DropEffect::Link), Some(DropEffect::Move)].map(|effect| look(&mut tree, Some(3), effect));
    let impossible = look(&mut tree, None, None);
    look(&mut tree, Some(3), Some(DropEffect::Copy));
    tree.release(4);
    let after = look(&mut tree, None, None);

    // Assert
    let nothing = (Vec::new(), [false, false]);
    assert_eq!(looks, [(vec![true], [true, false]), (vec![true], [false, true]), (vec![true], [false, false])]);
    assert_eq!([before, impossible, after], [nothing.clone(), nothing.clone(), nothing]);
}

/// Covers FILEOP-153: files from another program are told with their paths once, then each row they are over, and at the end whether they were dropped or
/// have left. A tree without drags takes none.
#[test]
fn dispatch_event_when_files_come_from_another_program_should_tell_their_way() {
    let paths = vec![PathBuf::from("One.cs"), PathBuf::from("Two.cs")];
    let entered = Told::Drag(TreeDragEvent::FilesEntered(paths.clone()));
    let on_the_way = [entered, moved_to(1), moved_to(3)];
    let cases = [
        (dragging_tree(), FileDropEvent::Submit { position: middle_of(3) }, Some(TreeDragEvent::Dropped)),
        (dragging_tree(), FileDropEvent::Exited, Some(TreeDragEvent::Cancelled)),
        (TreeView::new(), FileDropEvent::Submit { position: middle_of(3) }, None),
    ];
    for (tree_view, last, end) in cases {
        // Arrange
        let mut tree = DraggedTree::new(tree_view, 10, &[]);
        let external = ExternalPaths(paths.iter().cloned().collect());
        let events = [FileDropEvent::Entered { position: middle_of(1), paths: external }, FileDropEvent::Pending { position: middle_of(3) }, last];

        // Act
        for event in events {
            tree.window.update(|window, app| {
                window.dispatch_event(event.to_platform_input(), app);
            });
            tree.window.run_until_parked();
        }

        // Assert
        let expected: Vec<Told> = end.map_or_else(Vec::new, |event| on_the_way.iter().cloned().chain([Told::Drag(event)]).collect());
        assert_eq!(tree.take_told(), expected);
        assert_eq!(tree.window.debug_bounds("tree-drag-copy-badge"), None);
    }
}

/// Covers FILEOP-150: a tree that does not ask for it has no drags, and tells each click at once.
#[test]
fn press_when_rows_cannot_be_dragged_should_tell_only_the_click() {
    // Arrange
    let mut tree = DraggedTree::new(TreeView::new().with_several_selected(), 10, &[1, 2]);

    // Act
    tree.press(1, Modifiers::none());
    tree.drag_to(middle_of(4), Modifiers::none());
    tree.release(4);

    // Assert
    assert_eq!(tree.take_told(), [Told::Click(TreeViewEvent::Selected(1))]);
}
