//! Integration tests for the controls that dialogs and tool windows share: [`check_box`], [`outlined_check_box`] and
//! [`dialog_drop_down_box`].

use gpui::{Context, InteractiveElement as _, IntoElement, ParentElement as _, Quad, Render, Styled as _, TestAppContext, Window, div, px};
use rustide_theme::{LogicalPixels, Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, check_box, dialog_drop_down_box, outlined_check_box, to_color, to_pixels};

/// The color of the outlined check boxes, which nothing else in the window has.
const OUTLINE: ThemeColor = ThemeColor::rgb(0x12, 0x34, 0x56);

/// A window with two check boxes of each look and two drop-down boxes.
struct ControlWindow;

impl Render for ControlWindow {
    fn render(&mut self, window: &mut Window, context: &mut Context<'_, Self>) -> impl IntoElement {
        let size = (LogicalPixels::new(15.0), LogicalPixels::new(15.0));
        div()
            .w(px(300.0))
            .child(div().debug_selector(|| "on".to_owned()).child(check_box(true, "box-on", size, window, context)))
            .child(div().debug_selector(|| "off".to_owned()).child(check_box(false, "box-off", size, window, context)))
            .child(div().debug_selector(|| "outlined-on".to_owned()).child(outlined_check_box(true, "outlined-box-on", size, OUTLINE)))
            .child(div().debug_selector(|| "outlined-off".to_owned()).child(outlined_check_box(false, "outlined-box-off", size, OUTLINE)))
            .child(dialog_drop_down_box("chosen".into(), true, window, context).debug_selector(|| "works".to_owned()))
            .child(dialog_drop_down_box("chosen".into(), false, window, context).debug_selector(|| "later".to_owned()))
    }
}

/// Covers SESEARCH-012 and FINDFILES-003: a box has a mark while it is on, and the size that it is given.
#[test]
fn check_box_when_drawn_should_have_a_mark_only_while_it_is_on() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_, window) = context.add_window_view(|_, _| ControlWindow);

    // Act
    let marks = ["box-on-check", "box-off-check", "outlined-box-on-check", "outlined-box-off-check"].map(|name| window.debug_bounds(name).is_some());

    // Assert
    assert_eq!(marks, [true, false, true, false]);
    let heights = ["on", "off", "outlined-on", "outlined-off"].map(|name| window.debug_bounds(name).map(|bounds| bounds.size.height));
    assert_eq!(heights, [Some(px(15.0)); 4]);
}

/// Covers THEMEDARK-206: a check box of a dialog has an outline in the color that it is given, and what is behind it shows through.
#[test]
fn outlined_check_box_when_drawn_should_have_an_outline_and_no_fill() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_, window) = context.add_window_view(|_, _| ControlWindow);

    // Act
    let quads = window.update(|drawn, _| drawn.painted_quads());

    // Assert
    // gpui draws the sides of an outline as quads of their own, of which only the side shows.
    let outlined: Vec<_> = quads.iter().filter(|quad| quad.border_color == to_color(OUTLINE)).collect();
    let covers = |quad: &Quad, place| quad.bounds.intersect(&quad.content_mask.bounds).contains(place);
    let middles: Vec<_> = outlined.iter().map(|quad| quad.bounds.center()).collect();
    assert!(!middles.is_empty(), "there is no outline");
    assert!(middles.iter().all(|middle| !outlined.iter().any(|quad| covers(quad, middle))), "a box is filled: {outlined:?}");
}

/// Covers FINDFILES-003 and NOTDONE-003: the box is as tall as a text box and as wide as there is room, and its arrow is washed while nothing can be chosen.
#[test]
fn dialog_drop_down_box_when_it_is_not_implemented_should_be_marked() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (_, window) = context.add_window_view(|_, _| ControlWindow);
    let theme = Theme::dark();
    let wash = to_color(theme.colors.not_implemented_icon_wash);

    // Act
    let washed = ["works", "later"].map(|name| {
        let bounds = window.debug_bounds(name).expect("the box is drawn");
        let (quads, scale) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        let count = quads.iter().filter(|quad| quad.background.as_solid() == Some(wash) && bounds.scale(scale).contains(&quad.bounds.center())).count();
        (bounds.size.width, bounds.size.height, count)
    });

    // Assert
    let height = to_pixels(theme.metrics.dialog_text_box_height);
    assert_eq!(washed, [(px(300.0), height, 0), (px(300.0), height, 1)]);
}
