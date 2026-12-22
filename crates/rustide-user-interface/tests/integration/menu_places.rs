//! Integration tests for where menus and their submenus open near the edges of the window (MENUBAR-051), and for the arrow of a submenu row.

use gpui::{App, Bounds, Modifiers, Pixels, Point, Size, TestAppContext, VisualTestContext, point, px, size};
use rustide_commands::{Command, CommandError, CommandId, MenuItem};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, CommandDispatcher, MenuPopup, MenuStrip, TopLevelMenu, to_color};

use crate::document_well::bounds_of;

/// The command of every row that opens no submenu.
const ROW: CommandId = CommandId::new("test.row");

/// The row of the [`tall_menu`] that opens its submenu.
const SUBMENU_ROW: usize = 4;

/// The row of the submenu that opens a submenu of its own.
const NESTED_ROW: usize = 1;

/// The size of the window, unless a test needs another one.
const WINDOW: Size<Pixels> = size(px(900.0), px(600.0));

/// How far two edges may be apart that belong together: a submenu lies 2 px inside its parent menu, and places are rounded to whole pixels.
const CLOSE: Pixels = px(3.0);

/// The side of its parent menu on which a submenu opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Side {
    /// At the left of it.
    Left,
    /// At the right of it.
    Right,
}

/// Returns `count` rows that open no submenu.
fn rows(count: usize) -> Vec<MenuItem> {
    vec![MenuItem::Command(ROW); count]
}

/// Returns a menu of 10 rows. Its [`SUBMENU_ROW`] opens a submenu of `submenu_rows` rows, whose [`NESTED_ROW`] opens one of 2 rows.
fn tall_menu(submenu_rows: usize) -> Vec<MenuItem> {
    let mut submenu = rows(submenu_rows);
    submenu.insert(NESTED_ROW, MenuItem::Submenu { label: "Nested", items: rows(2) });
    let mut menu = rows(9);
    menu.insert(SUBMENU_ROW, MenuItem::Submenu { label: "Add", items: submenu });
    menu
}

/// Registers the command of the rows.
fn register_row(app: &mut App) -> Result<(), CommandError> {
    app.set_global(ActiveTheme(Theme::dark()));
    CommandDispatcher::register(app, Command::new(ROW, "A row of a menu"), None)
}

/// A window with an open menu.
struct OpenMenu {
    /// The window.
    window: VisualTestContext,
}

impl OpenMenu {
    /// Opens `items` as a context menu at `origin` in a window of `window_size`.
    ///
    /// # Errors
    ///
    /// Returns why the command of the rows could not be registered.
    fn new(context: &mut TestAppContext, items: Vec<MenuItem>, origin: Point<Pixels>, window_size: Size<Pixels>) -> Result<Self, CommandError> {
        context.update(register_row)?;
        let (_popup, window) = context.add_window_view(|window, popup_context| MenuPopup::new(items, origin, window, popup_context));
        window.simulate_resize(window_size);
        window.run_until_parked();
        Ok(Self { window: window.clone() })
    }

    /// Returns where the menu at `depth` is.
    fn panel(&mut self, depth: usize) -> Bounds<Pixels> {
        bounds_of(&mut self.window, format!("menu-{depth}")).unwrap_or_default()
    }

    /// Returns where the row at `index` of the menu at `depth` is.
    fn row(&mut self, depth: usize, index: usize) -> Bounds<Pixels> {
        bounds_of(&mut self.window, format!("menu-{depth}-row-{index}")).unwrap_or_default()
    }

    /// Lets the pointer rest on the row at `index` of the menu at `depth`.
    fn point_at(&mut self, depth: usize, index: usize) {
        let middle = self.row(depth, index).center();
        self.window.simulate_mouse_move(middle, None, Modifiers::none());
        self.window.run_until_parked();
    }

    /// Returns on which side of the menu at `depth` its submenu lies, or `None` when it is not right beside it.
    fn submenu_side(&mut self, depth: usize) -> Option<Side> {
        let (parent, submenu) = (self.panel(depth), self.panel(depth + 1));
        let sides = [(Side::Right, submenu.left() - parent.right()), (Side::Left, submenu.right() - parent.left())];
        sides.into_iter().find_map(|(side, distance)| (distance.abs() <= CLOSE).then_some(side))
    }

    /// Returns whether the submenu of the row at `index` of the menu at `depth` is level with that row.
    fn is_level(&mut self, depth: usize, index: usize) -> bool {
        (self.panel(depth + 1).top() - self.row(depth, index).top()).abs() <= CLOSE
    }

    /// Returns whether all of the menu at `depth` can be seen.
    fn is_inside(&mut self, depth: usize) -> bool {
        let panel = self.panel(depth);
        let window = self.window.update(|window, _| window.viewport_size());
        panel.size.width > px(0.0) && panel.left() >= px(0.0) && panel.top() >= px(0.0) && panel.right() <= window.width && panel.bottom() <= window.height
    }
}

/// Covers MENUBAR-051 and MENUBAR-017: a menu that had to move takes its submenus along, at every depth: level with their rows, right beside their parent menus
/// and inside the window.
#[test]
fn render_when_the_menu_opens_near_an_edge_should_open_its_submenus_beside_it_and_level_with_their_rows() {
    let cases = [
        ("away from the edges", point(px(10.0), px(10.0)), [Side::Right, Side::Right]),
        ("near the bottom", point(px(10.0), px(590.0)), [Side::Right, Side::Right]),
        ("near the right edge", point(px(890.0), px(10.0)), [Side::Left, Side::Right]),
        ("in the corner", point(px(890.0), px(590.0)), [Side::Left, Side::Right]),
    ];
    for (case, origin, expected_sides) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let mut menu = OpenMenu::new(&mut context, tall_menu(3), origin, WINDOW).expect("the command is new");

        // Act
        menu.point_at(0, SUBMENU_ROW);
        menu.point_at(1, NESTED_ROW);

        // Assert
        let places = [0, 1, 2].map(|depth| menu.panel(depth));
        assert_eq!([0, 1].map(|depth| menu.submenu_side(depth)), expected_sides.map(Some), "{case}: {places:?}");
        assert!(menu.is_level(0, SUBMENU_ROW) && menu.is_level(1, NESTED_ROW), "{case}: {places:?}");
        assert!([0, 1, 2].into_iter().all(|depth| menu.is_inside(depth)), "{case}: {places:?}");
    }
}

/// Covers MENUBAR-051: a submenu that is too tall for the room below its row moves up, but not farther than to the window's bottom edge.
#[test]
fn render_when_a_submenu_is_too_tall_below_its_row_should_move_it_up_only_as_far_as_needed() {
    for (case, left, expected_side) in [("at the right", px(10.0), Side::Right), ("at the left", px(890.0), Side::Left)] {
        // Arrange
        let mut context = TestAppContext::single();
        let mut menu = OpenMenu::new(&mut context, tall_menu(15), point(left, px(590.0)), WINDOW).expect("the command is new");

        // Act
        menu.point_at(0, SUBMENU_ROW);

        // Assert
        let (submenu, row) = (menu.panel(1), menu.row(0, SUBMENU_ROW));
        assert_eq!(menu.submenu_side(0), Some(expected_side), "{case}");
        assert!(submenu.top() < row.top(), "{case}: {submenu:?} {row:?}");
        assert!(menu.is_inside(1) && WINDOW.height - submenu.bottom() <= px(1.0), "{case}: {submenu:?}");
    }
}

/// Covers MENUBAR-051: where neither side of the parent menu has room, the submenu covers a part of it, but all of the submenu can be seen.
#[test]
fn render_when_the_window_has_no_room_beside_the_menu_should_keep_the_submenu_inside_and_level_with_its_row() {
    // Arrange
    let mut context = TestAppContext::single();
    let mut menu = OpenMenu::new(&mut context, tall_menu(3), point(px(10.0), px(10.0)), WINDOW).expect("the command is new");
    let narrow = menu.panel(0).size.width + px(40.0);
    menu.window.simulate_resize(size(narrow, WINDOW.height));
    menu.window.run_until_parked();

    // Act
    menu.point_at(0, SUBMENU_ROW);

    // Assert
    let places = [0, 1].map(|depth| menu.panel(depth));
    assert!(menu.is_inside(0) && menu.is_inside(1), "{places:?} in {narrow:?}");
    assert!(menu.is_level(0, SUBMENU_ROW), "{places:?}");
}

/// Covers MENUBAR-051 for the menus of the menu bar: in a window that is too low for one, and at whose right edge it opens, the submenu goes by where the menu
/// is.
#[test]
fn render_when_a_menu_of_the_menu_bar_had_to_move_should_open_its_submenu_beside_it_and_level_with_its_row() {
    // Arrange
    let mut context = TestAppContext::single();
    context.update(register_row).expect("the command is new");
    let menus = ["File", "Edit", "View"].map(|label| TopLevelMenu { label, items: tall_menu(3) });
    let (_strip, window) = context.add_window_view(|_, strip_context| MenuStrip::new(menus.into(), strip_context));
    window.run_until_parked();
    let mut menu = OpenMenu { window: window.clone() };
    let item = bounds_of(&mut menu.window, "menu-strip-View".to_owned()).expect("the strip shows the menu").center();
    menu.window.simulate_click(item, Modifiers::none());
    menu.window.run_until_parked();
    let (asked_for, width) = (menu.panel(0).origin, menu.panel(0).size.width);
    let low = size(asked_for.x + width - px(20.0), asked_for.y + menu.panel(0).size.height - px(5.0));

    // Act
    menu.window.simulate_resize(low);
    menu.window.run_until_parked();
    menu.point_at(0, SUBMENU_ROW);

    // Assert
    let places = [0, 1].map(|depth| menu.panel(depth));
    assert!(places[0].left() < asked_for.x && places[0].top() < asked_for.y, "the menu had to move: {places:?}");
    assert!(menu.is_level(0, SUBMENU_ROW), "{places:?}");
    assert!(menu.is_inside(0) && menu.is_inside(1), "{places:?} in {low:?}");
}

/// Covers NOTDONE-002 and THEMEDARK-109: the arrow of a submenu row takes the red of the label as its own color, so that it keeps its shape, and no wash
/// fills the box around it.
#[test]
fn render_when_nothing_in_a_submenu_is_implemented_should_not_lay_the_wash_over_its_arrow() {
    // Arrange
    let mut context = TestAppContext::single();

    // Act
    let mut menu = OpenMenu::new(&mut context, tall_menu(3), point(px(10.0), px(10.0)), WINDOW).expect("the command is new");

    // Assert
    let wash = to_color(Theme::dark().colors.not_implemented_icon_wash);
    let washed = menu.window.update(|window, _| window.painted_quads().iter().filter(|quad| quad.background.as_solid() == Some(wash)).count());
    assert_eq!(washed, 0, "no row has an icon, so nothing is washed");
    assert!(menu.window.debug_bounds("submenu-arrow-not-implemented").is_some(), "the arrow is drawn in red");
    assert_eq!(menu.window.debug_bounds("icon-submenu-arrow"), None, "and not in gray below it");
}
