//! Integration tests for [`ViewSplit`], the border between two parts of a view that can be dragged (MEMPROF-003, TESTEXP-006, DIAGTOOLS-011).

use std::{cell::RefCell, rc::Rc};

use gpui::{
    AppContext as _, Bounds, Context, Entity, InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Point, Render,
    Styled as _, TestAppContext, VisualTestContext, Window, div, point, px, size,
};
use rustide_commands::{Command, CommandArguments, CommandId, CommandParameter, ParameterKind};
use rustide_theme::{LogicalPixels, Theme};
use rustide_user_interface::{
    ActiveTheme, CommandDispatcher, CommandHandler, SplitAxis, ViewSplit, ViewSplitBorder, ViewSplitLayout, ViewSplitStyle, share_argument,
};

use crate::undo_shell::bounds_of;

/// The command that moves the border.
const MOVE: CommandId = CommandId::new("test.move-split");

/// The input of [`MOVE`].
const PARAMETERS: &[CommandParameter] =
    &[CommandParameter { name: "share", description: "The part of the room that the first part gets.", kind: ParameterKind::Text, is_required: true }];

/// The debug selector of the border.
const BORDER: &str = "test-split-border";

/// The debug selector of the first part.
const FIRST: &str = "test-split-first";

/// The debug selector of the second part.
const SECOND: &str = "test-split-second";

/// How thick the border is.
const THICKNESS: LogicalPixels = LogicalPixels::new(4.0);

/// The width from which on the parts of [`BY_WIDTH`] stand side by side.
const WIDE: LogicalPixels = LogicalPixels::new(500.0);

/// Parts that stand side by side where there is room, and one below the other elsewhere.
const BY_WIDTH: ViewSplitLayout = ViewSplitLayout::SideBySideFrom(|_| WIDE);

/// A view with two parts.
struct Divided {
    /// How they divide the room.
    split: ViewSplit,
}

impl Render for Divided {
    fn render(&mut self, _: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let part = |selector: &'static str| div().debug_selector(|| selector.to_owned()).size_full().into_any_element();
        div().size_full().flex().flex_col().child(self.split.render((part(FIRST), part(SECOND)), |divided| &mut divided.split, &theme, context))
    }
}

/// A window with a [`Divided`], and the shares that its command was given.
struct Shown {
    /// The view.
    view: Entity<Divided>,
    /// The window.
    window: VisualTestContext,
    /// What the command was given, in order.
    shares: Rc<RefCell<Vec<f32>>>,
}

impl Shown {
    /// Shows two parts that stand as `layout` says and share the room equally, in a window that is `width` wide and 400 pixels high.
    #[expect(clippy::expect_used, reason = "a window that cannot be set up must fail the test that needs it")]
    fn new(layout: ViewSplitLayout, width: f32) -> Self {
        let mut context = TestAppContext::single();
        let style = ViewSplitStyle {
            selector: BORDER,
            command: MOVE,
            layout,
            border: |theme| ViewSplitBorder { thickness: THICKNESS, color: theme.colors.pane_border, upper_line: None },
        };
        let shares: Rc<RefCell<Vec<f32>>> = Rc::default();
        let given = Rc::clone(&shares);
        let view = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            let view = app.new(|_| Divided { split: ViewSplit::new(style, 0.5) });
            let moved = view.clone();
            let handler: CommandHandler = Rc::new(move |arguments: &CommandArguments, handler_app| {
                let share = share_argument(arguments)?;
                given.borrow_mut().push(share);
                moved.update(handler_app, |divided, view_context| {
                    divided.split.set_share(share);
                    view_context.notify();
                });
                Ok(())
            });
            CommandDispatcher::register(app, Command::new(MOVE, "Move").with_parameters(PARAMETERS), Some(handler)).expect("the id is new");
            view
        });
        let shown = view.clone();
        let handle = context.add_window(move |_, _| Holder(shown));
        let window = VisualTestContext::from_window(handle.into(), &context);
        window.simulate_resize(size(px(width), px(400.0)));
        window.run_until_parked();
        Self { view, window, shares }
    }

    /// Presses the middle of the border and moves the pointer by `distance` with the button down. Returns where the pointer is then.
    fn begin_drag(&mut self, distance: Point<Pixels>) -> Point<Pixels> {
        let start = bounds_of(&mut self.window, BORDER).center();
        self.window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        self.move_to(start + distance);
        start + distance
    }

    /// Moves the pointer to `position` with the button down.
    fn move_to(&mut self, position: Point<Pixels>) {
        self.window.simulate_mouse_move(position, Some(MouseButton::Left), Modifiers::none());
        self.window.run_until_parked();
    }

    /// Returns where the border and the two parts are drawn.
    fn places(&mut self) -> [Bounds<Pixels>; 3] {
        [BORDER, FIRST, SECOND].map(|selector| bounds_of(&mut self.window, selector))
    }

    /// Returns how the parts stand, as the view says it.
    fn axis(&mut self) -> SplitAxis {
        self.window.update(|_, app| self.view.read(app).split.axis(&ActiveTheme::of(app).metrics))
    }
}

/// What the window shows: the view of [`Shown`].
struct Holder(Entity<Divided>);

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        self.0.clone()
    }
}

/// Covers MEMPROF-003 and DIAGTOOLS-011: the border lies between the parts and follows the pointer along the axis alone, through the command.
#[test]
fn render_when_the_border_is_dragged_should_move_it_with_the_pointer_through_the_command() {
    let cases = [(SplitAxis::Row, point(px(60.0), px(0.0))), (SplitAxis::Column, point(px(0.0), px(60.0)))];
    for (axis, expected) in cases {
        // Arrange
        let mut shown = Shown::new(ViewSplitLayout::Fixed(axis), 600.0);
        let [before, first, second] = shown.places();

        // Act
        shown.begin_drag(point(px(60.0), px(60.0)));
        let [after, ..] = shown.places();

        // Assert
        let is_between = match axis {
            SplitAxis::Row => first.right() <= before.left() && before.right() <= second.left() && before.size.width == px(THICKNESS.get()),
            SplitAxis::Column => first.bottom() <= before.top() && before.bottom() <= second.top() && before.size.height == px(THICKNESS.get()),
        };
        assert!(is_between, "{axis:?}: {first:?}, {before:?}, {second:?}");
        let missed = after.origin - before.origin - expected;
        assert!(missed.x.abs() <= px(1.0) && missed.y.abs() <= px(1.0), "{axis:?}: from {before:?} to {after:?}");
        assert!(matches!(&shown.shares.borrow()[..], [share] if *share > 0.5), "{axis:?}: {:?}", shown.shares.borrow());
    }
}

/// Covers TESTEXP-006: a border that is where the pointer holds it already runs no command.
#[test]
fn render_when_the_pointer_moves_only_beside_the_axis_should_run_no_command_again() {
    // Arrange
    let mut shown = Shown::new(ViewSplitLayout::Fixed(SplitAxis::Row), 600.0);
    let end = shown.begin_drag(point(px(60.0), px(0.0)));
    let count_before = shown.shares.borrow().len();

    // Act
    shown.move_to(end + point(px(0.0), px(50.0)));

    // Assert
    assert_eq!((count_before, shown.shares.borrow().len()), (1, 1));
}

/// Covers TESTEXP-006 and DOCK-059: the drag ends where the button is released or Esc is pressed.
#[test]
fn render_when_the_drag_has_ended_should_leave_the_border_where_it_is() {
    for is_ended_by_escape in [false, true] {
        // Arrange
        let mut shown = Shown::new(ViewSplitLayout::Fixed(SplitAxis::Row), 600.0);
        let end = shown.begin_drag(point(px(60.0), px(0.0)));
        if is_ended_by_escape {
            shown.window.simulate_keystrokes("escape");
        } else {
            shown.window.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        }
        shown.window.run_until_parked();

        // Act
        shown.move_to(end + point(px(90.0), px(0.0)));

        // Assert
        assert_eq!(shown.shares.borrow().len(), 1, "ended by Esc: {is_ended_by_escape}");
    }
}

/// Covers TESTEXP-001: the parts stand one below the other in a narrow room, side by side in a wide one, and change when the room does. Before they are drawn
/// they count as side by side.
#[test]
fn axis_when_the_room_changes_its_width_should_follow_it() {
    // Arrange
    let mut shown = Shown::new(BY_WIDTH, 400.0);
    let narrow = shown.axis();
    let [_, upper, lower] = shown.places();

    // Act
    shown.window.simulate_resize(size(px(700.0), px(400.0)));
    shown.window.run_until_parked();
    let wide = shown.axis();
    let [_, left, right] = shown.places();

    // Assert
    assert_eq!((narrow, wide), (SplitAxis::Column, SplitAxis::Row));
    assert!(upper.bottom() < lower.top() && left.right() < right.left(), "{upper:?}, {lower:?}, {left:?}, {right:?}");
}
