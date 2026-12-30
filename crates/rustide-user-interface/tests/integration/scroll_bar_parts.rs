//! Integration tests for the parts of a [`ListScrollBar`]: its arrows, its track and its thumb (specs/shell/scroll-bars.md).

use std::time::Duration;

use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Point, Quad,
    Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, TestAppContext, VisualTestContext, Window, div, point, px,
};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, ListScrollBar, RowScrollBar, ScrollArea, ScrollBarSizes, Scrolled as _, to_color};

/// The height of a row.
const ROW: f32 = 25.0;

/// A view with a large picture and both scroll bars around it, a [`ScrollArea`] beside it and a [`RowScrollBar`] behind that.
struct BarsWindow {
    /// How far the picture is scrolled.
    scroll: ScrollHandle,
    /// Its scroll bar at the right.
    vertical: ListScrollBar,
    /// Its scroll bar at the bottom.
    horizontal: ListScrollBar,
    /// The focus of something else.
    focus: FocusHandle,
    /// The height of the picture's place.
    height: Pixels,
    /// How far the contents of the area are scrolled.
    area_scroll: ScrollHandle,
    /// How high they are.
    area_contents: Pixels,
    /// The first row in view of the list that counts its rows.
    first_row: usize,
}

impl BarsWindow {
    /// Creates the content of the window.
    fn new(context: &mut Context<'_, Self>) -> Self {
        Self {
            scroll: ScrollHandle::default(),
            vertical: ListScrollBar::default(),
            horizontal: ListScrollBar::horizontal(),
            focus: context.focus_handle(),
            height: px(300.0),
            area_scroll: ScrollHandle::default(),
            area_contents: px(1_000.0),
            first_row: 0,
        }
    }
}

impl Render for BarsWindow {
    fn render(&mut self, _: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let theme = ActiveTheme::of(context);
        let picture = div().w(px(2_000.0)).h(px(3_000.0)).flex_none();
        let scrolled = div().id("picture").size_full().overflow_scroll().track_scroll(&self.scroll).child(picture);
        let rows = self.scroll.with_rows_of(px(ROW));
        // It ends where the vertical one begins, as wherever there are both.
        let lying = self.horizontal.render(&rows, "picture-horizontal-scroll-bar", |shown: &mut Self| &mut shown.horizontal, &theme, context);
        let place = div()
            .relative()
            .flex_none()
            .w(px(400.0))
            .h(self.height)
            .child(scrolled)
            .child(self.vertical.render(&rows, "picture-scroll-bar", |shown: &mut Self| &mut shown.vertical, &theme, context))
            .child(div().absolute().left_0().bottom_0().h(px(ListScrollBar::WIDTH)).w(px(400.0 - ListScrollBar::WIDTH)).child(lying));
        let contents = div().flex_none().w_full().h(self.area_contents);
        let area = ScrollArea::new("notes", div().w(px(100.0)).max_h(px(200.0)), contents).track_scroll(&self.area_scroll);
        let view = context.weak_entity();
        let scroll_rows = move |count: isize, app: &mut gpui::App| {
            let scrolled_view = view.clone();
            app.defer(move |later_app| {
                let Some(shown_view) = scrolled_view.upgrade() else { return };
                shown_view.update(later_app, |shown, view_context| {
                    shown.first_row = shown.first_row.saturating_add_signed(count);
                    view_context.notify();
                });
            });
        };
        let bar = RowScrollBar::new("counted-scroll-bar", (self.first_row, 10, 100), ScrollBarSizes::of_lists(&theme.metrics), scroll_rows);
        div()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .items_start()
            .child(place)
            .child(area)
            .child(div().relative().flex_none().w(px(60.0)).h(px(200.0)).child(bar))
    }
}

/// Opens the window, drawn until the scroll bars know what they scroll.
fn opened(context: &mut TestAppContext) -> (Entity<BarsWindow>, &mut VisualTestContext) {
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (view, window) = context.add_window_view(|_, view_context| BarsWindow::new(view_context));
    redraw(&view, window);
    (view, window)
}

/// Draws the view again.
fn redraw(view: &Entity<BarsWindow>, window: &mut VisualTestContext) {
    view.update(window, |_, view_context| view_context.notify());
    window.run_until_parked();
}

/// Returns the center of the part called `selector`.
#[expect(clippy::panic, reason = "a part that is not drawn must fail the test that works with it")]
fn center(window: &mut VisualTestContext, selector: &'static str) -> Point<Pixels> {
    window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn")).center()
}

/// Presses the left button at `position` and holds it.
fn hold(window: &mut VisualTestContext, position: Point<Pixels>) {
    window.simulate_mouse_down(position, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Moves the pointer to `position` with the button held.
fn drag(window: &mut VisualTestContext, position: Point<Pixels>) {
    window.simulate_mouse_move(position, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Lets go of the button at `position`.
fn release(window: &mut VisualTestContext, position: Point<Pixels>) {
    window.simulate_mouse_up(position, MouseButton::Left, Modifiers::none());
    window.run_until_parked();
}

/// Lets `milliseconds` pass, in steps short enough that every repetition comes in turn.
fn wait(window: &mut VisualTestContext, milliseconds: u64) {
    for _ in 0..milliseconds / 10 {
        window.executor().advance_clock(Duration::from_millis(10));
        window.run_until_parked();
    }
}

/// Returns how far the picture is scrolled to the right and down.
fn place_of(view: &Entity<BarsWindow>, window: &VisualTestContext) -> (Pixels, Pixels) {
    let offset = view.read_with(window, |shown, _| shown.scroll.offset());
    (-offset.x, -offset.y)
}

/// Covers SCROLLBAR-001, SCROLLBAR-002: the arrows are at both ends of each bar and the thumb between them, also at the end of the way.
#[test]
fn render_when_the_contents_do_not_fit_should_draw_the_thumb_between_the_arrows() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    for offset in [point(px(0.0), px(0.0)), point(px(-1_600.0), px(-2_700.0))] {
        // Act
        view.update(window, |shown, _| shown.scroll.set_offset(offset));
        redraw(&view, window);

        // Assert
        let names = ["picture-scroll-bar", "picture-scroll-arrow-up", "picture-scroll-thumb", "picture-scroll-arrow-down"];
        let [bar, up, thumb, down] = names.map(|name| window.debug_bounds(name).expect("the part is drawn"));
        assert!(bar.top() == up.top() && up.bottom() <= thumb.top() && thumb.bottom() <= down.top() + px(0.01) && down.bottom() == bar.bottom());
        let horizontal_names = [
            "picture-horizontal-scroll-bar",
            "picture-horizontal-scroll-arrow-left",
            "picture-horizontal-scroll-thumb",
            "picture-horizontal-scroll-arrow-right",
        ];
        let [lying_bar, left, lying_thumb, right] = horizontal_names.map(|name| window.debug_bounds(name).expect("the part is drawn"));
        assert!(
            lying_bar.left() == left.left()
                && left.right() <= lying_thumb.left()
                && lying_thumb.right() <= right.left() + px(0.01)
                && right.right() == lying_bar.right()
        );
    }
}

/// Covers SCROLLBAR-003: a bar too short for its arrows shares its length between them and has no thumb.
#[test]
fn render_when_the_bar_is_too_short_should_leave_the_thumb_out() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);

    // Act
    view.update(window, |shown, _| shown.height = px(12.0));
    redraw(&view, window);
    redraw(&view, window);

    // Assert
    let [bar, up, down] = ["picture-scroll-bar", "picture-scroll-arrow-up", "picture-scroll-arrow-down"].map(|name| window.debug_bounds(name).expect("drawn"));
    assert!(up.bottom() <= down.top() + px(0.01) && down.bottom() <= bar.bottom() + px(0.01), "{up:?} {down:?} in {bar:?}");
    assert_eq!(window.debug_bounds("picture-scroll-thumb"), None);
}

/// Covers SCROLLBAR-010: each arrow goes one row, or a little to the side, and the first one does nothing at the start.
#[test]
fn simulate_click_when_an_arrow_is_clicked_should_scroll_one_step() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let side = px(Theme::dark().metrics.scroll_arrow_side_step.get());
    let clicks = [
        ("picture-scroll-arrow-up", (px(0.0), px(0.0))),
        ("picture-scroll-arrow-down", (px(0.0), px(ROW))),
        ("picture-horizontal-scroll-arrow-right", (side, px(ROW))),
        ("picture-scroll-arrow-up", (side, px(0.0))),
        ("picture-horizontal-scroll-arrow-left", (px(0.0), px(0.0))),
    ];
    for (arrow, expected) in clicks {
        // Act
        let position = center(window, arrow);
        window.simulate_click(position, Modifiers::none());
        wait(window, 1_000);

        // Assert
        assert_eq!(place_of(&view, window), expected, "{arrow}");
    }
}

/// Covers SCROLLBAR-012: an arrow that is held goes on after a pause, rests while the pointer is off it, and ends with the button.
#[test]
fn simulate_mouse_down_when_an_arrow_is_held_should_repeat_until_it_is_released() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let arrow = center(window, "picture-scroll-arrow-down");
    let beside = arrow - point(px(100.0), px(0.0));

    // Act
    hold(window, arrow);
    wait(window, 200);
    let in_the_pause = place_of(&view, window).1;
    wait(window, 700);
    let held = place_of(&view, window).1;
    drag(window, beside);
    let left = place_of(&view, window).1;
    wait(window, 700);
    let rested = place_of(&view, window).1;
    drag(window, arrow);
    wait(window, 700);
    let returned = place_of(&view, window).1;
    release(window, arrow);
    wait(window, 700);

    // Assert
    assert_eq!(in_the_pause, px(ROW));
    assert!(held > px(5.0 * ROW), "{held:?}");
    assert_eq!(rested, left, "the pointer was off the arrow");
    assert!(returned > rested, "{rested:?} {returned:?}");
    assert_eq!(place_of(&view, window).1, returned, "the button was released");
}

/// Returns whether the part called `selector` is filled with `color`.
#[expect(clippy::panic, reason = "a part that is not drawn must fail the test that looks at it")]
fn is_filled(window: &mut VisualTestContext, selector: &'static str, color: ThemeColor) -> bool {
    let part = window.debug_bounds(selector).unwrap_or_else(|| panic!("{selector} is not drawn"));
    let (quads, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
    let place = part.scale(scale);
    let is_part = |quad: &Quad| place.contains(&quad.bounds.center()) && (quad.bounds.size.height - place.size.height).as_f32().abs() <= 1.0;
    quads.iter().any(|quad| is_part(quad) && quad.background.as_solid() == Some(to_color(color)))
}

/// Covers SCROLLBAR-001: the square of an arrow is filled and the thumb is lighter while the pointer is on it, and only then.
#[test]
fn simulate_mouse_move_when_a_part_is_under_the_pointer_should_light_it() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_view, window) = opened(&mut context);
    let colors = Theme::dark().colors;
    let parts = [
        ("picture-scroll-arrow-up", colors.scroll_bar_arrow_lit_fill),
        ("picture-scroll-arrow-down", colors.scroll_bar_arrow_lit_fill),
        ("picture-horizontal-scroll-arrow-left", colors.scroll_bar_arrow_lit_fill),
        ("picture-horizontal-scroll-arrow-right", colors.scroll_bar_arrow_lit_fill),
        ("picture-scroll-thumb", colors.scroll_bar_thumb_lit),
        ("picture-horizontal-scroll-thumb", colors.scroll_bar_thumb_lit),
    ];
    let elsewhere = point(px(50.0), px(50.0));
    for (part, lit) in parts {
        // Act
        let position = center(window, part);
        let before = is_filled(window, part, lit);
        window.simulate_mouse_move(position, None, Modifiers::none());
        window.run_until_parked();
        let under_the_pointer = is_filled(window, part, lit);
        window.simulate_mouse_move(elsewhere, None, Modifiers::none());
        window.run_until_parked();

        // Assert
        assert_eq!([before, under_the_pointer, is_filled(window, part, lit)], [false, true, false], "{part}");
    }
}

/// Covers SCROLLBAR-001: an arrow that is held and a thumb that is dragged stay lit while the pointer is elsewhere, until the button is released.
#[test]
fn simulate_mouse_down_when_a_part_is_held_should_keep_it_lit_beside_the_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_view, window) = opened(&mut context);
    let colors = Theme::dark().colors;
    let elsewhere = point(px(50.0), px(50.0));
    for (part, lit) in [("picture-scroll-arrow-down", colors.scroll_bar_arrow_lit_fill), ("picture-scroll-thumb", colors.scroll_bar_thumb_lit)] {
        // Act
        let position = center(window, part);
        hold(window, position);
        drag(window, elsewhere);
        let held = is_filled(window, part, lit);
        release(window, elsewhere);

        // Assert
        assert_eq!([held, is_filled(window, part, lit)], [true, false], "{part}");
    }
}

/// Covers SCROLLBAR-011 and SCROLLBAR-012: a press beside the thumb scrolls by what is in view, and held it goes on until the thumb is under the pointer.
#[test]
fn simulate_mouse_down_when_the_track_is_held_should_page_until_the_thumb_is_there() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let bar = window.debug_bounds("picture-scroll-bar").expect("the bar is drawn");
    let pressed = bar.center();

    // Act
    hold(window, pressed);
    let after_the_press = place_of(&view, window).1;
    wait(window, 3_000);
    let rested = place_of(&view, window).1;
    let thumb = window.debug_bounds("picture-scroll-thumb").expect("the thumb is drawn");
    release(window, pressed);

    // Assert
    assert_eq!(after_the_press, px(300.0));
    assert!(rested > after_the_press && rested < px(2_700.0), "{rested:?}");
    assert!(thumb.top() <= pressed.y && pressed.y <= thumb.bottom(), "{thumb:?} is not at {pressed:?}");
}

/// Covers SCROLLBAR-013: the thumb is dragged also while the pointer is beside the bar, until the button is released, which may happen outside of the window.
#[test]
fn simulate_mouse_move_when_the_thumb_is_held_should_follow_the_pointer_beside_the_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let thumb = center(window, "picture-horizontal-scroll-thumb");

    // Act
    hold(window, thumb);
    drag(window, thumb + point(px(1_000.0), px(-200.0)));
    let at_the_end = place_of(&view, window);
    window.simulate_mouse_move(thumb, None, Modifiers::none());
    window.run_until_parked();
    drag(window, thumb);

    // Assert
    assert_eq!(at_the_end, (px(1_600.0), px(0.0)));
    assert_eq!(place_of(&view, window), at_the_end, "the button was released unseen");
}

/// Covers SCROLLBAR-012: when the bar is not drawn any more, holding it ends, though nobody hears of the release.
#[test]
fn simulate_mouse_down_when_the_view_is_not_drawn_any_more_should_end_the_repetition() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let arrow = center(window, "picture-scroll-arrow-down");

    // Act
    hold(window, arrow);
    window.update(|shown_window, app| {
        let other = app.new(|_| Empty);
        shown_window.replace_root(app, |_, _| Holder(other));
    });
    wait(window, 3_000);
    let ended = place_of(&view, window);
    wait(window, 3_000);

    // Assert
    assert_eq!(place_of(&view, window), ended);
    assert!(ended.1 < px(2_700.0), "it did not go to the end: {ended:?}");
}

/// Nothing to be seen.
struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div()
    }
}

/// A window with another view.
struct Holder(Entity<Empty>);

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().child(self.0.clone())
    }
}

/// Covers SCROLLBAR-014: no part of the bar takes the keyboard from where it is, or gives it to what is around the bar.
#[test]
fn simulate_click_when_the_bar_is_clicked_should_leave_the_focus() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    for part in ["picture-scroll-arrow-down", "picture-scroll-thumb", "picture-horizontal-scroll-arrow-left"] {
        // Act
        let position = center(window, part);
        window.simulate_click(position, Modifiers::none());

        // Assert
        let is_focused = window.update(|shown_window, app| view.read(app).focus.is_focused(shown_window));
        assert!(!is_focused, "{part}");
    }
}

/// Covers SCROLLBAR-005 and SCROLLBAR-020: an area is as high as its contents and has no bar while they fit, and has one, no higher than it may get, when they
/// do not.
#[test]
fn scroll_area_when_the_contents_grow_should_get_its_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let mut seen = Vec::new();

    // Act
    for height in [50.0, 1_000.0, 50.0] {
        view.update(window, |shown, _| shown.area_contents = px(height));
        redraw(&view, window);
        redraw(&view, window);
        seen.push(window.debug_bounds("notes-scroll-bar").map(|bar| bar.size.height));
    }

    // Assert
    assert_eq!(seen, [None, Some(px(200.0)), None]);
}

/// Covers SCROLLBAR-010 and SCROLLBAR-020: the bar of an area scrolls it, by the handle of whoever draws it.
#[test]
fn scroll_area_when_its_arrow_is_clicked_should_scroll() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    redraw(&view, window);

    // Act
    let arrow = center(window, "notes-scroll-arrow-down");
    window.simulate_click(arrow, Modifiers::none());
    window.run_until_parked();

    // Assert
    let step = px(Theme::dark().metrics.scroll_arrow_row_step.get());
    assert_eq!(view.read_with(window, |shown, _| shown.area_scroll.offset().y), -step);
}

/// Covers SCROLLBAR-010 to SCROLLBAR-013: the bar of a list that counts its rows does the same as the others, though the list is drawn anew each time.
#[test]
fn row_scroll_bar_when_used_should_scroll_the_list_by_rows() {
    // Arrange
    let mut context = TestAppContext::single();
    let (view, window) = opened(&mut context);
    let first_row = |shown: &VisualTestContext| view.read_with(shown, |list, _| list.first_row);
    let arrow = center(window, "counted-scroll-arrow-down");

    // Act
    window.simulate_click(arrow, Modifiers::none());
    window.run_until_parked();
    let after_a_click = first_row(window);
    hold(window, arrow);
    wait(window, 1_000);
    release(window, arrow);
    let after_holding = first_row(window);
    let thumb = center(window, "counted-scroll-thumb");
    hold(window, thumb);
    drag(window, thumb + point(px(-300.0), px(1_000.0)));
    release(window, thumb);

    // Assert
    assert_eq!(after_a_click, 1);
    assert!(after_holding > 5, "{after_holding}");
    assert_eq!(first_row(window), 90);
}
