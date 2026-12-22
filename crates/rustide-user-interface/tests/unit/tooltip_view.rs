//! Unit tests for where [`TooltipView`] opens near the window's edges.

use std::time::Duration;

use gpui::{AppContext as _, Context, IntoElement, Modifiers, ParentElement as _, Quad, Render, Styled as _, TestAppContext, Window, div, px};
use rustide_commands::CommandId;
use rustide_theme::Theme;

use crate::{ActiveTheme, SettingsRegistry, ToolbarButton, TooltipView, environment_settings::TOOLTIP_COLORS, to_color, tooltip_colors::TooltipColors};

/// A view with one toolbar button in its bottom right corner.
struct CornerButton;

impl Render for CornerButton {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let button = ToolbarButton::new(CommandId::new("test.corner"), "save", "A tooltip wider than its button");
        div().size_full().relative().child(div().absolute().right(px(0.0)).bottom(px(0.0)).child(button))
    }
}

/// A tooltip with two lines.
struct TwoLineTooltip {
    /// The tooltip.
    tooltip: gpui::Entity<TooltipView>,
}

impl Render for TwoLineTooltip {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        self.tooltip.clone().into_any_element()
    }
}

/// Covers STARTBAR-005: a tooltip of two lines is 40 px tall, made of two 20 px lines.
#[test]
fn render_when_a_tooltip_has_two_lines_should_make_the_box_40_pixels_tall() {
    // Arrange
    let mut context = TestAppContext::single();
    let tooltip = context.update(|app| {
        let theme = Theme::dark();
        let shape = crate::TooltipShape { is_wrapped: false, zoom_factor: 1.0, line_height: Some(theme.metrics.tooltip_line_height) };
        app.set_global(ActiveTheme(theme));
        app.new(|_| TooltipView { text: "Linked Browsers - Disabled\nTurn it on first".into(), target: None, shape })
    });
    let (_view, window) = context.add_window_view(|_, _| TwoLineTooltip { tooltip });
    window.run_until_parked();

    // Act
    let bounds = window.debug_bounds("tooltip").expect("the tooltip is drawn");
    let step = Theme::dark().metrics.tooltip_line_height;

    // Assert
    assert_eq!(bounds.size.height, px(step.get() * 2.0));
    assert_eq!(step.get(), 20.0);
}

/// Covers MAINWIN-042: where the window ends right below the button, the tooltip opens above the button, and it stays inside
/// the window's right edge.
#[test]
fn builder_below_when_the_button_is_in_the_windows_corner_should_keep_the_tooltip_in_the_window_and_off_the_button() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(|app| app.set_global(ActiveTheme(Theme::dark())));
    let (_view, window) = context.add_window_view(|_, _| CornerButton);
    window.run_until_parked();
    let button = window.debug_bounds("test.corner-button").expect("the button is drawn");

    // Act
    window.simulate_mouse_move(button.center(), None, Modifiers::none());
    window.executor().advance_clock(Duration::from_secs(1));
    window.run_until_parked();

    // Assert
    let tooltip = window.debug_bounds("tooltip").expect("the tooltip shows");
    let size = window.update(|drawn, _| drawn.viewport_size());
    assert!(tooltip.size.width > button.size.width);
    assert!(tooltip.right() <= size.width && tooltip.left() >= px(0.0), "{tooltip:?} in {size:?}");
    assert!(tooltip.bottom() < button.top() && tooltip.top() >= px(0.0), "{tooltip:?} above {button:?}");
}

/// Covers OPTENV-023, THEMEDARK-105 and THEMEDARK-340: a tooltip is the light box with dark text until the user chooses dark tooltips, and the dark box
/// with light text then. Its size stays.
#[test]
fn render_when_the_user_has_chosen_the_colors_of_tooltips_should_paint_the_box_in_them() {
    let mut sizes = Vec::new();
    for (colors, is_dark) in [(None, false), (Some(TooltipColors::Light), false), (Some(TooltipColors::Dark), true)] {
        // Arrange
        let mut context = TestAppContext::single();
        let tooltip = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            SettingsRegistry::register(app, &TOOLTIP_COLORS).expect("the setting is registered once");
            if let Some(chosen) = colors {
                SettingsRegistry::set(app, &TOOLTIP_COLORS, chosen);
            }
            app.new(|_| TooltipView { text: "Save".into(), target: None, shape: false.into() })
        });

        // Act
        let (_view, window) = context.add_window_view(|_, _| TwoLineTooltip { tooltip });
        window.run_until_parked();

        // Assert
        let theme = Theme::dark().colors;
        let (fill, border) = if is_dark { (theme.tooltip_dark_fill, theme.tooltip_dark_border) } else { (theme.tooltip_fill, theme.tooltip_border) };
        let bounds = window.debug_bounds("tooltip").expect("the tooltip is drawn");
        let (quads, scale_factor) = window.update(|drawn, _| (drawn.painted_quads(), drawn.scale_factor()));
        // gpui paints the fill of an element as one quad and its border as four strips: quads of the whole box in the border's color, each cut to one edge
        // by its content mask.
        let of_the_box = || quads.iter().filter(|quad| quad.bounds == bounds.scale(scale_factor));
        let is_strip = |quad: &Quad| quad.content_mask.bounds.size.height.0 * 2.0 < quad.bounds.size.height.0;
        let painted_fill = of_the_box().find(|quad| !is_strip(quad)).and_then(|quad| quad.background.as_solid());
        let painted_border = of_the_box().find(|quad| is_strip(quad)).and_then(|quad| quad.background.as_solid());
        assert_eq!((painted_fill, painted_border), (Some(to_color(fill)), Some(to_color(border))), "{colors:?}");
        sizes.push(bounds.size);
    }
    assert!(sizes.windows(2).all(|pair| pair[0] == pair[1]), "{sizes:?}");
}
