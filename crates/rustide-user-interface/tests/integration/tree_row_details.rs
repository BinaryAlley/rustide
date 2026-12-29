//! Integration tests for what rows of a [`TreeView`] can have besides their text, such as the trees of the Git Changes window (specs/git/git-changes.md,
//! GITCHANGES-045 to GITCHANGES-055): a letter, buttons, dimmer and struck-through text and a tooltip, and for the keys that a tree takes.
//!
//! What the specs leave open and the tests need is assumed here: the builder methods of [`TreeRow`], [`TreeRowButton`], the events, [`TreeView::with_name`]
//! and [`TreeView::key_down`]. The row N of the tree called `some-tree` has the debug selector `some-tree-row-N`, and its parts follow with `-chevron`, `-text`
//! and `-letter`. A button has the last part of its command's id there. A tree without a name is called `tree`, as before.

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui::{
    App, AppContext as _, Bounds, Context, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement, KeyDownEvent, Modifiers, MouseButton,
    MouseDownEvent, MouseUpEvent, ParentElement as _, Pixels, Render, Styled as _, Subscription, TestAppContext, VisualTestContext, Window, div, point, px,
    size,
};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_text::ByteOffset;
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, CommandDispatcher, RowExpansion, TreeRow, TreeRowButton, TreeRowCheck, TreeView, TreeViewEvent, to_color};

/// What the tree is called in the tests.
const NAME: &str = "some-tree";

/// The command of a button that works.
const STAGE: CommandId = CommandId::new("test.stage");

/// The command of a button that is not implemented yet.
const UNDO: CommandId = CommandId::new("test.undo-changes");

/// A view around one or two trees, one beside the other, that passes the keys on to the first.
struct TreeOwner {
    /// The trees.
    trees: Vec<Entity<TreeView>>,
    /// The focus of the first tree.
    focus_handle: FocusHandle,
    /// The keys that the tree did not take.
    unused_keys: Rc<RefCell<Vec<String>>>,
}

impl Render for TreeOwner {
    fn render(&mut self, _window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let pass_on = context.listener(|owner, event: &KeyDownEvent, _, listener_context| {
            let is_taken = owner.trees.first().is_some_and(|tree| tree.update(listener_context, |view, tree_context| view.key_down(event, tree_context)));
            if !is_taken {
                owner.unused_keys.borrow_mut().push(event.keystroke.key.clone());
            }
        });
        let trees = self.trees.iter().map(|tree| div().flex_1().h_full().child(tree.clone()));
        div().size_full().flex().flex_row().track_focus(&self.focus_handle).on_key_down(pass_on).children(trees)
    }
}

/// A window with trees.
struct TreeWindow {
    /// The trees.
    trees: Vec<Entity<TreeView>>,
    /// The focus of the first tree, which does not have it at first.
    focus_handle: FocusHandle,
    /// The window.
    window: VisualTestContext,
    /// What the first tree reported, in order.
    events: Rc<RefCell<Vec<TreeViewEvent>>>,
    /// The keys that the first tree did not take.
    unused_keys: Rc<RefCell<Vec<String>>>,
    /// Keeps the events coming.
    _subscription: Subscription,
}

impl TreeWindow {
    /// Opens a window with one tree called [`NAME`], which shows `rows` with `selected` selected.
    ///
    /// # Errors
    ///
    /// Returns why the commands of the buttons could not be registered.
    fn new(rows: &[TreeRow], selected: Option<usize>) -> Result<Self, CommandError> {
        Self::open(vec![Some(NAME)], rows, selected)
    }

    /// Opens a window with a tree for each of `names`, each of which shows `rows` with `selected` selected.
    ///
    /// # Errors
    ///
    /// Returns why the commands of the buttons could not be registered.
    fn open(names: Vec<Option<&'static str>>, rows: &[TreeRow], selected: Option<usize>) -> Result<Self, CommandError> {
        let mut context = TestAppContext::single();
        context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            CommandDispatcher::register(app, Command::new(STAGE, "Stage"), Some(Rc::new(|_, _| Ok(()))))?;
            CommandDispatcher::register(app, Command::new(UNDO, "Undo Changes").not_implemented(), None)
        })?;
        let focus_handle = context.update(|app| app.focus_handle());
        let trees: Vec<Entity<TreeView>> = names
            .into_iter()
            .map(|name| {
                let tree = TreeView::new().with_focus_handle(focus_handle.clone());
                let called = match name {
                    Some(tree_name) => tree.with_name(tree_name),
                    None => tree,
                };
                let view = context.update(|app| app.new(|_| called));
                context.update(|app| view.update(app, |shown, tree_context| shown.set_rows(rows.to_vec(), selected, tree_context)));
                view
            })
            .collect();
        let (events, unused_keys) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(Vec::new())));
        let recorded = Rc::clone(&events);
        let record = move |_: Entity<TreeView>, event: &TreeViewEvent, _: &mut App| recorded.borrow_mut().push(*event);
        let subscription = context.update(|app| trees.first().map_or_else(|| Subscription::new(|| ()), |tree| app.subscribe(tree, record)));
        let owner = TreeOwner { trees: trees.clone(), focus_handle: focus_handle.clone(), unused_keys: Rc::clone(&unused_keys) };
        let window_handle = context.add_window(|_, _| owner);
        let window = VisualTestContext::from_window(window_handle.into(), &context);
        window.simulate_resize(size(px(400.0), px(200.0)));
        window.run_until_parked();
        Ok(Self { trees, focus_handle, window, events, unused_keys, _subscription: subscription })
    }

    /// Gives the focus to the first tree.
    fn focus(&mut self) {
        let focus_handle = self.focus_handle.clone();
        self.window.update(|window, app| window.focus(&focus_handle, app));
        self.window.run_until_parked();
    }

    /// Returns where `part` of the row `index` is drawn, or the row itself for an empty part.
    fn part(&mut self, index: usize, part: &str) -> Option<Bounds<Pixels>> {
        self.window.debug_bounds(part_selector(NAME, index, part))
    }

    /// Returns where `part` of the row `index` is drawn.
    ///
    /// # Panics
    ///
    /// Panics when it is not drawn, which makes the test fail.
    #[expect(clippy::panic, reason = "a part that is not drawn must fail the test that looks for it")]
    fn place(&mut self, index: usize, part: &str) -> Bounds<Pixels> {
        self.part(index, part).unwrap_or_else(|| panic!("row {index}: there is no {part}"))
    }

    /// Moves the pointer to the middle of the row `index`.
    fn point_at(&mut self, index: usize) {
        let position = self.place(index, "").center();
        self.window.simulate_mouse_move(position, None, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Returns which buttons the row `index` shows.
    fn buttons(&mut self, index: usize) -> Vec<&'static str> {
        ["undo-changes", "stage"].into_iter().filter(|button| self.part(index, button).is_some()).collect()
    }

    /// Returns where boxes with the fill `color` are painted.
    fn boxes(&mut self, color: ThemeColor) -> Vec<Bounds<Pixels>> {
        let fill = to_color(color);
        self.painted(move |painted| painted == Some(fill))
    }

    /// Returns where lines through texts are painted, and their colors.
    fn lines_through_texts(&mut self) -> Vec<(Bounds<Pixels>, Hsla)> {
        self.window.update(|window, _| {
            let scale = window.scale_factor();
            let lines = window.painted_underlines();
            lines.iter().map(|line| (line.bounds.map(|length| px(length.as_f32() / scale)), line.color)).collect()
        })
    }

    /// Returns where boxes are painted whose fill, if it is one color, `is_wanted`.
    fn painted(&mut self, is_wanted: impl Fn(Option<Hsla>) -> bool) -> Vec<Bounds<Pixels>> {
        self.window.update(|window, _| {
            let scale = window.scale_factor();
            let quads = window.painted_quads();
            let wanted = quads.iter().filter(|quad| is_wanted(quad.background.as_solid()));
            wanted.map(|quad| quad.bounds.map(|length| px(length.as_f32() / scale))).collect()
        })
    }
}

/// Returns the debug selector of `part` of the row `index` in the tree called `tree`.
fn part_selector(tree: &str, index: usize, part: &str) -> &'static str {
    let dash = if part.is_empty() { "" } else { "-" };
    Box::leak(format!("{tree}-row-{index}{dash}{part}").into_boxed_str())
}

/// Returns the two buttons that the rows of the tests have.
fn both_buttons() -> Vec<TreeRowButton> {
    vec![TreeRowButton::new(UNDO, "undo", "Undo Changes"), TreeRowButton::new(STAGE, "new-view", "Stage")]
}

/// Returns a file at `depth` called `text` with a letter and both buttons.
fn file(depth: usize, text: &str) -> TreeRow {
    TreeRow::new(depth, text.to_owned(), "file").with_letter("M").with_buttons(both_buttons())
}

/// Returns an expanded folder at `depth` with both buttons and no letter.
fn folder(depth: usize, text: &str) -> TreeRow {
    TreeRow { expansion: RowExpansion::Expanded, ..TreeRow::new(depth, text.to_owned(), "file") }.with_buttons(both_buttons())
}

/// Returns `count` rows with nothing but a text.
fn plain_rows(count: usize) -> Vec<TreeRow> {
    (0..count).map(|index| TreeRow::new(0, format!("Row {index}"), "file")).collect()
}

/// Covers GITCHANGES-048: the letters stand in one column at the right, whatever the depth and the length of the text, and left of the scroll bar.
#[test]
fn render_when_rows_have_letters_should_put_them_in_one_column_at_the_right() {
    for count in [3, 300] {
        // Arrange
        let mut rows = vec![folder(0, "src"), file(1, "short"), file(2, &"long".repeat(50)), file(0, "top")];
        rows.extend(plain_rows(count));

        // Act
        let mut tree = TreeWindow::new(&rows, None).expect("the commands are new");

        // Assert
        let letters = [1, 2, 3].map(|index| tree.place(index, "letter"));
        let row = tree.place(1, "");
        assert!(letters.iter().all(|letter| letter.center().x == letters[0].center().x), "rows: {count}, letters: {letters:?}");
        assert!(letters[0].right() <= row.right() && letters[0].left() > row.center().x, "at the right end: {letters:?}, {row:?}");
        let bar = tree.window.debug_bounds("some-tree-scroll-bar");
        assert_eq!(bar.is_some(), count == 300, "a scroll bar for {count} rows");
        assert!(bar.is_none_or(|scroll_bar| letters[0].right() <= scroll_bar.left()), "left of the scroll bar: {letters:?}, {bar:?}");
        assert_eq!(tree.part(0, "letter"), None, "a row without a letter has none");
    }
}

/// Covers GITCHANGES-048: a long text ends before the place of the buttons, also while they are not shown, so that nothing moves under the pointer. In a tree
/// whose rows have nothing at the right it goes on to the edge, as before.
#[test]
fn render_when_a_text_is_too_long_should_end_it_before_the_buttons() {
    // Arrange
    let long = "long".repeat(50);
    let mut tree = TreeWindow::new(&[file(0, &long), file(0, "short"), folder(1, &long)], None).expect("the commands are new");
    let mut plain = TreeWindow::new(&[TreeRow::new(0, long, "file")], None).expect("the commands are new");

    for index in [0, 2] {
        // Act
        let before = tree.place(index, "text");
        tree.point_at(index);

        // Assert
        let (after, first_button) = (tree.place(index, "text"), tree.place(index, "undo-changes"));
        assert_eq!(before, after, "row {index}: the text stays as it is");
        assert!(after.right() <= first_button.left(), "row {index}: {after:?}, {first_button:?}");
    }
    let (short, cut) = (tree.place(1, "text"), tree.place(0, "text"));
    assert!(short.size.width < cut.size.width, "a short text is as wide as it needs: {short:?}");
    let (whole, row) = (plain.place(0, "text"), plain.place(0, ""));
    assert!(whole.right() >= row.right() - px(1.0), "without a letter and buttons nothing is kept free: {whole:?}, {row:?}");
}

/// Covers GITCHANGES-052: only the row under the pointer shows its buttons, in their order left of the letter, and at the same place in a row without a letter.
#[test]
fn render_when_the_pointer_is_on_a_row_should_show_its_buttons() {
    // Arrange
    let rows = vec![folder(0, "src"), file(1, "one"), TreeRow::new(1, "none", "file").with_letter("D")];
    let mut tree = TreeWindow::new(&rows, None).expect("the commands are new");
    let at_first = [0, 1, 2].map(|index| tree.buttons(index));
    let all = vec!["undo-changes", "stage"];

    // Act
    let shown = [0, 1, 2].map(|row| {
        tree.point_at(row);
        [0, 1, 2].map(|index| tree.buttons(index))
    });
    tree.point_at(0);
    let in_folder = ["undo-changes", "stage"].map(|button| tree.place(0, button).center().x);
    tree.point_at(1);
    let [undo, stage, letter] = ["undo-changes", "stage", "letter"].map(|part| tree.place(1, part));
    tree.window.simulate_mouse_move(point(px(200.0), px(190.0)), None, Modifiers::none());
    tree.window.run_until_parked();

    // Assert
    let none = Vec::new;
    assert_eq!(at_first, [none(), none(), none()]);
    assert_eq!(shown, [[all.clone(), none(), none()], [none(), all, none()], [none(), none(), none()]]);
    assert!(undo.right() <= stage.left() && stage.right() <= letter.left(), "left to right: {undo:?}, {stage:?}, {letter:?}");
    assert_eq!(in_folder, [undo.center().x, stage.center().x]);
    assert_eq!([0, 1, 2].map(|index| tree.buttons(index)), [none(), none(), none()], "below the rows there is no button");
}

/// Covers GITCHANGES-052: the selected row has the same buttons while the tree has the keyboard focus.
#[test]
fn render_when_the_tree_has_the_focus_should_show_the_buttons_of_the_selected_row() {
    // Arrange
    let mut tree = TreeWindow::new(&[file(0, "one"), file(0, "two")], Some(1)).expect("the commands are new");
    let without_focus = [0, 1].map(|index| tree.buttons(index));

    // Act
    tree.focus();

    // Assert
    assert!(without_focus.iter().all(Vec::is_empty), "buttons without the focus: {without_focus:?}");
    assert_eq!([0, 1].map(|index| tree.buttons(index)), [vec![], vec!["undo-changes", "stage"]], "buttons with the focus");
}

/// Covers GITCHANGES-052, GITCHANGES-060 and AGENTS.md rule 22: a press on a button is told with its command, and is no click on the row, however fast it is
/// repeated. The tree itself runs nothing, as it does not know what the row stands for.
#[test]
fn click_when_a_button_of_a_row_is_pressed_should_report_it_and_not_the_row() {
    // Arrange
    let mut tree = TreeWindow::new(&[file(0, "one"), file(0, "two")], None).expect("the commands are new");
    tree.point_at(1);
    let position = tree.place(1, "stage").center();

    // Act
    for click_count in [1, 2] {
        let modifiers = Modifiers::none();
        tree.window.simulate_event(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count, first_mouse: false });
        tree.window.simulate_event(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count });
    }
    tree.window.run_until_parked();
    let of_button = tree.events.borrow_mut().split_off(0);
    let text = tree.place(1, "text").center();
    tree.window.simulate_click(text, Modifiers::none());

    // Assert
    assert_eq!(of_button, [TreeViewEvent::ButtonPressed { index: 1, command: STAGE }; 2]);
    assert_eq!(*tree.events.borrow(), [TreeViewEvent::Selected(1)], "the rest of the row works as before");
}

/// Covers QUICKACT-011: the check box stands between the chevron and the icon, shows its three states, and pushes the text of its row to the right.
#[test]
fn render_when_rows_have_check_boxes_should_show_what_is_ticked() {
    // Arrange
    let checks = [Some(TreeRowCheck::Ticked), Some(TreeRowCheck::Unticked), Some(TreeRowCheck::Partly), None];
    let rows = checks.map(|check| TreeRow { check, expansion: RowExpansion::Expanded, ..TreeRow::new(0, "row", "file") });

    // Act
    let mut tree = TreeWindow::new(&rows, None).expect("the commands are new");

    // Assert
    let marks = [0, 1, 2, 3].map(|index| ["tick", "tick-check", "tick-some"].map(|part| tree.part(index, part).is_some()));
    assert_eq!(marks, [[true, true, false], [true, false, false], [true, false, true], [false, false, false]]);
    let [chevron, tick, text, plain] = [(0, "chevron"), (0, "tick"), (0, "text"), (3, "text")].map(|(index, part)| tree.place(index, part));
    assert!(chevron.right() <= tick.left() && tick.right() < text.left(), "left to right: {chevron:?}, {tick:?}, {text:?}");
    assert!(plain.left() < text.left(), "a row without a box keeps no room for one: {plain:?}, {text:?}");
}

/// Covers QUICKACT-011 and AGENTS.md rule 22: a click on the box is told as one, and is none on the row.
#[test]
fn click_when_on_a_check_box_should_report_it_and_not_the_row() {
    // Arrange
    let rows = [TreeRow::new(0, "one", "file").with_check(TreeRowCheck::Ticked), TreeRow::new(0, "two", "file").with_check(TreeRowCheck::Unticked)];
    let mut tree = TreeWindow::new(&rows, None).expect("the commands are new");
    let position = tree.place(1, "tick").center();

    // Act
    tree.window.simulate_click(position, Modifiers::none());

    // Assert
    assert_eq!(*tree.events.borrow(), [TreeViewEvent::CheckClicked(1)]);
}

/// Covers GITBASE-070, NOTDONE-003 and AGENTS.md rule 30: a button whose command is not implemented is marked as soon as it shows, and no other.
#[test]
fn render_when_the_command_of_a_button_is_not_implemented_should_mark_it() {
    // Arrange
    let mut tree = TreeWindow::new(&[file(0, "one")], None).expect("the commands are new");
    let wash = Theme::dark().colors.not_implemented_icon_wash;

    // Act
    tree.point_at(0);

    // Assert
    let (marks, undo, stage) = (tree.boxes(wash), tree.place(0, "undo-changes"), tree.place(0, "stage"));
    assert!(marks.iter().any(|mark| mark.intersects(&undo)), "marks: {marks:?}, button: {undo:?}");
    assert!(!marks.iter().any(|mark| mark.intersects(&stage)), "marks: {marks:?}, button: {stage:?}");
}

/// Covers GITCHANGES-048 and THEMEDARK-166: the name of a deleted file has a line through it, as long as the name, and no other text has one.
#[test]
fn render_when_a_text_is_struck_through_should_draw_a_line_through_it() {
    // Arrange
    let mut tree = TreeWindow::new(&[file(0, "kept"), file(0, "deleted"), file(0, "dimmed")], None).expect("the commands are new");
    let before = tree.lines_through_texts();

    // Act
    let rows = vec![file(0, "kept"), file(0, "deleted").with_struck_through_text(), file(0, "dimmed").with_dimmed_text()];
    let shown = tree.trees[0].clone();
    tree.window.update(|_, app| shown.update(app, |view, context| view.set_rows(rows, None, context)));
    tree.window.run_until_parked();

    // Assert
    let (lines, text) = (tree.lines_through_texts(), tree.place(1, "text"));
    assert!(before.is_empty(), "lines: {before:?}");
    let [(line, color)] = lines.as_slice() else { panic!("one line through one text: {lines:?}") };
    assert!(line.size.height <= px(2.0) && line.top() > text.top() && line.bottom() < text.bottom(), "through the text: {line:?}, {text:?}");
    assert!((line.size.width - text.size.width).abs() <= px(2.0), "as long as the text: {line:?}, {text:?}");
    assert!(color.a > 0.0 && *color != to_color(Theme::dark().colors.text_primary), "as dim as the text: {color:?}");
}

/// Covers GITCHANGES-051 and MAINWIN-042: the tooltip of a row, of one line or more, opens below the row, and a row without one shows none.
#[test]
fn tooltip_when_the_pointer_rests_on_a_row_should_open_below_it() {
    // Arrange
    let rows = vec![file(0, "one").with_tooltip("Name: one\nFolder: here\nStatus: modified"), folder(0, "src").with_tooltip("C:\\work\\src"), file(0, "none")];
    let mut tree = TreeWindow::new(&rows, None).expect("the commands are new");
    tree.window.simulate_resize(size(px(400.0), px(600.0)));

    // Act
    let tooltips = [0, 1, 2].map(|index| {
        tree.window.simulate_mouse_move(point(px(390.0), px(590.0)), None, Modifiers::none());
        tree.window.run_until_parked();
        let position = tree.place(index, "text").center();
        tree.window.simulate_mouse_move(position, None, Modifiers::none());
        tree.window.executor().advance_clock(Duration::from_secs(2));
        tree.window.run_until_parked();
        tree.window.debug_bounds("tooltip")
    });

    // Assert
    let [Some(of_file), Some(of_folder), None] = tooltips else { panic!("two rows have one: {tooltips:?}") };
    let (file_row, folder_row) = (tree.place(0, ""), tree.place(1, ""));
    assert!(of_file.top() >= file_row.bottom() && of_folder.top() >= folder_row.bottom(), "below the rows: {of_file:?}, {of_folder:?}");
    assert!(of_file.size.height > of_folder.size.height * 2.0, "three lines and one: {of_file:?}, {of_folder:?}");
}

/// Covers GITCHANGES-052 and THEMEDARK-167: the row under the pointer has a fill in a tree that asks for it. Other trees stay as they are.
#[test]
fn render_when_the_tree_marks_the_row_under_the_pointer_should_fill_it() {
    for is_marked in [true, false] {
        // Arrange
        let mut tree = TreeWindow::new(&plain_rows(3), None).expect("the commands are new");
        if is_marked {
            let shown = tree.trees[0].clone();
            tree.window.update(|_, app| shown.update(app, TreeView::mark_row_under_pointer));
            tree.window.run_until_parked();
        }
        let before = tree.painted(|_| true);

        // Act
        tree.point_at(1);

        // Assert
        let row = tree.place(1, "");
        let added: Vec<Bounds<Pixels>> = tree.painted(|_| true).into_iter().filter(|painted| !before.contains(painted)).collect();
        assert_eq!(added.iter().any(|fill| fill.size.width >= row.size.width - px(2.0) && fill.intersects(&row)), is_marked, "row: {row:?}, added: {added:?}");
        assert!(added.iter().all(|fill| fill.top() >= row.top() && fill.bottom() <= row.bottom()), "no other row: {added:?}");
    }
}

/// Covers GITCHANGES-053 and SETREE-033: Up, Down, Home, End, Page Up and Page Down select a row and bring it into view, and Enter opens the selected one. The
/// tree changes nothing itself.
#[test]
fn key_down_when_a_key_moves_in_the_tree_should_report_the_row_to_select() {
    // Arrange
    let mut tree = TreeWindow::new(&plain_rows(300), Some(0)).expect("the commands are new");
    tree.focus();
    let in_view = (0..300).filter(|index| tree.part(*index, "").is_some()).count();
    let steps: [(&str, &dyn Fn(usize) -> bool); 11] = [
        ("down", &|row| row == 1),
        ("pagedown", &|row| row > 4 && row <= 1 + in_view),
        ("pageup", &|row| row == 1),
        ("up", &|row| row == 0),
        ("up", &|row| row == 0),
        ("pageup", &|row| row == 0),
        ("end", &|row| row == 299),
        ("down", &|row| row == 299),
        ("pagedown", &|row| row == 299),
        ("up", &|row| row == 298),
        ("home", &|row| row == 0),
    ];

    for (index, (key, is_expected)) in steps.into_iter().enumerate() {
        tree.events.borrow_mut().clear();

        // Act
        tree.window.simulate_keystrokes(key);
        tree.window.run_until_parked();

        // Assert
        let events = tree.events.borrow_mut().split_off(0);
        let [TreeViewEvent::Selected(row)] = events.as_slice() else { panic!("step {index}, {key}: {events:?}") };
        assert!(is_expected(*row), "step {index}, {key}: row {row}");
        let (shown, selected) = (tree.trees[0].clone(), *row);
        tree.window.update(|_, app| shown.update(app, |view, context| view.set_selected(Some(selected), context)));
        tree.window.run_until_parked();
        let place = tree.place(selected, "");
        assert!(place.top() >= px(0.0) && place.bottom() <= px(200.0), "step {index}, {key}: in view: {place:?}");
    }
    tree.window.simulate_keystrokes("enter");
    assert_eq!(*tree.events.borrow(), [TreeViewEvent::Activated(0)]);
    assert_eq!(*tree.unused_keys.borrow(), [""; 0]);
}

/// Covers GITCHANGES-053: without a selected row the keys begin at the first one. A tree without rows reports nothing. Keys that depend on what the rows stand
/// for, and shortcuts, are left to the owner.
#[test]
fn key_down_when_the_tree_cannot_use_a_key_should_leave_it_to_the_owner() {
    // Arrange
    let mut tree = TreeWindow::new(&plain_rows(3), None).expect("the commands are new");
    let mut empty = TreeWindow::new(&[], None).expect("the commands are new");

    // Act
    for window in [&mut tree, &mut empty] {
        window.focus();
        window.window.simulate_keystrokes("left right delete ctrl-home alt-down enter down");
        window.window.run_until_parked();
    }

    // Assert
    assert_eq!(*tree.events.borrow(), [TreeViewEvent::Selected(0)]);
    assert!(empty.events.borrow().is_empty(), "events: {:?}", empty.events.borrow());
    assert_eq!(tree.unused_keys.borrow().get(..5).unwrap_or_default(), ["left", "right", "delete", "home", "down"]);
}

/// Covers AGENTS.md rule 45: the rows, their parts and the scroll bar of two trees in one window are told apart by the names of the trees. A tree without a
/// name keeps the selectors it had.
#[test]
fn render_when_there_are_several_trees_should_tell_their_rows_apart() {
    // Arrange
    let mut rows = vec![folder(0, "src"), file(1, "one")];
    rows.extend(plain_rows(100));

    // Act
    let mut tree = TreeWindow::open(vec![Some("first"), None], &rows, None).expect("the commands are new");

    // Assert
    let [first, second] = ["first", "tree"].map(|name| {
        let parts = [(0, ""), (0, "chevron"), (0, "text"), (1, ""), (1, "letter")].map(|(index, part)| part_selector(name, index, part));
        let scroll_bar: &'static str = if name == "first" { "first-scroll-bar" } else { "tree-scroll-bar" };
        parts.into_iter().chain([scroll_bar]).map(|selector| tree.window.debug_bounds(selector)).collect::<Vec<_>>()
    });
    for (left, right) in first.iter().zip(&second) {
        let (Some(of_first), Some(of_second)) = (left, right) else { panic!("every part is drawn in both: {first:?}, {second:?}") };
        assert!(of_first.right() <= px(200.0) && of_second.left() >= px(200.0), "one beside the other: {of_first:?}, {of_second:?}");
    }
}

/// Covers GITCONFLICT-011: a dimmed suffix is appended to the row's text and its start is marked, while an empty suffix changes nothing.
#[test]
fn with_dimmed_suffix_when_called_should_append_the_suffix_and_mark_its_start() {
    // Arrange
    let row = TreeRow::new(0, "Clash.cs", "file").with_dimmed_suffix(" [both modified]");
    let empty = TreeRow::new(0, "Clash.cs", "file").with_dimmed_suffix("");

    // Act
    let with_suffix = (row.text.to_string(), row.dimmed_suffix_start);
    let without_suffix = (empty.text.to_string(), empty.dimmed_suffix_start);

    // Assert
    assert_eq!(with_suffix, ("Clash.cs [both modified]".to_owned(), Some(ByteOffset::new(8))));
    assert_eq!(without_suffix, ("Clash.cs".to_owned(), None));
}
