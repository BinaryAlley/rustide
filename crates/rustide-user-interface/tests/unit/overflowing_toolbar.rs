//! Unit tests for [`OverflowingToolbar`](crate::OverflowingToolbar).

use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, Context, Entity, FocusHandle, InteractiveElement as _, IntoElement, Modifiers, MouseButton, ParentElement as _, Pixels, Render, Styled as _,
    TestAppContext, VisualTestContext, Window, div, px,
};
use rustide_commands::{Command, CommandId, MenuItem};
use rustide_theme::{LogicalPixels, Theme};
use serde_json::json;

use crate::{
    ActiveTheme, CommandDispatcher, CommandHandler, ToolbarButton, ToolbarButtonBounds, ToolbarControl, ToolbarDropDownBox, ToolbarItem, ToolbarOverflow,
    ToolbarSearchBox, overflowing_toolbar, to_color,
};

/// The mark at the right end.
const MARK: &str = "test.more-button";

/// The bar.
const BAR: &str = "test.more-bar";

/// The commands of the toolbar's buttons, left to right: one that works, one that cannot run now, one that is not implemented and one that opens a list.
const BUTTONS: [CommandId; 4] = [CommandId::new("test.works"), CommandId::new("test.disabled"), CommandId::new("test.later"), CommandId::new("test.list")];

/// A window with a toolbar in a room as wide as the test says.
struct ToolbarOwner {
    /// How wide the toolbar is.
    width: f32,
    /// What does not fit.
    overflow: Entity<ToolbarOverflow>,
    /// Whether the list of the last button is open.
    is_list_open: Rc<Cell<bool>>,
    /// Where the last button is.
    list_button: ToolbarButtonBounds,
    /// What has the focus before the bar opens.
    focus_handle: FocusHandle,
}

impl Render for ToolbarOwner {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        let [works, disabled, later, list] = BUTTONS.map(|command| ToolbarButton::new(command, "wrench", "Button"));
        let list = list.with_drop_down_arrow_menu(vec![MenuItem::Command(BUTTONS[0])]).drop_down_open(self.is_list_open.get());
        let items = [works, disabled, later, list.recording_bounds(Rc::clone(&self.list_button))].map(ToolbarItem::Button);
        let toolbar = overflowing_toolbar(items.to_vec(), self.overflow.clone());
        div().size_full().track_focus(&self.focus_handle).child(div().w(px(self.width)).child(toolbar))
    }
}

/// Opens a window with the toolbar in a room `width` wide, whose commands are registered, and gives it the focus.
fn open_toolbar(context: &mut TestAppContext, width: f32) -> (Entity<ToolbarOwner>, &mut VisualTestContext) {
    let is_list_open = Rc::new(Cell::new(false));
    let overflow = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        let overflow = ToolbarOverflow::create(CommandId::new("test.more"), CommandId::new("test.close-more"), app);
        let (opened, closed, listed) = (overflow.clone(), overflow.clone(), Rc::clone(&is_list_open));
        let open: CommandHandler = Rc::new(move |_, handler_app| opened.update(handler_app, ToolbarOverflow::open));
        let close: CommandHandler = Rc::new(move |_, handler_app| {
            closed.update(handler_app, ToolbarOverflow::close);
            Ok(())
        });
        let toggle_list: CommandHandler = Rc::new(move |_, _| {
            listed.set(!listed.get());
            Ok(())
        });
        let nothing: CommandHandler = Rc::new(|_, _| Ok(()));
        let [works, disabled, later, list] = BUTTONS;
        let working = [("test.more", open), ("test.close-more", close), (works.as_str(), Rc::clone(&nothing)), (disabled.as_str(), nothing)];
        for (id, handler) in working.into_iter().chain([(list.as_str(), toggle_list)]) {
            CommandDispatcher::register(app, Command::new(CommandId::new(id), "Button"), Some(handler)).expect("the id is new");
        }
        CommandDispatcher::register(app, Command::new(later, "Later").not_implemented(), None).expect("the id is new");
        CommandDispatcher::set_enablement(app, disabled, Rc::new(|_| false));
        overflow
    });
    let (owner, window) = context.add_window_view(|window, view_context| {
        let focus_handle = view_context.focus_handle();
        window.focus(&focus_handle, view_context);
        ToolbarOwner { width, overflow, is_list_open, list_button: ToolbarButtonBounds::default(), focus_handle }
    });
    window.run_until_parked();
    (owner, window)
}

/// Clicks the middle of the element with the debug selector `selector`.
fn click(window: &mut VisualTestContext, selector: &'static str) {
    let place = window.debug_bounds(selector).expect("the element is drawn").center();
    window.simulate_click(place, Modifiers::none());
    window.run_until_parked();
}

/// Makes the toolbar `width` wide.
fn resize(owner: &Entity<ToolbarOwner>, window: &mut VisualTestContext, width: f32) {
    owner.update(window, |resized, context| {
        resized.width = width;
        context.notify();
    });
    window.run_until_parked();
}

/// Returns how many washes of the not-implemented red are painted in `place`.
fn washes_in(window: &mut VisualTestContext, place: Bounds<Pixels>) -> usize {
    let wash = to_color(Theme::dark().colors.not_implemented_icon_wash);
    window.update(|drawn, _| {
        let area = place.scale(drawn.scale_factor());
        drawn.painted_quads().iter().filter(|quad| quad.background.as_solid() == Some(wash) && area.contains(&quad.bounds.center())).count()
    })
}

/// Covers SETOOL-022 and AGENTS.md rule 30: the mark is red exactly while something behind it is not implemented.
#[test]
fn render_when_a_button_behind_the_mark_is_not_implemented_should_mark_the_mark() {
    for (width, expected_left_out, expected_washes) in [(80.0, json!(["test.later", "test.list"]), 1), (98.0, json!(["test.list"]), 0)] {
        // Arrange
        let mut context = TestAppContext::single();

        // Act
        let (owner, window) = open_toolbar(&mut context, width);

        // Assert
        let mark = window.debug_bounds(MARK).expect("the mark is drawn");
        assert_eq!(owner.read_with(window, |shown, app| shown.overflow.read(app).state()), json!({ "leftOut": expected_left_out, "isOpen": false }));
        assert_eq!(washes_in(window, mark), expected_washes, "width: {width}");
    }
}

/// Covers SETOOL-022: a click on a button that cannot run now leaves the bar open, one on a button that can closes it, and the focus goes back.
#[test]
fn render_when_a_button_in_the_bar_is_clicked_should_close_the_bar_only_if_it_does_something() {
    // Arrange
    let mut context = TestAppContext::single();
    let (owner, window) = open_toolbar(&mut context, 30.0);
    let has_focus = |shown: &mut VisualTestContext| owner.update_in(shown, |toolbar, focused, _| toolbar.focus_handle.is_focused(focused));

    // Act
    click(window, MARK);
    let opened = (window.debug_bounds(BAR).is_some(), has_focus(window));
    click(window, "test.disabled-button");
    let after_disabled = (window.debug_bounds(BAR).is_some(), has_focus(window));
    click(window, "test.works-button");
    let after_working = (window.debug_bounds(BAR).is_some(), has_focus(window));

    // Assert
    assert_eq!((opened, after_disabled, after_working), ((true, false), (true, false), (false, true)));
}

/// Covers SETOOL-022: a press that is let go of elsewhere uses no button, and a click with another mouse button neither.
#[test]
fn render_when_the_mouse_does_not_click_a_button_should_keep_the_bar_open() {
    // Arrange
    let mut context = TestAppContext::single();
    let (_owner, window) = open_toolbar(&mut context, 30.0);
    click(window, MARK);
    let [works, disabled] =
        ["test.works-button", "test.disabled-button"].map(|selector| window.debug_bounds(selector).expect("the button is in the bar").center());

    // Act
    window.simulate_mouse_down(works, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_up(disabled, MouseButton::Left, Modifiers::none());
    window.simulate_mouse_down(works, MouseButton::Right, Modifiers::none());
    window.simulate_mouse_up(works, MouseButton::Right, Modifiers::none());
    window.run_until_parked();

    // Assert
    assert!(window.debug_bounds(BAR).is_some());
}

/// Covers SETOOL-022: the bar closes when everything has a place, stays closed when the room gets narrow again, and gives the focus back.
#[test]
fn render_when_the_room_becomes_wide_enough_should_close_the_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let (owner, window) = open_toolbar(&mut context, 30.0);
    click(window, MARK);
    let was_open = window.debug_bounds(BAR).is_some();

    // Act
    resize(&owner, window, 300.0);
    let in_a_wide_room = (window.debug_bounds(BAR), window.debug_bounds(MARK));
    let has_focus = owner.update_in(window, |toolbar, focused, _| toolbar.focus_handle.is_focused(focused));
    resize(&owner, window, 30.0);

    // Assert
    assert!(was_open);
    assert_eq!((in_a_wide_room, has_focus), ((None, None), true));
    assert_eq!((window.debug_bounds(BAR), window.debug_bounds(MARK).is_some()), (None, true));
}

/// Covers SETOOL-022: the list of a button in the bar keeps the bar open until it closes, and hangs from the button there. While the bar is closed, it hangs
/// from the mark.
#[test]
fn render_when_the_list_of_a_button_in_the_bar_is_open_should_keep_the_bar_until_it_closes() {
    // Arrange
    let mut context = TestAppContext::single();
    let (owner, window) = open_toolbar(&mut context, 30.0);
    let recorded = |shown: &mut VisualTestContext| owner.read_with(shown, |toolbar, _| toolbar.list_button.get()).expect("the button has a place");
    let mark = window.debug_bounds(MARK).expect("the mark is drawn");
    let behind_the_mark = recorded(window);

    // Act
    click(window, MARK);
    click(window, "test.list-button");
    let (is_kept, in_the_bar) = (window.debug_bounds(BAR).is_some(), recorded(window));
    let button = window.debug_bounds("test.list-button").expect("the button is in the bar");
    owner.update(window, |toolbar, view_context| {
        toolbar.is_list_open.set(false);
        view_context.notify();
    });
    window.run_until_parked();

    // Assert
    assert_eq!((behind_the_mark.left(), behind_the_mark.right()), (mark.left(), mark.right()));
    assert!(is_kept, "the bar stays while the list is open");
    assert_eq!((in_the_bar.left(), in_the_bar.top()), (button.left(), button.top()));
    assert_eq!(window.debug_bounds(BAR), None);
}

/// Covers SETOOL-022 for entries of every kind: each has its command, a list where it has one, and is left out as a whole.
#[test]
fn render_when_nothing_fits_should_have_controls_of_every_kind_in_the_bar() {
    // Arrange
    let mut context = TestAppContext::single();
    let commands = ["test.choose", "test.count", "test.search"].map(CommandId::new);
    let overflow = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        for command in commands {
            CommandDispatcher::register(app, Command::new(command, "Control"), Some(Rc::new(|_, _| Ok(())))).expect("the id is new");
        }
        ToolbarOverflow::create(CommandId::new("test.more"), CommandId::new("test.close-more"), app)
    });
    let place = ToolbarButtonBounds::default();
    let width = LogicalPixels::new(100.0);
    let items = vec![
        ToolbarItem::DropDownBox(ToolbarDropDownBox::new(commands[0], "All", "Files", width).opening(Rc::clone(&place), |_, _| {})),
        ToolbarItem::Separator,
        ToolbarItem::Control(ToolbarControl::new(commands[1], "counter", |_, _| {
            div().debug_selector(|| "counter".to_owned()).w(px(40.0)).h(px(20.0)).into_any_element()
        })),
        ToolbarItem::SearchBox(ToolbarSearchBox::new(commands[2], "Search", width)),
    ];
    let shown = overflow.clone();
    let (_view, window) = context.add_window_view(|_, _| NarrowToolbar { items, overflow: shown });
    window.run_until_parked();
    let closed = overflow.read_with(window, |left_out, _| left_out.state());
    let has_place = place.get().is_some();

    // Act
    let outcome = overflow.update(window, ToolbarOverflow::open);
    window.run_until_parked();

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(closed, json!({ "leftOut": ["test.choose", "test.count", "test.search"], "isOpen": false }));
    assert!(has_place, "the list of the box would hang from the mark");
    let bar = window.debug_bounds(BAR).expect("the bar is drawn");
    for selector in ["test.choose-button", "counter", "test.search-button"] {
        assert!(window.debug_bounds(selector).is_some_and(|control| bar.contains(&control.center())), "{selector} is in the bar");
    }
}

/// A toolbar with room for the mark alone.
struct NarrowToolbar {
    /// The entries.
    items: Vec<ToolbarItem>,
    /// What does not fit.
    overflow: Entity<ToolbarOverflow>,
}

impl Render for NarrowToolbar {
    fn render(&mut self, _window: &mut Window, _context: &mut Context<'_, Self>) -> impl IntoElement {
        div().w(px(30.0)).child(overflowing_toolbar(self.items.clone(), self.overflow.clone()))
    }
}
